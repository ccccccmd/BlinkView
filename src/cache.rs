//! UI-owned, byte-budgeted frame storage.
use crate::pixels::Frame;
use std::collections::VecDeque;
// Indexes are scoped to one album. Switching albums clears both caches and
// invalidates their pending jobs before the new index becomes visible.
// Both limits apply. The UI owns the current frame and active tile separately.
pub const NEIGHBOR_MIB: usize = 16;
pub const THUMB_MIB: usize = 4;
pub const NEIGHBOR_BYTES: u64 = (NEIGHBOR_MIB as u64) << 20;

pub struct Cache {
    entries: VecDeque<(usize, Frame)>,
    max_entries: usize,
    limit: usize,
    capacity: usize,
    used: usize,
}
impl Cache {
    pub fn new(mib: usize, max_entries: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            max_entries: max_entries.max(1),
            limit: mib << 20,
            capacity: mib << 20,
            used: 0,
        }
    }
    pub fn clear(&mut self) {
        self.entries.clear();
        self.used = 0
    }
    pub fn bytes(&self) -> usize {
        self.used
    }
    pub fn reserve(&mut self, reserved: usize) {
        self.limit = self.capacity.saturating_sub(reserved);
        while self.used > self.limit {
            let Some((_, old)) = self.entries.pop_front() else {
                break;
            };
            self.used -= old.cost()
        }
    }
    pub fn get(&self, index: usize) -> Option<&Frame> {
        self.entries.iter().find(|(k, _)| *k == index).map(|p| &p.1)
    }
    pub fn take(&mut self, index: usize) -> Option<Frame> {
        let i = self.entries.iter().position(|x| x.0 == index)?;
        let (_, f) = self.entries.remove(i)?;
        self.used -= f.cost();
        Some(f)
    }
    pub fn make_room(&mut self, frame: &Frame) {
        if frame.partial || frame.cost() > self.limit {
            return;
        }
        while self.used + frame.cost() > self.limit || self.entries.len() >= self.max_entries {
            if let Some((_, old)) = self.entries.pop_front() {
                self.used -= old.cost()
            } else {
                break;
            }
        }
    }
    pub fn put(&mut self, index: usize, f: Frame) {
        if f.cost() > self.limit || f.partial {
            return;
        }
        self.take(index);
        self.make_room(&f);
        self.used += f.cost();
        self.entries.push_back((index, f))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{geometry::Size, pixels::Bitmap};
    #[test]
    fn count_and_bytes_are_independent_limits() {
        let mut cache = Cache::new(1, 2);
        let size = Size::new(8, 8);
        for i in [1, 2, 1, 3] {
            cache.put(
                i,
                Frame {
                    src: size,
                    area: size.bounds(),
                    bytes: 0,
                    partial: false,
                    bitmap: Bitmap::blank(size).unwrap(),
                },
            );
        }
        assert!(cache.get(2).is_none());
        assert!(cache.take(1).is_some());
        assert_eq!(cache.bytes(), 256);
        assert!(cache.get(3).is_some());
    }
    #[test]
    fn making_room_for_the_current_frame_preserves_the_newest_neighbor() {
        let mut c = Cache::new(1, 2);
        let frame = |size: Size| Frame {
            src: size,
            area: size.bounds(),
            bytes: 0,
            partial: false,
            bitmap: Bitmap::blank(size).unwrap(),
        };
        let small = Size::new(64, 32);
        c.put(0, frame(small));
        c.put(1, frame(small));
        c.make_room(&frame(Size::new(1024, 512)));
        let mut current = frame(small);
        current.partial = true;
        c.make_room(&current);
        assert!(c.get(0).is_some());
        current.partial = false;
        c.make_room(&current);
        assert!(c.get(0).is_none() && c.get(1).is_some());
        assert_eq!(c.bytes(), current.cost());
        c.put(2, current);
        assert!(c.get(1).is_some() && c.get(2).is_some());
    }
    #[test]
    fn cap_bytes() {
        let mut c = Cache::new(1, 16);
        let src = Size::new(512, 256);
        for i in 0..12 {
            c.put(
                i,
                Frame {
                    src,
                    area: src.bounds(),
                    bytes: 0,
                    partial: false,
                    bitmap: Bitmap::blank(src).unwrap(),
                },
            );
            assert!(c.bytes() <= 1 << 20);
        }
        assert_eq!(c.entries.len(), 2);
        c.reserve(512 << 10);
        assert_eq!(c.bytes(), 512 << 10);
        assert!(c.get(11).is_some());
        c.reserve(2 << 20);
        assert_eq!(c.bytes(), 0);
        c.reserve(0);
        assert_eq!(c.limit, 1 << 20);
        c.clear();
        assert_eq!(c.bytes(), 0)
    }
}
