//! Stateless drawing over the active photograph and the last committed UI state.
use crate::language::tr;
mod controls;
mod panel;
use super::*;
use crate::{
    geometry::Area,
    paint::{Color, Icon},
};
const BG: Color = 0x0c0f13;
const BAR: Color = 0x191d23;
const PANEL: Color = 0x1a1e24;
const DOCK: Color = 0x191e25;
const HAIR: Color = 0x353b44;
const HOVER: Color = 0x303842;
const TEXT: Color = 0xf3f6fb;
const MUTED: Color = 0xb3c0cc;
const INK: Color = 0x78c9ff;
fn short_size(n: u64) -> String {
    if n >= 1048576 {
        format!("{:.2} MB", n as f64 / 1048576.)
    } else if n >= 1024 {
        format!("{:.0} KB", n as f64 / 1024.)
    } else {
        format!("{n} B")
    }
}
fn fit_rect(s: Size, r: Rect) -> Rect {
    let k = (r.w as f64 / s.w.max(1) as f64).min(r.h as f64 / s.h.max(1) as f64);
    let d = s.scaled(k);
    Rect::new(
        r.x + (r.w - d.w as i32) / 2,
        r.y + (r.h - d.h as i32) / 2,
        d.w as i32,
        d.h as i32,
    )
}
fn map_rect(s: Size, a: Area, r: Rect) -> Rect {
    let dx = r.w as f64 / s.w as f64;
    let dy = r.h as f64 / s.h as f64;
    Rect::new(
        r.x + (a.x as f64 * dx).round() as i32,
        r.y + (a.y as f64 * dy).round() as i32,
        ((a.w as f64 * dx).round() as i32).max(2),
        ((a.h as f64 * dy).round() as i32).max(2),
    )
}
impl App {
    pub(super) fn draw_photo(&self, c: &mut Canvas) {
        c.fill(self.layout.head, BAR);
        self.image_scene(c);
    }
    pub(super) fn redraw_controls(&self) {
        self.redraw_part(self.layout.head);
        self.redraw_part(self.layout.dock);
        for b in &self.layout.buttons {
            if !b.dock && matches!(b.action, Act::Prev | Act::Next) {
                self.redraw_part(b.rect);
            }
        }
    }
    pub(super) fn draw(&self, c: &mut Canvas, photo: bool) {
        if let Some(panel) = &self.settings {
            let inner = self.panel_interior();
            let dirty = c.dirty;
            if inner.has(dirty.x, dirty.y) && inner.has(dirty.r() - 1, dirty.b() - 1) {
                // Pointer and keyboard feedback need no resampling of the photo underneath.
                self.settings_card(c, panel);
                return;
            }
        }
        let l = &self.layout;
        if photo && l.port.overlaps(c.dirty) {
            self.image_scene(c)
        }
        if l.head.overlaps(c.dirty) {
            self.title(c)
        }
        if l.film.h != 0 && l.film.overlaps(c.dirty) {
            c.fill(l.film, PANEL);
            c.fill(Rect::new(0, l.film.y, l.film.w, 1), HAIR)
        }
        if l.panel.w != 0 && l.panel.overlaps(c.dirty) {
            self.side(c)
        }
        if l.dock.w > 0 {
            c.round(l.dock, self.dp(14), 0x424850);
            c.round(l.dock.inset(1), self.dp(13), DOCK);
        }
        for b in &l.buttons {
            if b.rect.overlaps(c.dirty) {
                self.button(c, *b)
            }
        }
        self.feedback(c);
        if self.help {
            self.help_card(c)
        }
        if let Some(panel) = &self.settings {
            self.settings_card(c, panel);
        }
    }
    fn image_scene(&self, c: &mut Canvas) {
        let p = self.layout.port;
        c.clip(p);
        if let (Some(v), Some(f)) = (&self.view, &self.displayed) {
            let dest = v.project(f.area);
            let top = dest.y.max(p.y);
            let bottom = dest.b().min(p.b());
            if dest.y > p.y {
                c.fill(Rect::new(p.x, p.y, p.w, dest.y - p.y), BG)
            }
            if dest.b() < p.b() {
                c.fill(Rect::new(p.x, dest.b(), p.w, p.b() - dest.b()), BG)
            }
            if dest.x > p.x {
                c.fill(Rect::new(p.x, top, dest.x - p.x, bottom - top), BG)
            }
            if dest.r() < p.r() {
                c.fill(Rect::new(dest.r(), top, p.r() - dest.r(), bottom - top), BG)
            }
            let tile = self.tile.as_ref().filter(|t| {
                t.src == f.src && v.scale > f.scale() + 0.001 && t.area.size().pixels() > 0
            });
            let crisp = self.sharp && v.scale > 1.;
            if !tile.is_some_and(|t| t.area.contains(v.visible())) {
                c.image(dest, &f.bitmap, crisp)
            }
            if let Some(t) = tile {
                c.image(v.project(t.area), &t.bitmap, crisp)
            }
            if self.reading {
                let bar = self.dp(4);
                let proportion = v.visible().h as f64 / v.src.h as f64;
                let height = (p.h as f64 * proportion).round().max(self.dp(14) as f64) as i32;
                c.round(
                    Rect::new(
                        p.r() - bar - 2,
                        p.y + ((p.h - height) as f64 * v.progress()) as i32,
                        bar,
                        height,
                    ),
                    bar / 2,
                    0x8ec2bb,
                );
            }
        } else {
            c.fill(p, BG);
            if self.pending.is_none() {
                let (cx, cy) = p.center();
                let fail = self.fault.is_some();
                let icon = if fail { Icon::Broken } else { Icon::Brand };
                c.icon(
                    Rect::new(
                        cx - self.dp(36),
                        cy - self.dp(103),
                        self.dp(72),
                        self.dp(72),
                    ),
                    icon,
                    64,
                    if fail { 0xffae79 } else { TEXT },
                    BG,
                );
                c.words(
                    Rect::new(p.x, cy - self.dp(28), p.w, self.dp(31)),
                    if fail {
                        tr("无法显示这张图片", "Cannot display image")
                    } else {
                        "BlinkView"
                    },
                    TEXT,
                    22,
                    true,
                    true,
                );
                let line = self.fault.map(Failure::message).unwrap_or(tr(
                    "将图片拖到这里，或按 Ctrl + O 打开",
                    "Drop an image here or press Ctrl + O",
                ));
                c.words(
                    Rect::new(p.x, cy + self.dp(6), p.w, self.dp(25)),
                    line,
                    MUTED,
                    14,
                    false,
                    true,
                );
            }
        }
        c.unclip()
    }
    fn title(&self, c: &mut Canvas) {
        let head = self.layout.head;
        let dp = |i| self.dp(i);
        if head.h == 0 {
            return;
        }
        c.fill(head, BAR);
        c.fill(Rect::new(0, head.b() - 1, head.w, 1), 0x2a2f36);
        c.icon(
            Rect::new(dp(12), 0, dp(28), head.h),
            Icon::Brand,
            24,
            TEXT,
            BAR,
        );
        let name = if self.files.is_empty() {
            "BlinkView".to_string()
        } else {
            self.filename(self.current)
        };
        let n = self.layout.name;
        c.caption(n, &name, TEXT, 13, false, false);
        if self.layout.counter.w > 0 && !self.scanning {
            let estimated = name
                .chars()
                .map(|c| if c.is_ascii() { 8 } else { 14 })
                .sum::<i32>();
            let left = n.x + dp(estimated + 18).min(n.w + dp(4));
            c.fill(Rect::new(left, dp(16), 1, head.h - dp(32)), HAIR);
            let status = format!("{:02}   /   {:02}", self.current + 1, self.files.len());
            c.caption(
                Rect::new(left + dp(15), 0, dp(115), head.h),
                &status,
                MUTED,
                12,
                false,
                false,
            );
        }
    }
    fn side(&self, c: &mut Canvas) {
        let dp = |i| self.dp(i);
        let r = self.layout.panel;
        let Some(f) = &self.displayed else { return };
        let Some(v) = &self.view else { return };
        c.fill(r, PANEL);
        c.fill(Rect::new(r.x, r.y, 1, r.h), HAIR);
        let line = |off, hh| Rect::new(r.x + dp(16), r.y + off, r.w - dp(32), hh);
        c.caption(
            line(dp(6), dp(36)),
            if self.reading {
                tr("长图导航", "Navigator")
            } else {
                tr("图片信息", "Image info")
            },
            TEXT,
            14,
            true,
            false,
        );
        let mini = self.layout.miniature(self.dpi, f.src);
        if f.bitmap.encoded() {
            c.cell(mini, &f.bitmap);
        } else {
            c.image(mini, &f.bitmap, false);
        }
        let marker = map_rect(f.src, v.visible(), mini);
        if marker != mini || self.reading {
            c.outline(marker, dp(2), if self.reading { 0x69eec0 } else { INK })
        }
        if self.reading {
            let center = r.center().0;
            if r.h > dp(190) {
                c.caption(
                    Rect::new(center - dp(34), r.b() - dp(46), dp(68), dp(32)),
                    &format!("{:.0}%", v.progress() * 100.),
                    0x91e1c9,
                    13,
                    true,
                    true,
                );
            }
            c.caption(
                Rect::new(r.x, r.b() - dp(73), r.w, dp(24)),
                tr("拖动选框定位", "Drag to navigate"),
                MUTED,
                12,
                false,
                true,
            );
        } else {
            let mut y = mini.b() - r.y + dp(18);
            c.fill(line(y, 1), HAIR);
            y += dp(12);
            c.words(
                line(y, dp(31)),
                &self.filename(self.current),
                TEXT,
                14,
                true,
                false,
            );
            y += dp(34);
            let kind = self
                .files
                .name(self.current)
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_uppercase();
            for (k, val) in [
                (tr("格式", "Format"), kind),
                (tr("尺寸", "Size"), format!("{} × {} px", f.src.w, f.src.h)),
                (tr("大小", "File size"), short_size(f.bytes)),
                (
                    tr("像素", "Pixels"),
                    format!("{:.2} MP", f.src.pixels() as f64 / 1e6),
                ),
                (tr("缩放", "Zoom"), format!("{:.1}%", v.scale * 100.)),
                (
                    tr("旋转", "Rotation"),
                    format!("{}°", self.turns as u32 * 90),
                ),
            ] {
                if y + dp(30) > r.h {
                    break;
                }
                let row = line(y, dp(29));
                c.words(row, k, MUTED, 13, false, false);
                c.words(
                    Rect::new(row.x + dp(65), row.y, row.w - dp(65), row.h),
                    &val,
                    TEXT,
                    13,
                    false,
                    false,
                );
                y += dp(30);
            }
        }
    }
}
