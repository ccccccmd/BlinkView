//! Process four BGRA pixels per iteration. SSE2 is part of the x64 baseline.
//! All source indexing uses checked slices. No extra scanline buffer or padding.
use super::{Pixel, Tap, mix};

pub(super) fn horizontal(out: &mut [Pixel], row: &[Pixel], taps: &[Tap]) {
    debug_assert_eq!(out.len(), taps.len());
    #[cfg(target_arch = "x86_64")]
    let (out, taps) = {
        let (blocks, tail) = out.as_chunks_mut::<4>();
        let (coords, rest) = taps.as_chunks::<4>();
        for (dst, columns) in blocks.iter_mut().zip(coords) {
            *dst = interpolate(row, columns);
        }
        (tail, rest)
    };
    for (v, x) in out.iter_mut().zip(taps) {
        *v = mix(
            u32::from_le_bytes(row[x.left as usize]),
            u32::from_le_bytes(row[x.right as usize]),
            x.t,
        )
        .to_le_bytes();
    }
}

#[cfg(target_arch = "x86_64")]
#[inline(always)]
fn interpolate(row: &[Pixel], taps: &[Tap; 4]) -> [Pixel; 4] {
    use core::arch::x86_64::*;
    // Only the right edge can repeat its last pixel. Keep the tap weight
    // unchanged there, including for a one-pixel image.
    let load = |tap: Tap| {
        let i = tap.left as usize;
        let pixels = if i + 1 < row.len() {
            [row[i], row[i + 1]]
        } else {
            [row[i]; 2]
        };
        // SAFETY: both types contain exactly eight initialized bytes.
        unsafe { _mm_cvtsi64_si128(std::mem::transmute::<[Pixel; 2], i64>(pixels)) }
    };
    // SAFETY: all operations below use registers and initialized value types.
    // Unpack two pairs into 16-bit lanes, one lane for each color component.
    unsafe {
        let zero = _mm_setzero_si128();
        let pair = |a: Tap, b: Tap| {
            let both = _mm_unpacklo_epi32(load(a), load(b));
            let l = _mm_unpacklo_epi8(both, zero);
            let r = _mm_unpackhi_epi8(both, zero);
            let t = _mm_unpacklo_epi64(_mm_set1_epi16(a.t as i16), _mm_set1_epi16(b.t as i16));
            // (left*256 + (right-left)*t + 128) mod 65536. The complete
            // numerator is in 128..=65408, so the result is exact.
            let base = _mm_slli_epi16::<8>(l);
            let delta = _mm_mullo_epi16(_mm_sub_epi16(r, l), t);
            let sum = _mm_add_epi16(base, _mm_add_epi16(delta, _mm_set1_epi16(128)));
            _mm_srli_epi16::<8>(sum)
        };
        let lo = pair(taps[0], taps[1]);
        let hi = pair(taps[2], taps[3]);
        let bgra = _mm_or_si128(
            _mm_packus_epi16(lo, hi),
            _mm_set1_epi32(0xff000000u32 as i32),
        );
        std::mem::transmute::<__m128i, [Pixel; 4]>(bgra)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_match_scalar_for_every_weight_and_tail() {
        for n in [1, 2, 3, 4, 7, 32, 127, 511] {
            let pixels: Vec<Pixel> = (0..n)
                .map(|x| {
                    let v = x as u8;
                    [v, 255 - v, v.wrapping_mul(137), v.rotate_left(3)]
                })
                .collect();
            for width in [1, 2, 3, 4, 5, 7, 13, 86, 100, 1597] {
                for start in [0, width / 3, width - 1] {
                    let taps: Vec<_> = (start..width).map(|x| Tap::new(x, n, width)).collect();
                    let mut out = vec![[0; 4]; taps.len()];
                    horizontal(&mut out, &pixels, &taps);
                    for (dst, t) in out.iter().zip(&taps) {
                        let a = u32::from_le_bytes(pixels[t.left as usize]);
                        let b = u32::from_le_bytes(pixels[t.right as usize]);
                        assert_eq!(*dst, mix(a, b, t.t).to_le_bytes());
                    }
                }
            }
        }
        let row = [[0, 255, 145, 255], [255, 0, 128, 255]];
        let taps: Vec<_> = (0..=255)
            .map(|t| Tap {
                left: 0,
                right: 1,
                t,
            })
            .collect();
        let mut dst = [[0; 4]; 256];
        horizontal(&mut dst, &row, &taps);
        for (t, v) in dst.iter().enumerate() {
            assert_eq!(
                *v,
                mix(
                    u32::from_le_bytes(row[0]),
                    u32::from_le_bytes(row[1]),
                    t as u32
                )
                .to_le_bytes()
            );
        }
    }
}
