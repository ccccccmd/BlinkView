//! Windows shell interop. No file association, registry or source-file writes.
use crate::language::tr;
use crate::{album::supported, layout::Act, on_demand, pixels::Bitmap};
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{DataExchange::*, Memory::*},
    UI::{Controls::Dialogs::*, Shell::*, WindowsAndMessaging::*},
};

pub fn image_title(path: &std::path::Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.file_name()
        .unwrap_or_default()
        .encode_wide()
        .chain("  —  BlinkView".encode_utf16())
        .chain(Some(0))
        .collect()
}
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn paths(buf: &[u16]) -> Vec<PathBuf> {
    let parts: Vec<_> = buf
        .split(|&c| c == 0)
        .take_while(|s| !s.is_empty())
        .map(|s| PathBuf::from(OsString::from_wide(s)))
        .collect();
    if parts.len() <= 1 {
        return parts;
    }
    parts.iter().skip(1).map(|p| parts[0].join(p)).collect()
}
pub fn choose(hwnd: HWND) -> Vec<PathBuf> {
    let mut file = vec![0u16; 65536];
    let title = wide(tr("打开图片", "Open image"));
    let filter = wide(&format!(
        "{}\0*.jpg;*.jpeg;*.jpe;*.jfif;*.png;*.webp;*.bmp;*.dib;*.gif;*.tif;*.tiff;*.ico;*.heic;*.heif;*.avif;*.jxr\0{}\0*.*\0\0",
        tr("图片文件", "Images"),
        tr("所有文件", "All files")
    ));
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrTitle: title.as_ptr(),
        Flags: OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_EXPLORER
            | OFN_ALLOWMULTISELECT
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT,
        ..Default::default()
    };
    if unsafe { on_demand::open_file(&mut dialog) } {
        paths(&file)
    } else {
        vec![]
    }
}
pub fn dropped(h: HDROP) -> Vec<PathBuf> {
    unsafe {
        let mut out = Vec::new();
        let count = on_demand::query_drop(h, u32::MAX, null_mut(), 0).min(100000);
        for i in 0..count {
            let n = on_demand::query_drop(h, i, null_mut(), 0);
            if n == 0 || n > 32768 {
                continue;
            }
            let mut name = vec![0; n as usize + 1];
            if on_demand::query_drop(h, i, name.as_mut_ptr(), n + 1) == n {
                let p = PathBuf::from(OsString::from_wide(&name[..n as usize]));
                if supported(&p) {
                    out.push(p)
                }
            }
        }
        on_demand::finish_drop(h);
        out
    }
}
fn clipboard_dib(image: &Bitmap) -> Option<HGLOBAL> {
    // The clipboard uses the original BGRA decode, never a fitted BGR frame.
    if image.packed() {
        return None;
    }
    unsafe {
        let bytes = image.pixels.len();
        let header = BITMAPV5HEADER {
            bV5Size: size_of::<BITMAPV5HEADER>() as u32,
            bV5Width: image.size.w as i32,
            bV5Height: -(image.size.h as i32),
            bV5Planes: 1,
            bV5BitCount: 32,
            bV5Compression: BI_BITFIELDS,
            bV5SizeImage: bytes as u32,
            bV5RedMask: 0xff0000,
            bV5GreenMask: 0xff00,
            bV5BlueMask: 255,
            bV5AlphaMask: 0xff000000,
            bV5CSType: 0x73524742,
            bV5Intent: 4,
            ..Default::default()
        };
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes + size_of::<BITMAPV5HEADER>());
        if mem.is_null() {
            return None;
        }
        let data = GlobalLock(mem).cast::<BITMAPV5HEADER>();
        if data.is_null() {
            GlobalFree(mem);
            return None;
        }
        data.write(header);
        std::ptr::copy_nonoverlapping(image.pixels.as_ptr(), data.add(1).cast(), bytes);
        GlobalUnlock(mem);
        Some(mem)
    }
}
pub fn copy_image(hwnd: HWND, image: &Bitmap) -> bool {
    let Some(mem) = clipboard_dib(image) else {
        return false;
    };
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            GlobalFree(mem);
            return false;
        }
        let ok = EmptyClipboard() != 0 && !SetClipboardData(17, mem).is_null();
        CloseClipboard();
        if !ok {
            GlobalFree(mem);
        }
        ok
    }
}
pub fn reveal(path: &std::path::Path) {
    use std::os::windows::process::CommandExt;
    let mut value = OsString::from("/select,\"");
    value.push(path);
    value.push("\"");
    if let Some(windir) = std::env::var_os("SystemRoot") {
        let exe = PathBuf::from(windir).join("explorer.exe");
        let _ = std::process::Command::new(exe).raw_arg(value).spawn();
    }
}
pub enum Selection {
    Settings,
    ToggleLanguage,
    Button(Act),
    Zoom(f64),
}
pub struct MenuState {
    pub loaded: bool,
    pub film: bool,
    pub sharp: bool,
    pub reader: bool,
    pub full: bool,
    pub acceleration: bool,
    pub refresh: bool,
}
pub fn popup(hwnd: HWND, point: POINT, scales: bool, state: MenuState) -> Option<Selection> {
    let MenuState {
        loaded,
        film,
        sharp,
        reader,
        full,
        acceleration,
        refresh,
    } = state;
    use Act::*;
    use Selection::*;
    let mut list = Vec::new();
    unsafe {
        let m = CreatePopupMenu();
        if m.is_null() {
            return None;
        }
        let mut add = |label: &str, item: Selection, checked: bool, active: bool| {
            if label.is_empty() {
                AppendMenuW(m, MF_SEPARATOR, 0, null());
                return;
            }
            let flags = MF_STRING
                | if checked { MF_CHECKED } else { 0 }
                | if active { 0 } else { MF_GRAYED };
            list.push(item);
            AppendMenuW(m, flags, list.len(), wide(label).as_ptr());
        };
        if !scales {
            add(
                tr("打开图片\tCtrl+O", "Open image\tCtrl+O"),
                Button(Open),
                false,
                true,
            );
            add(
                tr("在资源管理器中显示", "Show in File Explorer"),
                Button(ShowFile),
                false,
                loaded,
            );
            add(
                tr("复制图片\tCtrl+C", "Copy image\tCtrl+C"),
                Button(Copy),
                false,
                loaded,
            );
            add("", Button(Open), false, false);
        }
        add(
            tr("适应窗口\t0", "Fit window\t0"),
            Button(Fit),
            false,
            loaded,
        );
        add(
            tr("原始尺寸\t1", "Actual size\t1"),
            Button(One),
            false,
            loaded,
        );
        add(
            tr("适宽阅读\tW", "Fit width\tW"),
            Button(Width),
            reader,
            loaded,
        );
        add("", Button(Open), false, false);
        if scales {
            for pct in [25, 50, 75, 100, 125, 150, 200, 400, 800] {
                add(&format!("{pct}%"), Zoom(pct as f64 / 100.), false, true);
            }
        } else {
            add(
                tr("向右旋转\tR", "Rotate right\tR"),
                Button(Rotate),
                false,
                loaded,
            );
            add(
                tr("锐利像素\tP", "Sharp pixels\tP"),
                Button(Sharp),
                sharp,
                loaded,
            );
            add(
                tr("硬件加速", "Hardware acceleration"),
                Button(Hardware),
                acceleration,
                true,
            );
            add(tr("胶片条\tG", "Filmstrip\tG"), Button(Film), film, loaded);
            add(
                if reader {
                    tr("长图导航\tI", "Navigator\tI")
                } else {
                    tr("图片信息\tI", "Image info\tI")
                },
                Button(Info),
                false,
                loaded,
            );
            add(
                if full {
                    tr("退出全屏\tF", "Exit full screen\tF")
                } else {
                    tr("全屏查看\tF", "Full screen\tF")
                },
                Button(Full),
                false,
                true,
            );
            add(
                tr("重新加载\tF5", "Reload\tF5"),
                Button(Refresh),
                false,
                refresh,
            );
            add("", Button(Open), false, false);
            add(tr("设置…\tS", "Settings…\tS"), Settings, false, true);
            add(
                tr("键盘与鼠标\tF1", "Keyboard and mouse\tF1"),
                Button(Keys),
                false,
                true,
            );
            add(
                tr("English\tCtrl+L", "简体中文\tCtrl+L"),
                ToggleLanguage,
                false,
                true,
            );
        }
        let id = TrackPopupMenuEx(
            m,
            TPM_RETURNCMD
                | TPM_RIGHTBUTTON
                | if scales {
                    TPM_BOTTOMALIGN | TPM_CENTERALIGN
                } else {
                    0
                },
            point.x,
            point.y,
            hwnd,
            null(),
        );
        DestroyMenu(m);
        if id <= 0 || id as usize > list.len() {
            None
        } else {
            Some(list.swap_remove(id as usize - 1))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dib_preserves_alpha_and_physical_row_order() {
        let pixels = vec![64, 25, 217, 111, 232, 47, 114, 255];
        let image = Bitmap::from_raw(crate::geometry::Size::new(1, 2), pixels);
        let handle = clipboard_dib(&image).unwrap();
        unsafe {
            let data = GlobalLock(handle).cast::<BITMAPV5HEADER>();
            assert!(!data.is_null());
            assert_eq!((*data).bV5Height, -2);
            assert_eq!((*data).bV5AlphaMask, 0xff000000);
            assert_eq!(
                std::slice::from_raw_parts(data.add(1).cast::<u8>(), 8),
                image.pixels
            );
            GlobalUnlock(handle);
            GlobalFree(handle);
        }
    }
    #[test]
    fn shell_drop_filters_non_images_and_keeps_unicode() {
        let names = wide("D:\\试图 2.jpeg\0D:\\notes.txt\0D:\\风景.webp\0");
        unsafe {
            let header = DROPFILES {
                pFiles: size_of::<DROPFILES>() as u32,
                fWide: 1,
                ..Default::default()
            };
            let h = GlobalAlloc(GMEM_MOVEABLE, size_of::<DROPFILES>() + names.len() * 2);
            assert!(!h.is_null());
            let data = GlobalLock(h).cast::<DROPFILES>();
            assert!(!data.is_null());
            data.write(header);
            std::ptr::copy_nonoverlapping(names.as_ptr(), data.add(1).cast(), names.len());
            GlobalUnlock(h);
            assert_eq!(
                dropped(h),
                vec![
                    PathBuf::from("D:\\试图 2.jpeg"),
                    PathBuf::from("D:\\风景.webp")
                ]
            );
        }
    }
    #[test]
    fn dialog_handles_unicode() {
        let paths = paths(&wide("C:\\截图 演示\0图1.png\0图2.png\0"));
        assert_eq!(
            paths,
            vec![
                PathBuf::from("C:\\截图 演示\\图1.png"),
                PathBuf::from("C:\\截图 演示\\图2.png")
            ]
        )
    }
}
