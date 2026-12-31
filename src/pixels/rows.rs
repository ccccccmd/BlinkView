//! Restore scaled JPEG rows independently within the fitted buffer budget.
use super::{Bitmap, Failure, Ordering, Result, SEQ};
use crate::{geometry::Size, raster::Reducer};
#[cfg_attr(target_arch = "aarch64", path = "rows/arm64.rs")]
mod delta;

pub(super) struct RowIndex {
    offsets: Vec<u32>,
    fit: Size,
}
pub(crate) struct Candidate {
    bitmap: Bitmap,
    cursor: usize,
    limit: usize,
    // Largest gap between the amount a forward resampler could have
    // written so far and the number of bytes we have encoded.
    gap: usize,
}
impl Candidate {
    pub(crate) fn new(input: Size, fit: Size) -> Option<Self> {
        if input.w > 4096
            || input.h > 4096
            || input.w < fit.w
            || input.h < fit.h
            || input.pixels() > fit.pixels() * GRID_RATIO
            || !delta::available()
        {
            return None;
        }
        let budget = (fit.w as usize * 3).next_multiple_of(4) * fit.h as usize;
        // Leave room for the row index and the bounded GDI scanline scratch.
        let limit = budget.checked_sub(4 * input.h as usize + 56 * 1024)?;
        if limit < input.pixels() as usize / MIN_DIVISOR {
            return None;
        }
        let mut offsets = Vec::new();
        offsets.try_reserve_exact(input.h as usize).ok()?;
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(budget).ok()?;
        let bitmap = Bitmap {
            id: SEQ.fetch_add(1, Ordering::Relaxed),
            size: input,
            pixels,
            packed: true,
            rows: Some(Box::new(RowIndex { offsets, fit })),
        };
        Some(Self {
            bitmap,
            cursor: 0,
            limit,
            gap: 0,
        })
    }
    pub(crate) fn received(&self) -> usize {
        self.bitmap.rows.as_ref().unwrap().offsets.len()
    }
    pub(crate) fn push(&mut self, row: &[[u8; 4]]) -> bool {
        let b = &mut self.bitmap;
        let index = b.rows.as_mut().unwrap();
        if row.len() != b.size.w as usize || index.offsets.len() >= b.size.h as usize {
            return false;
        }
        let bound = (self.cursor + 4 * row.len() + 32).min(self.limit);
        b.pixels.resize(bound, 0);
        // SAFETY: construction checked CPU support for the selected codec.
        let Some(bytes) = (unsafe { delta::encode(row, &mut b.pixels[self.cursor..]) }) else {
            return false;
        };
        let n = index.offsets.len() + 1;
        let stride = (index.fit.w as usize * 3).next_multiple_of(4);
        let budget = stride * index.fit.h as usize;
        let (offset, bytes) = locate(&b.pixels, index, self.cursor, bytes);
        // Reserve space for in-place replay up to each row's actual
        // source offset, including references back to an earlier row.
        let written = ((n - 1) * index.fit.h as usize).div_ceil(b.size.h as usize) * stride;
        let gap = self.gap.max(written.saturating_sub(offset));
        let end = self.cursor + bytes + 8;
        // If every remaining row fits even at its maximum encoded size,
        // no fallback can occur and the replay gap is no longer needed.
        let left = b.size.h as usize - n;
        let guaranteed = end + remaining_bound(left, row.len()) <= self.limit;
        let too_dense =
            n >= PROBE && (self.cursor + bytes) * b.size.h as usize > self.limit * (n + 8);
        if end > self.limit || (!guaranteed && (end + gap > budget || too_dense)) {
            return false;
        }
        self.gap = gap;
        index.offsets.push(offset as u32);
        self.cursor += bytes;
        true
    }
    pub(crate) fn fallback(self) -> Result<Reducer> {
        let mut b = self.bitmap;
        let input = b.size;
        let index = b.rows.take().unwrap();
        b.size = index.fit;
        // Keep the original allocation. A rejected row is still in the
        // caller's strip, so only the accepted prefix needs to be moved.
        let budget = b.stride() * b.size.h as usize;
        if self.gap + self.cursor + 8 > budget {
            return Err(Failure::Invalid);
        }
        b.pixels.resize(budget, 0);
        b.pixels.copy_within(..self.cursor + 8, self.gap);
        let mut r = Reducer::with_output(input, b);
        let mut row = vec![[0; 4]; input.w as usize];
        for (y, &offset) in index.offsets.iter().enumerate() {
            // SAFETY: construction checked CPU support and the row
            // index only describes complete, internally encoded blocks.
            unsafe { delta::decode(r.unread(self.gap + offset as usize)?, &mut row) }
            if !r.push(y as u32, row.as_flattened()) {
                return Err(Failure::Invalid);
            }
        }
        Ok(r)
    }
    pub(crate) fn finish(mut self) -> Result<Bitmap> {
        let index = self.bitmap.rows.as_ref().unwrap();
        if index.offsets.len() != self.bitmap.size.h as usize {
            return Err(Failure::Invalid);
        }
        self.bitmap.pixels.truncate(self.cursor + 8);
        self.bitmap.pixels.shrink_to_fit();
        Ok(self.bitmap)
    }
}
impl Bitmap {
    pub fn encoded(&self) -> bool {
        self.rows.is_some()
    }
    pub fn cost(&self) -> usize {
        self.pixels.capacity()
            + self
                .rows
                .as_ref()
                .map_or(0, |d| d.offsets.capacity() * 4 + size_of::<RowIndex>())
    }
    pub(super) fn restore(&self, y: usize, out: &mut [[u8; 4]]) {
        let at = self.rows.as_ref().unwrap().offsets[y] as usize;
        // SAFETY: only Candidate creates an index, after checking CPU support.
        unsafe { delta::decode(&self.pixels[at..], out) }
    }
    pub(crate) fn fitted(&self) -> Result<Bitmap> {
        let index = self.rows.as_ref().unwrap();
        let mut r = Reducer::new(self.size, index.fit)?;
        let mut row = vec![[0; 4]; self.size.w as usize];
        for y in 0..index.offsets.len() {
            self.restore(y, &mut row);
            if !r.push(y as u32, row.as_flattened()) {
                return Err(Failure::Invalid);
            }
        }
        r.finish()
    }
}

#[inline(always)]
fn remaining_bound(rows: usize, width: usize) -> usize {
    // The header takes one byte on x64 and up to two on ARM64.
    // Each plane needs at most eight bytes. The tail is verbatim BGRA.
    // The caller already counted the final eight readable padding bytes.
    #[cfg(target_arch = "aarch64")]
    const BLOCK_BYTES: usize = 26;
    #[cfg(target_arch = "x86_64")]
    use delta::BLOCK_BYTES;
    rows * (width / 8 * BLOCK_BYTES + width % 8 * 4)
}

// A 2x linear reduction can have four times the fitted pixel count.
// The grid can still fit if the image contains repeated rows or if
// most of its color channels change by only a few levels per pixel.
const GRID_RATIO: u64 = 4;
const MIN_DIVISOR: usize = 2;
// Limit replay on noisy input. x64 sees a full history of 64 rows
// before deciding whether to continue packing.
const PROBE: usize = if cfg!(target_arch = "aarch64") {
    96
} else {
    64
};

#[inline(always)]
fn locate(data: &[u8], index: &RowIndex, cursor: usize, bytes: usize) -> (usize, usize) {
    let recent = index.offsets.iter().rev().take(64);
    #[cfg(target_arch = "x86_64")]
    let recent = delta::matching_headers(recent, data, cursor, bytes);
    let encoded = &data[cursor..cursor + bytes];
    for &start in recent {
        let candidate = start as usize;
        if candidate + bytes <= cursor && data[candidate..candidate + bytes] == *encoded {
            return (candidate, 0);
        }
    }
    (cursor, bytes)
}

impl Bitmap {
    // For reductions above 2:1 by area, x64 previously kept a plain
    // BGR fit. Only this new class of grids can spend its savings on
    // wider GDI bands. Count allocated capacity, including the index.
    pub(crate) fn band_budget(&self) -> usize {
        let Some(index) = &self.rows else { return 0 };
        if cfg!(target_arch = "aarch64") || self.size.pixels() <= 2 * index.fit.pixels() {
            return 0;
        }
        let stride = (index.fit.w as usize * 3).next_multiple_of(4);
        (stride * index.fit.h as usize).saturating_sub(self.cost())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use delta::{available, decode, encode};

    #[test]
    fn lossless_across_wraps_tails_and_short_buffers() {
        if !available() {
            return;
        }
        for width in [1, 7, 8, 9, 15, 16, 17, 129, 1500, 2048] {
            for step in [0, 1, 2, 7, 11, 19, 33, 65, 127, 128, 201, 255] {
                let row: Vec<_> = (0..width)
                    .map(|x| {
                        let v = (x * step) as u8;
                        [v, v.rotate_left(3), v.wrapping_mul(19), 255]
                    })
                    .collect();
                let mut data = vec![0; width * 4 + 32];
                let mut out = vec![[0; 4]; width];
                // SAFETY: the CPU check above gates both functions.
                unsafe {
                    let size = encode(&row, &mut data).unwrap();
                    decode(&data[..size + 8], &mut out);
                    assert!(encode(&row, &mut []).is_none());
                }
                assert_eq!(row, out);
            }
        }
    }

    #[test]
    fn last_rows_fit_even_with_full_width_channels_and_verbatim_tails() {
        if !available() {
            return;
        }
        for width in 8..=33 {
            let row: Vec<_> = (0..width)
                .map(|x| {
                    if x % 2 == 0 {
                        [0, 128, 0, 255]
                    } else {
                        [0, 0, 0, 255]
                    }
                })
                .collect();
            let mut data = vec![0; remaining_bound(3, width) + 8];
            let mut cursor = 0;
            for _ in 0..3 {
                // SAFETY: the CPU check above gates encoding.
                cursor += unsafe { encode(&row, &mut data[cursor..]) }.unwrap();
            }
            assert_eq!(cursor + 8, data.len());
        }
    }

    #[test]
    fn bounded_grid_handles_tails_incomplete_rows_and_mixed_entropy() {
        if !delta::available() {
            return;
        }
        let input = Size::new(1001, 600);
        let fit = Size::new(757, 454);
        let mut grid = Candidate::new(input, fit).unwrap();
        assert!(!grid.push(&[[0; 4]; 3]));
        assert!(grid.finish().is_err());
        let smooth = vec![[51, 29, 30, 255]; input.w as usize];
        let noisy = |y: u32| -> Vec<_> {
            (0..input.w)
                .map(|i| {
                    let v = (i + 3 * y).wrapping_mul(0x9e3779b9).to_be_bytes();
                    [v[0], v[1], v[2], 255]
                })
                .collect()
        };
        let mut grid = Candidate::new(input, fit).unwrap();
        for _ in 0..input.h {
            assert!(grid.push(&smooth));
        }
        let decoded = grid.finish().unwrap();
        let mut row = vec![[0; 4]; input.w as usize];
        decoded.expand_row((input.h - 1) as usize, &mut row);
        assert_eq!(row, smooth);

        for split in [0, 100, 220] {
            let mut grid = Candidate::new(input, fit).unwrap();
            let ptr = grid.bitmap.pixels.as_ptr();
            let mut reference = Reducer::new(input, fit).unwrap();
            let source = |y| if y < split { smooth.clone() } else { noisy(y) };
            for y in 0..input.h {
                assert!(reference.push(y, source(y).as_flattened()));
            }
            let failed = (0..input.h).find(|&y| !grid.push(&source(y))).unwrap();
            assert!(failed >= split);
            let mut reduced = grid.fallback().unwrap();
            for y in failed..input.h {
                assert!(reduced.push(y, source(y).as_flattened()));
            }
            let result = reduced.finish().unwrap();
            assert_eq!(ptr, result.pixels.as_ptr());
            assert!(result.bgra() == reference.finish().unwrap().bgra());
        }
    }
}
