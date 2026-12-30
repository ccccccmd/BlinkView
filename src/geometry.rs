//! All coordinates are physical pixels. A viewport never owns image buffers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    pub w: u32,
    pub h: u32,
}
impl Size {
    pub const fn new(w: u32, h: u32) -> Self {
        Self { w, h }
    }
    pub fn pixels(self) -> u64 {
        self.w as u64 * self.h as u64
    }
    pub fn bounds(self) -> Area {
        Area {
            x: 0,
            y: 0,
            w: self.w,
            h: self.h,
        }
    }
    pub fn flipped(self) -> Self {
        Self::new(self.h, self.w)
    }
    pub fn fit_scale(self, dst: Self) -> f64 {
        (dst.w as f64 / self.w as f64)
            .min(dst.h as f64 / self.h as f64)
            .min(1.)
    }
    pub fn fit(self, dst: Self) -> Self {
        self.scaled(self.fit_scale(dst))
    }
    pub fn scaled(self, k: f64) -> Self {
        Self::new(
            ((self.w as f64 * k).round() as u32).max(1),
            ((self.h as f64 * k).round() as u32).max(1),
        )
    }
    pub fn limited(self, max: u64) -> Self {
        if self.pixels() <= max {
            return self;
        }
        let a = (max as f64 / self.pixels() as f64).sqrt();
        Self::new(
            ((self.w as f64 * a) as u32).max(1),
            ((self.h as f64 * a) as u32).max(1),
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}
impl Area {
    pub fn size(self) -> Size {
        Size::new(self.w, self.h)
    }
    pub fn right(self) -> u32 {
        self.x + self.w
    }
    pub fn bottom(self) -> u32 {
        self.y + self.h
    }
    pub fn contains(self, b: Self) -> bool {
        self.x <= b.x && self.y <= b.y && self.right() >= b.right() && self.bottom() >= b.bottom()
    }
    pub fn surround(self, margin: u32, limit: Size) -> Self {
        let x = self.x.saturating_sub(margin);
        let y = self.y.saturating_sub(margin);
        Self {
            x,
            y,
            w: (self.right() + margin).min(limit.w) - x,
            h: (self.bottom() + margin).min(limit.h) - y,
        }
    }
}

// Mirror horizontally before quarter turns. Works on both complete frames and tiles.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Orient {
    pub mirror: bool,
    pub turns: u8,
}
impl Orient {
    pub fn new(tag: u16, rot: u8) -> Self {
        let (mirror, r) = match tag {
            2 => (true, 0),
            3 => (false, 2),
            4 => (true, 2),
            5 => (true, 3),
            6 => (false, 1),
            7 => (true, 1),
            8 => (false, 3),
            _ => (false, 0),
        };
        Self {
            mirror,
            turns: (r + rot) % 4,
        }
    }
    pub fn size(self, s: Size) -> Size {
        if self.turns % 2 == 1 { s.flipped() } else { s }
    }
    pub fn inverse(self) -> Self {
        if self.mirror {
            self
        } else {
            Self {
                turns: (4 - self.turns) % 4,
                ..self
            }
        }
    }
    pub fn area(self, mut r: Area, mut s: Size) -> Area {
        if self.mirror {
            r.x = s.w - r.right();
        }
        for _ in 0..self.turns {
            r = Area {
                x: s.h - r.bottom(),
                y: r.x,
                w: r.h,
                h: r.w,
            };
            s = s.flipped();
        }
        r
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn r(self) -> i32 {
        self.x + self.w
    }
    pub fn b(self) -> i32 {
        self.y + self.h
    }
    pub fn inset(self, d: i32) -> Self {
        Self::new(self.x + d, self.y + d, self.w - 2 * d, self.h - 2 * d)
    }
    pub fn has(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.r() && y >= self.y && y < self.b()
    }
    pub fn size(self) -> Size {
        Size::new(self.w.max(1) as u32, self.h.max(1) as u32)
    }
    pub fn center(self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
    pub fn overlaps(self, b: Self) -> bool {
        self.x < b.r() && self.r() > b.x && self.y < b.b() && self.b() > b.y
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Fit,
    One,
    Width,
    Free,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct View {
    pub port: Rect,
    pub src: Size,
    pub mode: Mode,
    pub scale: f64,
    pub x: f64,
    pub y: f64,
    pub reading: bool,
}
impl View {
    pub fn new(port: Rect, src: Size, reading: bool) -> Self {
        let mut v = Self {
            port,
            src,
            ..Self::default()
        };
        v.place(if reading { Mode::Width } else { Mode::Fit });
        v
    }
    pub fn fit(&self) -> f64 {
        (self.port.w.max(1) as f64 / self.src.w.max(1) as f64)
            .min(self.port.h.max(1) as f64 / self.src.h.max(1) as f64)
            .min(1.)
    }
    pub fn place(&mut self, mode: Mode) {
        self.mode = mode;
        self.reading = mode == Mode::Width;
        self.scale = match mode {
            Mode::Fit => self.fit(),
            Mode::Width => self.port.w.max(1) as f64 / self.src.w.max(1) as f64,
            Mode::One => 1.,
            Mode::Free => self.scale,
        };
        self.x = self.port.x as f64 + (self.port.w as f64 - self.width()) * 0.5;
        self.y = if self.reading {
            self.port.y as f64
        } else {
            self.port.y as f64 + (self.port.h as f64 - self.height()) * 0.5
        };
        self.clamp();
    }
    fn width(&self) -> f64 {
        self.src.w as f64 * self.scale
    }
    fn height(&self) -> f64 {
        self.src.h as f64 * self.scale
    }
    fn clamp(&mut self) {
        let limit = |p: f64, start: i32, total: i32, scaled: f64| {
            let d = total as f64 - scaled;
            if d >= 0. {
                start as f64 + d * 0.5
            } else {
                p.clamp(start as f64 + d, start as f64)
            }
        };
        self.x = limit(self.x, self.port.x, self.port.w, self.width());
        self.y = limit(self.y, self.port.y, self.port.h, self.height());
    }
    pub fn resize(&mut self, p: Rect) {
        if p == self.port {
            return;
        }
        let old = self.port;
        self.port = p;
        if self.mode == Mode::Fit {
            self.place(Mode::Fit);
            return;
        }
        if self.mode == Mode::Width {
            // Preserve the reading position. At the end the last row is the
            // anchor, especially when hiding the minimap widens the document.
            let at_end = self.height() > old.h as f64
                && (self.y + self.height() - old.b() as f64).abs() < 0.5;
            let top = ((old.y as f64 - self.y) / self.scale).max(0.);
            self.place(Mode::Width);
            if at_end {
                self.jump(1.);
                return;
            }
            self.y = p.y as f64 - top * self.scale;
        } else {
            self.x += (p.center().0 - old.center().0) as f64;
            self.y += (p.center().1 - old.center().1) as f64;
        }
        self.clamp();
    }
    pub fn zoom(&mut self, target: f64, anchor: (i32, i32)) {
        let k = target.clamp(self.fit().min(0.04), 32.);
        let ratio = k / self.scale;
        self.x = anchor.0 as f64 + (self.x - anchor.0 as f64) * ratio;
        self.y = anchor.1 as f64 + (self.y - anchor.1 as f64) * ratio;
        self.scale = k;
        self.mode = if (k - 1.).abs() < 0.00001 {
            Mode::One
        } else {
            Mode::Free
        };
        self.clamp();
    }
    pub fn pan(&mut self, x: f64, y: f64) {
        self.x += x;
        self.y += y;
        self.clamp()
    }
    pub fn jump(&mut self, ratio: f64) {
        self.y =
            self.port.y as f64 - ratio.clamp(0., 1.) * (self.height() - self.port.h as f64).max(0.);
        self.clamp()
    }
    pub fn progress(&self) -> f64 {
        ((self.port.y as f64 - self.y) / (self.height() - self.port.h as f64).max(1.)).clamp(0., 1.)
    }
    pub fn project(&self, r: Area) -> Rect {
        let left = (self.x + r.x as f64 * self.scale).round() as i32;
        let top = (self.y + r.y as f64 * self.scale).round() as i32;
        Rect::new(
            left,
            top,
            ((r.w as f64 * self.scale).round() as i32).max(1),
            ((r.h as f64 * self.scale).round() as i32).max(1),
        )
    }
    pub fn visible(&self) -> Area {
        let range = |a: i32, b: i32, pos: f64, lim: u32| {
            let start =
                (((a as f64 - pos) / self.scale).floor().max(0.) as u32).min(lim.saturating_sub(1));
            let end = (((b as f64 - pos) / self.scale).ceil().max(0.) as u32)
                .min(lim)
                .max(start + 1);
            (start, end - start)
        };
        let (x, w) = range(self.port.x, self.port.r(), self.x, self.src.w);
        let (y, h) = range(self.port.y, self.port.b(), self.y, self.src.h);
        Area { x, y, w, h }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exif_roundtrip() {
        let s = Size::new(67, 41);
        let r = Area {
            x: 11,
            y: 3,
            w: 19,
            h: 31,
        };
        for tag in 1..=8 {
            for rot in 0..4 {
                let t = Orient::new(tag, rot);
                let out = t.area(r, s);
                assert!(t.size(s).bounds().contains(out));
                assert_eq!(t.inverse().area(out, t.size(s)), r);
            }
        }
    }
    #[test]
    fn anchored_zoom() {
        let mut v = View::new(Rect::new(4, 50, 1000, 800), Size::new(3000, 2400), false);
        let x = (390. - v.x) / v.scale;
        let y = (329. - v.y) / v.scale;
        v.zoom(1., (390, 329));
        assert!(((390. - v.x) / v.scale - x).abs() < 1e-6);
        assert!(((329. - v.y) / v.scale - y).abs() < 1e-6);
        assert_eq!(v.visible().size(), Size::new(1000, 800));
    }
    #[test]
    fn width_resize_retains_top_row_and_one_is_physical() {
        for dpi in [96, 120, 144, 192] {
            let p = Rect::new(0, 46 * dpi / 96, 880 * dpi / 96, 590 * dpi / 96);
            let mut v = View::new(p, Size::new(1280, 16000), true);
            v.jump(0.5);
            let top = (v.port.y as f64 - v.y) / v.scale;
            v.resize(Rect {
                w: p.w + 202 * dpi / 96,
                ..p
            });
            assert!(((v.port.y as f64 - v.y) / v.scale - top).abs() < 0.01);
            v.place(Mode::One);
            let pixel = Area {
                x: 300,
                y: 400,
                w: 1,
                h: 1,
            };
            assert_eq!(v.project(pixel).size(), Size::new(1, 1));
            v.resize(p);
            assert_eq!(v.scale, 1.);
        }
    }
    #[test]
    fn reader_at_end_stays_at_end_across_resize() {
        let narrow = Rect::new(0, 58, 1322, 839);
        let wide = Rect::new(0, 58, 1575, 839);
        let mut v = View::new(narrow, Size::new(560, 5600), true);
        v.jump(1.);
        for port in [wide, Rect::new(0, 0, 1920, 1080), narrow] {
            v.resize(port);
            assert_eq!(v.visible().bottom(), v.src.h);
            assert!((v.progress() - 1.).abs() < 1e-8);
        }
    }
    #[test]
    fn reader_bounds() {
        let mut v = View::new(Rect::new(0, 30, 1024, 640), Size::new(1280, 16000), true);
        assert_eq!(v.visible().y, 0);
        v.pan(0., -640.);
        v.resize(Rect::new(0, 40, 512, 380));
        assert_eq!(v.visible().y, 800);
        v.jump(1.);
        assert_eq!(v.visible().bottom(), 16000);
        v.pan(0., -99999.);
        assert_eq!(v.progress(), 1.);
        v.jump(0.);
        assert_eq!(v.visible().y, 0);
    }
    #[test]
    fn small_image_is_never_upscaled_by_fit() {
        let v = View::new(Rect::new(0, 44, 1440, 900), Size::new(101, 51), false);
        assert_eq!(v.scale, 1.);
        assert_eq!(v.visible(), v.src.bounds());
    }
}
