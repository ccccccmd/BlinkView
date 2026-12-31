//! Opt-in allocator accounting for the x64 Windows heap experiment.
//! Snapshots are requested from the UI thread at quiescent boundaries.
//! The file contains counts and sizes only. No addresses or allocation contents.
use std::alloc::{GlobalAlloc, Layout, System};
use std::io::{self, Write};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use windows_sys::Win32::{
    Foundation::{ERROR_NO_MORE_ITEMS, GetLastError, HANDLE},
    System::{
        Memory::{
            GetProcessHeaps, HEAP_SUMMARY, HeapLock, HeapSummary, HeapUnlock, HeapWalk,
            PROCESS_HEAP_ENTRY,
        },
        ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
        Threading::GetCurrentProcess,
    },
};

pub const SNAPSHOT: u32 = 0x805b;
pub const CLOSED: usize = 99999;
const MAX_HEAPS: usize = 128;

#[global_allocator]
static ALLOCATOR: Counting = Counting;
static BLOCKS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn allocated(p: *mut u8, n: usize) -> *mut u8 {
    if !p.is_null() {
        BLOCKS.fetch_add(1, Relaxed);
        BYTES.fetch_add(n, Relaxed);
    }
    p
}

// SAFETY: forward the original pointer, layout and alignment to System.
// Only successful operations change counters. Never allocate in the hooks.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        allocated(unsafe { System.alloc(layout) }, layout.size())
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        allocated(unsafe { System.alloc_zeroed(layout) }, layout.size())
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        BYTES.fetch_sub(layout.size(), Relaxed);
        BLOCKS.fetch_sub(1, Relaxed);
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let result = unsafe { System.realloc(ptr, layout, size) };
        if !result.is_null() {
            BYTES.fetch_add(size.wrapping_sub(layout.size()), Relaxed);
        }
        result
    }
}

#[derive(Default)]
struct Totals {
    busy: u64,
    free: u64,
    committed: u64,
    blocks: u64,
    large: u64,
    // Separate exact 256-byte blocks from changes elsewhere in this bucket.
    small: [u64; 2],
    exact: u64,
    summary_gap: i64,
}

impl Totals {
    fn visit(&mut self, handle: HANDLE) -> bool {
        const REGION: u16 = 1;
        const UNCOMMITTED: u16 = 2;
        const BUSY: u16 = 4;
        let mut summary = HEAP_SUMMARY {
            cb: size_of::<HEAP_SUMMARY>() as u32,
            ..Default::default()
        };
        let mut entry = PROCESS_HEAP_ENTRY::default();
        let start = self.busy;
        // SAFETY: handle comes from this process's current heap list. While
        // locked, walk with a stack-only buffer, no formatting or callbacks.
        unsafe {
            if HeapSummary(handle, 0, &mut summary) == 0 || HeapLock(handle) == 0 {
                return false;
            }
            while HeapWalk(handle, &mut entry) != 0 {
                let bytes = u64::from(entry.cbData);
                if entry.wFlags & BUSY != 0 {
                    self.blocks += 1;
                    self.busy += bytes;
                    if bytes >= 65536 {
                        self.large += bytes;
                    }
                    if (256..512).contains(&bytes) {
                        self.small[0] += 1;
                        self.small[1] += bytes;
                        self.exact += u64::from(bytes == 256);
                    }
                } else if entry.wFlags & (REGION | UNCOMMITTED) == 0 {
                    self.free += bytes;
                }
            }
            let done = GetLastError() == ERROR_NO_MORE_ITEMS;
            if HeapUnlock(handle) == 0 || !done {
                return false;
            }
        }
        self.committed += summary.cbCommitted as u64;
        // The two calls are not atomic. Surface differences to the reader.
        self.summary_gap += ((self.busy - start) as i64 - summary.cbAllocated as i64).abs();
        true
    }
}

pub fn snapshot(id: usize) -> bool {
    let live = BYTES.load(Relaxed);
    let objects = BLOCKS.load(Relaxed);
    let mut mem = PROCESS_MEMORY_COUNTERS_EX {
        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    let mut heaps = [std::ptr::null_mut(); MAX_HEAPS];
    // SAFETY: the buffers and sizes match the two Win32 calls.
    let n = unsafe {
        if K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&mut mem as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
            mem.cb,
        ) == 0
        {
            return false;
        }
        GetProcessHeaps(MAX_HEAPS as u32, heaps.as_mut_ptr()) as usize
    };
    let mut totals = Totals::default();
    if n == 0 || n > MAX_HEAPS || !heaps[..n].iter().all(|&h| totals.visit(h)) {
        return false;
    }
    let Some(path) = std::env::var_os("BLINKVIEW_HEAP_CSV") else {
        return false;
    };
    let save = || -> io::Result<()> {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        let mut writer = io::BufWriter::new(file);
        writeln!(
            writer,
            "{id},{live},{objects},{n},{},{},{},{},{},{},{},{},{},{},{}",
            mem.PrivateUsage,
            mem.PeakPagefileUsage,
            totals.busy,
            totals.free,
            totals.committed,
            totals.blocks,
            totals.large,
            totals.small[0],
            totals.small[1],
            totals.exact,
            totals.summary_gap
        )?;
        writer.flush()
    };
    save().is_ok()
}
