use super::*;
use crate::language::tr;
impl App {
    pub fn paint(&mut self, dc: HDC, dirty: Rect, printing: bool) {
        if self.size.pixels() == 0 {
            return;
        }
        if !printing
            && self.gpu.is_none()
            && !self.failed_gpu
            && self.displayed.is_some()
            && self.acceleration
        {
            match Gpu::new(self.hwnd, self.size) {
                Ok(g) => self.gpu = Some(g),
                Err(_) => {
                    self.failed_gpu = true;
                    self.acceleration = false;
                    self.hint(tr(
                        "硬件加速不可用，已恢复普通绘制",
                        "Hardware acceleration unavailable. Using GDI.",
                    ));
                    self.trace("gpu_fallback")
                }
            }
        }
        let mut gpu = if printing { None } else { self.gpu.take() };
        let mut symbols = mem::take(&mut self.symbols);
        let mut film = mem::take(&mut self.cells);
        let mut rendered = false;
        if let Some(ref mut g) = gpu
            && g.begin(self.size).is_ok()
        {
            self.draw(
                &mut Canvas {
                    dc,
                    gpu: Some(g),
                    dirty: self.layout.win,
                    symbols: &mut symbols,
                    film: &mut film,
                    dpi: self.dpi,
                },
                true,
            );
            rendered = g.finish()
        }
        let mut photo_only = false;
        let mut drew_captions = false;
        if !rendered {
            if gpu.is_some() {
                gpu = None;
                self.failed_gpu = true;
                self.acceleration = false;
                self.hint(tr("已恢复普通绘制", "Using GDI"));
                self.trace("gpu_fallback")
            }
            let mut canvas = Canvas {
                dc,
                gpu: None,
                dirty,
                symbols: &mut symbols,
                film: &mut film,
                dpi: self.dpi,
            };
            // Put the first photo on screen before GDI initializes the font stack.
            // Print requests and long-running opens always get a complete scene.
            if self.opening
                && !printing
                && !self.load_hint
                && self.fault.is_none()
                && !self.help
                && self.settings.is_none()
                && !self.film
                && !self.info
                && self.toast.is_none()
            {
                photo_only = true;
                self.draw_photo(&mut canvas);
                if self.displayed.is_some() {
                    self.opening = false;
                    self.redraw_controls();
                }
            } else {
                if !printing {
                    self.opening = false;
                }
                // While the first tile decodes, paint the navigation and its
                // labels. If the tile arrives during this paint, the next pass
                // can use it directly instead of scaling the old preview first.
                let map_only = self.opening_map
                    && self.reading
                    && !printing
                    && self.pending == Some(Kind::Tile)
                    && !self.load_hint
                    && self.settings.is_none()
                    && !self.help
                    && self.layout.panel.w > 0;
                self.draw(&mut canvas, !map_only);
                if map_only {
                    self.redraw_part(self.layout.port);
                }
                drew_captions = self.metrics.active
                    && self.reading
                    && self.layout.panel.w > 0
                    && self.layout.panel.overlaps(dirty)
                    && self.settings.is_none()
                    && !self.help;
            }
        }
        self.symbols = symbols;
        self.cells = film;
        if printing {
            return;
        }
        self.gpu = gpu;
        self.opening_map = false;
        if rendered {
            self.opening = false;
        }
        if let Some(mark) = self.mark.take() {
            if self.metrics.active {
                unsafe {
                    GdiFlush();
                }
            }
            self.trace(mark);
            if self.need_scan && !self.files.is_empty() {
                self.need_scan = false;
                self.workers.scan(self.files.path(0), self.selection.take());
            }
            if self.metrics.active {
                self.timer(SAVED, 3100)
            }
        }
        if drew_captions {
            unsafe {
                GdiFlush();
            }
            self.trace("map_text");
        }
        if self.metrics.active
            && !photo_only
            && !self.metrics.controls_drawn
            && self.displayed.is_some()
        {
            unsafe {
                GdiFlush();
            }
            self.metrics.controls_drawn = true;
            self.trace("controls");
        }
    }
}
