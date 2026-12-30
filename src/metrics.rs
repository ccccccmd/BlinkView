//! Opt-in stdout measurements. No paths, filenames, image content or persistent logs.
use std::io::Write;
use windows_sys::Win32::System::{
    Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
    ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
    Threading::GetCurrentProcess,
};
pub fn tick() -> i64 {
    let mut q = 0;
    unsafe { QueryPerformanceCounter(&mut q) };
    q
}
pub struct Metrics {
    start: i64,
    hz: i64,
    request: i64,
    pub active: bool,
    pub controls_drawn: bool,
}
impl Metrics {
    pub fn new(start: i64) -> Self {
        let active = std::env::var_os("BLINKVIEW_TRACE").is_some();
        let mut hz = 0;
        if active {
            unsafe { QueryPerformanceFrequency(&mut hz) };
        }
        Self {
            start,
            hz,
            request: start,
            active,
            controls_drawn: false,
        }
    }
    pub fn next(&mut self) {
        if self.active {
            self.request = tick()
        }
    }
    pub fn mark(&self, stage: &str, index: usize, cached: usize, gpu: bool) {
        if !self.active {
            return;
        }
        let now = tick();
        let mut m = PROCESS_MEMORY_COUNTERS_EX {
            cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        unsafe {
            K32GetProcessMemoryInfo(
                GetCurrentProcess(),
                (&mut m as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                m.cb,
            );
        }
        let us = |time| (now - time) * 1_000_000 / self.hz;
        let _ = writeln!(
            std::io::stdout().lock(),
            "{stage},{index},{},{},{},{},{},{},{},{},{},{}",
            us(self.start),
            us(self.request),
            m.PrivateUsage,
            m.PeakPagefileUsage,
            m.WorkingSetSize,
            m.PeakWorkingSetSize,
            cached,
            now,
            self.hz,
            gpu as u8
        );
    }
}
