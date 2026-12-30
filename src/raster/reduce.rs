//! Stream a downscaled photo into its display buffer; keep just two source rows.
//! Use the same sampling positions and rounding as the GDI drawing path.
use super::{Pixel, Plan, Tap, blend_rows};
use crate::{
    geometry::Size,
    pixels::{Bitmap, Failure, Result},
};

pub(crate) struct Reducer {
    input: Size,
    plan: Plan,
    rows: [Vec<Pixel>; 2],
    line: Vec<Pixel>,
    output: Bitmap,
    next: u32,
    received: u32,
}

impl Reducer {
    pub(crate) fn new(input: Size, dst: Size) -> Result<Self> {
        if dst.w > input.w || dst.h > input.h || dst.pixels() == 0 {
            return Err(Failure::Invalid);
        }
        Ok(Self::with_output(input, Bitmap::bgr(dst)?))
    }

    pub(crate) fn with_output(input: Size, output: Bitmap) -> Self {
        let dst = output.size;
        let width = dst.w as usize;
        Self {
            input,
            plan: Plan::new(input.w, dst.w as i32, 0, dst.w as i32),
            rows: [vec![[0; 4]; width], vec![[0; 4]; width]],
            line: vec![[0; 4]; width],
            output,
            next: 0,
            received: 0,
        }
    }

    // During a change of representation, unread source rows live in the
    // unused tail of the destination. Never read a row already overwritten.
    pub(crate) fn unread(&self, offset: usize) -> Result<&[u8]> {
        if offset < self.next as usize * self.output.stride() {
            return Err(Failure::Invalid);
        }
        self.output.pixels.get(offset..).ok_or(Failure::Invalid)
    }

    pub(crate) fn push(&mut self, start: u32, bytes: &[u8]) -> bool {
        let stride = self.input.w as usize * 4;
        if start != self.received
            || !bytes.len().is_multiple_of(stride)
            || bytes.len() / stride > (self.input.h - self.received) as usize
        {
            return false;
        }
        let dst = self.output.size;
        for row in bytes.chunks_exact(stride) {
            let index = self.received as usize;
            self.received += 1;
            self.plan
                .apply(&mut self.rows[index & 1], row.as_chunks::<4>().0);
            while self.next < dst.h {
                let y = Tap::new(self.next as i32, self.input.h, dst.h as i32);
                if y.right >= self.received {
                    break;
                }
                blend_rows(
                    &mut self.line,
                    &self.rows[y.left as usize & 1],
                    &self.rows[y.right as usize & 1],
                    y.t as u16,
                );
                for (dst, src) in self
                    .output
                    .bgr_row_mut(self.next as usize)
                    .iter_mut()
                    .zip(&self.line)
                {
                    dst.copy_from_slice(&src[..3]);
                }
                self.next += 1;
            }
        }
        true
    }

    pub(crate) fn finish(self) -> Result<Bitmap> {
        if self.received != self.input.h || self.next != self.output.size.h {
            return Err(Failure::Invalid);
        }
        Ok(self.output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{geometry::Rect, raster::bands};

    #[test]
    fn arbitrary_strips_match_complete_interpolation() {
        for (w, h, dw, dh) in [
            (1, 1, 1, 1),
            (2, 2, 1, 1),
            (311, 257, 259, 239),
            (511, 129, 256, 65),
            (333, 69, 333, 52),
        ] {
            let source = Size::new(w, h);
            let pixels = (0..source.pixels())
                .flat_map(|i| [i as u8, (i / 5) as u8, (i * 7) as u8, 255])
                .collect();
            let bmp = Bitmap::from_raw(source, pixels);
            let dest = Rect::new(0, 0, dw as i32, dh as i32);
            let mut expected = Vec::new();
            bands(&bmp, dest, dest, |_, p| {
                expected.extend_from_slice(p.as_flattened())
            });
            for lines in [1, 2, 16, 31, 64] {
                let mut reduce = Reducer::new(source, Size::new(dw, dh)).unwrap();
                for (n, data) in bmp.pixels.chunks((lines * w * 4) as usize).enumerate() {
                    assert!(reduce.push(n as u32 * lines, data));
                }
                assert!(reduce.finish().unwrap().bgra() == expected);
            }
        }
    }

    #[test]
    fn refuses_missing_or_overlapping_rows() {
        let mut reduce = Reducer::new(Size::new(2, 4), Size::new(1, 3)).unwrap();
        assert!(!reduce.push(1, &[0; 8]));
        assert!(!reduce.push(0, &[0; 7]));
        assert!(!reduce.push(0, &[0; 40]));
        assert!(reduce.push(0, &[0; 8]));
        assert!(!reduce.push(0, &[0; 8]));
        assert!(reduce.finish().is_err());
    }
}
