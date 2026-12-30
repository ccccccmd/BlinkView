//! Modal preferences. Hit-testing and painting share the same DPI-aware rectangles.
use super::*;
use crate::{
    language::{self, tr},
    preferences::{Language, Preferences},
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

pub(super) const COUNTS: [usize; 4] = [3, 2, 2, 2];
const RESET: usize = 4;
const CANCEL: usize = 5;
const SAVE: usize = 6;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Item(pub usize, pub usize);

pub(crate) struct Panel {
    pub draft: Preferences,
    pub focus: usize,
    pub keyboard: bool,
    pub(super) hover: Option<Item>,
    pub(super) pressed: Option<Item>,
    pub failed: bool,
}

impl Panel {
    fn new(draft: Preferences) -> Self {
        Self {
            draft,
            focus: 0,
            keyboard: true,
            hover: None,
            pressed: None,
            failed: false,
        }
    }
    pub fn selected(&self, row: usize) -> usize {
        match row {
            0 => self.draft.language as usize,
            1 => self.draft.wheel_flips as usize,
            2 => self.draft.pinned as usize,
            _ => self.draft.sharp as usize,
        }
    }
    fn change(&mut self, Item(row, col): Item) {
        match row {
            0 => {
                self.draft.language = [Language::System, Language::Chinese, Language::English][col]
            }
            1 => self.draft.wheel_flips = col != 0,
            2 => self.draft.pinned = col != 0,
            3 => self.draft.sharp = col != 0,
            RESET => self.draft = Preferences::default(),
            _ => return,
        }
        self.failed = false;
    }
}

pub(super) struct Card {
    pub bounds: Rect,
    pub head: Rect,
    pub labels: [Rect; 4],
    pub choices: [[Rect; 3]; 4],
    pub actions: [Rect; 3],
}
impl Card {
    fn new(size: Size, dpi: u32) -> Self {
        let d = |x| dip(dpi, x);
        let w = d(460).min(size.w as i32 - d(16)).max(1);
        let h = d(344).min(size.h as i32 - d(16)).max(1);
        let bounds = Rect::new((size.w as i32 - w) / 2, (size.h as i32 - h) / 2, w, h);
        let pad = if w < d(410) { d(14) } else { d(24) };
        let head = Rect::new(bounds.x + pad, bounds.y, w - 2 * pad, h * 18 / 100);
        let label = head.w * 31 / 100;
        let step = h * 60 / 400;
        let height = (step - d(8)).min(d(32)).max(1);
        let labels = std::array::from_fn(|i| {
            Rect::new(
                head.x,
                head.b() + i as i32 * step + (step - height) / 2,
                label,
                height,
            )
        });
        let choices = std::array::from_fn(|row| {
            let count = COUNTS[row] as i32;
            let cell = (head.w - label) / count;
            std::array::from_fn(|i| {
                Rect::new(
                    head.r() - (count - i as i32) * cell,
                    labels[row].y,
                    cell,
                    height,
                )
            })
        });
        let button = d(84).min(head.w / 4);
        let y = bounds.b() - (h - head.h - 4 * step + height) / 2;
        let actions = [
            Rect::new(head.x, y, button + d(14), height),
            Rect::new(head.r() - 2 * button - d(8), y, button, height),
            Rect::new(head.r() - button, y, button, height),
        ];
        Self {
            bounds,
            head,
            labels,
            choices,
            actions,
        }
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<Item> {
        for (row, &count) in COUNTS.iter().enumerate() {
            if let Some(col) = self.choices[row][..count].iter().position(|r| r.has(x, y)) {
                return Some(Item(row, col));
            }
        }
        self.actions
            .iter()
            .position(|r| r.has(x, y))
            .map(|i| Item(RESET + i, 0))
    }
}

impl App {
    pub fn show_settings(&mut self) {
        self.drag = None;
        self.pressed = None;
        self.hovered = None;
        self.tooltip = false;
        self.stop(HOVER);
        self.help = false;
        self.settings = Some(Panel::new(self.prefs));
        self.redraw();
    }
    pub(super) fn card(&self) -> Card {
        Card::new(self.size, self.dpi)
    }
    // All changing controls are inside the opaque part of the rounded panel.
    pub(super) fn panel_interior(&self) -> Rect {
        self.card().bounds.inset(self.dp(8))
    }
    fn choose(&mut self, item: Item) {
        let Some(panel) = &mut self.settings else {
            return;
        };
        match item.0 {
            CANCEL => (),
            SAVE => {
                let prefs = panel.draft;
                if prefs.save().is_err() {
                    panel.failed = true;
                    self.redraw_part(self.panel_interior());
                    return;
                }
                // Applying defaults must also clear temporary Ctrl+L and P overrides.
                language::apply(prefs.language);
                self.sharp = prefs.sharp;
                self.prefs = prefs;
                self.wheel_remainder = 0;
                self.hint(tr("已保存设置", "Settings saved"));
            }
            _ => {
                panel.change(item);
                self.redraw_part(self.panel_interior());
                return;
            }
        }
        self.settings = None;
        self.tools = true;
        self.layout();
        self.timer(HIDE, 2300);
        self.redraw();
    }
    pub fn settings_key(&mut self, code: u16, repeat: bool) -> bool {
        let Some(panel) = &mut self.settings else {
            return false;
        };
        panel.keyboard = true;
        panel.hover = None;
        panel.pressed = None;
        let row = panel.focus;
        match code {
            VK_ESCAPE => self.choose(Item(CANCEL, 0)),
            VK_TAB | VK_UP | VK_DOWN => {
                let back = code == VK_UP
                    || (code == VK_TAB && unsafe { GetKeyState(VK_SHIFT as i32) < 0 });
                panel.focus = (row + if back { SAVE } else { 1 }) % (SAVE + 1);
                self.redraw_part(self.panel_interior());
            }
            VK_LEFT | VK_RIGHT | VK_SPACE if row < RESET => {
                let n = COUNTS[row];
                let delta = if code == VK_LEFT { n - 1 } else { 1 };
                let next = (panel.selected(row) + delta) % n;
                self.choose(Item(row, next));
            }
            VK_SPACE | VK_RETURN if !repeat => {
                self.choose(Item(if row < RESET { SAVE } else { row }, 0))
            }
            _ => (),
        }
        true
    }
    pub(super) fn settings_move(&mut self, point: Option<(i32, i32)>) {
        let card = self.card();
        let Some(panel) = &mut self.settings else {
            return;
        };
        let hover = point.and_then(|(x, y)| card.hit(x, y));
        if hover != panel.hover {
            panel.hover = hover;
            self.redraw_part(card.bounds.inset(self.dp(8)));
        }
    }
    pub(super) fn settings_click(&mut self, x: i32, y: i32, down: bool) {
        let card = self.card();
        let Some(panel) = &mut self.settings else {
            return;
        };
        let target = if card.bounds.has(x, y) {
            card.hit(x, y)
        } else {
            Some(Item(CANCEL, 0))
        };
        if down {
            panel.keyboard = false;
            panel.pressed = target;
            if let Some(item) = target {
                panel.focus = item.0;
            }
        } else if let Some(item) = panel.pressed.take()
            && Some(item) == target
        {
            self.choose(item);
            return;
        }
        self.redraw_part(card.bounds.inset(self.dp(8)));
    }
    pub fn release_settings_press(&mut self) {
        if let Some(panel) = &mut self.settings
            && panel.pressed.take().is_some()
        {
            self.redraw_part(self.panel_interior());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_targets_fit_and_round_trip() {
        for dpi in [96, 120, 144, 192, 288] {
            for (w, h) in [(380, 270), (462, 360), (1260, 795)] {
                let card = Card::new(Size::new(dip(dpi, w) as u32, dip(dpi, h) as u32), dpi);
                let mut all = Vec::new();
                for (row, &count) in COUNTS.iter().enumerate() {
                    for (col, &button) in card.choices[row][..count].iter().enumerate() {
                        all.push((Item(row, col), button));
                    }
                }
                for (i, &r) in card.actions.iter().enumerate() {
                    all.push((Item(i + RESET, 0), r));
                }
                for &(item, r) in &all {
                    assert!(card.bounds.has(r.x, r.y) && card.bounds.has(r.r() - 1, r.b() - 1));
                    assert!(r.h >= dip(dpi, 26));
                    assert!(card.hit(r.center().0, r.center().1) == Some(item));
                    assert!(!all.iter().any(|&(other, s)| item != other && r.overlaps(s)));
                }
            }
        }
    }
    #[test]
    fn edits_and_reset_stay_in_the_draft() {
        let initial = Preferences {
            pinned: true,
            ..Default::default()
        };
        let mut p = Panel::new(initial);
        p.change(Item(0, 2));
        p.change(Item(1, 1));
        assert_eq!(p.draft.language, Language::English);
        assert!(p.draft.wheel_flips);
        p.change(Item(RESET, 0));
        assert_eq!(p.draft, Preferences::default());
        assert!(initial.pinned && !initial.wheel_flips);
    }
}
