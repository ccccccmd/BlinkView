//! Two static translations per label, no catalogue loading or preference writes.
use std::{
    ffi::OsString,
    iter::Peekable,
    sync::atomic::{AtomicBool, Ordering},
};
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

static CHINESE: AtomicBool = AtomicBool::new(false);

fn select(args: &mut Peekable<impl Iterator<Item = OsString>>, system: u16) -> bool {
    // LANG_CHINESE covers both simplified and traditional Windows installations.
    let choice = match args.peek().and_then(|v| v.to_str()) {
        Some("--lang=zh-CN" | "--lang=zh") => true,
        Some("--lang=en") => false,
        _ => return system & 0x03ff == 4,
    };
    args.next();
    choice
}

pub fn init(args: &mut Peekable<impl Iterator<Item = OsString>>) {
    let system = unsafe { GetUserDefaultUILanguage() };
    CHINESE.store(select(args, system), Ordering::Relaxed);
}

pub fn tr(zh: &'static str, en: &'static str) -> &'static str {
    if CHINESE.load(Ordering::Relaxed) {
        zh
    } else {
        en
    }
}

pub fn toggle() -> &'static str {
    CHINESE.fetch_xor(true, Ordering::Relaxed);
    tr("简体中文", "English")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_language_does_not_consume_filenames() {
        for (system, chinese) in [
            (0x0804, true),
            (0x0404, true),
            (0x0409, false),
            (0x0411, false),
        ] {
            let mut files = [OsString::from("雪山 2.jpg")].into_iter().peekable();
            assert_eq!(select(&mut files, system), chinese);
            assert_eq!(files.next().unwrap(), "雪山 2.jpg");
        }
    }

    #[test]
    fn only_the_first_explicit_switch_overrides_windows() {
        for (arg, chinese) in [
            ("--lang=zh-CN", true),
            ("--lang=zh", true),
            ("--lang=en", false),
        ] {
            let mut files = [
                OsString::from(arg),
                OsString::from("sample.png"),
                OsString::from("--lang=en"),
            ]
            .into_iter()
            .peekable();
            assert_eq!(
                select(&mut files, if chinese { 0x0409 } else { 0x0804 }),
                chinese
            );
            assert_eq!(files.count(), 2);
        }
    }
}
