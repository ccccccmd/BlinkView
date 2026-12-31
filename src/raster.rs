//! Clipped, separable BGRA interpolation for GDI. Working memory scales with the
//! visible width. A 32x zoom of a long screenshot never allocates a giant bitmap.
mod horizontal;
mod plan;
mod reduce;
use crate::{geometry::Rect, pixels::Bitmap};
use horizontal::horizontal;
use plan::Plan;
pub(crate) use reduce::Reducer;

#[derive(Clone, Copy)]
struct Tap {
    left: u32,
    right: u32,
    t: u32,
}
impl Tap {
    fn new(pixel: i32, input: u32, output: i32) -> Self {
        let pos = ((2 * pixel as i64 + 1) * input as i64 * 128 / output as i64 - 128)
            .clamp(0, (input as i64 - 1) * 256);
        let left = (pos / 256) as u32;
        Self {
            left,
            right: (left + 1).min(input - 1),
            t: (pos % 256) as u32,
        }
    }
}

// Alpha has been composited. B and R are already 16 bits apart, so put G
// in the next 16-bit lane and blend all three channels with no carries.
#[inline(always)]
fn mix(a: u32, b: u32, t: u32) -> u32 {
    const LANES: u64 = 0xff_00ff_00ff;
    let lanes = |x: u32| (x as u64 | (x as u64) << 24) & LANES;
    let y = (lanes(a) * (256 - t) as u64 + lanes(b) * t as u64 + 0x80_0080_0080) >> 8;
    (y as u32 & 0xff00ff) | ((y >> 24) as u32 & 0xff00) | 0xff000000
}

fn blend_rows(out: &mut [Pixel], top: &[Pixel], bottom: &[Pixel], fraction: u16) {
    #[cfg(target_arch = "x86_64")]
    if out.len() >= 8 && is_x86_feature_detected!("avx2") {
        // SAFETY: AVX2 checked here. The kernel works on checked slices.
        return unsafe { vertical::blend_avx2(out, top, bottom, fraction) };
    }
    blend_tail(out, top, bottom, fraction)
}

pub fn bands(bmp: &Bitmap, dest: Rect, clip: Rect, mut emit: impl FnMut(Rect, &[Pixel])) {
    let width = clip.w as usize;
    #[cfg(target_arch = "aarch64")]
    let height = clip.h.min(if bmp.encoded() { 16 } else { 64 }) as usize;
    #[cfg(target_arch = "x86_64")]
    let height = clip.h.min(band_height(bmp, width)) as usize;
    let first = clip.x - dest.x;
    let plan = Plan::new(bmp.size.w, dest.w, first, clip.w);
    let (pixels, _) = bmp.pixels.as_chunks::<4>();
    let mut scratch = if bmp.packed() {
        vec![[0; 4]; bmp.size.w as usize]
    } else {
        Vec::new()
    };
    let mut rows = [vec![[0; 4]; width], vec![[0; 4]; width]];
    let mut cached = [usize::MAX; 2];
    let mut band = vec![[0; 4]; width * height];
    for y0 in (clip.y..clip.b()).step_by(height) {
        let count = height.min((clip.b() - y0) as usize);
        for (j, out) in band.chunks_exact_mut(width).take(count).enumerate() {
            let y = Tap::new(y0 - dest.y + j as i32, bmp.size.h, dest.h);
            for sy in [y.left as usize, y.right as usize] {
                let slot = sy & 1;
                if cached[slot] == sy {
                    continue;
                }
                let pos = sy * bmp.size.w as usize;
                let row = if bmp.packed() {
                    bmp.expand_row(sy, &mut scratch);
                    &scratch[..]
                } else {
                    &pixels[pos..pos + bmp.size.w as usize]
                };
                plan.apply(&mut rows[slot], row);
                cached[slot] = sy;
            }
            let top = &rows[y.left as usize & 1];
            let bottom = &rows[y.right as usize & 1];
            blend_rows(out, top, bottom, y.t as u16);
        }
        emit(
            Rect::new(clip.x, y0, clip.w, count as i32),
            &band[..width * count],
        );
    }
}

type Pixel = [u8; 4];

#[cfg(target_arch = "x86_64")]
mod vertical;

// Contiguous bytes let LLVM vectorize the vertical pass. The largest sum,
// 255 * 256 + 128, fits in u16. No alignment or CPU feature assumptions.
fn blend_tail(out: &mut [Pixel], top: &[Pixel], bottom: &[Pixel], fraction: u16) {
    let upper = top.as_flattened();
    let lower = bottom.as_flattened();
    for ((v, &a), &b) in out.as_flattened_mut().iter_mut().zip(upper).zip(lower) {
        *v = ((a as u16 * (256 - fraction) + b as u16 * fraction + 128) >> 8) as u8;
    }
}

#[cfg(target_arch = "x86_64")]
fn band_height(bmp: &Bitmap, width: usize) -> i32 {
    if !bmp.encoded() {
        return 64;
    }
    // A scalar tap per column bounds the x64 vector plan too. Reserve
    // an expanded source row and two horizontally sampled rows before
    // growing the existing 16-row band. Cap GDI calls at 64 rows.
    let scratch = size_of::<Pixel>() * bmp.size.w as usize
        + (size_of::<Tap>() + 2 * size_of::<Pixel>()) * width;
    let row = size_of::<Pixel>() * width.max(1);
    (bmp.band_budget().saturating_sub(scratch) / row).clamp(16, 64) as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Size;

    #[test]
    fn channels_round_independently() {
        for t in 0..=256 {
            let a = [255u8, 11, 5, 255];
            let b = [252u8, 244, 10, 255];
            let v = mix(u32::from_le_bytes(a), u32::from_le_bytes(b), t).to_le_bytes();
            for i in 0..4 {
                assert_eq!(
                    v[i] as u32,
                    (a[i] as u32 * (256 - t) + b[i] as u32 * t + 128) / 256
                );
            }
        }
    }

    #[test]
    fn two_pass_weights_match_independent_channels() {
        let top: Vec<Pixel> = (0..=255u8)
            .map(|k| [k, 255 - k, k.rotate_left(1), 255])
            .collect();
        let bottom: Vec<Pixel> = top.iter().rev().copied().collect();
        let mut output = vec![[0; 4]; top.len()];
        for t in 0..=256 {
            blend_rows(&mut output, &top, &bottom, t as u16);
            for ((a, b), pixel) in top.iter().zip(&bottom).zip(&output) {
                let horizontal = mix(u32::from_le_bytes(*a), u32::from_le_bytes(*b), t);
                assert_eq!(*pixel, horizontal.to_le_bytes());
                for k in 0..4 {
                    assert_eq!(
                        pixel[k] as u32,
                        (a[k] as u32 * (256 - t) + b[k] as u32 * t + 128) / 256
                    );
                }
            }
        }
    }

    #[test]
    fn vertical_blends_match_the_portable_path_with_tails() {
        let top: Vec<_> = (0..31_u8).map(|v| [0, v, 255, v.rotate_left(2)]).collect();
        let bottom: Vec<_> = top.iter().rev().map(|&[a, b, c, d]| [c, d, a, b]).collect();
        let mut actual = [[0; 4]; 31];
        let mut expected = [[0; 4]; 31];
        for n in 1..=31 {
            for fraction in 0..=256 {
                blend_rows(&mut actual[..n], &top[..n], &bottom[..n], fraction);
                blend_tail(&mut expected[..n], &top[..n], &bottom[..n], fraction);
                assert_eq!(actual, expected);
            }
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn jpeg_bands_spend_only_the_space_saved_by_a_retained_grid() {
        use crate::pixels::Candidate;
        if !(is_x86_feature_detected!("ssse3") && is_x86_feature_detected!("bmi2")) {
            return;
        }
        let input = Size::new(1500, 1000);
        let make = |fit| {
            let mut grid = Candidate::new(input, fit).unwrap();
            let mut row = vec![[0; 4]; input.w as usize];
            for y in 0..input.h {
                for (x, p) in row.iter_mut().enumerate() {
                    *p = [x as u8, (y % 7) as u8, (x >> 3) as u8, 255];
                }
                assert!(grid.push(&row));
            }
            grid.finish().unwrap()
        };
        let large = make(input.fit(Size::new(1260, 749)));
        assert_eq!(band_height(&large, 1260), 16);

        let small = make(input.fit(Size::new(901, 592)));
        assert_eq!(band_height(&small, 901), 64);
        // A very wide zoom leaves little room for the output band.
        assert_eq!(band_height(&small, 32768), 16);
        let available = small.band_budget();
        for w in [3840, 7680, 12288] {
            let h = band_height(&small, w) as usize;
            let used = 4 * 1500 + w * (size_of::<Tap>() + 8 + 4 * h);
            assert!((16..=64).contains(&h));
            assert!(h == 16 || used <= available);
            assert!(h == 64 || used + w * 4 > available);
        }

        let raw = Bitmap::from_raw(input, small.bgra());
        assert_eq!(band_height(&raw, 901), 64);
        let dest = Rect::new(-80, -60, 1066, 710);
        let clip = Rect::new(2, 3, 899, 587);
        let mut reference = Vec::new();
        bands(&raw, dest, clip, |_, p| reference.extend_from_slice(p));
        for step in [16, 64, clip.h] {
            let mut actual = Vec::new();
            for y in (clip.y..clip.b()).step_by(step as usize) {
                let part = Rect::new(clip.x, y, clip.w, (clip.b() - y).min(step));
                bands(&small, dest, part, |_, p| actual.extend_from_slice(p));
            }
            assert!(actual == reference);
        }
    }

    #[test]
    fn zooming_a_padded_photo_keeps_the_same_active_pixels() {
        let size = Size::new(131, 89);
        let mut packed = Bitmap::bgr(size).unwrap();
        for y in 0..size.h as usize {
            for (x, p) in packed.bgr_row_mut(y).iter_mut().enumerate() {
                *p = [(x * 2) as u8, y as u8, (x + y) as u8];
            }
        }
        let plain = Bitmap::from_raw(size, packed.bgra());
        let output = |src: &Bitmap| {
            let mut v = Vec::new();
            bands(
                src,
                Rect::new(-32, -10, 391, 266),
                Rect::new(0, 0, 210, 165),
                |_, p| v.extend_from_slice(p),
            );
            v
        };
        assert_eq!(output(&packed), output(&plain));
    }
    #[test]
    fn clipped_bands_equal_a_crop_of_the_full_render() {
        let size = Size::new(19, 43);
        let pixels = (0..size.pixels())
            .flat_map(|i| [i as u8, (i / 2) as u8, 237, 255])
            .collect();
        let bmp = Bitmap::from_raw(size, pixels);
        let dest = Rect::new(-12, -37, 64, 202);
        let clip = Rect::new(6, 15, 22, 145);
        let mut whole = Vec::new();
        bands(&bmp, dest, dest, |_, p| whole.extend_from_slice(p));
        let mut h = 0;
        bands(&bmp, dest, clip, |r, p| {
            for (i, line) in p.chunks_exact(r.w as usize).enumerate() {
                let from = ((r.y - dest.y + i as i32) * dest.w + r.x - dest.x) as usize;
                assert_eq!(&whole[from..from + r.w as usize], line);
                h += 1;
            }
        });
        assert_eq!(h, clip.h);
    }
}
