//! Translate keys and deferred shell actions without nested mutable borrows.
use super::*;
pub(super) fn keyboard(key: usize, repeat: bool) {
    use Act::*;
    let code = key as u16;
    let control = ctrl();
    if repeat && code == VK_ESCAPE {
        return;
    }
    if control && code == 0x57 {
        if !repeat {
            app(|s| s.act(Close));
        }
        return;
    }
    if app(|s| s.settings_key(code, repeat)) == Some(true) {
        return;
    }
    if control {
        if !repeat {
            match code {
                VK_OEM_COMMA => {
                    app(App::show_settings);
                }
                0x4f => {
                    app(|s| s.act(Open));
                }
                0x43 => {
                    app(|s| s.act(Copy));
                }
                0x4c => {
                    app(|s| s.hint(crate::language::toggle()));
                }
                _ => (),
            }
        }
        return;
    }
    if code == VK_ESCAPE {
        app(|s| {
            if s.help {
                s.act(Keys)
            } else if s.full {
                s.act(Full)
            } else {
                s.act(Close)
            }
        });
        return;
    }
    let action = match code {
        VK_LEFT => Prev,
        VK_RIGHT | VK_SPACE => Next,
        VK_HOME => Top,
        VK_END => Bottom,
        VK_PRIOR => Up,
        VK_NEXT => Down,
        VK_UP | VK_DOWN => {
            app(|s| {
                if s.reading {
                    s.scroll_by(s.dp(if code == VK_UP { 60 } else { -60 }) as f64)
                } else {
                    s.act(if code == VK_UP { Prev } else { Next })
                }
            });
            return;
        }
        VK_ADD | VK_OEM_PLUS => Plus,
        VK_SUBTRACT | VK_OEM_MINUS => Minus,
        0x30 | VK_NUMPAD0 => Fit,
        0x31 | VK_NUMPAD1 => One,
        0x57 => Width,
        0x52 => Rotate,
        0x47 => Film,
        0x49 => Info,
        0x50 => Sharp,
        0x53 => {
            if !repeat {
                app(App::show_settings);
            }
            return;
        }
        VK_F11 | VK_RETURN | 0x46 => Full,
        VK_F5 => Refresh,
        VK_F1 | VK_OEM_2 => Keys,
        _ => return,
    };
    if repeat && !matches!(action, Prev | Next | Plus | Minus | Up | Down) {
        return;
    }
    app(|s| s.act(action));
}
fn toggle_full(hwnd: HWND) {
    unsafe {
        let mut place = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let flags = SWP_FRAMECHANGED | SWP_NOOWNERZORDER | SWP_NOZORDER | SWP_NOACTIVATE;
        if !FULL.get() {
            if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) == 0
                || GetWindowPlacement(hwnd, &mut place) == 0
            {
                return;
            }
            RESTORE.set(Some(place));
            FULL.set(true);
            app(|s| {
                s.full = true;
            });
            SetWindowLongPtrW(
                hwnd,
                GWL_STYLE,
                (WS_POPUP | WS_VISIBLE | WS_CLIPCHILDREN) as isize,
            );
            let m = info.rcMonitor;
            SetWindowPos(
                hwnd,
                null_mut(),
                m.left,
                m.top,
                m.right - m.left,
                m.bottom - m.top,
                flags,
            );
        } else {
            FULL.set(false);
            app(|s| {
                s.full = false;
            });
            SetWindowLongPtrW(
                hwnd,
                GWL_STYLE,
                (WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_CLIPCHILDREN) as isize,
            );
            if let Some(saved) = RESTORE.take() {
                SetWindowPlacement(hwnd, &saved);
            }
            SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                0,
                0,
                flags | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
        app(|s| s.resized(client(hwnd), GetDpiForWindow(hwnd), IsZoomed(hwnd) != 0));
    }
}
pub(super) fn external(hwnd: HWND, cmd: usize) {
    match cmd {
        app::OPEN => {
            let files = shell::choose(hwnd);
            if !files.is_empty() {
                app(|s| s.open(files));
            }
        }
        app::MIN => unsafe {
            ShowWindow(hwnd, SW_MINIMIZE);
        },
        app::MAX => {
            if FULL.get() {
                toggle_full(hwnd)
            } else {
                unsafe {
                    ShowWindow(
                        hwnd,
                        if IsZoomed(hwnd) != 0 {
                            SW_RESTORE
                        } else {
                            SW_MAXIMIZE
                        },
                    );
                }
            }
        }
        app::FULL => toggle_full(hwnd),
        app::SHOW_FILE => {
            if let Some(Some(path)) =
                app(|s| (!s.files.is_empty()).then(|| s.files.path(s.current)))
            {
                shell::reveal(&path)
            }
        }
        app::MORE | app::ZOOM_MENU | app::CONTEXT => {
            let scale = cmd == app::ZOOM_MENU;
            let Some((mut pt, state)) = app(|s| {
                let b = s
                    .layout
                    .buttons
                    .iter()
                    .find(|b| b.action == if scale { Act::Percent } else { Act::More });
                let mut p = cursor(hwnd);
                if cmd != app::CONTEXT
                    && let Some(button) = b
                {
                    p = POINT {
                        x: button.rect.center().0,
                        y: if scale {
                            button.rect.y - s.dp(6)
                        } else {
                            button.rect.b()
                        },
                    };
                }
                (
                    p,
                    shell::MenuState {
                        loaded: s.displayed.is_some(),
                        film: s.film,
                        sharp: s.sharp,
                        reader: s.reading,
                        full: s.full,
                        acceleration: s.acceleration,
                        refresh: !s.files.is_empty(),
                    },
                )
            }) else {
                return;
            };
            unsafe {
                ClientToScreen(hwnd, &mut pt);
            }
            if let Some(a) = shell::popup(hwnd, pt, scale, state) {
                app(|s| match a {
                    shell::Selection::Settings => s.show_settings(),
                    shell::Selection::Zoom(k) => s.set_zoom(k),
                    shell::Selection::Button(act) => s.act(act),
                    shell::Selection::ToggleLanguage => s.hint(crate::language::toggle()),
                });
            }
        }
        _ => (),
    }
}
