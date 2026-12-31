//! Exact bilinear interpolation of eight adjacent BGRA pixels.
use super::Pixel;

#[target_feature(enable = "avx2")]
pub(super) unsafe fn blend_avx2(out: &mut [Pixel], top: &[Pixel], bottom: &[Pixel], fraction: u16) {
    use core::arch::x86_64::*;
    if fraction == 0 || fraction == 256 {
        out.copy_from_slice(if fraction == 0 { top } else { bottom });
        return;
    }
    let (dst, tail) = out.as_chunks_mut::<8>();
    let (a, at) = top.as_chunks::<8>();
    let (b, bt) = bottom.as_chunks::<8>();
    // Subtract 128 before the signed dot product. The exact sum
    // fits i16 (-32768..=32512) so saturation cannot lose a bit.
    // Adding 0x8080 restores the bias and rounds to nearest.
    let t = _mm256_set1_epi16(i16::from_le_bytes([(256 - fraction) as u8, fraction as u8]));
    let lerp = |pairs| {
        let values = _mm256_xor_si256(pairs, _mm256_set1_epi8(-128));
        let sum = _mm256_maddubs_epi16(t, values);
        _mm256_srli_epi16::<8>(_mm256_add_epi16(sum, _mm256_set1_epi16(-32640)))
    };
    for ((out, top), bottom) in dst.iter_mut().zip(a).zip(b) {
        // SAFETY: all three blocks contain exactly 32 bytes.
        unsafe {
            let upper = _mm256_loadu_si256(top.as_ptr().cast());
            let lower = _mm256_loadu_si256(bottom.as_ptr().cast());
            let x = lerp(_mm256_unpacklo_epi8(upper, lower));
            let y = lerp(_mm256_unpackhi_epi8(upper, lower));
            _mm256_storeu_si256(out.as_mut_ptr().cast(), _mm256_packus_epi16(x, y));
        }
    }
    super::blend_tail(tail, at, bt, fraction);
}
