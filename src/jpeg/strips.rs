//! The C side writes one bounded strip at a time. No source row survives the
//! callback. Preview and thumbnail sampling keep the existing half-pixel grid.
use crate::geometry::Size;
use crate::pixels::{Bitmap, Candidate, Failure, Frame, Goal, Result};
use crate::raster::Reducer;

// A sequential JPEG needs only a few rows to amortize the FFI call.
// The reducer retains its own two interpolation rows across callbacks.
pub(super) const ROWS: u32 = 4;
// ARM64 batches up to 512 KiB per call. With streamed coefficients
// x64 can use the same small output buffer for both kinds of JPEG.
pub(super) const PROGRESSIVE_ROWS: u32 = 64;
pub(super) fn band_height(width: u32, progressive: bool) -> u32 {
    if cfg!(target_arch = "aarch64") && progressive && width <= 2048 {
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
    target: Size,
    preserve: bool,
    mode: Mode,
}

enum Mode {
    Sample(Sample),
    Grid(Candidate),
    Fit(Reducer),
    AwaitFinal,
}

impl Strips {
    pub(super) fn new(
        input: Size,
        dst: Size,
        preview: bool,
        goal: Goal,
        source: Size,
    ) -> Result<Self> {
        let preserve = matches!(goal, Goal::Open(port)
            if Frame::covers_scale(input, source, 1.2 * source.fit_scale(port)));
        let mode = if goal.is_thumb() {
            Mode::Sample(Sample::new(input, dst)?)
        } else if preview {
            Mode::Sample(Sample::new(input, input.fit(Size::new(900, 600)))?)
        } else {
            Self::surface(input, dst, preserve)?
        };
        Ok(Self {
            input,
            target: dst,
            preserve,
            mode,
        })
    }

    fn surface(input: Size, dst: Size, preserve: bool) -> Result<Mode> {
        if preserve && let Some(grid) = Candidate::new(input, dst) {
            return Ok(Mode::Grid(grid));
        }
        Ok(Mode::Fit(Reducer::new(input, dst)?))
    }
    pub(super) fn push(&mut self, y: u32, data: &[u8]) -> bool {
        if matches!(self.mode, Mode::AwaitFinal) && y == 0 {
            let Ok(mode) = Self::surface(self.input, self.target, self.preserve) else {
                return false;
            };
            self.mode = mode;
        }
        match &mut self.mode {
            Mode::Sample(sample) => sample.push(self.input, y, data),
            Mode::Fit(fit) => fit.push(y, data),
            Mode::AwaitFinal => false,
            Mode::Grid(grid) => {
                let stride = self.input.w as usize * 4;
                if grid.received() != y as usize || !data.len().is_multiple_of(stride) {
                    return false;
                }
                for (n, row) in data.chunks_exact(stride).enumerate() {
                    if !grid.push(row.as_chunks::<4>().0) {
                        let Mode::Grid(grid) = std::mem::replace(&mut self.mode, Mode::AwaitFinal)
                        else {
                            return false;
                        };
                        let Ok(mut fit) = grid.fallback() else {
                            return false;
                        };
                        if !fit.push(y + n as u32, &data[n * stride..]) {
                            return false;
                        }
                        self.mode = Mode::Fit(fit);
                        break;
                    }
                }
                true
            }
        }
    }

    pub(super) fn preview(&mut self) -> Result<Bitmap> {
        match std::mem::replace(&mut self.mode, Mode::AwaitFinal) {
            Mode::Sample(sample) => sample.finish(),
            _ => Err(Failure::Invalid),
        }
    }

    pub(super) fn finish(self) -> Result<Bitmap> {
        match self.mode {
            Mode::Grid(grid) => grid.finish(),
            Mode::Sample(sample) => sample.finish(),
            Mode::Fit(fit) => fit.finish(),
            Mode::AwaitFinal => Err(Failure::Invalid),
        }
    }
}

#[cfg(target_arch = "aarch64")]
mod pipeline;
#[cfg(target_arch = "aarch64")]
pub(super) use pipeline::Feed;
#[cfg(target_arch = "x86_64")]
pub(super) type Feed = Strips;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn final_buffer_is_deferred_until_the_first_final_row() {
        let input = Size::new(64, 16);
        let target = Size::new(32, 8);
        let mut s = Strips::new(input, target, true, Goal::Open(target), input).unwrap();
        let pixels = vec![255; (input.pixels() * 4) as usize];
        assert!(s.push(0, &pixels));
        assert!(matches!(s.mode, Mode::Sample(_)));
        assert_eq!(s.preview().unwrap().size, input);
        assert!(matches!(s.mode, Mode::AwaitFinal));
        assert!(s.push(0, &pixels));
        assert_eq!(s.finish().unwrap().size, target);
    }
    #[test]
    fn strip_sampling_matches_full_preview() {
        let input = Size::new(725, 831);
        let target = Size::new(117, 132);
        let src: Vec<_> = (0..input.pixels() * 4).map(|i| (i % 251) as u8).collect();
        let expected = Bitmap::preview(&src, input, target).unwrap();
        let mut strips = Strips::new(input, target, false, Goal::Thumb(target), input).unwrap();
        for (i, band) in src.chunks((input.w * ROWS * 4) as usize).enumerate() {
            assert!(strips.push(i as u32 * ROWS, band));
        }
        assert!(strips.finish().unwrap().pixels == expected.pixels);
    }
}
