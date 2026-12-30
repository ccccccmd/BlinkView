use crate::geometry::{Area, Orient, Size};
use crate::language::tr;
use std::sync::atomic::{AtomicU64, Ordering};
pub type Result<T> = std::result::Result<T, Failure>;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Invalid,
    Io,
    TooBig,
    Cancelled,
    Unsupported,
}
impl Failure {
    pub fn message(self) -> &'static str {
        match self {
            Self::Io => tr(
                "无法读取文件，请检查路径和访问权限",
                "Check the file path and permissions",
            ),
            Self::TooBig => tr(
                "图片需要的内存超过本次查看上限",
                "Image exceeds the memory limit",
            ),
            Self::Unsupported => tr("此格式或编码暂不支持", "Unsupported image format"),
            Self::Cancelled => tr("请求已取消", "Request cancelled"),
            Self::Invalid => tr("图片已损坏或编码不受支持", "Damaged or unsupported image"),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Goal {
    Fit(Size),
    Warm(Size),
    Thumb(Size),
    Tile(Area, f64),
    // Same sampling grid as a Tile, with a shorter top band for WIC.
    FirstPage(Area, f64, u32),
    Copy,
}

pub const DISPLAY_PIXELS: u64 = 12 * 1024 * 1024;
pub const MAX_COPY: u64 = 32 * 1024 * 1024;

impl Goal {
    pub fn desired(self, src: Size) -> Result<(Area, Size)> {
        if src.pixels() == 0 || src.w > 262144 || src.h > 262144 || src.pixels() > 250_000_000 {
            return Err(Failure::TooBig);
        }
        match self {
            Goal::Fit(dst) | Goal::Warm(dst) | Goal::Thumb(dst) => {
                let out = src.fit(dst).limited(DISPLAY_PIXELS);
                if matches!(self, Self::Warm(_)) && out.pixels() * 4 > crate::cache::NEIGHBOR_BYTES
                {
                    return Err(Failure::TooBig);
                }
                Ok((src.bounds(), out))
            }
            Goal::Tile(a, k) | Goal::FirstPage(a, k, _)
                if src.bounds().contains(a) && a.size().pixels() > 0 =>
            {
                Ok((
                    a,
                    a.size().scaled(k.clamp(0.001, 1.)).limited(DISPLAY_PIXELS),
                ))
            }
            Goal::Copy if src.pixels() <= MAX_COPY => Ok((src.bounds(), src)),
            _ => Err(Failure::TooBig),
        }
    }
    pub fn is_thumb(self) -> bool {
        matches!(self, Self::Thumb(_))
    }
    pub fn is_copy(self) -> bool {
        matches!(self, Self::Copy)
    }
    pub fn is_fit(self) -> bool {
        matches!(self, Self::Fit(_))
    }
}
pub struct Bitmap {
    pub id: u64,
    pub size: Size,
    pub pixels: Vec<u8>,
}
static SEQ: AtomicU64 = AtomicU64::new(1);
pub fn bytes(len: usize) -> Result<Vec<u8>> {
    let mut v = Vec::new();
    v.try_reserve_exact(len).map_err(|_| Failure::TooBig)?;
    v.resize(len, 0);
    Ok(v)
}
impl Bitmap {
    pub fn from_raw(size: Size, pixels: Vec<u8>) -> Self {
        debug_assert_eq!(size.pixels() * 4, pixels.len() as u64);
        Self {
            id: SEQ.fetch_add(1, Ordering::Relaxed),
            size,
            pixels,
        }
    }
    pub fn blank(size: Size) -> Result<Self> {
        if size.pixels() == 0 || size.pixels() > MAX_COPY {
            return Err(Failure::TooBig);
        }
        Ok(Self::from_raw(size, bytes(size.pixels() as usize * 4)?))
    }
    pub fn orient(mut self, t: Orient) -> Result<Self> {
        if t == Orient::default() {
            return Ok(self);
        }
        let w = self.size.w as usize;
        let h = self.size.h as usize;
        if t.turns == 0 || t.turns == 2 {
            let flip_y = t.turns == 2;
            let flip_x = t.mirror ^ flip_y;
            if flip_y {
                for y in 0..h / 2 {
                    let (one, two) = self.pixels.split_at_mut((h - y - 1) * w * 4);
                    one[y * w * 4..(y + 1) * w * 4].swap_with_slice(&mut two[..w * 4]);
                }
            }
            if flip_x {
                for row in self.pixels.chunks_exact_mut(w * 4) {
                    for x in 0..w / 2 {
                        let left = x * 4;
                        let right = (w - x - 1) * 4;
                        let (a, b) = row.split_at_mut(right);
                        a[left..left + 4].swap_with_slice(&mut b[..4]);
                    }
                }
            }
            return Ok(self);
        }
        self.transpose(t, &|| false)
    }
    fn transpose(&self, t: Orient, cancelled: &dyn Fn() -> bool) -> Result<Self> {
        debug_assert_eq!(t.turns & 1, 1);
        let w = self.size.w as usize;
        let h = self.size.h as usize;
        // Work on small blocks to keep rotated writes cache-friendly.
        let mut out = Self::blank(self.size.flipped())?;
        let (source, _) = self.pixels.as_chunks::<4>();
        let (target, _) = out.pixels.as_chunks_mut::<4>();
        let rev_y = (t.turns == 3) ^ t.mirror;
        for y0 in (0..h).step_by(32) {
            if cancelled() {
                return Err(Failure::Cancelled);
            }
            for x0 in (0..w).step_by(32) {
                for y in y0..h.min(y0 + 32) {
                    let tx = if t.turns == 1 { h - 1 - y } else { y };
                    for x in x0..w.min(x0 + 32) {
                        let ty = if rev_y { w - 1 - x } else { x };
                        target[ty * h + tx] = source[y * w + x];
                    }
                }
            }
        }
        Ok(out)
    }
    // A quick preview or a navigation thumbnail. Never retain the full source for this.
    pub fn preview(src: &[u8], size: Size, dst: Size) -> Result<Self> {
        let mut out = Self::blank(dst)?;
        if size == dst {
            out.pixels.copy_from_slice(src);
            return Ok(out);
        }
        // Every row samples the same columns. Keep the half-pixel alignment
        // while moving all horizontal divisions out of the inner loop.
        let (width, cols) = (size.w as usize, dst.w as usize);
        let columns: Vec<_> = (0..cols)
            .map(|x| (2 * x + 1) * width / (2 * cols))
            .collect();
        let (pixels, _) = src.as_chunks::<4>();
        let (target, _) = out.pixels.as_chunks_mut::<4>();
        for (y, line) in target.chunks_exact_mut(cols).enumerate() {
            let base = ((2 * y + 1) * size.h as usize / (2 * dst.h as usize)) * width;
            let row = &pixels[base..base + width];
            for (p, &x) in line.iter_mut().zip(&columns) {
                *p = row[x];
            }
        }
        Ok(out)
    }
    // The common path is opaque. Flatten premultiplied transparent pixels only for display.
    pub fn background(&mut self, raw: Area) {
        // The checkerboard must retain its phase across adjacent crops. Work in
        // decoder coordinates, before the EXIF or user rotation is applied.
        let ox = (raw.x as u64 * self.size.w as u64 / raw.w as u64) as usize;
        let oy = (raw.y as u64 * self.size.h as u64 / raw.h as u64) as usize;
        for (i, p) in self.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if p[3] == 255 {
                continue;
            }
            let (x, y) = (i % self.size.w as usize, i / self.size.w as usize);
            let gray = if ((x + ox) / 12 + (y + oy) / 12) % 2 == 0 {
                49u16
            } else {
                61
            };
            let plus = ((255 - p[3] as u16) * gray / 255) as u8;
            for c in &mut p[..3] {
                *c = c.saturating_add(plus)
            }
            p[3] = 255;
        }
    }
}
pub struct Frame {
    pub bitmap: Bitmap,
    pub src: Size,
    pub area: Area,
    pub bytes: u64,
    pub partial: bool,
}
impl Frame {
    pub fn clockwise(&self, cancelled: &dyn Fn() -> bool) -> Result<Self> {
        let src = self.src.flipped();
        let bitmap = self.bitmap.transpose(Orient::new(1, 1), cancelled)?;
        Ok(Self {
            bitmap,
            src,
            area: src.bounds(),
            bytes: self.bytes,
            partial: false,
        })
    }
    pub fn scale(&self) -> f64 {
        (self.bitmap.size.w as f64 / self.area.w as f64)
            .min(self.bitmap.size.h as f64 / self.area.h as f64)
    }
    pub fn covers(&self, r: Area, scale: f64) -> bool {
        if !self.area.contains(r) {
            return false;
        }
        let k = scale.min(1.);
        let rounded = self.area.size().scaled(k);
        self.scale() + 0.002 >= k
            || (self.bitmap.size.w >= rounded.w && self.bitmap.size.h >= rounded.h)
    }
    pub fn cost(&self) -> usize {
        self.bitmap.pixels.capacity()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_exif_pixels() {
        for i in 1..=8 {
            let s = Size::new(3, 2);
            let mut im = Bitmap::blank(s).unwrap();
            for (k, p) in im.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                p[0] = k as u8
            }
            let t = Orient::new(i, 0);
            let moved = im.orient(t).unwrap();
            let expected = [
                [0, 1, 2, 3, 4, 5],
                [2, 1, 0, 5, 4, 3],
                [5, 4, 3, 2, 1, 0],
                [3, 4, 5, 0, 1, 2],
                [0, 3, 1, 4, 2, 5],
                [3, 0, 4, 1, 5, 2],
                [5, 2, 4, 1, 3, 0],
                [2, 5, 1, 4, 0, 3],
            ];
            assert_eq!(
                moved
                    .pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|p| p[0])
                    .collect::<Vec<_>>(),
                expected[i as usize - 1]
            );
        }
    }
    #[test]
    fn preview_samples_pixel_centers_and_preserves_alpha() {
        let size = Size::new(7, 5);
        let pixels: Vec<_> = (0..35u8).flat_map(|k| [k, 8, 240, 255 - k]).collect();
        let same = Bitmap::preview(&pixels, size, size).unwrap();
        assert_eq!(same.pixels, pixels);
        let preview = Bitmap::preview(&pixels, size, Size::new(3, 2)).unwrap();
        let expected: Vec<_> = [8, 10, 12, 22, 24, 26]
            .into_iter()
            .flat_map(|k| [k, 8, 240, 255 - k])
            .collect();
        assert_eq!(preview.pixels, expected);
    }
    #[test]
    fn deny_large_copy() {
        assert!(Goal::Copy.desired(Size::new(12000, 8000)).is_err());
        assert!(
            Goal::Fit(Size::new(1280, 790))
                .desired(Size::new(12000, 8000))
                .is_ok()
        );
    }
}
