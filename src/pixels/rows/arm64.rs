//! Lossless JPEG row codec for Windows ARM64. The row format is private
//! to this process. Each eight-pixel block stores signed differences for
//! B-G, G and R-G. Any final partial block is verbatim.
use core::arch::aarch64::*;

pub(super) fn available() -> bool {
    // Advanced SIMD is part of the Windows ARM64 ABI.
    cfg!(target_feature = "neon")
}

const GREEN_ONLY: u8 = 0xf0;

// Join adjacent fields in three stages. Each byte has at most 'bits'
// significant bits, so a pair, quartet and octet fit in 16, 32 and 64 bits.
const BYTES: u64 = 0x00ff_00ff_00ff_00ff;
const PAIRS: u64 = 0x0000_ffff_0000_ffff;
const HALF: u64 = 0xffff_ffff;

fn pack(x: u64, bits: usize) -> u64 {
    let x = (x & BYTES) | (((x >> 8) & BYTES) << bits);
    let x = (x & PAIRS) | (((x >> 16) & PAIRS) << (2 * bits));
    (x & HALF) | ((x >> 32) << (4 * bits))
}

// A field of at most eight bits spans one or two bytes. For every
// supported width, plan the byte pairs and signed shifts once at compile time.
struct Expansion {
    pairs: [u8; 16],
    left: [i16; 8],
    right: [i16; 8],
}

static EXPAND: [Expansion; 9] = {
    let mut plans = [const {
        Expansion {
            pairs: [0; 16],
            left: [0; 8],
            right: [0; 8],
        }
    }; 9];
    let mut bits = 0;
    while bits <= 8 {
        let mut i = 0;
        while i < 8 {
            let pos = i * bits;
            plans[bits].pairs[2 * i] = (pos / 8) as u8;
            plans[bits].pairs[2 * i + 1] = (pos / 8 + 1) as u8;
            // Move the sign bit to bit 15, then shift back arithmetically.
            // A zero-width field shifts the entire lane out, even if the
            // next block or the padding is nonzero.
            plans[bits].left[i] = (16 - bits - pos % 8) as i16;
            plans[bits].right[i] = bits as i16 - 16;
            i += 1;
        }
        bits += 1;
    }
    plans
};

#[inline(always)]
fn unpack(x: u64, bits: usize) -> uint8x8_t {
    let p = &EXPAND[bits];
    // SAFETY: the fixed-size arrays cover one full register per load.
    // A pair ending at byte 8 reads the zeroed upper half of the table.
    unsafe {
        let table = vcombine_u8(vcreate_u8(x), vdup_n_u8(0));
        let lanes = vqtbl1q_u8(table, vld1q_u8(p.pairs.as_ptr()));
        let high = vshlq_s16(vreinterpretq_s16_u8(lanes), vld1q_s16(p.left.as_ptr()));
        vreinterpret_u8_s8(vmovn_s16(vshlq_s16(high, vld1q_s16(p.right.as_ptr()))))
    }
}

#[target_feature(enable = "neon")]
pub(super) unsafe fn encode(src: &[[u8; 4]], dst: &mut [u8]) -> Option<usize> {
    let (blocks, tail) = src.as_chunks::<8>();
    let mut prev = [vdup_n_u8(0); 3];
    let mut n = 0;
    for block in blocks {
        // Reserve the largest possible block before writing overlapping words.
        let buf = dst.get_mut(n..n + 26)?;
        // SAFETY: the block contains exactly 32 initialized BGRA bytes.
        let uint8x8x4_t(b, g, r, _) = unsafe { vld4_u8(block.as_ptr().cast()) };
        let mut pos = 2;
        let mut widths = [0u8; 3];
        for (i, plane) in [vsub_u8(b, g), g, vsub_u8(r, g)].into_iter().enumerate() {
            let diff = vsub_u8(plane, vext_u8::<7>(prev[i], plane));
            prev[i] = plane;
            let sign = vreinterpret_u8_s8(vshr_n_s8::<7>(vreinterpret_s8_u8(diff)));
            let zig = veor_u8(vshl_n_u8::<1>(diff), sign);
            let bits = (8 - vmaxv_u8(zig).leading_zeros()) as usize;
            // Zigzag tells us how many bits a signed field requires. Store
            // the original low bits so unpack can sign-extend in one pass.
            widths[i] = bits as u8;
            let mask = vdup_n_u8(((1u16 << bits) - 1) as u8);
            let word = vget_lane_u64::<0>(vreinterpret_u64_u8(vand_u8(diff, mask)));
            buf[pos..pos + 8].copy_from_slice(&pack(word, bits).to_le_bytes());
            pos += bits;
        }
        let chroma = widths[0] | (widths[2] << 4);
        if chroma == 0 {
            // Neither colour difference changes. Both nibbles in a normal
            // header are at most 8, so 0xf0..=0xf8 can encode G alone.
            buf[0] = GREEN_ONLY | widths[1];
            buf.copy_within(2..10, 1);
            n += pos - 1;
        } else {
            buf[0] = chroma;
            buf[1] = (pos - 2) as u8;
            n += pos;
        }
    }
    let bytes = tail.as_flattened();
    dst.get_mut(n..n + bytes.len())?.copy_from_slice(bytes);
    Some(n + bytes.len())
}

#[target_feature(enable = "neon")]
pub(super) unsafe fn decode(src: &[u8], dst: &mut [[u8; 4]]) {
    let (blocks, tail) = dst.as_chunks_mut::<8>();
    let zero = vdup_n_u8(0);
    let mut prev = [zero; 3];
    let mut n = 0;
    for block in blocks {
        // Each complete row, including its last empty plane, has eight
        // readable padding bytes. The fields mask out all following data.
        let read = |at: usize, bits: usize, last: &mut uint8x8_t| {
            let word = u64::from_le_bytes(src[at..at + 8].try_into().unwrap());
            let d = unpack(word, bits);
            let d = vadd_u8(d, vext_u8::<7>(zero, d));
            let d = vadd_u8(d, vext_u8::<6>(zero, d));
            let d = vadd_u8(d, vext_u8::<4>(zero, d));
            let plane = vadd_u8(d, *last);
            *last = vdup_lane_u8::<7>(plane);
            plane
        };
        let tag = src[n];
        let (b, g, r) = if tag >= GREEN_ONLY {
            let bits = (tag - GREEN_ONLY) as usize;
            let g = if bits == 0 {
                prev[1]
            } else {
                read(n + 1, bits, &mut prev[1])
            };
            n += 1 + bits;
            (prev[0], g, prev[2])
        } else {
            let blue = (tag & 15) as usize;
            let red = (tag >> 4) as usize;
            let total = src[n + 1] as usize;
            let start = n + 2;
            n = start + total;
            (
                read(start, blue, &mut prev[0]),
                read(start + blue, total - blue - red, &mut prev[1]),
                read(n - red, red, &mut prev[2]),
            )
        };
        let pixels = uint8x8x4_t(vadd_u8(b, g), g, vadd_u8(r, g), vdup_n_u8(255));
        // SAFETY: the block holds exactly eight writable BGRA pixels.
        unsafe { vst4_u8(block.as_mut_ptr().cast(), pixels) }
    }
    let bytes = tail.as_flattened_mut();
    bytes.copy_from_slice(&src[n..n + bytes.len()]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_final_block_needs_only_the_eight_padding_bytes() {
        let pixels = [[127, 15, 250, 255]; 16];
        let mut encoded = [0u8; 64];
        let mut restored = [[0u8; 4]; 16];
        // SAFETY: ARM64 has NEON. The final block has three empty planes.
        unsafe {
            let n = encode(&pixels, &mut encoded).unwrap();
            assert_eq!(encoded[n - 1], GREEN_ONLY);
            encoded[n..n + 8].fill(255);
            decode(&encoded[..n + 8], &mut restored);
        }
        assert_eq!(pixels, restored);
    }

    #[test]
    fn one_byte_headers_keep_nonzero_colour_offsets_across_blocks() {
        for bits in 0..=8 {
            let step = if bits == 0 { 0 } else { 128u8 >> (8 - bits) };
            let mut pixels = [[37u8, 0, 19, 255]; 25];
            for p in &mut pixels[8..24] {
                *p = [
                    37u8.wrapping_sub(step),
                    0u8.wrapping_sub(step),
                    19u8.wrapping_sub(step),
                    255,
                ];
            }
            let mut encoded = [0u8; 96];
            let mut out = [[0u8; 4]; 25];
            // SAFETY: Windows ARM64 requires NEON. Keep eight padding bytes.
            unsafe {
                let n = encode(&pixels, &mut encoded).unwrap();
                let second = 2 + encoded[1] as usize;
                assert_eq!(encoded[second], GREEN_ONLY + bits);
                assert_eq!(n, second + 1 + bits as usize + 1 + 4);
                decode(&encoded[..n + 8], &mut out);
            }
            assert_eq!(out, pixels);
        }
    }

    #[test]
    fn all_plane_widths_match_bit_order_and_ignore_following_bytes() {
        for bits in 0..=8 {
            let mask = (1u64 << bits) - 1;
            for seed in 0..=255u8 {
                let bytes = std::array::from_fn(|i| seed.rotate_left(i as u32) & mask as u8);
                let word = u64::from_le_bytes(bytes);
                let expected = bytes
                    .into_iter()
                    .rev()
                    .fold(0u64, |v, x| (v << bits) | u64::from(x));
                assert_eq!(pack(word, bits), expected);
                let padding = u64::MAX.checked_shl(8 * bits as u32).unwrap_or(0);
                let result = unpack(expected | padding, bits);
                // SAFETY: Windows ARM64 requires NEON.
                let got = unsafe { vget_lane_u64::<0>(vreinterpret_u64_u8(result)) };
                let signed = bytes.map(|b| {
                    if bits != 0 && b >> (bits - 1) != 0 {
                        b | !(mask as u8)
                    } else {
                        b
                    }
                });
                assert_eq!(got.to_le_bytes(), signed);
            }
        }
    }
}
