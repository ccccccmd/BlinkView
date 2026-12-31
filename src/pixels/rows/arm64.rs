//! Lossless JPEG row codec for Windows ARM64. The three planes, block
//! headers and verbatim tail have the same layout as the x64 codec.
use core::arch::aarch64::*;

pub(super) fn available() -> bool {
    // Advanced SIMD is part of the Windows ARM64 ABI.
    cfg!(target_feature = "neon")
}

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
// supported width, plan the byte pairs and right shifts once at compile time.
struct Expansion {
    pairs: [u8; 16],
    shifts: [i16; 8],
}

static EXPAND: [Expansion; 9] = {
    let mut plans = [const {
        Expansion {
            pairs: [0; 16],
            shifts: [0; 8],
        }
    }; 9];
    let mut bits = 0;
    while bits <= 8 {
        let mut i = 0;
        while i < 8 {
            let pos = i * bits;
            plans[bits].pairs[2 * i] = (pos / 8) as u8;
            plans[bits].pairs[2 * i + 1] = (pos / 8 + 1) as u8;
            plans[bits].shifts[i] = -((pos % 8) as i16);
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
        let aligned = vshlq_u16(vreinterpretq_u16_u8(lanes), vld1q_s16(p.shifts.as_ptr()));
        let mask = vdup_n_u8(((1u16 << bits) - 1) as u8);
        vand_u8(vmovn_u16(aligned), mask)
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
        let mut header = 0u16;
        for (i, plane) in [vsub_u8(b, g), g, vsub_u8(r, g)].into_iter().enumerate() {
            let diff = vsub_u8(plane, vext_u8::<7>(prev[i], plane));
            prev[i] = plane;
            let sign = vreinterpret_u8_s8(vshr_n_s8::<7>(vreinterpret_s8_u8(diff)));
            let zig = veor_u8(vshl_n_u8::<1>(diff), sign);
            let bits = (8 - vmaxv_u8(zig).leading_zeros()) as usize;
            header |= (bits as u16) << (4 * i);
            let word = vget_lane_u64::<0>(vreinterpret_u64_u8(zig));
            buf[pos..pos + 8].copy_from_slice(&pack(word, bits).to_le_bytes());
            pos += bits;
        }
        buf[..2].copy_from_slice(&header.to_le_bytes());
        n += pos;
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
        let header = u16::from_le_bytes([src[n], src[n + 1]]);
        n += 2;
        let mut planes = [zero; 3];
        for (i, plane) in planes.iter_mut().enumerate() {
            let bits = (header >> (4 * i) & 15) as usize;
            if bits == 0 {
                *plane = prev[i];
                continue;
            }
            let word = u64::from_le_bytes(src[n..n + 8].try_into().unwrap());
            n += bits;
            let zig = unpack(word, bits);
            let sign = vneg_s8(vreinterpret_s8_u8(vand_u8(zig, vdup_n_u8(1))));
            let d = veor_u8(vshr_n_u8::<1>(zig), vreinterpret_u8_s8(sign));
            // Inclusive prefix sum, with a carry from the preceding block.
            let d = vadd_u8(d, vext_u8::<7>(zero, d));
            let d = vadd_u8(d, vext_u8::<6>(zero, d));
            let d = vadd_u8(d, vext_u8::<4>(zero, d));
            *plane = vadd_u8(d, prev[i]);
            prev[i] = vdup_lane_u8::<7>(*plane);
        }
        let [b, g, r] = planes;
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
                assert_eq!(got, word);
            }
        }
    }
}
