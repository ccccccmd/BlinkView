use super::*;
use crate::language::tr;
use std::time::{Duration, Instant};

#[derive(PartialEq, Eq)]
enum Motion {
    Continuous,
    Jump,
    Reflow,
}

fn refine_now(previous: &mut Option<Instant>, now: Instant) -> bool {
    // Lead with an immediate request. Coalesce further inputs in the same
    // gesture so a long sequence of wheel messages cannot starve the worker.
    previous
        .replace(now)
        .is_none_or(|last| now.duration_since(last) >= Duration::from_millis(80))
}

impl App {
    pub fn on_timer(&mut self, which: usize) {
        self.stop(which);
        match which {
            REFINE => self.refine(),
            IDLE => self.prefetch(),
            HIDE => {
                if self.pressed.is_none()
                    && self.hovered.is_none()
                    && self.drag.is_none()
                    && !self.prefs.pinned
                    && self.settings.is_none()
                    && !self.help
                {
                    self.tools = false;
                    self.layout();
                    self.redraw();
                }
            }
            HOVER => {
                if self.hovered.is_some() && self.pressed.is_none() {
                    self.tooltip = true;
                    self.redraw()
                }
            }
            TIP => {
                self.toast = None;
                self.redraw()
            }
            LOAD_HINT => {
                if self.scanning && self.queued != 0 {
                    self.hint(tr("正在读取同目录图片", "Reading folder…"));
                    return;
                }
                if matches!(self.pending, Some(Kind::Open | Kind::Tile)) {
                    self.load_hint = true;
                    self.redraw()
                }
            }
            TRIM => self.trim(false),
            STATS => self.trace("settled"),
            SAVED => self.trace("idle"),
            _ => (),
        }
    }
    fn wake(&mut self) {
        if !self.tools {
            self.tools = true;
            self.layout();
            self.redraw()
        }
        if !self.prefs.pinned {
            self.timer(HIDE, 2300)
        }
    }
    fn animate_view(&mut self, motion: Motion) {
        // Small wheel deltas often stay inside the requested overscan.
        // Let the current decode finish instead of restarting on every event.
        let in_flight = self.detail_in_flight();
        if self.pending == Some(Kind::Tile) && !in_flight {
            self.workers.invalidate();
            self.pending = None;
            self.stop(LOAD_HINT);
            self.load_hint = false;
            self.last_tile = None;
        }
        if self.reading && self.layout.end != self.view.is_some_and(|v| v.progress() > 0.98) {
            self.layout()
        }
        if !in_flight && !self.reuse_detail() && self.drag.is_none() {
            if motion != Motion::Continuous || refine_now(&mut self.last_motion, Instant::now()) {
                self.stop(REFINE);
                self.refine();
            } else {
                self.timer(REFINE, 12);
            }
        }
        self.timer(TRIM, CACHE_IDLE_MS);
        if motion == Motion::Reflow {
            self.redraw()
        } else {
            self.redraw_view()
        }
    }
    pub fn flush_zoom(&mut self) {
        if std::mem::take(&mut self.zoom_queued) {
            self.finish_zoom();
        }
    }
    fn finish_zoom(&mut self) {
        self.animate_view(Motion::Continuous);
        // Record reuse only after the new viewport has been painted.
        if self.metrics.active
            && self.pending.is_none()
            && self.mark.is_none()
            && self.view.is_some_and(|v| {
                self.displayed
                    .as_ref()
                    .is_some_and(|f| !f.partial && f.covers(v.visible(), v.scale))
            })
        {
            self.mark = Some("detail");
        }
    }
    fn zoom(&mut self, factor: f64, anchor: (i32, i32)) {
        if let Some(v) = &mut self.view {
            if self.mark == Some("detail") {
                self.mark = None;
            }
            v.zoom(factor, anchor);
            self.zoom_queued = false;
            self.finish_zoom()
        }
    }
    pub fn set_zoom(&mut self, scale: f64) {
        self.zoom(scale, self.layout.port.center())
    }
    pub fn place(&mut self, mode: Mode) {
        if self.view.is_none() {
            return;
        }
        self.zoom_queued = false;
        self.wheel_remainder = 0;
        self.reading = mode == Mode::Width;
        self.navigation = true;
        if !self.reading {
            self.remember(None)
        }
        self.info = false;
        self.layout();
        if let Some(v) = &mut self.view {
            v.place(mode)
        }
        self.last_tile = None;
        self.animate_view(Motion::Reflow);
        self.opening_map = self.reading
            && self.pending == Some(Kind::Tile)
            && self.layout.panel.w > 0
            && self.gpu.is_none();
    }
    pub fn scroll_by(&mut self, delta: f64) {
        if let Some(v) = &mut self.view {
            let y = v.y;
            v.pan(0., delta);
            if v.y != y {
                self.animate_view(Motion::Continuous)
            }
        }
    }
    pub fn wheel(&mut self, x: i32, y: i32, delta: i32, ctrl: bool) {
        if self.settings.is_some() || self.help || delta == 0 {
            return;
        }
        self.wake();
        let strip = self.layout.film.has(x, y);
        if ctrl || self.reading || strip {
            self.wheel_remainder = 0;
        }
        if strip {
            self.slide(if delta > 0 { -1 } else { 1 });
            return;
        }
        if !self.layout.port.has(x, y) && !self.layout.panel.has(x, y) {
            return;
        }
        if self.reading && !ctrl {
            self.scroll_by(delta as f64 / 120. * self.dp(112) as f64)
        } else if !ctrl && self.prefs.wheel_flips {
            self.wheel_remainder += delta;
            let steps = self.wheel_remainder / 120;
            self.wheel_remainder %= 120;
            if steps != 0 {
                self.navigate(-steps);
            }
        } else if let Some(v) = &mut self.view {
            let factor = 1.2f64.powf((delta as f64 / 120.).clamp(-8., 8.));
            let anchor = if self.layout.port.has(x, y) {
                (x, y)
            } else {
                v.port.center()
            };
            // Preserve every cursor anchor, but issue only one decode for
            // wheel events already waiting in the window's message queue.
            v.zoom(v.scale * factor, anchor);
            if self.mark == Some("detail") {
                self.mark = None;
            }
            if !self.zoom_queued {
                self.zoom_queued = true;
                if unsafe { PostMessageW(self.hwnd, FLUSH_ZOOM, 0, 0) } == 0 {
                    self.flush_zoom();
                }
            }
        }
    }
    pub fn double_click(&mut self, x: i32, y: i32) {
        if let Some(v) = self.view {
            if self.layout.hit(x, y).is_none() && v.port.has(x, y) {
                if (v.scale - 1.).abs() < 0.00001 {
                    self.place(Mode::Fit)
                } else {
                    self.zoom(1., (x, y))
                }
            }
        } else if self.files.is_empty() {
            self.external(OPEN)
        }
    }
    fn slide(&mut self, d: i32) {
        let max = self.files.len().saturating_sub(self.layout.slots);
        self.scroll = Some((self.layout.first as i64 + d as i64).clamp(0, max as i64) as usize);
        self.layout();
        self.redraw_part(self.layout.film);
        self.timer(IDLE, 55)
    }
    pub fn act(&mut self, action: Act) {
        use Act::*;
        self.wake();
        self.tooltip = false;
        self.stop(HOVER);
        if self.help && action != Keys && action != Close {
            self.help = false;
            self.redraw();
            return;
        }
        match action {
            Close => unsafe {
                PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
            },
            Min => self.external(MIN),
            Max => self.external(MAX),
            More => self.external(MORE),
            Percent => self.external(ZOOM_MENU),
            Open => self.external(OPEN),
            Full => self.external(FULL),
            ShowFile => self.external(SHOW_FILE),
            Prev => self.navigate(-1),
            Next => self.navigate(1),
            Pick(i) => self.pick(i),
            StripBack => self.slide(-(self.layout.slots as i32)),
            StripNext => self.slide(self.layout.slots as i32),
            Film => {
                self.film = !self.film;
                self.scroll = None;
                self.layout();
                self.redraw();
                if !self.film {
                    self.thumbs.clear();
                    self.cells = Default::default()
                }
                self.timer(REFINE, 100);
                self.timer(IDLE, 105)
            }
            Info | ExitPanel => {
                if self.reading {
                    self.navigation = !self.navigation;
                    self.layout();
                    self.animate_view(Motion::Reflow);
                } else if self.displayed.is_some() {
                    self.info = !self.info;
                    self.layout();
                    self.redraw();
                    self.timer(REFINE, 90);
                    if self.info
                        && self.layout.panel.w == 0
                        && let Some(f) = &self.displayed
                    {
                        self.hint(format!(
                            "{} × {} px    {:.1} MiB",
                            f.src.w,
                            f.src.h,
                            f.bytes as f64 / 1048576.
                        ))
                    }
                }
            }
            Fit => self.place(Mode::Fit),
            One => self.place(Mode::One),
            Width => self.place(if self.reading { Mode::Fit } else { Mode::Width }),
            Plus | Minus => {
                if let Some(v) = self.view {
                    self.set_zoom(v.scale * if action == Plus { 1.25 } else { 0.8 })
                }
            }
            Rotate => {
                if self.displayed.is_some() {
                    self.start(self.target, (self.wanted_turns + 1) % 4)
                }
            }
            Refresh => self.reload(),
            Sharp => {
                self.sharp = !self.sharp;
                self.hint(if self.sharp {
                    tr("锐利像素", "Sharp pixels")
                } else {
                    tr("平滑缩放", "Smooth zoom")
                })
            }
            Hardware => {
                self.acceleration = !self.acceleration;
                self.failed_gpu = false;
                self.gpu = None;
                self.redraw();
            }
            Top | Bottom => {
                if self.reading {
                    if let Some(v) = &mut self.view {
                        v.jump(if action == Top { 0. } else { 1. });
                        self.animate_view(Motion::Jump)
                    }
                } else if !self.files.is_empty() {
                    self.pick(if action == Top {
                        0
                    } else {
                        self.files.len() - 1
                    })
                }
            }
            Up | Down => {
                if self.reading {
                    self.scroll_by(
                        self.layout.port.h as f64 * if action == Up { 0.85 } else { -0.85 },
                    )
                } else {
                    self.navigate(if action == Up { -1 } else { 1 })
                }
            }
            Copy => {
                if self.displayed.is_none() {
                    return;
                }
                if self.pending == Some(Kind::Open) {
                    self.hint(tr(
                        "请等待当前图片清晰后再复制",
                        "Wait for the image to finish loading",
                    ));
                    return;
                }
                self.stop(LOAD_HINT);
                self.load_hint = false;
                self.last_tile = None;
                self.pending = Some(Kind::Copy);
                self.workers.focus(Job::new(
                    self.files.path(self.current),
                    self.turns,
                    Kind::Copy,
                    Goal::Copy,
                ));
                self.hint(tr("正在复制原始像素…", "Copying full-size image…"))
            }
            Keys => {
                self.help = !self.help;
                self.redraw()
            }
        }
    }
    pub fn enabled(&self, act: Act) -> bool {
        match act {
            Act::Next => self.scanning || self.target + 1 < self.files.len(),
            Act::Prev => self.scanning || self.target > 0,
            Act::StripBack => self.layout.first > 0,
            Act::StripNext => self.layout.first + self.layout.slots < self.files.len(),
            Act::Film => !self.files.is_empty(),
            Act::Info | Act::Copy | Act::Rotate | Act::Fit | Act::One | Act::Width => {
                self.displayed.is_some()
            }
            _ => true,
        }
    }
    fn seek_map(&mut self, x: i32, y: i32) {
        let dpi = self.dpi;
        if let Some(v) = &mut self.view {
            let map = self.layout.miniature(dpi, v.src);
            if map.w < 1 || map.h < 1 {
                return;
            }
            let (nx, ny) = (
                ((x - map.x) as f64 / map.w as f64).clamp(0., 1.),
                ((y - map.y) as f64 / map.h as f64).clamp(0., 1.),
            );
            if v.mode == Mode::Fit {
                v.place(Mode::One)
            }
            v.x = v.port.center().0 as f64 - nx * v.src.w as f64 * v.scale;
            v.y = v.port.center().1 as f64 - ny * v.src.h as f64 * v.scale;
            v.pan(0., 0.);
            self.animate_view(Motion::Continuous);
        }
    }
    pub fn mouse_down(&mut self, x: i32, y: i32) {
        if self.settings.is_some() {
            self.settings_click(x, y, true);
            return;
        }
        self.wake();
        self.tooltip = false;
        self.stop(HOVER);
        if self.help {
            self.help = false;
            self.redraw();
            return;
        }
        if let Some(b) = self.layout.hit(x, y) {
            if self.enabled(b.action) {
                self.pressed = Some(b);
                self.redraw_part(b.rect)
            }
        } else if self.layout.port.has(x, y) && self.view.is_some() {
            self.drag = Some(Drag::Pan(x, y))
        } else if self
            .view
            .is_some_and(|v| self.layout.miniature(self.dpi, v.src).has(x, y))
        {
            self.drag = Some(Drag::Navigate);
            self.seek_map(x, y)
        }
    }
    pub fn finish_drag(&mut self) {
        if self.drag.take().is_some() {
            self.stop(REFINE);
            self.refine();
        }
    }
    pub fn mouse_up(&mut self, x: i32, y: i32) {
        if self.settings.is_some() {
            self.settings_click(x, y, false);
            return;
        }
        let pressed = self.pressed.take();
        self.finish_drag();
        if let Some(b) = pressed {
            self.redraw_part(b.rect);
            if b.rect.has(x, y) {
                self.act(b.action)
            }
        }
    }
    pub fn moved(&mut self, x: i32, y: i32) {
        if self.settings.is_some() {
            self.settings_move(Some((x, y)));
            return;
        }
        self.wake();
        if let Some(drag) = self.drag {
            match drag {
                Drag::Navigate => self.seek_map(x, y),
                Drag::Pan(px, py) => {
                    self.drag = Some(Drag::Pan(x, y));
                    if let Some(v) = &mut self.view {
                        let old = (v.x, v.y);
                        v.pan((x - px) as f64, (y - py) as f64);
                        if old != (v.x, v.y) {
                            self.animate_view(Motion::Continuous)
                        }
                    }
                }
            }
            return;
        }
        let btn = self.layout.hit(x, y);
        if self.hovered != btn {
            if let Some(b) = self.hovered {
                self.redraw_part(b.rect)
            }
            if let Some(b) = btn {
                self.redraw_part(b.rect)
            }
            self.hovered = btn;
            if self.tooltip {
                self.redraw()
            }
            self.tooltip = false;
            self.stop(HOVER);
            if btn.is_some() {
                self.timer(HOVER, 680)
            }
        }
    }
    pub fn leave(&mut self) {
        if self.settings.is_some() {
            self.settings_move(None);
            return;
        }
        self.tooltip = false;
        self.stop(HOVER);
        if self.hovered.take().is_some() {
            self.redraw()
        }
        self.timer(HIDE, 1200)
    }
    pub fn cursor(&self, x: i32, y: i32) -> windows_sys::core::PCWSTR {
        if self.settings.is_some() {
            return if self.card().hit(x, y).is_some() {
                IDC_HAND
            } else {
                IDC_ARROW
            };
        }
        if self
            .layout
            .hit(x, y)
            .is_some_and(|b| self.enabled(b.action))
        {
            return IDC_HAND;
        }
        if let Some(v) = self.view {
            if self.layout.miniature(self.dpi, v.src).has(x, y)
                || matches!(self.drag, Some(Drag::Navigate))
            {
                return IDC_HAND;
            }
            if v.port.has(x, y) && v.scale > v.fit() + 0.001 {
                return IDC_SIZEALL;
            }
        }
        IDC_ARROW
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_first_move_is_immediate_and_a_burst_only_refines_again_after_a_pause() {
        let t = Instant::now();
        let mut previous = None;
        assert!(refine_now(&mut previous, t));
        for i in 1..=30 {
            assert!(!refine_now(
                &mut previous,
                t + Duration::from_millis(10 * i)
            ));
        }
        assert!(refine_now(&mut previous, t + Duration::from_millis(400)));
    }
}
