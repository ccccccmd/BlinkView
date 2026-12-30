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
        let mut rendered = false;
        if let Some(ref mut g) = gpu
            && g.begin(self.size).is_ok()
        {
            self.draw(&mut Canvas {
                dc,
                gpu: Some(g),
                dirty: self.layout.win,
                symbols: &mut symbols,
                dpi: self.dpi,
            });
            rendered = g.finish()
        }
        if !rendered {
            if gpu.is_some() {
                gpu = None;
                self.failed_gpu = true;
                self.acceleration = false;
                self.hint(tr("已恢复普通绘制", "Using GDI"));
                self.trace("gpu_fallback")
            }
            self.draw(&mut Canvas {
                dc,
                gpu: None,
                dirty,
                symbols: &mut symbols,
                dpi: self.dpi,
            });
        }
        self.symbols = symbols;
        if printing {
            return;
        }
        self.gpu = gpu;
        if let Some(mark) = self.mark.take() {
            if self.metrics.active {
                unsafe {
                    GdiFlush();
                }
            }
            self.trace(mark);
            if self.need_scan && !self.files.is_empty() {
                self.need_scan = false;
                self.workers
                    .scan(self.files[0].clone(), self.selection.take());
            }
            if self.metrics.active {
                self.timer(SAVED, 3100)
            }
        }
    }
}
