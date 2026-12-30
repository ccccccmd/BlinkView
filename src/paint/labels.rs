//! Direct GDI output for short labels. Leave ellipsis, shaping and bidirectional
//! layout to DrawTextW, and fall back to it if measuring or drawing fails.
use super::*;

fn simple_label(text: &[u16]) -> bool {
    !text.is_empty()
        && text.len() <= 256
        && text.iter().all(|&u| {
            matches!(
                u,
                0x20..=0x7e | 0x4e00..=0x9fff | 0x3000..=0x301f | 0xff01..=0xff5e | 0x2026
            )
        })
}

impl Canvas<'_> {
    pub fn words(&mut self, r: Rect, text: &str, color: Color, dip: i32, bold: bool, center: bool) {
        self.text(r, text, color, (dip, bold), center, false);
    }

    // Short captions on the canvas and reading map use the direct path.
    // Preserve Windows text layout for dialogs, help and settings.
    pub fn caption(
        &mut self,
        r: Rect,
        text: &str,
        color: Color,
        dip: i32,
        bold: bool,
        center: bool,
    ) {
        self.text(r, text, color, (dip, bold), center, true);
    }

    fn text(
        &mut self,
        r: Rect,
        text: &str,
        color: Color,
        (dip, bold): (i32, bool),
        center: bool,
        direct: bool,
    ) {
        if r.w <= 0 || r.h <= 0 || !r.overlaps(self.dirty) {
            return;
        }
        let size = self.px(dip);
        // A UTF-16 label never needs more code units than its UTF-8 byte count.
        let mut local = [0u16; 96];
        let long;
        let s = if text.len() <= local.len() {
            let mut count = 0;
            for u in text.encode_utf16() {
                local[count] = u;
                count += 1;
            }
            &local[..count]
        } else {
            long = text.encode_utf16().collect::<Vec<_>>();
            &long
        };
        unsafe {
            if let Some(gpu) = &mut self.gpu {
                if gpu.words(r, s, color, size, bold, center).is_err() {
                    gpu.failed = true
                }
            } else {
                // Select the Windows Simplified Chinese UI face directly for
                // short all-Han captions. Segoe UI would link the same glyphs.
                let han =
                    direct && !s.is_empty() && s.iter().all(|c| (0x4e00..=0x9fff).contains(c));
                let font = ui_font(
                    if han && !bold { self.px(dip + 1) } else { size },
                    bold,
                    han,
                );
                let old = SelectObject(self.dc, font);
                SetTextColor(self.dc, bgr(color));
                SetBkMode(self.dc, TRANSPARENT as i32);
                let mut rc = raw(r);
                let flags = DT_SINGLELINE
                    | DT_NOPREFIX
                    | DT_VCENTER
                    | DT_END_ELLIPSIS
                    | if center { DT_CENTER } else { DT_LEFT };
                let mut dim = windows_sys::Win32::Foundation::SIZE::default();
                let drawn = if direct
                    && simple_label(s)
                    && GetTextExtentPoint32W(self.dc, s.as_ptr(), s.len() as i32, &mut dim) != 0
                    && dim.cx <= r.w
                {
                    let x = r.x + if center { (r.w - dim.cx) / 2 } else { 0 };
                    ExtTextOutW(
                        self.dc,
                        x,
                        r.y + (r.h - dim.cy) / 2 - i32::from(han),
                        ETO_CLIPPED,
                        &rc,
                        s.as_ptr(),
                        s.len() as u32,
                        std::ptr::null(),
                    ) != 0
                } else {
                    false
                };
                if !drawn {
                    DrawTextW(self.dc, s.as_ptr(), s.len() as i32, &mut rc, flags);
                }
                SelectObject(self.dc, old);
                DeleteObject(font);
            }
        }
    }
}

fn ui_font(size: i32, bold: bool, han: bool) -> HFONT {
    unsafe {
        CreateFontW(
            -size,
            0,
            0,
            0,
            if bold { 600 } else { 400 },
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            DEFAULT_PITCH as u32,
            if han {
                windows_sys::w!("Microsoft YaHei UI")
            } else {
                windows_sys::w!("Segoe UI")
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_single_line_plain_labels_take_the_shortcut() {
        for text in ["100%", "照片 12.png", "正在加载细节…"] {
            assert!(simple_label(&text.encode_utf16().collect::<Vec<_>>()));
        }
        for text in ["", "A\tB", "line\nbreak", "🎨.png", "صورة.png", "a\u{0301}"] {
            assert!(!simple_label(&text.encode_utf16().collect::<Vec<_>>()));
        }
        assert!(!simple_label(&[65; 257]));
    }
}
