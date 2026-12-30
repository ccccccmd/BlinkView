//! Two static translations per label, no catalogue loading or preference writes.
use std::{
    ffi::OsString,
    iter::Peekable,
    sync::atomic::{AtomicBool, Ordering},
};
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

static CHINESE: AtomicBool = AtomicBool::new(false);

use crate::preferences::Language;

pub fn command_line(args: &mut Peekable<impl Iterator<Item = OsString>>) -> Option<Language> {
    let choice = match args.peek().and_then(|v| v.to_str()) {
        Some("--lang=zh-CN" | "--lang=zh") => Language::Chinese,
        Some("--lang=en") => Language::English,
        _ => return None,
    };
    args.next();
    Some(choice)
}

fn chinese(language: Language, system: u16) -> bool {
    match language {
        Language::System => system & 0x03ff == 4,
        Language::Chinese => true,
        Language::English => false,
    }
}

pub fn apply(language: Language) {
    CHINESE.store(
        chinese(language, unsafe { GetUserDefaultUILanguage() }),
        Ordering::Relaxed,
    );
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
            assert_eq!(command_line(&mut files), None);
            assert_eq!(super::chinese(Language::System, system), chinese);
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
                super::chinese(
                    command_line(&mut files).unwrap(),
                    if chinese { 0x0409 } else { 0x0804 }
                ),
                chinese
            );
            assert_eq!(files.count(), 2);
        }
    }
}
