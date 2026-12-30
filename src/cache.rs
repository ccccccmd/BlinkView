//! UI-owned, byte-budgeted frame storage.
use crate::pixels::Frame;
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
};
// Count bytes, not pictures. The current frame and active tile are owned by the UI separately.
pub const NEIGHBOR_MIB: usize = 16;
pub const THUMB_MIB: usize = 4;
pub const NEIGHBOR_BYTES: u64 = (NEIGHBOR_MIB as u64) << 20;

pub struct Cache {
    entries: VecDeque<(PathBuf, Frame)>,
    limit: usize,
    capacity: usize,
    used: usize,
}
impl Cache {
    pub fn new(mib: usize) -> Self {
        Self {
            entries: VecDeque::new(),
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
    pub fn reserve_for_detail(&mut self, reserved: usize) {
        self.limit = self.capacity.saturating_sub(reserved);
        while self.used > self.limit {
            let Some((_, old)) = self.entries.pop_front() else {
                break;
            };
            self.used -= old.cost()
        }
    }
    pub fn get(&self, path: &Path) -> Option<&Frame> {
        self.entries.iter().find(|(p, _)| p == path).map(|p| &p.1)
    }
    pub fn take(&mut self, path: &Path) -> Option<Frame> {
        let i = self.entries.iter().position(|x| x.0 == path)?;
        let (_, f) = self.entries.remove(i)?;
        self.used -= f.cost();
        Some(f)
    }
    pub fn put(&mut self, path: PathBuf, f: Frame) {
        if f.cost() > self.limit || f.partial {
            return;
        }
        self.take(&path);
        while self.used + f.cost() > self.limit || self.entries.len() >= 96 {
            if let Some((_, old)) = self.entries.pop_front() {
                self.used -= old.cost()
            } else {
                break;
            }
        }
        self.used += f.cost();
        self.entries.push_back((path, f))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{geometry::Size, pixels::Bitmap};
    #[test]
    fn cap_bytes() {
        let mut c = Cache::new(1);
        let src = Size::new(512, 256);
        for i in 0..12 {
            c.put(
                format!("{i}").into(),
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
        c.reserve_for_detail(512 << 10);
        assert_eq!(c.bytes(), 512 << 10);
        assert!(c.get(Path::new("11")).is_some());
        c.reserve_for_detail(2 << 20);
        assert_eq!(c.bytes(), 0);
        c.reserve_for_detail(0);
        assert_eq!(c.limit, 1 << 20);
        c.clear();
        assert_eq!(c.bytes(), 0)
    }
}
