//! The Win32 message loop owns exactly one App. Modal calls run outside its borrow
//! so nested WM_SIZE, WM_PAINT and DPI messages are safe.
use crate::language::tr;
mod commands;
use crate::{
    app::{self, App},
    geometry::{Rect, Size},
    jobs::{self, Job, Kind, Workers},
    layout::{Act, Layout, dip},
    pixels::Goal,
    shell,
};
use commands::{external, keyboard};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    w,
};

thread_local! {
    static APP:RefCell<Option<App>>=const{RefCell::new(None)};
    static FULL:Cell<bool>=const{Cell::new(false)};
    static RESTORE:Cell<Option<WINDOWPLACEMENT>>=const{Cell::new(None)};
}
fn app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| {
        let mut state = cell.try_borrow_mut().ok()?;
        state.as_mut().map(f)
    })
}
fn x(l: LPARAM) -> i32 {
    l as i16 as i32
}
fn y(l: LPARAM) -> i32 {
    (l >> 16) as i16 as i32
}
fn client(hwnd: HWND) -> Size {
    let mut r = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut r);
    }
    Size::new(r.right.max(1) as u32, r.bottom.max(1) as u32)
}
fn cursor(hwnd: HWND) -> POINT {
    let mut p = POINT::default();
    unsafe {
        GetCursorPos(&mut p);
        ScreenToClient(hwnd, &mut p);
    }
    p
}
fn ctrl() -> bool {
    unsafe { GetKeyState(VK_CONTROL as i32) < 0 }
}
fn hit_test(hwnd: HWND, lp: LPARAM) -> isize {
    let mut p = POINT { x: x(lp), y: y(lp) };
    unsafe {
        ScreenToClient(hwnd, &mut p);
    }
    app(|s| {
        let (x, y) = (p.x, p.y);
        if !s.full && !s.max {
            let z = s.dp(6);
            let top = y < s.dp(4);
            let bottom = y >= s.size.h as i32 - z;
            let left = x < z;
            let right = x >= s.size.w as i32 - z;
            let hit = match (left, right, top, bottom) {
                (true, _, true, _) => HTTOPLEFT,
                (_, true, true, _) => HTTOPRIGHT,
                (true, _, _, true) => HTBOTTOMLEFT,
                (_, true, _, true) => HTBOTTOMRIGHT,
                (true, _, _, _) => HTLEFT,
                (_, true, _, _) => HTRIGHT,
                (_, _, true, _) => HTTOP,
                (_, _, _, true) => HTBOTTOM,
                _ => HTCLIENT,
            };
            if hit != HTCLIENT {
                return hit as isize;
            }
        }
        if s.settings.is_none() && s.layout.head.has(x, y) && s.layout.hit(x, y).is_none() {
            HTCAPTION as isize
        } else {
            HTCLIENT as isize
        }
    })
    .unwrap_or(HTCLIENT as isize)
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            #[cfg(feature = "heap-probe")]
            crate::heap_probe::SNAPSHOT if lp == 0 => {
                return crate::heap_probe::snapshot(wp) as isize;
            }
            // Use the whole window as the client from the initial RECT request.
            // A later frame-change round trip is unnecessary.
            WM_NCCALCSIZE => {
                if wp != 0 && !FULL.get() && IsZoomed(hwnd) != 0 {
                    let p = &mut *(lp as *mut NCCALCSIZE_PARAMS);
                    let mut mon = MONITORINFO {
                        cbSize: size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    if GetMonitorInfoW(
                        MonitorFromRect(&p.rgrc[0], MONITOR_DEFAULTTONEAREST),
                        &mut mon,
                    ) != 0
                    {
                        p.rgrc[0] = mon.rcWork
                    }
                }
                return 0;
            }
            WM_NCHITTEST => return hit_test(hwnd, lp),
            WM_ERASEBKGND => return 1,
            WM_GETMINMAXINFO => {
                let m = &mut *(lp as *mut MINMAXINFO);
                let dpi = GetDpiForWindow(hwnd).max(96);
                m.ptMinTrackSize = POINT {
                    x: dip(dpi, 380),
                    y: dip(dpi, 270),
                };
                return 0;
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                let r = ps.rcPaint;
                let dirty = Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top);
                app(|s| s.paint(dc, dirty, false));
                EndPaint(hwnd, &ps);
                return 0;
            }
            WM_PRINTCLIENT => {
                app(|s| s.paint(wp as HDC, s.layout.win, true));
                return 0;
            }
            WM_SIZE => {
                if wp == SIZE_MINIMIZED as usize {
                    app(|s| s.trim(true));
                } else {
                    app(|s| {
                        s.resized(
                            client(hwnd),
                            GetDpiForWindow(hwnd).max(96),
                            IsZoomed(hwnd) != 0,
                        )
                    });
                }
                return 0;
            }
            WM_DPICHANGED => {
                let r = *(lp as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                app(|s| s.resized(client(hwnd), (wp & 65535) as u32, IsZoomed(hwnd) != 0));
                return 0;
            }
            WM_KEYDOWN => {
                keyboard(wp, (lp & (1 << 30)) != 0);
                return 0;
            }
            WM_SETCURSOR if (lp & 0xffff) == HTCLIENT as isize => {
                let p = cursor(hwnd);
                let kind = app(|s| s.cursor(p.x, p.y)).unwrap_or(IDC_ARROW);
                SetCursor(LoadCursorW(null_mut(), kind));
                return 1;
            }
            WM_MOUSEMOVE => {
                let mut tracker = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tracker);
                app(|s| s.moved(x(lp), y(lp)));
                return 0;
            }
            0x02a3 => {
                app(|s| s.leave());
                return 0;
            } // WM_MOUSELEAVE
            WM_LBUTTONDBLCLK
                if app(|s| s.settings.is_none() && s.layout.hit(x(lp), y(lp)).is_none())
                    .unwrap_or(true) =>
            {
                app(|s| s.double_click(x(lp), y(lp)));
                return 0;
            }
            // CS_DBLCLKS replaces the second button-down. Keep both clicks on controls.
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                SetFocus(hwnd);
                SetCapture(hwnd);
                app(|s| s.mouse_down(x(lp), y(lp)));
                return 0;
            }
            WM_LBUTTONUP => {
                app(|s| s.mouse_up(x(lp), y(lp)));
                ReleaseCapture();
                return 0;
            }
            WM_CAPTURECHANGED => {
                app(|s| {
                    s.release_settings_press();
                    s.pressed = None;
                    s.finish_drag();
                });
                return 0;
            }
            WM_MOUSEWHEEL => {
                let mut p = POINT { x: x(lp), y: y(lp) };
                ScreenToClient(hwnd, &mut p);
                app(|s| s.wheel(p.x, p.y, (wp >> 16) as i16 as i32, wp & 8 != 0 || ctrl()));
                return 0;
            }
            WM_CONTEXTMENU => {
                if app(|s| s.settings.is_none()) == Some(true) {
                    PostMessageW(hwnd, app::SHELL, app::CONTEXT, 0);
                }
                return 0;
            }
            WM_DROPFILES => {
                let files = shell::dropped(wp as _);
                app(|s| {
                    if s.settings.is_some() {
                        return;
                    }
                    if files.is_empty() {
                        s.hint(tr("请拖入支持的图片文件", "Drop a supported image file"))
                    } else {
                        s.open(files)
                    }
                });
                return 0;
            }
            jobs::RESULT => {
                app(|s| s.accept());
                return 0;
            }
            WM_TIMER => {
                app(|s| s.on_timer(wp));
                return 0;
            }
            app::FLUSH_ZOOM => {
                app(App::flush_zoom);
                return 0;
            }
            app::SHELL => {
                external(hwnd, wp);
                return 0;
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                return 0;
            }
            _ => (),
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}
pub fn run(files: Vec<PathBuf>, start: i64, language: Option<crate::preferences::Language>) -> i32 {
    unsafe {
        // Let the image thread start while Windows returns the work area and DPI.
        let mut workers = Workers::new();
        let mut work = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0);
        let dpi = GetDpiForSystem().max(96);
        let width = dip(dpi, 1260)
            .min((work.right - work.left) * 88 / 100)
            .max(380);
        let height = dip(dpi, 795)
            .min((work.bottom - work.top) * 88 / 100)
            .max(270);
        if let Some(path) = files.first() {
            let port = Size::new(width as u32, (height - Layout::header(dpi)).max(1) as u32);
            workers.focus(Job::new(path.clone(), 0, Kind::Open, Goal::Open(port)));
        }
        // Let the first decoder run while we read the small preferences file.
        let prefs = crate::preferences::Preferences::load();
        crate::language::apply(language.unwrap_or(prefs.language));
        let instance = GetModuleHandleW(null());
        let icon = |size| LoadImageW(instance, 101usize as _, IMAGE_ICON, size, size, LR_SHARED);
        let class = w!("BlinkView.Native");
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS | CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: icon(32),
            hIconSm: icon(16),
            lpszClassName: class,
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 {
            return 3;
        }
        let test = std::env::var_os("BLINKVIEW_OFFSCREEN").is_some();
        let left = if test {
            -15000
        } else {
            work.left + (work.right - work.left - width) / 2
        };
        let top = if test {
            -15000
        } else {
            work.top + (work.bottom - work.top - height) / 2
        };
        let title = files.first().map(|p| shell::image_title(p));
        let hwnd = CreateWindowExW(
            if test {
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_ACCEPTFILES
            } else {
                WS_EX_ACCEPTFILES
            },
            class,
            title.as_ref().map_or(w!("BlinkView"), |s| s.as_ptr()),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            left,
            top,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return 4;
        }
        let dark = 1i32;
        DwmSetWindowAttribute(hwnd, 20, (&dark as *const i32).cast(), 4);
        let mut state = App::new(
            hwnd,
            client(hwnd),
            GetDpiForWindow(hwnd).max(96),
            start,
            workers,
            prefs,
        );
        state.initial(files);
        APP.with(|slot| *slot.borrow_mut() = Some(state));
        // A small image may already be ready. Include it in the very first paint.
        app(App::accept);
        ShowWindow(
            hwnd,
            if test {
                SW_SHOWNOACTIVATE
            } else {
                SW_SHOWNORMAL
            },
        );
        // ShowWindow can take long enough for the first request to finish.
        // Drain it now rather than painting another loading frame.
        app(App::accept);
        UpdateWindow(hwnd);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        APP.with(|slot| {
            slot.borrow_mut().take();
        });
        msg.wParam as i32
    }
}
