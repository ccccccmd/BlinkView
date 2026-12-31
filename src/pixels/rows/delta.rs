//! Lossless, independently readable rows for an opaque scaled JPEG.
//! Blocks of eight pixels store horizontal differences of G, B-G and R-G.
//! One tag per block at the start of the row lets the next layout load
//! independently of the previous block. Each plane takes 0..8 bytes.
//! No encoded bytes originate outside this module.
use core::arch::x86_64::*;

pub(super) fn available() -> bool {
    is_x86_feature_detected!("ssse3") && is_x86_feature_detected!("bmi2")
}

// Each byte selects three plane widths. Round color widths up to
// one of five lossless sizes so 5 * 9 * 5 combinations fit in one byte.
pub(super) const BLOCK_BYTES: usize = 25;
const COLOR: [usize; 5] = [0, 2, 3, 4, 8];

// The maximum unsigned delta of a plane determines its bit width.
// Map the three maxima to their layout digits, without a branch per color.
const fn byte_widths(color: bool) -> [u8; 256] {
    let mut lut = [0; 256];
    let mut i = 0;
    while i < 256 {
        let bits = 8 - (i as u8).leading_zeros() as u8;
        lut[i] = if color {
            match bits {
                0 => 0,
                1 | 2 => 1,
                3 => 2,
                4 => 3,
                _ => 4,
            }
        } else {
            bits
        };
        i += 1;
    }
    lut
}
static CHROMA: [u8; 256] = byte_widths(true);
static GREEN: [u8; 256] = byte_widths(false);

#[derive(Clone, Copy)]
struct Layout {
    b: u64,
    g: u64,
    r: u64,
    bytes: u8,
    green_at: u8,
    red_at: u8,
    sign: i32,
}
// The high bit of each signed field. A missing plane has no sign bit.
const fn sign_bit(bits: u8) -> u8 {
    ((1_u16 << bits) >> 1) as u8
}
static LAYOUT: [Layout; 256] = {
    let mut result = [Layout {
        b: 0,
        g: 0,
        r: 0,
        bytes: 0,
        green_at: 0,
        red_at: 0,
        sign: 0,
    }; 256];
    let mut i = 0;
    while i < 225 {
        let b = COLOR[i % 5] as u8;
        let g = (i / 25) as u8;
        let r = COLOR[(i / 5) % 5] as u8;
        result[i] = Layout {
            b: mask(b as usize),
            g: mask(g as usize),
            r: mask(r as usize),
            bytes: b + g + r,
            green_at: b,
            red_at: b + g,
            sign: i32::from_le_bytes([sign_bit(b), sign_bit(g), sign_bit(r), 0]),
        };
        i += 1;
    }
    result
};
// A row starts with its layout tags. Reject different prefixes before
// comparing the entire row. Short rows always get a full comparison.
#[inline(always)]
pub(super) fn matching_headers<'a>(
    offsets: impl Iterator<Item = &'a u32>,
    data: &'a [u8],
    cursor: usize,
    bytes: usize,
) -> impl Iterator<Item = &'a u32> {
    let prefix = data[cursor..].first_chunk::<8>();
    offsets.filter(move |&&start| bytes < 8 || data[start as usize..].first_chunk::<8>() == prefix)
}

// Replicate each green channel into the blue and red positions.
#[target_feature(enable = "ssse3")]
fn green(p: __m128i) -> __m128i {
    _mm_shuffle_epi8(
        p,
        _mm_setr_epi8(1, -1, 1, -1, 5, -1, 5, -1, 9, -1, 9, -1, 13, -1, 13, -1),
    )
}
const ONES: u64 = 0x0101010101010101;
const fn mask(bits: usize) -> u64 {
    ((1u64 << bits) - 1) * ONES
}

// A tail shorter than one block is a verbatim BGRA suffix. Eight padding
// bytes at the end of each allocation allow full-word loads on short planes.
#[target_feature(enable = "ssse3,bmi2")]
pub(super) unsafe fn encode(src: &[[u8; 4]], dst: &mut [u8]) -> Option<usize> {
    let (blocks, tail) = src.as_chunks::<8>();
    let (tags, dst) = dst.split_at_mut_checked(blocks.len())?;
    let mut n = 0;
    let mut prev = _mm_setzero_si128();
    for (tag, block) in tags.iter_mut().zip(blocks) {
        let buf = dst.get_mut(n..n + BLOCK_BYTES - 1)?;
        // SAFETY: two groups of four pixels, each exactly one SSE register.
        let a = unsafe { _mm_loadu_si128(block.as_ptr().cast()) };
        let b = unsafe { _mm_loadu_si128(block.as_ptr().add(4).cast()) };
        let a = _mm_sub_epi8(a, green(a));
        let b = _mm_sub_epi8(b, green(b));
        let zig = |x| {
            let sign = _mm_cmpgt_epi8(_mm_setzero_si128(), x);
            _mm_xor_si128(_mm_add_epi8(x, x), sign)
        };
        let lo = _mm_sub_epi8(a, _mm_alignr_epi8::<12>(a, prev));
        let hi = _mm_sub_epi8(b, _mm_alignr_epi8::<12>(b, a));
        prev = b;
        // Zigzag only selects the width. Store the original low bits,
        // so decoding can sign-extend an entire BGRA block in two steps.
        let m = _mm_max_epu8(zig(lo), zig(hi));
        let m = _mm_max_epu8(m, _mm_srli_si128::<8>(m));
        let m = _mm_max_epu8(m, _mm_srli_si128::<4>(m));
        let [mb, mg, mr, _] = _mm_cvtsi128_si32(m).to_le_bytes();
        let collect = _mm_setr_epi8(0, 4, 8, 12, 1, 5, 9, 13, 2, 6, 10, 14, -1, -1, -1, -1);
        let lo = _mm_shuffle_epi8(lo, collect);
        let hi = _mm_shuffle_epi8(hi, collect);
        let bg = _mm_unpacklo_epi32(lo, hi);
        let red = _mm_unpackhi_epi32(lo, hi);
        let b = _mm_cvtsi128_si64(bg) as u64;
        let g = _mm_cvtsi128_si64(_mm_srli_si128::<8>(bg)) as u64;
        let r = _mm_cvtsi128_si64(red) as u64;
        let ng = GREEN[mg as usize] as usize;
        let ib = CHROMA[mb as usize] as usize;
        let ir = CHROMA[mr as usize] as usize;
        let code = (ib + 5 * ir + 25 * ng) as u8;
        *tag = code;
        // The last write can span at most 16 + 8 bytes. Later
        // stores overwrite only the unused high bytes of earlier words.
        let layout = &LAYOUT[code as usize];
        for (start, x, bits) in [
            (0, b, layout.b),
            (layout.green_at, g, layout.g),
            (layout.red_at, r, layout.r),
        ] {
            let i = start as usize;
            buf[i..i + 8].copy_from_slice(&_pext_u64(x, bits).to_le_bytes());
        }
        n += layout.bytes as usize;
    }
    let bytes = tail.as_flattened();
    dst.get_mut(n..n + bytes.len())?.copy_from_slice(bytes);
    Some(tags.len() + n + bytes.len())
}

type Block = [[u8; 4]; 8];

#[target_feature(enable = "sse2,bmi2")]
#[inline]
fn planes(src: &[u8], tag: u8, cursor: &mut usize) -> (__m128i, __m128i) {
    let layout = &LAYOUT[tag as usize];
    let n = *cursor;
    *cursor += layout.bytes as usize;
    let red = layout.red_at as usize;
    // The last plane starts after B and G. A single checked window
    // covers all three word loads, including zero-width planes.
    let window = &src[n..n + red + 8];
    let extract = |i: usize, bits| {
        let v = u64::from_le_bytes(window[i..i + 8].try_into().unwrap());
        _mm_cvtsi64_si128(_pdep_u64(v, bits) as i64)
    };
    let b = extract(0, layout.b);
    let g = extract(layout.green_at as usize, layout.g);
    let r = extract(red, layout.r);
    let bg = _mm_unpacklo_epi8(b, g);
    let ra = _mm_unpacklo_epi8(r, _mm_setzero_si128());
    (bg, ra)
}

#[target_feature(enable = "ssse3,bmi2")]
fn decode_narrow(src: &[u8], tags: &[u8], blocks: &mut [Block]) -> usize {
    let mut n = 0;
    // Alpha deltas are zero. Carry opaque alpha through the prefix sum.
    let mut prev = _mm_set1_epi32(-16777216);
    for (block, &tag) in blocks.iter_mut().zip(tags) {
        let (bg, ra) = planes(src, tag, &mut n);
        let mut prefix = |v| {
            let sign = _mm_set1_epi32(LAYOUT[tag as usize].sign);
            let d = _mm_sub_epi8(_mm_xor_si128(v, sign), sign);
            let d = _mm_add_epi8(d, _mm_slli_si128::<4>(d));
            let d = _mm_add_epi8(d, _mm_slli_si128::<8>(d));
            let pixels = _mm_add_epi8(d, prev);
            prev = _mm_shuffle_epi32::<255>(pixels);
            _mm_add_epi8(pixels, green(pixels))
        };
        let a = prefix(_mm_unpacklo_epi16(bg, ra));
        let b = prefix(_mm_unpackhi_epi16(bg, ra));
        // SAFETY: block has exactly eight consecutive BGRA pixels.
        unsafe {
            _mm_storeu_si128(block.as_mut_ptr().cast(), a);
            _mm_storeu_si128(block.as_mut_ptr().add(4).cast(), b);
        }
    }
    n
}

#[target_feature(enable = "bmi2,avx2")]
fn decode_wide(src: &[u8], tags: &[u8], blocks: &mut [Block]) -> usize {
    let mut n = 0;
    // Alpha deltas are zero. Carry opaque alpha through the prefix sum.
    let mut prev = _mm256_set1_epi32(-16777216);
    let greens = _mm256_broadcastsi128_si256(_mm_setr_epi8(
        1, -1, 1, -1, 5, -1, 5, -1, 9, -1, 9, -1, 13, -1, 13, -1,
    ));
    for (block, &tag) in blocks.iter_mut().zip(tags) {
        let (bg, ra) = planes(src, tag, &mut n);
        let lo = _mm_unpacklo_epi16(bg, ra);
        let hi = _mm_unpackhi_epi16(bg, ra);
        let v = _mm256_set_m128i(hi, lo);
        // Flip each sign bit and subtract it to extend within each byte.
        let sign = _mm256_set1_epi32(LAYOUT[tag as usize].sign);
        let d = _mm256_sub_epi8(_mm256_xor_si256(v, sign), sign);
        let d = _mm256_add_epi8(d, _mm256_slli_si256::<4>(d));
        let d = _mm256_add_epi8(d, _mm256_slli_si256::<8>(d));
        // Each lane now holds four prefix sums. Carry the last pixel
        // of the low lane into all four pixels in the high lane.
        let last = _mm256_shuffle_epi32::<255>(d);
        let carry = _mm256_permute2x128_si256::<0x08>(last, last);
        let pixels = _mm256_add_epi8(_mm256_add_epi8(d, carry), prev);
        prev = _mm256_permutevar8x32_epi32(pixels, _mm256_set1_epi32(7));
        let pixels = _mm256_add_epi8(pixels, _mm256_shuffle_epi8(pixels, greens));
        // SAFETY: block contains eight consecutive BGRA pixels.
        unsafe { _mm256_storeu_si256(block.as_mut_ptr().cast(), pixels) };
    }
    n
}

#[target_feature(enable = "ssse3,bmi2")]
pub(super) unsafe fn decode(src: &[u8], dst: &mut [[u8; 4]]) {
    let (blocks, tail) = dst.as_chunks_mut::<8>();
    let (tags, src) = src.split_at(blocks.len());
    let n = if is_x86_feature_detected!("avx2") {
        // SAFETY: AVX2 checked here, BMI2 required by the caller.
        unsafe { decode_wide(src, tags, blocks) }
    } else {
        decode_narrow(src, tags, blocks)
    };
    let bytes = tail.as_flattened_mut();
    bytes.copy_from_slice(&src[n..n + bytes.len()]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_fields_cross_byte_boundaries_without_changing_alpha() {
        if !available() {
            return;
        }
        // Exercise both limits of each signed width, including chroma
        // fields rounded up to a wider layout, with carries between blocks.
        let mut pixel = [0_u8, 255, 17, 255];
        let mut src = Vec::new();
        for change in 0..=255_u8 {
            for _ in 0..8 {
                pixel[0] = pixel[0].wrapping_add(change);
                pixel[1] = pixel[1].wrapping_sub(change);
                pixel[2] = pixel[2].wrapping_add(change.rotate_left(1));
                src.push(pixel);
            }
        }
        let mut buf = vec![0; src.len() * 4];
        let mut dst = vec![[[0; 4]; 8]; src.len() / 8];
        // SAFETY: feature checks guard both paths. Supply only the eight
        // padding bytes guaranteed by the bitmap, with nonzero contents.
        unsafe {
            let n = encode(&src, &mut buf).unwrap();
            buf[n..n + 8].fill(0xff);
            let (tags, bytes) = buf[..n + 8].split_at(dst.len());
            assert_eq!(decode_narrow(bytes, tags, &mut dst) + tags.len(), n);
            assert_eq!(dst.as_flattened(), src);
            if is_x86_feature_detected!("avx2") {
                dst.fill([[0; 4]; 8]);
                assert_eq!(decode_wide(bytes, tags, &mut dst) + tags.len(), n);
                assert_eq!(dst.as_flattened(), src);
            }
        }
    }

    #[test]
    fn every_plane_width_reconstructs_the_same_pixels() {
        if !available() {
            return;
        }
        // Repeating a signed change of -2^(n-1) needs exactly n
        // zigzag bits. Walk all combinations, including zero-width fields.
        let value = |bits: u8| (((1_u16 << bits) >> 1) as u8).wrapping_neg();
        let mut row = Vec::new();
        let mut rgb = [0_u8, 0, 0, 255];
        for b in 0..=8_u8 {
            for r in 0..=8_u8 {
                for g in 0..=8_u8 {
                    let g = value(g);
                    for _ in 0..8 {
                        rgb[0] = rgb[0].wrapping_add(g).wrapping_add(value(b));
                        rgb[1] = rgb[1].wrapping_add(g);
                        rgb[2] = rgb[2].wrapping_add(g).wrapping_add(value(r));
                        row.push(rgb);
                    }
                }
            }
        }
        let mut data = vec![0; row.len() * 4];
        let mut dst = vec![[[0; 4]; 8]; row.len() / 8];
        // SAFETY: SSSE3 and BMI2 were verified above. Wide loads have
        // exactly the same eight-byte suffix as a finished bitmap.
        unsafe {
            let n = encode(&row, &mut data).unwrap();
            let (tags, src) = data[..n + 8].split_at(dst.len());
            let mut seen = [false; 225];
            for &tag in tags {
                seen[tag as usize] = true;
            }
            assert!(seen.into_iter().all(|hit| hit));
            assert_eq!(decode_narrow(src, tags, &mut dst) + tags.len(), n);
            assert_eq!(row, dst.as_flattened());
            if is_x86_feature_detected!("avx2") {
                dst.fill([[0; 4]; 8]);
                assert_eq!(decode_wide(src, tags, &mut dst) + tags.len(), n);
                assert_eq!(row, dst.as_flattened());
            }
        }
    }
}
