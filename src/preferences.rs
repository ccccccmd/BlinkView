//! Per-user defaults. Loading never creates a directory or a file.
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Language {
    #[default]
    System,
    Chinese,
    English,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Preferences {
    pub language: Language,
    pub wheel_flips: bool,
    pub pinned: bool,
    pub sharp: bool,
}

const MAX_BYTES: u64 = 256;

fn directory() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("BlinkView"))
}

fn parse(text: &str) -> Option<Preferences> {
    let mut lines = text.lines();
    let language = match lines.next()? {
        "language=system" => Language::System,
        "language=zh-CN" => Language::Chinese,
        "language=en" => Language::English,
        _ => return None,
    };
    let options = Preferences {
        language,
        wheel_flips: lines.next()?.strip_prefix("wheel_flips=")?.parse().ok()?,
        pinned: lines.next()?.strip_prefix("pinned=")?.parse().ok()?,
        sharp: lines.next()?.strip_prefix("sharp=")?.parse().ok()?,
    };
    lines.next().is_none().then_some(options)
}

impl Preferences {
    pub fn load() -> Self {
        directory().and_then(|p| Self::read(&p)).unwrap_or_default()
    }

    fn read(dir: &Path) -> Option<Self> {
        let file = File::open(dir.join("settings-v1.ini")).ok()?;
        let mut text = String::new();
        let n = file.take(MAX_BYTES + 1).read_to_string(&mut text).ok()?;
        if n > MAX_BYTES as usize {
            return None;
        }
        parse(&text)
    }

    pub fn save(self) -> io::Result<()> {
        self.write(&directory().ok_or(io::ErrorKind::NotFound)?)
    }

    fn write(self, dir: &Path) -> io::Result<()> {
        let language = match self.language {
            Language::System => "system",
            Language::Chinese => "zh-CN",
            Language::English => "en",
        };
        let contents = format!(
            "language={language}\nwheel_flips={}\npinned={}\nsharp={}\n",
            self.wheel_flips, self.pinned, self.sharp
        );
        fs::create_dir_all(dir)?;
        let tmp = dir.join(format!("settings-{}.tmp", std::process::id()));
        let mut file = File::create_new(&tmp)?;
        let written = file
            .write_all(contents.as_bytes())
            .and_then(|_| file.sync_all());
        drop(file);
        let result = written.and_then(|_| fs::rename(&tmp, dir.join("settings-v1.ini")));
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_or_partial_options_never_change_defaults() {
        let valid = "language=en\nwheel_flips=true\npinned=false\nsharp=true\n";
        assert!(parse(valid).unwrap().wheel_flips);
        for bad in [
            valid.replace("en\n", "invalid\n"),
            valid.replace("true", "1"),
            valid.to_owned() + "extra=1",
            valid[..20].to_owned(),
        ] {
            assert!(parse(&bad).is_none());
        }
    }
    #[test]
    fn preferences_round_trip_and_bounded_reads() {
        let dir =
            std::env::temp_dir().join(format!("BlinkView-test-options-{}", std::process::id()));
        assert_eq!(Preferences::read(&dir), None);
        assert!(!dir.exists());
        for language in [Language::Chinese, Language::English, Language::System] {
            let prefs = Preferences {
                language,
                sharp: true,
                ..Default::default()
            };
            prefs.write(&dir).unwrap();
            assert_eq!(Preferences::read(&dir), Some(prefs));
        }
        let file = dir.join("settings-v1.ini");
        fs::write(&file, [0; 512]).unwrap();
        assert_eq!(Preferences::read(&dir), None);
        fs::remove_file(file).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
