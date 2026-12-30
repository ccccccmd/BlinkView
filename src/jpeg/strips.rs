//! The C side writes one bounded strip at a time. No source row survives the
//! callback. Preview and thumbnail sampling keep the existing half-pixel grid.
use crate::geometry::Size;
use crate::pixels::{Bitmap, Failure, Result};
use crate::raster::Reducer;

// A sequential JPEG needs only a few rows to amortize the FFI call.
// The reducer retains its own two interpolation rows across callbacks.
pub(super) const ROWS: u32 = 4;
// Collect enough final lines to let libjpeg retire its first coefficient
// pages before allocating the fitted destination. Bound scratch to 512 KiB.
pub(super) const PROGRESSIVE_ROWS: u32 = 64;
pub(super) fn band_height(width: u32, progressive: bool) -> u32 {
    if progressive && width <= 2048 {
        PROGRESSIVE_ROWS
    } else {
        ROWS
    }
}

struct Sample {
    bitmap: Bitmap,
    columns: Vec<usize>,
    next: usize,
}

impl Sample {
    fn new(input: Size, dst: Size) -> Result<Self> {
        let width = input.w as usize;
        let cols = dst.w as usize;
        Ok(Self {
            bitmap: Bitmap::blank(dst)?,
            columns: (0..cols)
                .map(|x| (2 * x + 1) * width / (2 * cols))
                .collect(),
            next: 0,
        })
    }

    fn push(&mut self, size: Size, y: u32, pixels: &[u8]) -> bool {
        let n = self.bitmap.size.h as usize;
        let width = size.w as usize;
        let cols = self.columns.len();
        let (src, _) = pixels.as_chunks::<4>();
        let (out, _) = self.bitmap.pixels.as_chunks_mut::<4>();
        while self.next < n {
            let line = (2 * self.next + 1) * size.h as usize / (2 * n);
            let Some(offset) = line.checked_sub(y as usize) else {
                return false;
            };
            let Some(row) = src.chunks_exact(width).nth(offset) else {
                break;
            };
            let start = self.next * cols;
            for (dst, &x) in out[start..start + cols].iter_mut().zip(&self.columns) {
                *dst = row[x];
            }
            self.next += 1;
        }
        true
    }

    fn finish(self) -> Result<Bitmap> {
        if self.next == self.bitmap.size.h as usize {
            Ok(self.bitmap)
        } else {
            Err(Failure::Invalid)
        }
    }
}

pub(super) struct Strips {
    input: Size,
    sample: Option<Sample>,
    fit: Option<Reducer>,
    target: Size,
}

impl Strips {
    pub(super) fn new(input: Size, dst: Size, preview: bool, thumbnail: bool) -> Result<Self> {
        let sample = if thumbnail {
            Some(Sample::new(input, dst)?)
        } else if preview {
            Some(Sample::new(input, input.fit(Size::new(900, 600)))?)
        } else {
            None
        };
        let fit = if thumbnail || preview {
            None
        } else {
            Some(Reducer::new(input, dst)?)
        };
        Ok(Self {
            input,
            sample,
            fit,
            target: dst,
        })
    }

    pub(super) fn push(&mut self, y: u32, data: &[u8]) -> bool {
        if let Some(sample) = self.sample.as_mut() {
            sample.push(self.input, y, data)
        } else {
            // Do not reserve or clear the fitted surface before the preview.
            if self.fit.is_none() && y == 0 {
                self.fit = Reducer::new(self.input, self.target).ok();
            }
            self.fit.as_mut().is_some_and(|r| r.push(y, data))
        }
    }

    pub(super) fn preview(&mut self) -> Result<Bitmap> {
        self.sample.take().ok_or(Failure::Invalid)?.finish()
    }

    pub(super) fn finish(self) -> Result<Bitmap> {
        match self.fit {
            Some(fit) => fit.finish(),
            None => self.sample.ok_or(Failure::Invalid)?.finish(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn final_buffer_is_deferred_until_the_first_final_row() {
        let input = Size::new(64, 16);
        let target = Size::new(32, 8);
        let mut s = Strips::new(input, target, true, false).unwrap();
        let pixels = vec![255; (input.pixels() * 4) as usize];
        assert!(s.push(0, &pixels));
        assert!(s.fit.is_none());
        assert_eq!(s.preview().unwrap().size, input);
        assert!(s.fit.is_none());
        assert!(s.push(0, &pixels));
        assert_eq!(s.finish().unwrap().size, target);
    }
    #[test]
    fn strip_sampling_matches_full_preview() {
        let input = Size::new(725, 831);
        let target = Size::new(117, 132);
        let src: Vec<_> = (0..input.pixels() * 4).map(|i| (i % 251) as u8).collect();
        let expected = Bitmap::preview(&src, input, target).unwrap();
        let mut strips = Strips::new(input, target, false, true).unwrap();
        for (i, band) in src.chunks((input.w * ROWS * 4) as usize).enumerate() {
            assert!(strips.push(i as u32 * ROWS, band));
        }
        assert!(strips.finish().unwrap().pixels == expected.pixels);
    }
}
