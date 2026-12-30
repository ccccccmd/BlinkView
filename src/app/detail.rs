//! Visible detail is independent of the fit image. One previous reader region
//! can be reused, charged against the same budget as adjacent photos.
use super::*;
fn covers_move(request: Option<(crate::geometry::Area, u32)>, view: Option<View>) -> bool {
    let (Some((area, zoom)), Some(v)) = (request, view) else {
        return false;
    };
    zoom == (v.scale * 10000.) as u32 && area.contains(v.visible())
}

impl App {
    pub(super) fn detail_in_flight(&self) -> bool {
        self.pending == Some(Kind::Tile) && covers_move(self.last_tile, self.view)
    }
    pub(super) fn remember(&mut self, frame: Option<Frame>) {
        self.previous_tile = frame.filter(|f| self.reading && f.cost() <= 12 << 20);
        let reserved = self.previous_tile.as_ref().map_or(0, Frame::cost);
        self.cache.reserve(reserved);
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
        let (Some(v), Some(base)) = (self.view, &self.displayed) else {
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
        let (goal, covered) = if self.reading && visible.y == 0 && area.h < base.src.h {
            // Keep a quarter-page below the first viewport. Later pages
            // retain the usual half-page margin in both directions.
            let top = visible.surround(pad / 2, base.src);
            (Goal::FirstPage(area, v.scale, top.h), top)
        } else {
            (Goal::Tile(area, v.scale), area)
        };
        let key = (covered, (v.scale * 10000.) as u32);
        if self.last_tile == Some(key) {
            return;
        }
        // A cache miss will replace the previous tile. Release it before the
        // decoder allocates a third region, keeping the current tile on screen.
        self.remember(None);
        self.last_tile = Some(key);
        self.pending = Some(Kind::Tile);
        self.timer(LOAD_HINT, 180);
        self.workers.focus(Job::new(
            self.files.path(self.current),
            self.turns,
            Kind::Tile,
            goal,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn small_scroll_preserves_the_request_but_a_jump_or_zoom_does_not() {
        let mut view = View::new(Rect::new(0, 0, 1000, 800), Size::new(1000, 16000), true);
        let job = Some((view.visible().surround(300, view.src), 10000));
        view.pan(0., -110.);
        assert!(covers_move(job, Some(view)));
        view.pan(0., -410.);
        assert!(!covers_move(job, Some(view)));
        view.jump(0.);
        view.scale = 1.1;
        assert!(!covers_move(job, Some(view)));
    }
}
