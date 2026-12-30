//! Memoize the native-size GDI cells. A neighboring photo may appear in
//! several consecutive filmstrips before its background thumbnail is ready.
use super::*;
use crate::geometry::Size;
use std::collections::VecDeque;

#[derive(Default)]
pub struct Film {
    entries: VecDeque<(u64, Bitmap)>,
    pub bytes: usize,
}

impl Film {
    pub const LIMIT: usize = 256 << 10;

    fn scaled(&mut self, dc: HDC, src: &Bitmap, size: Size) -> Option<&Bitmap> {
        if let Some(i) = self
            .entries
            .iter()
            .position(|(id, b)| *id == src.id && b.size == size)
        {
            return Some(&self.entries[i].1);
        }
        self.make_room(size)?;
        let id = src.id;
        let fit;
        let src = if src.encoded() {
            fit = src.fitted().ok()?;
            &fit
        } else {
            src
        };
        let bitmap = reduce(dc, src, size)?;
        self.save(id, bitmap)
    }
    fn make_room(&mut self, size: Size) -> Option<()> {
        let cost = size.pixels().checked_mul(4)?;
        if cost == 0 || cost > Self::LIMIT as u64 {
            return None;
        }
        while self.bytes + cost as usize > Self::LIMIT || self.entries.len() >= 24 {
            let (_, old) = self.entries.pop_front()?;
            self.bytes -= old.pixels.capacity();
        }
        Some(())
    }
    fn save(&mut self, id: u64, bitmap: Bitmap) -> Option<&Bitmap> {
        let bytes = bitmap.pixels.capacity();
        if self.bytes + bytes > Self::LIMIT {
            return None;
        }
        self.bytes += bytes;
        self.entries.push_back((id, bitmap));
        self.entries.back().map(|(_, b)| b)
    }
}

impl Canvas<'_> {
    pub fn cell(&mut self, r: Rect, src: &Bitmap) {
        if r.w <= 0 || r.h <= 0 || !r.overlaps(self.dirty) {
            return;
        }
        if self.gpu.is_none() && r.w < 256 && r.w < src.size.w as i32 && r.h < src.size.h as i32 {
            // Dirty bounds can span several disjoint painted regions. Avoid
            // creating a memory DC and a scaled bitmap for a clipped cell.
            if unsafe { RectVisible(self.dc, &raw(r)) } == 0 {
                return;
            }
            if let Some(cell) = self.film.scaled(self.dc, src, r.size()) {
                Self::blit(self.dc, &mut self.gpu, r, cell, false);
                return;
            }
        }
        self.image(r, src, false)
    }
}

// Use the same HALFTONE scaling as the uncached path. Read only the small
// offscreen bitmap we created, and release both GDI handles on every exit.
fn reduce(dc: HDC, src: &Bitmap, size: Size) -> Option<Bitmap> {
    let mut bmp = Bitmap::blank(size).ok()?;
    let (w, h) = (size.w as i32, size.h as i32);
    unsafe {
        let mem = CreateCompatibleDC(dc);
        if mem.is_null() {
            return None;
        }
        let dest = CreateCompatibleBitmap(dc, w, h);
        if dest.is_null() {
            DeleteDC(mem);
            return None;
        }
        let prev = SelectObject(mem, dest);
        let mut info = bitmap_info(w, h, false);
        let mut ok = false;
        if !prev.is_null() {
            let sw = src.size.w as i32;
            let sh = src.size.h as i32;
            let drawn = SetStretchBltMode(mem, HALFTONE) != 0
                && SetBrushOrgEx(mem, 0, 0, null_mut()) != 0
                && StretchDIBits(
                    mem,
                    0,
                    0,
                    w,
                    h,
                    0,
                    0,
                    sw,
                    sh,
                    src.pixels.as_ptr().cast(),
                    &bitmap_info(sw, sh, src.packed()),
                    DIB_RGB_COLORS,
                    SRCCOPY,
                ) > 0;
            SelectObject(mem, prev);
            ok = drawn
                && GetDIBits(
                    mem,
                    dest,
                    0,
                    size.h,
                    bmp.pixels.as_mut_ptr().cast(),
                    &mut info,
                    DIB_RGB_COLORS,
                ) == h;
        }
        DeleteObject(dest);
        DeleteDC(mem);
        ok.then_some(bmp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cells_are_bounded_by_count_and_bytes() {
        let mut film = Film::default();
        for size in [Size::new(78, 52), Size::new(3, 3), Size::new(196, 110)] {
            for id in 0..80 {
                film.make_room(size).unwrap();
                film.save(id, Bitmap::blank(size).unwrap()).unwrap();
                assert!(film.entries.len() <= 24 && film.bytes <= Film::LIMIT);
                assert_eq!(
                    film.bytes,
                    film.entries
                        .iter()
                        .map(|(_, b)| b.pixels.capacity())
                        .sum::<usize>()
                );
            }
        }
        assert!(film.make_room(Size::new(0, 4)).is_none());
        assert!(film.make_room(Size::new(1024, 1024)).is_none());
    }

    #[test]
    fn a_cached_cell_needs_the_same_source_and_dimensions() {
        let mut film = Film::default();
        let source = Bitmap::blank(Size::new(400, 300)).unwrap();
        let size = Size::new(64, 48);
        let cell = Bitmap::blank(size).unwrap();
        let id = cell.id;
        film.make_room(size).unwrap();
        film.save(source.id, cell).unwrap();
        assert_eq!(film.scaled(null_mut(), &source, size).unwrap().id, id);
        assert_eq!(film.entries.len(), 1);
    }
}
