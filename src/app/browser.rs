use super::*;
use crate::language::tr;
impl App {
    /// The single-file startup request already runs in parallel with window creation.
    pub fn initial(&mut self, files: Vec<PathBuf>) {
        if !files.is_empty() {
            self.opening = true;
            self.set_selection(files);
            self.pending = Some(Kind::Open);
            self.timer(LOAD_HINT, 180);
        }
        self.layout();
    }
    fn set_selection(&mut self, files: Vec<PathBuf>) {
        self.need_scan = true;
        self.scanning = true;
        self.explicit_selection = files.len() > 1;
        if self.explicit_selection {
            self.files = vec![files[0].clone()].into();
            self.selection = Some(files);
        } else {
            self.files = files.into();
            self.selection = None;
        }
    }
    pub(super) fn reload(&mut self) {
        if self.explicit_selection {
            // Keep F5 inside a selection, including files from multiple directories.
            self.cache.clear();
            self.thumbs.clear();
            self.cells = Default::default();
            self.start(self.current, self.turns);
        } else if !self.files.is_empty() {
            self.open(vec![self.files.path(self.current)])
        }
    }
    pub fn open(&mut self, files: Vec<PathBuf>) {
        if files.is_empty() {
            return;
        }
        self.workers.invalidate();
        self.opening = false;
        self.workers.cancel_album();
        self.cache.clear();
        self.thumbs.clear();
        self.cells = Default::default();
        self.scroll = None;
        self.flipped = false;
        self.displayed = None;
        self.fault = None;
        self.tile = None;
        self.remember(None);
        self.view = None;
        self.info = false;
        self.reading = false;
        self.opening_map = false;
        self.target = 0;
        self.current = 0;
        self.turns = 0;
        self.wanted_turns = 0;
        self.help = false;
        self.wheel_remainder = 0;
        self.queued = 0;
        self.toast = None;
        self.drag = None;
        self.pressed = None;
        self.set_selection(files);
        self.start(0, 0);
    }
    pub(super) fn start(&mut self, index: usize, turns: u8) {
        if index >= self.files.len() {
            return;
        }
        if self.changed {
            self.metrics.next()
        }
        self.zoom_queued = false;
        self.stop(REFINE);
        self.stop(IDLE);
        self.stop(TRIM);
        self.pending = Some(Kind::Open);
        self.target = index;
        self.wanted_turns = turns;
        self.last_tile = None;
        self.load_hint = false;
        self.toast = None;
        if turns == 0
            && let Some(f) = self.cache.take(index)
        {
            self.workers.invalidate();
            self.commit(Some(f), None, turns);
            return;
        }
        // On a cache miss the currently displayed frame becomes a neighbor.
        // Evict its oldest victim before allocating the next decode surface.
        if index != self.current
            && self.turns == 0
            && let Some(frame) = &self.displayed
        {
            self.cache.make_room(frame);
        }
        self.timer(LOAD_HINT, 180);
        let port = self.layout.port.size();
        let goal = if self.displayed.is_none() && turns == 0 {
            Goal::Open(port)
        } else {
            Goal::Fit(port)
        };
        let mut job = Job::new(self.files.path(index), turns, Kind::Open, goal);
        if index == self.current && turns == (self.turns + 1) % 4 {
            // Reuse an immutable fit buffer. The worker creates the new orientation
            // while the UI can still paint the old frame or cancel this request.
            job.rotate = self
                .displayed
                .as_ref()
                .filter(|f| !f.partial && f.area == f.src.bounds())
                .cloned();
        }
        self.workers.focus(job);
        if self.displayed.is_none() {
            self.layout();
            self.redraw()
        }
    }
    pub fn navigate(&mut self, delta: i32) {
        if self.files.is_empty() {
            return;
        }
        if self.scanning {
            let first = self.queued == 0;
            self.queued = self.queued.saturating_add(delta);
            // Most directory results arrive within a paint. Avoid showing
            // and erasing a message when the user presses Next immediately.
            if first && self.pending.is_none() {
                self.timer(LOAD_HINT, 180);
            }
            return;
        }
        let next =
            (self.target as i64 + delta as i64).clamp(0, self.files.len() as i64 - 1) as usize;
        if next == self.target {
            self.hint(if delta < 0 {
                tr("已经是第一张", "First image")
            } else {
                tr("已经是最后一张", "Last image")
            });
            return;
        }
        self.pick(next)
    }
    pub(super) fn pick(&mut self, i: usize) {
        if i >= self.files.len() {
            return;
        }
        if i == self.current && self.pending != Some(Kind::Open) && self.fault.is_none() {
            return;
        }
        self.direction = if i >= self.target { 1 } else { -1 };
        self.flipped = true;
        self.scroll = None;
        if i == self.current
            && self.displayed.as_ref().is_some_and(|p| !p.partial)
            && self.wanted_turns == self.turns
        {
            self.workers.invalidate();
            self.pending = None;
            self.target = i;
            self.load_hint = false;
            self.timer(IDLE, 200);
            self.layout();
            self.redraw();
            return;
        }
        self.start(i, 0)
    }
    fn commit(&mut self, next: Option<Frame>, err: Option<Failure>, turns: u8) {
        let partial = next.as_ref().is_some_and(|f| f.partial);
        let upgrade = self
            .displayed
            .as_ref()
            .is_some_and(|im| im.partial && next.as_ref().is_some_and(|f| im.src == f.src))
            && self.current == self.target
            && self.turns == turns;
        if let Some(prev) = self.displayed.take()
            && self.current != self.target
            && self.turns == 0
            && !prev.partial
            && let Ok(owned) = Arc::try_unwrap(prev)
        {
            self.cache.put(self.current, owned)
        }
        self.stop(LOAD_HINT);
        self.load_hint = false;
        self.current = self.target;
        self.turns = turns;
        self.displayed = next.map(Arc::new);
        self.fault = err;
        self.pending = if partial { Some(Kind::Open) } else { None };
        if !upgrade || self.fault.is_some() {
            self.view = None;
            self.last_motion = None;
            self.tile = None;
            self.remember(None);
            self.drag = None
        }
        self.changed = true;
        self.tools = true;
        self.layout();
        if let Some(f) = &self.displayed
            && self.view.is_none()
        {
            self.view = Some(View::new(self.layout.port, f.src, self.reading))
        }
        if !upgrade && !self.opening {
            let title = crate::shell::image_title(self.files.name(self.current));
            unsafe {
                SetWindowTextW(self.hwnd, title.as_ptr());
            }
        }
        self.mark = Some(if err.is_some() {
            "error"
        } else if partial {
            "preview"
        } else {
            "image"
        });
        self.trace(if partial {
            "preview_ready"
        } else {
            "pixels_ready"
        });
        self.timer(HIDE, 2300);
        if !partial {
            self.timer(REFINE, 115);
            self.timer(IDLE, 210);
            self.timer(TRIM, CACHE_IDLE_MS);
            if self.metrics.active {
                self.timer(STATS, 800);
            }
        }
        self.redraw()
    }
    pub fn accept(&mut self) {
        while let Some(a) = self.workers.next() {
            match a {
                Answer::Album { items, start, .. } => {
                    self.scanning = false;
                    self.files = items;
                    self.current = start;
                    self.target = start;
                    self.layout();
                    if self.film
                        || self.info
                        || self.help
                        || self.settings.is_some()
                        || self.toast.is_some()
                    {
                        self.redraw()
                    } else {
                        self.redraw_controls()
                    }
                    self.trace("directory");
                    let queued = mem::take(&mut self.queued);
                    if queued != 0 {
                        self.navigate(queued)
                    } else if self.film {
                        self.timer(IDLE, 80)
                    }
                }
                Answer::Loaded { job, frame, .. } => match job.kind {
                    Kind::Open => {
                        if !self.files.matches(self.target, &job.path) {
                            continue;
                        }
                        match frame {
                            Ok(pic) => self.commit(Some(pic), None, job.turns),
                            Err(fail) => self.commit(None, Some(fail), job.turns),
                        }
                    }
                    Kind::Tile => {
                        self.stop(LOAD_HINT);
                        self.load_hint = false;
                        self.pending = None;
                        if let Ok(frame) = frame {
                            if self
                                .displayed
                                .as_ref()
                                .is_some_and(|im| im.src == frame.src)
                            {
                                self.use_detail(frame);
                                self.mark = Some("detail");
                                if self.tile.is_some() {
                                    // An overlay updates only the picture. The minimap and
                                    // filmstrip still show the unchanged fitted frame.
                                    self.redraw_part(self.layout.port)
                                } else if self.film {
                                    self.redraw()
                                } else {
                                    self.redraw_view()
                                }
                            }
                        } else {
                            self.hint(tr(
                                "无法加载更清晰的细节，保留当前预览",
                                "Detail unavailable. Showing preview.",
                            ))
                        }
                        self.timer(IDLE, 160);
                    }
                    Kind::Copy => {
                        self.pending = None;
                        let ok =
                            frame.is_ok_and(|f| crate::shell::copy_image(self.hwnd, &f.bitmap));
                        self.hint(if ok {
                            tr("已复制当前图片", "Image copied")
                        } else {
                            tr(
                                "复制失败，图片过大或剪贴板正忙",
                                "Image too large or clipboard busy",
                            )
                        });
                        self.timer(REFINE, 90);
                        self.timer(IDLE, 200);
                    }
                    Kind::Thumb(index) => {
                        if self.film
                            && let Ok(f) = frame
                        {
                            self.thumbs.put(index, f);
                            self.redraw_part(self.layout.film)
                        }
                    }
                    Kind::Prefetch(index) => {
                        if let Ok(f) = frame
                            && self.current != index
                        {
                            self.cache.put(index, f);
                            self.trace("prefetch")
                        }
                    }
                },
            }
        }
    }
    pub(super) fn prefetch(&mut self) {
        if self.pending.is_some() || self.scanning || self.files.is_empty() {
            return;
        }
        let mut jobs = Vec::new();
        if self.film && self.layout.film.h > 0 {
            let first = self.layout.first;
            let to = (first + self.layout.slots).min(self.files.len());
            for i in first..to {
                if (i != self.current || self.displayed.is_none()) && self.thumbs.get(i).is_none() {
                    jobs.push(Job::new(
                        self.files.path(i),
                        0,
                        Kind::Thumb(i),
                        Goal::Thumb(Size::new(self.dp(84) as u32, self.dp(58) as u32)),
                    ));
                }
            }
        }
        if self.flipped
            && !self.reading
            && self.displayed.is_some()
            && self.view.is_some_and(|v| v.mode == Mode::Fit)
        {
            let next = (self.current as i64 + self.direction as i64) as usize;
            if next < self.files.len() && self.cache.get(next).is_none() {
                jobs.push(Job::new(
                    self.files.path(next),
                    0,
                    Kind::Prefetch(next),
                    Goal::Warm(self.layout.port.size()),
                ));
            }
        }
        self.workers.idle(jobs)
    }
    pub fn trim(&mut self, minimized: bool) {
        self.gpu = None;
        self.cells = Default::default();
        self.remember(None);
        self.cache.clear();
        if !self.film || minimized {
            self.thumbs.clear()
        }
        if minimized {
            self.symbols = Symbols::default();
            self.tile = None;
            self.last_tile = None;
        }
        if self.pending.is_none() {
            self.workers.trim();
        }
        self.trace("trim")
    }
}
