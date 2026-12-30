use crate::geometry::{Rect, Size};
use crate::language::tr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Open,
    Film,
    Info,
    More,
    Min,
    Max,
    Close,
    Prev,
    Next,
    Minus,
    Percent,
    Plus,
    Fit,
    One,
    Width,
    Rotate,
    Full,
    Up,
    Down,
    Top,
    Bottom,
    StripBack,
    StripNext,
    Pick(usize),
    Copy,
    Refresh,
    Keys,
    Sharp,
    Hardware,
    ExitPanel,
    ShowFile,
}
impl Act {
    pub fn label(self) -> &'static str {
        use Act::*;
        match self {
            Open => tr("打开图片  Ctrl+O", "Open image  Ctrl+O"),
            Film => tr("胶片条  G", "Filmstrip  G"),
            Info => tr("图片信息  I", "Image info  I"),
            More => tr("更多操作", "More"),
            Min => tr("最小化", "Minimize"),
            Max => tr("最大化 / 还原", "Maximize / Restore"),
            Close => tr("关闭", "Close"),
            Prev => tr("上一张  ←", "Previous  ←"),
            Next => tr("下一张  →", "Next  →"),
            Minus => tr("缩小  −", "Zoom out  −"),
            Plus => tr("放大  +", "Zoom in  +"),
            Percent => tr("缩放比例", "Zoom level"),
            Fit => tr("适应窗口  0", "Fit window  0"),
            One => tr("原始尺寸  1", "Actual size  1"),
            Width => tr("适宽阅读  W", "Fit width  W"),
            Rotate => tr("向右旋转  R", "Rotate right  R"),
            Full => tr("切换全屏  F", "Full screen  F"),
            Up => tr("上一屏", "Page up"),
            Down => tr("下一屏", "Page down"),
            Top => tr("回到顶部", "Go to top"),
            Bottom => tr("跳到底部", "Go to bottom"),
            StripBack => tr("前一组", "Previous group"),
            StripNext => tr("后一组", "Next group"),
            Pick(_) => "",
            Copy => tr("复制图片", "Copy image"),
            Refresh => tr("重新加载", "Reload"),
            Keys => tr("操作指南", "Shortcuts"),
            Sharp => tr("锐利像素", "Sharp pixels"),
            Hardware => tr("硬件加速", "Hardware acceleration"),
            ExitPanel => tr("收起侧栏", "Hide sidebar"),
            ShowFile => tr("在资源管理器中显示", "Show in File Explorer"),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Button {
    pub action: Act,
    pub rect: Rect,
    pub dock: bool,
}
#[derive(Default)]
pub struct Layout {
    pub win: Rect,
    pub head: Rect,
    pub port: Rect,
    pub dock: Rect,
    pub film: Rect,
    pub panel: Rect,
    pub buttons: Vec<Button>,
    pub first: usize,
    pub slots: usize,
    pub reader: bool,
    pub end: bool,
    pub counter: Rect,
    pub name: Rect,
    pub empty: Rect,
}
#[derive(Default)]
pub struct LayoutState {
    pub full: bool,
    pub film: bool,
    pub info: bool,
    pub reader: bool,
    pub navigation: bool,
    pub tools: bool,
    pub end: bool,
    pub current: usize,
    pub total: usize,
    pub scroll: Option<usize>,
    pub has_image: bool,
}

pub fn dip(dpi: u32, v: i32) -> i32 {
    (dpi as i32 * v + 48) / 96
}
impl Layout {
    pub fn header(dpi: u32) -> i32 {
        dip(dpi, 46)
    }
    pub fn build(size: Size, dpi: u32, state: LayoutState) -> Self {
        let LayoutState {
            full,
            film,
            info,
            reader,
            navigation,
            tools,
            end,
            current,
            total,
            scroll,
            has_image,
        } = state;
        let dp = |v| dip(dpi, v);
        let w = size.w.max(1) as i32;
        let h = size.h.max(1) as i32;
        let mut l = Self {
            win: Rect::new(0, 0, w, h),
            reader,
            end,
            ..Default::default()
        };
        let header = if full { 0 } else { Self::header(dpi) };
        if header > 0 {
            l.head = Rect::new(0, 0, w, header);
            let mut x = w;
            let mut right = |act: Act, ww: i32| {
                x -= dp(ww);
                l.buttons.push(Button {
                    action: act,
                    rect: Rect::new(x, 0, dp(ww), header),
                    dock: false,
                });
            };
            right(Act::Close, 46);
            right(Act::Max, 46);
            right(Act::Min, 46);
            right(Act::More, 44);
            if w >= dp(574) {
                right(Act::Info, 38)
            }
            if w >= dp(610) {
                right(Act::Film, 38)
            }
            right(Act::Open, 38);
            let from = dp(50);
            let counter = if total > 0 && w >= dp(690) {
                dp(125)
            } else {
                0
            };
            let name_w = (x - from - counter - dp(12)).clamp(dp(36), dp(386));
            l.name = Rect::new(from, 0, name_w, header);
            if counter > 0 {
                l.counter = Rect::new(l.name.r() + dp(5), 0, counter, header)
            }
        }
        let strip_h = if total > 0 && film && h >= dp(330) {
            dp(88)
        } else {
            0
        };
        let sidebar = if (info || reader && navigation) && has_image && w >= dp(765) {
            dp(if reader { 202 } else { 244 })
        } else {
            0
        };
        let port = Rect::new(
            0,
            header,
            (w - sidebar).max(1),
            (h - header - strip_h).max(1),
        );
        l.port = port;
        if sidebar > 0 {
            l.panel = Rect::new(w - sidebar, header, sidebar, port.h);
            l.buttons.push(Button {
                action: Act::ExitPanel,
                rect: Rect::new(w - dp(42), header + dp(7), dp(32), dp(32)),
                dock: false,
            });
            if reader && port.h > dp(190) {
                let x = w - sidebar / 2;
                for (act, y) in [(Act::Up, -1), (Act::Down, 1)] {
                    l.buttons.push(Button {
                        action: act,
                        rect: Rect::new(x + dp(y * 53) - dp(16), port.b() - dp(46), dp(32), dp(32)),
                        dock: false,
                    });
                }
            }
        }
        if strip_h > 0 {
            l.film = Rect::new(0, h - strip_h, w, strip_h);
            let slot_w = dp(92);
            let gap = dp(8);
            let slots = (((w - dp(105)) / slot_w).max(1) as usize).min(total);
            let first = scroll
                .unwrap_or(current.saturating_sub(slots / 2))
                .min(total - slots);
            l.first = first;
            l.slots = slots;
            let start = (w - slot_w * slots as i32) / 2;
            for j in 0..slots {
                let r = Rect::new(
                    start + j as i32 * slot_w + gap / 2,
                    h - strip_h / 2 - dp(29),
                    slot_w - gap,
                    dp(58),
                );
                l.buttons.push(Button {
                    action: Act::Pick(first + j),
                    rect: r,
                    dock: false,
                });
            }
            for (act, x) in [
                (Act::StripBack, start - dp(45)),
                (Act::StripNext, w - start + dp(5)),
            ] {
                l.buttons.push(Button {
                    action: act,
                    rect: Rect::new(x, h - strip_h / 2 - dp(20), dp(40), dp(40)),
                    dock: false,
                });
            }
        }
        if !has_image {
            l.empty = Rect::new(
                port.w / 2 - dp(78),
                port.center().1 + dp(40),
                dp(156),
                dp(42),
            );
            l.buttons.push(Button {
                action: Act::Open,
                rect: l.empty,
                dock: false,
            });
        }
        if has_image && tools && port.h >= dp(155) {
            let wide = port.w >= dp(570);
            let narrow = port.w < dp(450);
            let unit = if narrow { 31 } else { 37 };
            let mut actions = vec![
                (Act::Prev, unit),
                (Act::Next, unit),
                (Act::Minus, unit),
                (Act::Percent, if narrow { 57 } else { 72 }),
                (Act::Plus, unit),
                (Act::Fit, unit),
            ];
            if wide {
                actions.push((Act::One, unit))
            }
            if !narrow {
                actions.push((Act::Width, unit));
                actions.push((Act::Rotate, unit))
            }
            actions.push((Act::Full, unit));
            let gap = |a: Act| {
                if matches!(a, Act::Minus | Act::Fit | Act::Full) && !narrow {
                    dp(12)
                } else {
                    0
                }
            };
            let len = actions.iter().map(|&(a, v)| dp(v) + gap(a)).sum::<i32>() + dp(18);
            let y = if end && reader {
                port.y + dp(12)
            } else {
                port.b() - dp(74)
            };
            let mut x = port.x + (port.w - len) / 2;
            l.dock = Rect::new(x, y, len, dp(52));
            x += dp(9);
            for (action, ww) in actions {
                x += gap(action);
                l.buttons.push(Button {
                    action,
                    rect: Rect::new(x, y + dp(8), dp(ww), dp(36)),
                    dock: true,
                });
                x += dp(ww)
            }
            if total > 1 && !reader && port.w > dp(540) && port.h >= dp(285) {
                for (action, x) in [(Act::Prev, port.x + dp(18)), (Act::Next, port.r() - dp(56))] {
                    l.buttons.push(Button {
                        action,
                        rect: Rect::new(x, port.center().1 - dp(25), dp(38), dp(50)),
                        dock: false,
                    });
                }
            }
        }
        l
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<Button> {
        self.buttons
            .iter()
            .rev()
            .copied()
            .find(|b| b.rect.has(x, y))
    }
    pub fn miniature(&self, dpi: u32, s: Size) -> Rect {
        let dp = |v| dip(dpi, v);
        let r = self.panel;
        if r.w == 0 || s.pixels() == 0 {
            return Rect::default();
        }
        let room = if self.reader {
            r.h - dp(123)
        } else {
            (r.h - dp(280)).clamp(dp(30), dp(165))
        };
        let factor = ((r.w - dp(32)) as f64 / s.w as f64).min(room.max(1) as f64 / s.h as f64);
        let fit = s.scaled(factor);
        let (w, h) = (fit.w as i32, fit.h as i32);
        Rect::new(r.x + (r.w - w) / 2, r.y + dp(53) + (room - h) / 2, w, h)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controls_inside() {
        for dpi in [96, 120, 144, 192] {
            for width in [380, 450, 540, 610, 770, 900, 1280, 1920] {
                for reader in [false, true] {
                    let n = Size::new(dip(dpi, width) as u32, dip(dpi, 560) as u32);
                    let l = Layout::build(
                        n,
                        dpi,
                        LayoutState {
                            film: true,
                            reader,
                            navigation: true,
                            tools: true,
                            current: 11,
                            total: 50,
                            has_image: true,
                            ..Default::default()
                        },
                    );
                    for (i, a) in l.buttons.iter().enumerate() {
                        assert!(
                            a.rect.x >= 0 && a.rect.r() <= n.w as i32,
                            "{a:?} at {width} {dpi}"
                        );
                        for b in &l.buttons[i + 1..] {
                            assert!(
                                !a.rect.overlaps(b.rect),
                                "{a:?} overlaps {b:?} at {width} {dpi}"
                            );
                        }
                    }
                }
            }
        }
    }
}
