use super::*;
use crate::app::settings::{COUNTS, Item, Panel};

impl App {
    pub(super) fn settings_card(&self, c: &mut Canvas, panel: &Panel) {
        let card = self.card();
        let r = card.bounds;
        let d = |v| self.dp(v);
        let head = card.head;
        let compact = r.w < d(410);
        c.round(r, d(16), 0x596575);
        c.round(r.inset(1), d(15), PANEL);
        c.words(head, tr("设置", "Settings"), TEXT, 18, true, false);
        let subtitle = if panel.failed {
            tr(
                "无法保存，请检查文件夹权限",
                "Can't save. Check folder access.",
            )
        } else {
            tr("Esc  取消", "Esc  Cancel")
        };
        let width = if panel.failed { head.w - d(88) } else { d(76) };
        c.words(
            Rect::new(head.r() - width, head.y, width, head.h),
            subtitle,
            if panel.failed { 0xffb5a8 } else { MUTED },
            12,
            false,
            true,
        );
        let labels = [
            tr("界面语言", "Language"),
            tr("滚轮操作", "Mouse wheel"),
            tr("工具栏", "Toolbar"),
            tr("放大显示", "Zoomed pixels"),
        ];
        let choices = [
            [tr("跟随系统", "System"), "简体中文", "English"],
            [tr("缩放", "Zoom"), tr("翻图", "Change image"), ""],
            [
                tr("自动隐藏", "Auto-hide"),
                tr("始终显示", "Always show"),
                "",
            ],
            [tr("平滑", "Smooth"), tr("锐利像素", "Sharp"), ""],
        ];
        let radius = d(8);
        let font = if compact { 12 } else { 13 };
        for (row, &count) in COUNTS.iter().enumerate() {
            c.words(card.labels[row], labels[row], TEXT, font, false, false);
            let first = card.choices[row][0];
            c.round(
                Rect::new(first.x, first.y, first.w * count as i32, first.h),
                radius,
                BG,
            );
            for col in 0..count {
                let rect = card.choices[row][col];
                let item = Item(row, col);
                let active = panel.selected(row) == col;
                if active && panel.keyboard && panel.focus == row {
                    c.round(rect, radius, INK);
                }
                let hovered = panel.hover == Some(item);
                if active || hovered || panel.pressed == Some(item) {
                    let fill = if panel.pressed == Some(item) {
                        0x345574
                    } else if active {
                        0x223f55
                    } else {
                        HOVER
                    };
                    c.round(rect.inset(d(2)), d(6), fill);
                }
                c.words(
                    rect,
                    choices[row][col],
                    if active {
                        INK
                    } else if hovered {
                        TEXT
                    } else {
                        MUTED
                    },
                    font,
                    active,
                    true,
                );
            }
        }
        let actions = [
            tr("恢复默认", "Defaults"),
            tr("取消", "Cancel"),
            tr("保存", "Save"),
        ];
        c.fill(
            Rect::new(head.x, 2 * card.actions[0].center().1 - r.b(), head.w, 1),
            HAIR,
        );
        for (i, &rect) in card.actions.iter().enumerate() {
            let item = Item(i + 4, 0);
            let hot = panel.hover == Some(item);
            let pressed = panel.pressed == Some(item);
            if panel.keyboard && panel.focus == item.0 {
                c.round(rect, d(9), TEXT);
                c.round(rect.inset(1), d(8), PANEL);
            }
            let primary = i == 2;
            let fill = match (primary, pressed, hot) {
                (true, true, _) => 0x57afe2,
                (true, _, true) => 0x9bdaff,
                (true, _, _) => INK,
                (_, true, _) => HAIR,
                (_, _, true) => HOVER,
                _ if i == 1 => 0x2b333d,
                _ => PANEL,
            };
            c.round(rect.inset(d(2)), d(7), fill);
            let color = if primary {
                BG
            } else if i == 0 && !hot {
                MUTED
            } else {
                TEXT
            };
            c.words(rect, actions[i], color, 13, primary, true);
        }
    }
}
