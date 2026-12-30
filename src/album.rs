//! Local image discovery and numeric filename order.
use std::{
    cmp::Ordering as Cmp,
    ffi::OsStr,
    path::{Path, PathBuf},
};
// A scanned directory shares one parent. Explicit selections can have
// duplicate names in different folders and retain their absolute paths.
pub struct Album {
    folder: Option<PathBuf>,
    entries: Entries,
}

enum Entries {
    Paths(Box<[PathBuf]>),
    Names { text: Box<str>, ends: Box<[usize]> },
}

impl Entries {
    // Keep the original OS strings if even one name is not valid UTF-8.
    // Offsets always come from complete strings, never from a byte scan.
    fn compact(items: &[PathBuf]) -> Option<Self> {
        let bytes = items.iter().try_fold(0usize, |sum, p| {
            sum.checked_add(p.as_os_str().as_encoded_bytes().len())
        })?;
        let mut text = String::with_capacity(bytes);
        let mut ends = Vec::with_capacity(items.len() + 1);
        ends.push(0);
        for item in items {
            text.push_str(item.to_str()?);
            ends.push(text.len());
        }
        Some(Self::Names {
            text: text.into_boxed_str(),
            ends: ends.into_boxed_slice(),
        })
    }
    fn len(&self) -> usize {
        match self {
            Self::Paths(paths) => paths.len(),
            Self::Names { ends, .. } => ends.len() - 1,
        }
    }
    fn name(&self, index: usize) -> &Path {
        match self {
            Self::Paths(paths) => &paths[index],
            Self::Names { text, ends } => Path::new(&text[ends[index]..ends[index + 1]]),
        }
    }
}

impl Default for Album {
    fn default() -> Self {
        Vec::new().into()
    }
}

impl From<Vec<PathBuf>> for Album {
    fn from(entries: Vec<PathBuf>) -> Self {
        Self {
            folder: None,
            entries: Entries::Paths(entries.into_boxed_slice()),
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
        let packed = if folder.is_some() && items.len() >= 256 {
            Entries::compact(&items)
        } else {
            None
        };
        let entries = packed.unwrap_or_else(|| Entries::Paths(items.into_boxed_slice()));
        (Self { folder, entries }, start)
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.len() == 0
    }
    pub fn name(&self, index: usize) -> &Path {
        self.entries.name(index)
    }
    pub fn path(&self, index: usize) -> PathBuf {
        let entry = self.name(index);
        match &self.folder {
            Some(dir) => dir.join(entry),
            None => entry.to_owned(),
        }
    }
    pub fn matches(&self, index: usize, path: &Path) -> bool {
        if index >= self.len() {
            return false;
        }
        let entry = self.name(index);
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
    path.file_name().is_some_and(supported_name)
}

// Directory enumeration already returned a bare file name. The extension
// is ASCII, so even unpaired UTF-16 elsewhere in the name is harmless.
pub(crate) fn supported_name(name: &OsStr) -> bool {
    let bytes = name.as_encoded_bytes();
    let Some(dot) = bytes.iter().rposition(|&b| b == b'.') else {
        return false;
    };
    if dot == 0 {
        return false;
    }
    let e = &bytes[dot + 1..];
    [
        "jpg", "jpeg", "jpe", "jfif", "png", "webp", "bmp", "dib", "gif", "tif", "tiff", "ico",
        "heic", "heif", "avif", "jxr",
    ]
    .iter()
    .any(|x| e.eq_ignore_ascii_case(x.as_bytes()))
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
    let skip = common_prefix(items);
    items.sort_unstable_by(|a, b| {
        natural(
            &a.as_os_str().as_encoded_bytes()[skip..],
            &b.as_os_str().as_encoded_bytes()[skip..],
        )
    })
}

// A camera roll often repeats the same long prefix. Skip exactly equal
// bytes once per folder, without splitting a numeric run such as 09 / 010.
fn common_prefix(items: &[PathBuf]) -> usize {
    let Some((first, rest)) = items.split_first() else {
        return 0;
    };
    let mut prefix = first.as_os_str().as_encoded_bytes();
    for name in rest {
        let other = name.as_os_str().as_encoded_bytes();
        let n = prefix.iter().zip(other).take_while(|(x, y)| x == y).count();
        if n == 0 {
            return 0;
        }
        prefix = &prefix[..n];
    }
    while prefix.last().is_some_and(u8::is_ascii_digit) {
        prefix = &prefix[..prefix.len() - 1];
    }
    prefix.len()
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
    fn compact_names_preserve_boundaries_and_selection() {
        let folder = PathBuf::from(r"C:\相册");
        let list: Vec<_> = (0..512)
            .map(|i| PathBuf::from(format!("旅行🌊 {i}.png")))
            .collect();
        let chosen = folder.join(&list[153]);
        let (album, index) = Album::scanned(Some(folder.clone()), list.clone(), chosen.clone());
        assert!(matches!(album.entries, Entries::Names { .. }));
        assert_eq!(index, 153);
        assert!(album.matches(index, &chosen));
        assert!(!album.matches(list.len(), &chosen));
        for (i, name) in list.iter().enumerate() {
            assert_eq!(album.name(i), name);
            assert_eq!(album.path(i), folder.join(name));
        }
    }
    #[test]
    fn unpaired_utf16_remains_lossless() {
        use std::os::windows::ffi::OsStringExt;
        let name = PathBuf::from(std::ffi::OsString::from_wide(&[0xd800, 46, 112, 110, 103]));
        let folder = PathBuf::from(r"D:\images");
        let mut names = vec![PathBuf::from("a.jpg"); 256];
        names.push(name.clone());
        let path = folder.join(&name);
        let (album, i) = Album::scanned(Some(folder), names, path.clone());
        assert_eq!(i, 256);
        assert_eq!(album.name(i), name);
        assert_eq!(album.path(i), path);
    }
    #[test]
    fn directory_filters_and_shared_prefix_preserve_native_names() {
        for name in [
            "a.png",
            ".jpg",
            ".a.JPG",
            "图 001.TiFf",
            "x.jpg.x",
            "x.",
            "IMG1234.avif",
            "img.jfif",
        ] {
            let path = Path::new(name);
            let expected = path.extension().is_some_and(|e| {
                ["png", "jpg", "tiff", "avif", "jfif"]
                    .iter()
                    .any(|ext| e.eq_ignore_ascii_case(OsStr::new(ext)))
            });
            assert_eq!(supported(path), expected);
        }
        for head in ["", "旅行📷", "IMG_2026_", "IMG_000", "IMG_12"] {
            let mut files: Vec<_> = [
                "1.jpg", "01.jpg", "1.JPG", "1", "1a.jpg", "120.png", "12.png", "00.png", "10",
                "02", "a.jpg", "1.jpg",
            ]
            .iter()
            .map(|s| PathBuf::from(format!("{head}{s}")))
            .collect();
            let mut expected = files.clone();
            sort(&mut expected);
            sort_names(&mut files);
            assert_eq!(files, expected);
        }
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
