//! Local image discovery and numeric filename order.
use std::{
    cmp::Ordering as Cmp,
    ffi::OsStr,
    path::{Path, PathBuf},
};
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
