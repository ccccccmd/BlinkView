//! Single-window state. Decoders and directory enumeration never borrow UI state.
mod browser;
mod detail;
mod input;
mod render;
mod scene;
mod settings;
use crate::{
    cache::Cache,
    geometry::{Mode, Rect, Size, View},
    jobs::{Answer, Job, Kind, Workers},
    layout::{Act, Button, Layout, LayoutState, dip},
    metrics::Metrics,
    paint::{Canvas, Gpu, Symbols},
    pixels::{Failure, Frame, Goal},
};
use std::{mem, path::PathBuf, ptr::null, sync::Arc};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::*,
};

pub const FLUSH_ZOOM: u32 = WM_APP + 3;
pub const SHELL: u32 = WM_APP + 2;
pub const OPEN: usize = 1;
pub const FULL: usize = 2;
pub const MAX: usize = 3;
pub const MORE: usize = 4;
pub const ZOOM_MENU: usize = 5;
pub const SHOW_FILE: usize = 6;
pub const MIN: usize = 7;
pub const CONTEXT: usize = 8;
const HIDE: usize = 1;
const REFINE: usize = 2;
const IDLE: usize = 3;
const TIP: usize = 4;
const LOAD_HINT: usize = 5;
const TRIM: usize = 6;
const CACHE_IDLE_MS: u32 = 6000;
const HOVER: usize = 7;
const SAVED: usize = 8;
const STATS: usize = 9;

#[derive(Clone, Copy)]
pub enum Drag {
    Pan(i32, i32),
    Navigate,
}
pub struct App {
    pub hwnd: HWND,
    pub size: Size,
    pub dpi: u32,
    pub max: bool,
    pub full: bool,
    pub layout: Layout,
    pub view: Option<View>,
    pub files: crate::album::Album,
    pub current: usize,
    pub target: usize,
    pub turns: u8,
    pub displayed: Option<Arc<Frame>>,
    pub tile: Option<Frame>,
    previous_tile: Option<Frame>,
    pub fault: Option<Failure>,
    pub film: bool,
    pub info: bool,
    pub reading: bool,
    navigation: bool,
    opening_map: bool,
    pub sharp: bool,
    prefs: crate::preferences::Preferences,
    pub(crate) settings: Option<settings::Panel>,
    wheel_remainder: i32,
    pub help: bool,
    pub tools: bool,
    pub hovered: Option<Button>,
    pub pressed: Option<Button>,
    pub drag: Option<Drag>,
    pub toast: Option<String>,
    pub load_hint: bool,
    pub tooltip: bool,
    pub thumbs: Cache,
    pub pending: Option<Kind>,
    pub scanning: bool,
    workers: Workers,
    cache: Cache,
    direction: i32,
    flipped: bool,
    scroll: Option<usize>,
    need_scan: bool,
    explicit_selection: bool,
    selection: Option<Vec<PathBuf>>,
    queued: i32,
    wanted_turns: u8,
    zoom_queued: bool,
    last_motion: Option<std::time::Instant>,
    last_tile: Option<(crate::geometry::Area, u32)>,
    metrics: Metrics,
    mark: Option<&'static str>,
    symbols: Symbols,
    cells: crate::paint::Film,
    pub acceleration: bool,
    gpu: Option<Gpu>,
    failed_gpu: bool,
    changed: bool,
    opening: bool,
}
impl App {
    pub fn new(
        hwnd: HWND,
        size: Size,
        dpi: u32,
        start: i64,
        workers: Workers,
        prefs: crate::preferences::Preferences,
    ) -> Self {
        workers.attach(hwnd);
        let acceleration = std::env::var("BLINKVIEW_RENDERER").as_deref() == Ok("d2d");
        let state = Self {
            hwnd,
            size,
            dpi,
            max: false,
            full: false,
            layout: Layout::default(),
            view: None,
            files: Default::default(),
            current: 0,
            target: 0,
            turns: 0,
            wanted_turns: 0,
            displayed: None,
            tile: None,
            previous_tile: None,
            fault: None,
            film: false,
            info: false,
            reading: false,
            navigation: true,
            opening_map: false,
            sharp: prefs.sharp,
            prefs,
            settings: None,
            wheel_remainder: 0,
            help: false,
            tools: true,
            hovered: None,
            pressed: None,
            drag: None,
            toast: None,
            load_hint: false,
            tooltip: false,
            thumbs: {
                let mut cache = Cache::new(crate::cache::THUMB_MIB, 96);
                cache.reserve(crate::paint::Film::LIMIT);
                cache
            },
            pending: None,
            workers,
            cache: Cache::new(crate::cache::NEIGHBOR_MIB, 16),
            direction: 1,
            flipped: false,
            scroll: None,
            need_scan: false,
            explicit_selection: false,
            selection: None,
            scanning: false,
            queued: 0,
            metrics: Metrics::new(start),
            mark: None,
            symbols: Symbols::default(),
            cells: crate::paint::Film::default(),
            acceleration,
            gpu: None,
            failed_gpu: false,
            changed: false,
            opening: false,
            zoom_queued: false,
            last_motion: None,
            last_tile: None,
        };
        state.trace("window");
        state
    }
    pub fn trace(&self, stage: &str) {
        self.metrics.mark(
            stage,
            self.current + 1,
            self.cache.bytes()
                + self.thumbs.bytes()
                + self.cells.bytes
                + self.previous_tile.as_ref().map_or(0, Frame::cost),
            self.gpu.is_some(),
        )
    }
    pub fn dp(&self, v: i32) -> i32 {
        dip(self.dpi, v)
    }
    pub fn filename(&self, index: usize) -> String {
        if index >= self.files.len() {
            return String::new();
        }
        self.files
            .name(index)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
    pub fn hint(&mut self, s: impl Into<String>) {
        self.toast = Some(s.into());
        self.timer(TIP, 1750);
        self.redraw()
    }
    pub fn timer(&self, which: usize, ms: u32) {
        unsafe {
            SetTimer(self.hwnd, which, ms, None);
        }
    }
    fn stop(&self, which: usize) {
        unsafe {
            KillTimer(self.hwnd, which);
        }
    }
    pub fn redraw(&self) {
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }
    // A pan or zoom leaves the title bar and the filmstrip unchanged.
    fn redraw_view(&self) {
        self.redraw_part(self.layout.port);
        self.redraw_part(self.layout.panel);
    }
    pub fn redraw_part(&self, r: Rect) {
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        let rect = RECT {
            left: r.x,
            top: r.y,
            right: r.r(),
            bottom: r.b(),
        };
        unsafe {
            InvalidateRect(self.hwnd, &rect, 0);
        }
    }
    pub fn external(&self, what: usize) {
        unsafe {
            PostMessageW(self.hwnd, SHELL, what, 0);
        }
    }
    fn layout(&mut self) {
        let end = self.view.as_ref().is_some_and(|v| v.progress() > 0.98);
        let active = self.displayed.is_some();
        let mut l = Layout::build(
            self.size,
            self.dpi,
            LayoutState {
                full: self.full,
                film: self.film,
                info: self.info,
                reader: self.reading,
                navigation: self.navigation,
                tools: self.tools,
                end,
                current: self.current,
                total: self.files.len(),
                scroll: self.scroll,
                has_image: active,
            },
        );
        if !active && self.pending == Some(Kind::Open) && self.fault.is_none() {
            l.buttons.retain(|b| b.rect != l.empty);
        }
        if let Some(v) = &mut self.view {
            v.resize(l.port)
        }
        self.layout = l;
        if self
            .hovered
            .is_some_and(|b| !self.layout.buttons.contains(&b))
        {
            self.hovered = None;
            self.tooltip = false
        }
    }
    pub fn resized(&mut self, s: Size, dpi: u32, max: bool) {
        if s.w == 0 || s.h == 0 {
            return;
        }
        if self.dpi != dpi {
            self.thumbs.clear();
            self.cells = Default::default();
        }
        self.size = s;
        self.dpi = dpi;
        self.max = max;
        self.layout();
        if let Some(v) = &self.view {
            self.reading = v.reading
        }
        self.redraw();
        self.timer(REFINE, 125);
        if self.film {
            self.timer(IDLE, 210)
        }
    }
}
