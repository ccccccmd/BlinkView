//! For modest scale changes, four bilinear samples span at most eight
//! pixels. Plan one contiguous load and a shuffle per group, once per draw.
use super::{Pixel, Tap, horizontal};
use core::arch::x86_64::*;

struct Group {
    start: u32,
    indices: [u8; 8],
    weights: [u8; 4],
}

pub(super) struct Plan {
    groups: Vec<Group>,
    tail: Vec<Tap>,
}

impl Plan {
    pub(super) fn new(input: u32, output: i32, first: i32, width: i32) -> Self {
        let fast = input >= 8
            && u64::from(input) <= output as u64 * 2
            && width >= 16
            && is_x86_feature_detected!("avx2");
        let count = if fast { width / 4 } else { 0 };
        let mut groups = Vec::with_capacity(count as usize);
        let tap = |x| Tap::new(first + x, input, output);
        for i in 0..count {
            let [a, b, c, d] = std::array::from_fn(|j| tap(4 * i + j as i32));
            let start = a.left.min(input - 8);
            // Keep both edges, including the final repeated pixel, in range.
            debug_assert!(d.right < start + 8);
            groups.push(Group {
                start,
                indices: [
                    a.left, b.left, a.right, b.right, c.left, d.left, c.right, d.right,
                ]
                .map(|x| (x - start) as u8),
                weights: [a.t as u8, b.t as u8, c.t as u8, d.t as u8],
            });
        }
        Self {
            groups,
            tail: (count * 4..width).map(tap).collect(),
        }
    }

    pub(super) fn apply(&self, dst: &mut [Pixel], src: &[Pixel]) {
        let (blocks, rest) = dst.split_at_mut(self.groups.len() * 4);
        if !self.groups.is_empty() {
            // SAFETY: only new() can populate groups after detecting AVX2.
            unsafe { run(blocks.as_chunks_mut::<4>().0, src, &self.groups) }
        }
        horizontal(rest, src, &self.tail);
    }
}

#[target_feature(enable = "avx2")]
unsafe fn run(out: &mut [[Pixel; 4]], src: &[Pixel], groups: &[Group]) {
    let zero = _mm256_setzero_si256();
    let repeat = _mm_setr_epi8(0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3);
    for (dst, g) in out.iter_mut().zip(groups) {
        let i = g.start as usize;
        let pixels = &src[i..i + 8];
        // SAFETY: the checked slice covers all 32 bytes, regardless of alignment.
        let raw = unsafe { _mm256_loadu_si256(pixels.as_ptr().cast()) };
        let mask = _mm_cvtsi64_si128(i64::from_le_bytes(g.indices));
        let pair = _mm256_permutevar8x32_epi32(raw, _mm256_cvtepu8_epi32(mask));
        let left = _mm256_unpacklo_epi8(pair, zero);
        let right = _mm256_unpackhi_epi8(pair, zero);
        let t = _mm_cvtsi32_si128(i32::from_le_bytes(g.weights));
        let t = _mm256_cvtepu8_epi16(_mm_shuffle_epi8(t, repeat));
        let delta = _mm256_mullo_epi16(_mm256_sub_epi16(right, left), t);
        let base = _mm256_slli_epi16::<8>(left);
        let sum = _mm256_add_epi16(base, _mm256_add_epi16(delta, _mm256_set1_epi16(128)));
        let x = _mm256_srli_epi16::<8>(sum);
        let packed = _mm_packus_epi16(_mm256_castsi256_si128(x), _mm256_extracti128_si256::<1>(x));
        let opaque = _mm_or_si128(packed, _mm_set1_epi32(-16777216));
        // SAFETY: dst contains exactly 16 bytes.
        unsafe { _mm_storeu_si128(dst.as_mut_ptr().cast(), opaque) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipped_plans_match_the_portable_sampler() {
        for input in [1, 7, 8, 9, 13, 31, 135, 1500, 2049] {
            let src: Vec<_> = (0..input)
                .map(|x: u32| {
                    let v = x as u8;
                    [v.wrapping_mul(131), v.rotate_left(3), v, 255]
                })
                .collect();
            for width in [1, 13, 16, 19, 254, 750, 751, 1349, 3000] {
                for start in [0, width / 3, width - 1] {
                    let taps: Vec<_> = (start..width).map(|x| Tap::new(x, input, width)).collect();
                    let mut expected = vec![[0; 4]; taps.len()];
                    let mut got = expected.clone();
                    horizontal(&mut expected, &src, &taps);
                    Plan::new(input, width, start, width - start).apply(&mut got, &src);
                    assert_eq!(got, expected);
                }
            }
        }
    }
}
