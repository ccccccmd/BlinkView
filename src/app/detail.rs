//! Visible detail is independent of the fit image. One previous reader region
//! can be reused, charged against the same budget as adjacent photos.
use super::*;
impl App {
    pub(super) fn remember(&mut self, frame: Option<Frame>) {
        self.previous_tile = frame.filter(|f| self.reading && f.cost() <= 12 << 20);
        let reserved = self.previous_tile.as_ref().map_or(0, Frame::cost);
        self.cache.reserve_for_detail(reserved);
    }
    pub(super) fn use_detail(&mut self, frame: Frame) {
        if frame.area == frame.src.bounds() && frame.cost() <= 8 * 1024 * 1024 {
            self.displayed = Some(Arc::new(frame));
            self.tile = None;
            self.remember(None);
        } else {
            let old = self.tile.replace(frame);
            self.remember(old);
        }
    }
    pub(super) fn reuse_detail(&mut self) -> bool {
        if !self.reading || self.pending.is_some() {
            return false;
        }
        let Some(v) = self.view else { return false };
        let region = v.visible();
        let covers = |t: &Frame| t.src == v.src && t.covers(region, v.scale);
        if self.tile.as_ref().is_some_and(covers) {
            return true;
        }
        if !self.previous_tile.as_ref().is_some_and(covers) {
            return false;
        }
        let previous = self.previous_tile.take();
        let old = mem::replace(&mut self.tile, previous);
        self.remember(old);
        self.stop(REFINE);
        self.last_tile = None;
        self.mark = Some("detail");
        true
    }
    pub(super) fn refine(&mut self) {
        if self.pending.is_some() || self.drag.is_some() {
            return;
        }
        let (Some(v), Some(base)) = (&self.view, &self.displayed) else {
            return;
        };
        if base.partial {
            return;
        }
        let visible = v.visible();
        if base.covers(visible, v.scale) {
            self.tile = None;
            self.last_tile = None;
            self.remember(None);
            return;
        }
        if self
            .tile
            .as_ref()
            .is_some_and(|d| d.covers(visible, v.scale))
        {
            return;
        }
        let pad = if self.reading {
            (visible.h / 2).clamp(128, 1280)
        } else {
            160
        };
        let area = visible.surround(pad, base.src);
        let key = (area, (v.scale * 10000.) as u32);
        if self.last_tile == Some(key) {
            return;
        }
        self.last_tile = Some(key);
        self.pending = Some(Kind::Tile);
        self.timer(LOAD_HINT, 180);
        self.workers.focus(Job::new(
            &self.files[self.current],
            self.turns,
            Kind::Tile,
            Goal::Tile(area, v.scale),
        ));
    }
}
