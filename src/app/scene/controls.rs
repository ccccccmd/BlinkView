//! Buttons and transient overlays shared by all viewing modes.
use super::*;
use crate::language::tr;
impl App {
    pub(super) fn button(&self, c: &mut Canvas, b: Button) {
        use Act::*;
        let r = b.rect;
        let dp = |i| self.dp(i);
        let a = b.action;
        let enabled = self.enabled(a);
        let hover = self.hovered == Some(b) && enabled;
        let pressed = self.pressed == Some(b) && enabled;
        if let Pick(i) = a {
            let current = self.current == i;
            let edge = if current {
                INK
            } else if hover {
                0xc2c8cf
            } else {
                0x292e36
            };
            c.round(r, dp(6), edge);
            let inner = r.inset(dp(2));
            c.round(inner, dp(4), BG);
            if let Some(f) = if current {
                self.displayed.as_deref()
            } else {
                self.thumbs
                    .get(&self.files[i])
                    .or_else(|| self.cache.get(&self.files[i]))
            } {
                c.image(fit_rect(f.bitmap.size, inner.inset(1)), &f.bitmap, false)
            } else {
                c.icon(inner, Icon::Image, 19, MUTED, BG)
            }
            return;
        }
        if a == Open && r == self.layout.empty {
            c.round(r, dp(8), if hover { 0x53bbfe } else { INK });
            c.words(r, tr("打开图片", "Open image"), 0x102238, 14, true, true);
            return;
        }
        let head = self.layout.head.has(r.x, r.y);
        let side = !b.dock && matches!(a, Prev | Next);
        if side && !enabled {
            return;
        }
        let square = matches!(a, Min | Max | Close);
        let active = match a {
            Fit => self.view.is_some_and(|v| v.mode == Mode::Fit),
            One => self.view.is_some_and(|v| v.mode == Mode::One),
            Width => self.reading,
            Info => self.info || self.reading && self.navigation,
            Film => self.film,
            _ => false,
        };
        let normal = if head {
            BAR
        } else if side {
            0x1a1e25
        } else if b.dock {
            DOCK
        } else {
            PANEL
        };
        let bg = if hover && a == Close {
            0xc42b1c
        } else if pressed {
            0x3e4e5a
        } else if hover {
            HOVER
        } else if active {
            0x223746
        } else {
            normal
        };
        let color = if !enabled {
            0x606b76
        } else if active {
            INK
        } else {
            TEXT
        };
        if b.dock && self.layout.port.w >= dp(450) && matches!(a, Minus | Fit | Full) {
            c.fill(
                Rect::new(r.x - dp(6), r.y + dp(10), 1, r.h - dp(20)),
                0x414850,
            )
        }
        if side {
            c.round(r, dp(10), bg)
        } else if square {
            c.fill(r, bg)
        } else if hover || active || pressed {
            let pad = if head { dp(6) } else { dp(1) };
            c.round(
                Rect::new(r.x + dp(1), r.y + pad, r.w - dp(2), r.h - pad * 2),
                dp(7),
                bg,
            )
        }
        if a == Percent {
            let k = self.view.map(|v| v.scale * 100.).unwrap_or_default();
            let val = if k < 100. && (k - k.round()).abs() >= 0.05 {
                format!("{k:.1}%")
            } else {
                format!("{k:.0}%")
            };
            let wide = r.w > dp(60);
            let label = Rect::new(r.x, r.y, r.w - if wide { dp(13) } else { 0 }, r.h);
            c.caption(label, &val, TEXT, 13, true, true);
            if wide {
                c.icon(
                    Rect::new(r.r() - dp(17), r.y, dp(12), r.h),
                    Icon::Down,
                    12,
                    MUTED,
                    bg,
                )
            }
            return;
        }
        let kind = match a {
            Open => Icon::Open,
            Info => Icon::Info,
            Film => Icon::Film,
            More => Icon::More,
            Min => Icon::Min,
            Max => {
                if self.max {
                    Icon::Restore
                } else {
                    Icon::Max
                }
            }
            Close | ExitPanel => Icon::Close,
            Prev | StripBack | Up => Icon::Prev,
            Next | StripNext | Down => Icon::Next,
            Minus => Icon::Minus,
            Plus => Icon::Plus,
            Fit => Icon::Fit,
            One => Icon::One,
            Width => Icon::Width,
            Rotate => Icon::Rotate,
            Full => {
                if self.full {
                    Icon::Unfull
                } else {
                    Icon::Full
                }
            }
            _ => return,
        };
        let isize = if square {
            17
        } else if side {
            22
        } else if a == ExitPanel {
            16
        } else {
            19
        };
        c.icon(r, kind, isize, color, bg)
    }
    pub(super) fn feedback(&self, c: &mut Canvas) {
        let dp = |i| self.dp(i);
        let p = self.layout.port;
        let label = if let Some(s) = &self.toast {
            Some(s.clone())
        } else if self.load_hint && self.pending == Some(Kind::Open) {
            Some(format!(
                "{}   {}",
                tr("正在打开", "Opening"),
                self.filename(self.target)
            ))
        } else if self.load_hint || self.displayed.as_ref().is_some_and(|p| p.partial) {
            Some(tr("正在加载细节…", "Loading detail…").to_owned())
        } else {
            None
        };
        if let Some(s) = label {
            let w = dp(s
                .chars()
                .map(|c| if c.is_ascii() { 8 } else { 14 })
                .sum::<i32>()
                + 40)
            .min(p.w - dp(24));
            let r = Rect::new(p.center().0 - w / 2, p.y + dp(18), w, dp(36));
            c.round(r, dp(8), 0x272e38);
            c.caption(r.inset(dp(5)), &s, TEXT, 13, false, true);
        } else if self.tooltip
            && let Some(button) = self.hovered
        {
            let txt = if button.action == Act::Info && self.reading {
                tr("长图导航  I", "Navigator  I").to_string()
            } else if let Act::Pick(i) = button.action {
                self.filename(i)
            } else {
                button.action.label().to_string()
            };
            let w = dp(txt
                .chars()
                .map(|c| if c.is_ascii() { 8 } else { 14 })
                .sum::<i32>()
                + 24)
            .min(self.size.w as i32 - dp(12));
            let x = (button.rect.center().0 - w / 2)
                .clamp(dp(4), (self.size.w as i32 - w - dp(4)).max(dp(4)));
            let y = if button.rect.y < dp(65) {
                button.rect.b() + dp(8)
            } else {
                button.rect.y - dp(40)
            };
            let rect = Rect::new(x, y, w, dp(31));
            c.round(rect, dp(6), 0x525965);
            c.round(rect.inset(1), dp(6), 0x262b33);
            c.words(rect.inset(dp(4)), &txt, TEXT, 12, false, true)
        }
    }
    pub(super) fn help_card(&self, c: &mut Canvas) {
        let dp = |i| self.dp(i);
        let w = dp(410).min(self.size.w as i32 - dp(18));
        let h = dp(446).min(self.size.h as i32 - dp(18));
        let r = Rect::new(
            (self.size.w as i32 - w) / 2,
            (self.size.h as i32 - h) / 2,
            w,
            h,
        );
        c.round(r, dp(16), 0x55606c);
        c.round(r.inset(1), dp(15), PANEL);
        let l = r.x + dp(24);
        let mut y = r.y + dp(13);
        let inner = w - dp(48);
        c.words(
            Rect::new(l, y, inner, dp(35)),
            tr("键盘与鼠标", "Shortcuts"),
            TEXT,
            18,
            true,
            false,
        );
        c.words(
            Rect::new(l + inner - dp(112), y, dp(112), dp(35)),
            concat!("BlinkView ", env!("CARGO_PKG_VERSION")),
            MUTED,
            12,
            false,
            true,
        );
        y += dp(42);
        let rows = [
            (tr("打开图片", "Open image"), "Ctrl + O"),
            (tr("上一张 / 下一张", "Previous / Next"), "←  /  →"),
            (
                tr("放大或缩小", "Zoom in / out"),
                if self.prefs.wheel_flips {
                    tr("Ctrl + 滚轮", "Ctrl + Wheel")
                } else {
                    tr("滚轮  /  +  −", "Wheel  /  +  −")
                },
            ),
            (
                tr("原始尺寸 / 适窗", "Actual size / Fit"),
                tr("双击  /  1  0", "Double-click  /  1  0"),
            ),
            (tr("胶片条 / 信息", "Filmstrip / Info"), "G  /  I"),
            (tr("适宽阅读", "Fit width"), "W"),
            (tr("按屏阅读", "Page up / down"), "PgUp  /  PgDn"),
            (tr("旋转 / 锐利像素", "Rotate / Sharp pixels"), "R  /  P"),
            (tr("复制图片", "Copy image"), "Ctrl + C"),
            (tr("语言 / 设置", "Language / Settings"), "Ctrl + L  /  S"),
            (tr("全屏 / 返回", "Full screen / Back"), "F  /  Esc"),
        ];
        let step = ((h - dp(96)) / rows.len() as i32).max(dp(13));
        for (name, key) in rows {
            c.fill(Rect::new(l, y, inner, 1), HAIR);
            c.words(
                Rect::new(l, y, inner / 2, step),
                name,
                TEXT,
                13,
                false,
                false,
            );
            c.words(
                Rect::new(l + inner / 2, y, inner / 2, step),
                key,
                INK,
                13,
                true,
                true,
            );
            y += step
        }
        c.words(
            Rect::new(l, r.b() - dp(37), inner, dp(25)),
            tr("按 Esc 或单击任意位置返回", "Press Esc or click to go back"),
            MUTED,
            12,
            false,
            true,
        )
    }
}
