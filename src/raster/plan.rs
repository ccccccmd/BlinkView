//! Plan one eight-pixel load per four bilinear samples at modest scales.
use super::{Pixel, Tap, horizontal};
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64::*;

struct Group {
    start: u32,
    indices: [u8; 8],
    weights: [u8; 4],
}

pub(super) struct Plan {
    groups: Vec<Planned>,
    tail: Vec<Tap>,
}

impl Plan {
    pub(super) fn new(input: u32, output: i32, first: i32, width: i32) -> Self {
        let fast = input >= 8
            && u64::from(input) <= output as u64 * 2
            && width >= 16
            && supports_grouped_loads();
        let count = if fast { width / 4 } else { 0 };
        let mut groups = Vec::with_capacity(count as usize);
        let tap = |x| Tap::new(first + x, input, output);
        for i in 0..count {
            let [a, b, c, d] = std::array::from_fn(|j| tap(4 * i + j as i32));
            let start = a.left.min(input - 8);
            // Keep both edges, including the final repeated pixel, in range.
            debug_assert!(d.right < start + 8);
            groups.push(prepare(Group {
                start,
                indices: [
                    a.left, b.left, a.right, b.right, c.left, d.left, c.right, d.right,
                ]
                .map(|x| (x - start) as u8),
                weights: [a.t as u8, b.t as u8, c.t as u8, d.t as u8],
            }));
        }
        Self {
            groups,
            tail: (count * 4..width).map(tap).collect(),
        }
    }

    pub(super) fn apply(&self, dst: &mut [Pixel], src: &[Pixel]) {
        let (blocks, rest) = dst.split_at_mut(self.groups.len() * 4);
        if !self.groups.is_empty() {
            // SAFETY: new() populates groups only when the CPU supports run().
            unsafe { run(blocks.as_chunks_mut::<4>().0, src, &self.groups) }
        }
        horizontal(rest, src, &self.tail);
    }
}
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn run(out: &mut [[Pixel; 4]], src: &[Pixel], groups: &[Planned]) {
    // Pair the left and right samples of each color channel. Each
    // half of the vector covers two output pixels. Repeat their weights
    // four times so the same dot product handles all BGRA channels.
    let interleave = _mm256_broadcastsi128_si256(_mm_setr_epi8(
        0, 8, 1, 9, 2, 10, 3, 11, 4, 12, 5, 13, 6, 14, 7, 15,
    ));
    let repeat = _mm256_setr_epi8(
        0, 1, 0, 1, 0, 1, 0, 1, 2, 3, 2, 3, 2, 3, 2, 3, 4, 5, 4, 5, 4, 5, 4, 5, 6, 7, 6, 7, 6, 7,
        6, 7,
    );
    let sample = |g: &Planned| {
        let i = g.start as usize;
        let pixels = &src[i..i + 8];
        // SAFETY: the checked slice covers all 32 bytes, regardless of alignment.
        let raw = unsafe { _mm256_loadu_si256(pixels.as_ptr().cast()) };
        let mask = _mm_cvtsi64_si128(i64::from_le_bytes(g.indices));
        let pair = _mm256_permutevar8x32_epi32(raw, _mm256_cvtepu8_epi32(mask));
        let pair = _mm256_shuffle_epi8(pair, interleave);
        // Centering the samples puts every weighted sum in -32768..=32512.
        let pair = _mm256_xor_si256(pair, _mm256_set1_epi8(-128));
        // One byte per tap, two taps per pixel, four pixels per group.
        let weights = _mm_cvtsi64_si128(i64::from_le_bytes(g.weights));
        let weights = _mm256_shuffle_epi8(_mm256_broadcastq_epi64(weights), repeat);
        let sum = _mm256_maddubs_epi16(weights, pair);
        // Adding 0x8080 restores the bias and rounds to nearest.
        let fixed = _mm256_add_epi16(sum, _mm256_set1_epi16(-32640));
        _mm256_srli_epi16::<8>(fixed)
    };
    // A pair of four-pixel groups fills one AVX2 store. Keep the
    // weights and indices compact even for very wide clipped rows.
    store_pairs(out, groups, sample);
}

#[inline(always)]
fn supports_grouped_loads() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        is_x86_feature_detected!("avx2")
    }
    #[cfg(target_arch = "aarch64")]
    {
        cfg!(target_feature = "neon")
    }
}

// NEON shuffles bytes, while AVX2 shuffles complete pixels. Expand the
// indices just once per column group, then reuse them across all rows.
#[cfg(target_arch = "aarch64")]
struct Planned {
    start: u32,
    left: [Pixel; 4],
    right: [Pixel; 4],
    weights: [Pixel; 4],
}

#[cfg(target_arch = "aarch64")]
fn prepare(group: Group) -> Planned {
    let [l0, l1, r0, r1, l2, l3, r2, r3] = group.indices;
    let channels = |index: u8| {
        let b = 4 * index;
        [b, b + 1, b + 2, b + 3]
    };
    Planned {
        start: group.start,
        left: [l0, l1, l2, l3].map(channels),
        right: [r0, r1, r2, r3].map(channels),
        weights: group.weights.map(|t| [t; 4]),
    }
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn run(out: &mut [[Pixel; 4]], src: &[Pixel], groups: &[Planned]) {
    use core::arch::aarch64::*;
    for (dst, g) in out.iter_mut().zip(groups) {
        let i = g.start as usize;
        let pixels = &src[i..i + 8];
        // SAFETY: the checked slice covers 32 bytes, and each fixed-size
        // array contains exactly 16 byte indices or weights.
        let (left, right, t) = unsafe {
            let table = vld1q_u8_x2(pixels.as_ptr().cast());
            (
                vqtbl2q_u8(table, vld1q_u8(g.left.as_ptr().cast())),
                vqtbl2q_u8(table, vld1q_u8(g.right.as_ptr().cast())),
                vld1q_u8(g.weights.as_ptr().cast()),
            )
        };
        let blend = |l, r, w| {
            let base = vshlq_n_u16::<8>(vmovl_u8(l));
            let delta = vsubl_u8(r, l);
            vrshrn_n_u16::<8>(vmlaq_u16(base, delta, vmovl_u8(w)))
        };
        let lo = blend(vget_low_u8(left), vget_low_u8(right), vget_low_u8(t));
        let hi = blend(vget_high_u8(left), vget_high_u8(right), vget_high_u8(t));
        let alpha = vreinterpretq_u8_u32(vdupq_n_u32(0xff00_0000));
        let bgra = vorrq_u8(vcombine_u8(lo, hi), alpha);
        // SAFETY: dst contains exactly four writable BGRA pixels.
        unsafe { vst1q_u8(dst.as_mut_ptr().cast(), bgra) }
    }
}

#[cfg(target_arch = "x86_64")]
struct Planned {
    start: u32,
    indices: [u8; 8],
    weights: [u8; 8],
}

#[cfg(target_arch = "x86_64")]
#[inline(always)]
fn prepare(group: Group) -> Planned {
    let mut indices = group.indices;
    let mut weights = [0; 8];
    for (i, t) in group.weights.into_iter().enumerate() {
        // When t=0, average two copies of the same pixel instead of
        // attempting to store the coefficient 256 in one byte.
        let w = if t == 0 {
            let k = (i / 2) * 4 + i % 2;
            indices[k + 2] = indices[k];
            128
        } else {
            t
        };
        weights[2 * i] = w.wrapping_neg();
        weights[2 * i + 1] = w;
    }
    Planned {
        start: group.start,
        indices,
        weights,
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[inline]
fn store_pairs(out: &mut [[Pixel; 4]], groups: &[Planned], sample: impl Fn(&Planned) -> __m256i) {
    let (pairs, tail) = out.as_chunks_mut::<2>();
    let (taps, extra) = groups.as_chunks::<2>();
    for (dst, [a, b]) in pairs.iter_mut().zip(taps) {
        // The pack is lane-local. Reorder its four two-pixel pairs
        // from A0 B0 A1 B1 back into display order A0 A1 B0 B1.
        let packed = _mm256_packus_epi16(sample(a), sample(b));
        let pixels = _mm256_permute4x64_epi64::<0xd8>(packed);
        let opaque = _mm256_or_si256(pixels, _mm256_set1_epi32(-16777216));
        // SAFETY: the destination holds two full groups (32 bytes).
        unsafe { _mm256_storeu_si256(dst.as_mut_ptr().cast(), opaque) }
    }
    if let ([dst], [g]) = (tail, extra) {
        let x = sample(g);
        let packed = _mm_packus_epi16(_mm256_castsi256_si128(x), _mm256_extracti128_si256::<1>(x));
        let opaque = _mm_or_si128(packed, _mm_set1_epi32(-16777216));
        // SAFETY: the final group contains exactly 16 writable bytes.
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
