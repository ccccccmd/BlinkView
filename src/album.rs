//! Local image discovery and numeric filename order.
use std::{
    cmp::Ordering as Cmp,
    ffi::OsStr,
    path::{Path, PathBuf},
};
// A scanned directory shares one parent. Explicit selections can have
// duplicate names in different folders and retain their absolute paths.
#[derive(Default)]
pub struct Album {
    folder: Option<PathBuf>,
    entries: Box<[PathBuf]>,
}

impl From<Vec<PathBuf>> for Album {
    fn from(entries: Vec<PathBuf>) -> Self {
        Self {
            folder: None,
            entries: entries.into_boxed_slice(),
        }
    }
}

impl Album {
    pub fn scanned(
        folder: Option<PathBuf>,
        mut items: Vec<PathBuf>,
        path: PathBuf,
    ) -> (Self, usize) {
        let selected = if folder.is_some() {
            path.file_name().map(Path::new).unwrap_or(&path)
        } else {
            &path
        };
        let start = items
            .iter()
            .position(|p| p == selected)
            .or_else(|| {
                items
                    .iter()
                    .position(|p| p.as_os_str().eq_ignore_ascii_case(selected.as_os_str()))
            })
            .unwrap_or_else(|| {
                items.insert(0, selected.to_owned());
                0
            });
        (
            Self {
                folder,
                entries: items.into_boxed_slice(),
            },
            start,
        )
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn name(&self, index: usize) -> &Path {
        &self.entries[index]
    }
    pub fn path(&self, index: usize) -> PathBuf {
        let entry = self.name(index);
        match &self.folder {
            Some(dir) => dir.join(entry),
            None => entry.to_owned(),
        }
    }
    pub fn matches(&self, index: usize, path: &Path) -> bool {
        let Some(entry) = self.entries.get(index) else {
            return false;
        };
        if let Some(dir) = &self.folder {
            path.parent() == Some(dir.as_path())
                && path
                    .file_name()
                    .is_some_and(|s| s.eq_ignore_ascii_case(entry.as_os_str()))
        } else {
            entry == path
        }
    }
}

pub fn supported(path: &Path) -> bool {
    let Some(e) = path.extension().and_then(OsStr::to_str) else {
        return false;
    };
    [
        "jpg", "jpeg", "jpe", "jfif", "png", "webp", "bmp", "dib", "gif", "tif", "tiff", "ico",
        "heic", "heif", "avif", "jxr",
    ]
    .iter()
    .any(|x| e.eq_ignore_ascii_case(x))
}

fn natural(a: &[u8], b: &[u8]) -> Cmp {
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let (l, r) = (i, j);
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1
            }
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1
            }
            let (mut x, mut y) = (l, r);
            while x + 1 < i && a[x] == b'0' {
                x += 1
            }
            while y + 1 < j && b[y] == b'0' {
                y += 1
            }
            let cmp = (i - x).cmp(&(j - y)).then_with(|| a[x..i].cmp(&b[y..j]));
            if cmp != Cmp::Equal {
                return cmp;
            }
        } else {
            let cmp = a[i].to_ascii_lowercase().cmp(&b[j].to_ascii_lowercase());
            if cmp != Cmp::Equal {
                return cmp;
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i)
        .cmp(&(b.len() - j))
        .then_with(|| a.len().cmp(&b.len()))
        .then_with(|| a.cmp(b))
}
// Directory entries already carry bare names. Sorting these directly avoids
// splitting a full path on every comparison in a large folder.
pub fn sort_names(items: &mut [PathBuf]) {
    items.sort_unstable_by(|a, b| {
        natural(
            a.as_os_str().as_encoded_bytes(),
            b.as_os_str().as_encoded_bytes(),
        )
    })
}

pub fn sort(items: &mut [PathBuf]) {
    items.sort_unstable_by(|a, b| {
        natural(
            a.file_name().unwrap_or_default().as_encoded_bytes(),
            b.file_name().unwrap_or_default().as_encoded_bytes(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_folder_preserves_selected_paths_and_missing_entries() {
        let folder = PathBuf::from(r"D:\相册");
        let (files, index) = Album::scanned(
            Some(folder.clone()),
            vec!["1.png".into(), "2.png".into()],
            folder.join("2.PNG"),
        );
        assert_eq!(index, 1);
        assert_eq!(files.name(index), Path::new("2.png"));
        assert!(files.matches(index, &folder.join("2.PNG")));
        assert!(!files.matches(index, Path::new(r"E:\相册\2.png")));
        assert_eq!(files.path(0), folder.join("1.png"));
        let (missing, index) =
            Album::scanned(Some(folder.clone()), vec![], folder.join("missing.png"));
        assert_eq!(missing.path(index), folder.join("missing.png"));
        let other = PathBuf::from(r"E:\相册\2.png");
        let (mixed, index) = Album::scanned(
            None,
            vec![folder.join("2.png"), other.clone()],
            other.clone(),
        );
        assert_eq!(index, 1);
        assert_eq!(mixed.path(index), other);
        assert_ne!(mixed.path(0), mixed.path(index));
    }
    #[test]
    fn order() {
        let mut names = [
            "2.jpg",
            "a45.jpg",
            "10.jpg",
            "a4.jpg",
            "001.jpg",
            "1.jpg",
            "a100000000000000000001.jpg",
        ]
        .map(PathBuf::from);
        let mut plain = names.clone();
        sort_names(&mut plain);
        sort(&mut names);
        assert_eq!(plain, names);
        assert_eq!(
            names,
            [
                "1.jpg",
                "001.jpg",
                "2.jpg",
                "10.jpg",
                "a4.jpg",
                "a45.jpg",
                "a100000000000000000001.jpg"
            ]
            .map(PathBuf::from)
        )
    }
}
