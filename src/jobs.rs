//! Latest-request scheduling. No decoding, directory enumeration or sorting on the UI thread.
use crate::{
    album::{sort, sort_names, supported},
    codec::Decoder,
    pixels::{Failure, Frame, Goal, Result},
};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};
pub const RESULT: u32 = WM_APP + 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Open,
    Tile,
    Copy,
    Prefetch,
    Thumb,
}
#[derive(Clone)]
pub struct Job {
    pub path: PathBuf,
    pub turns: u8,
    pub kind: Kind,
    pub goal: Goal,
    pub rotate: Option<Arc<Frame>>,
}
impl Job {
    pub fn new(path: &Path, turns: u8, kind: Kind, goal: Goal) -> Self {
        Self {
            path: path.to_path_buf(),
            turns,
            kind,
            goal,
            rotate: None,
        }
    }
}
pub enum Answer {
    Loaded {
        job: Job,
        frame: Result<Frame>,
        ticket: u64,
    },
    Album {
        items: Vec<PathBuf>,
        start: usize,
        token: u64,
    },
}
#[derive(Clone)]
struct Inbox {
    hwnd: Arc<OnceLock<usize>>,
    tx: Sender<Answer>,
}
impl Inbox {
    fn send(&self, a: Answer) {
        if self.tx.send(a).is_ok() {
            self.wake();
        }
    }
    fn wake(&self) {
        if let Some(&hwnd) = self.hwnd.get() {
            unsafe {
                PostMessageW(hwnd as HWND, RESULT, 0, 0);
            }
        }
    }
}
struct Lane {
    state: Mutex<Pending>,
    notify: Condvar,
    closed: AtomicBool,
}
#[derive(Default)]
struct Pending {
    batch: VecDeque<(u64, Job)>,
    since: Option<Instant>,
}
impl Lane {
    fn start(name: &str, desk: Inbox, epoch: Arc<AtomicU64>, low: bool) -> Arc<Self> {
        let lane = Arc::new(Self {
            state: Mutex::new(Pending::default()),
            notify: Condvar::new(),
            closed: AtomicBool::new(false),
        });
        let work = lane.clone();
        thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                if low {
                    use windows_sys::Win32::System::Threading::{
                        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
                    };
                    unsafe {
                        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
                    }
                }
                let mut decoder = Decoder::default();
                loop {
                    let (ticket, mut job) = {
                        let mut state = work.state.lock().unwrap();
                        state.since = None;
                        while state.batch.is_empty() && !work.closed.load(Ordering::Acquire) {
                            state = work.notify.wait(state).unwrap();
                        }
                        if work.closed.load(Ordering::Acquire) {
                            return;
                        }
                        state.since = Some(Instant::now());
                        state.batch.pop_front().unwrap()
                    };
                    let stale = || {
                        epoch.load(Ordering::Relaxed) != ticket
                            || work.closed.load(Ordering::Relaxed)
                    };
                    if stale() {
                        continue;
                    }
                    let rotate = job.rotate.take();
                    let publish = |frame| {
                        if !stale() && job.kind == Kind::Open {
                            desk.send(Answer::Loaded {
                                job: job.clone(),
                                frame: Ok(frame),
                                ticket,
                            });
                        }
                    };
                    let frame = if let Some(source) = rotate {
                        source.clockwise(&stale)
                    } else {
                        decoder.decode(&job.path, job.goal, job.turns, &stale, &publish)
                    };
                    if !stale() && !matches!(frame, Err(Failure::Cancelled)) {
                        desk.send(Answer::Loaded { job, frame, ticket });
                    }
                }
            })
            .expect("Unable to create image worker");
        lane
    }
    fn set(&self, id: u64, jobs: impl IntoIterator<Item = Job>) {
        let mut p = self.state.lock().unwrap();
        p.batch.clear();
        p.batch.extend(jobs.into_iter().map(|job| (id, job)));
        self.notify.notify_one();
    }
    fn blocked(&self) -> bool {
        self.state
            .lock()
            .unwrap()
            .since
            .is_some_and(|t| t.elapsed() > Duration::from_millis(180))
    }
    fn clear(&self) {
        self.state.lock().unwrap().batch.clear()
    }
    fn stop(&self) {
        self.closed.store(true, Ordering::Release);
        self.clear();
        self.notify.notify_all()
    }
}

pub struct Workers {
    load: Arc<Lane>,
    idle: Option<Arc<Lane>>,
    epoch: Arc<AtomicU64>,
    album: Arc<AtomicU64>,
    inbox: Inbox,
    rx: Receiver<Answer>,
}
impl Workers {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let inbox = Inbox {
            hwnd: Arc::new(OnceLock::new()),
            tx,
        };
        let epoch = Arc::new(AtomicU64::new(0));
        Self {
            load: Lane::start("image", inbox.clone(), epoch.clone(), false),
            idle: None,
            epoch,
            album: Arc::new(AtomicU64::new(0)),
            inbox,
            rx,
        }
    }
    pub fn attach(&self, hwnd: HWND) {
        self.inbox
            .hwnd
            .set(hwnd as usize)
            .expect("one window per inbox");
        // A tiny image can finish before CreateWindowExW returns.
        self.inbox.wake();
    }
    fn spare(&mut self) -> &Arc<Lane> {
        self.idle.get_or_insert_with(|| {
            Lane::start("auxiliary", self.inbox.clone(), self.epoch.clone(), true)
        })
    }
    pub fn invalidate(&mut self) -> u64 {
        let ticket = self.epoch.fetch_add(1, Ordering::AcqRel) + 1;
        self.load.clear();
        if let Some(idle) = &self.idle {
            idle.clear()
        }
        ticket
    }
    pub fn focus(&mut self, job: Job) {
        let id = self.invalidate();
        // A stale file read or an uninterruptible system codec must not hold up the new target.
        if job.kind == Kind::Open && self.load.blocked() && !self.spare().blocked() {
            self.spare().set(id, [job]);
        } else {
            self.load.set(id, [job])
        }
    }
    pub fn idle(&mut self, jobs: Vec<Job>) {
        if !jobs.is_empty() {
            let e = self.epoch.load(Ordering::Acquire);
            self.spare().set(e, jobs);
        }
    }
    pub fn cancel_album(&self) {
        self.album.fetch_add(1, Ordering::AcqRel);
    }
    pub fn scan(&self, path: PathBuf, selection: Option<Vec<PathBuf>>) {
        let id = self.album.fetch_add(1, Ordering::AcqRel) + 1;
        let token = self.album.clone();
        let dest = self.inbox.clone();
        let fallback = path.clone();
        let spawned = thread::Builder::new()
            .name("directory".into())
            .spawn(move || {
                let from_directory = selection.is_none();
                let mut items = selection.unwrap_or_default();
                let current = || id == token.load(Ordering::Acquire);
                if from_directory
                    && let Some(folder) = path.parent()
                    && let Ok(dir) = std::fs::read_dir(folder)
                {
                    for file in dir.flatten() {
                        if !current() {
                            return;
                        }
                        let name = file.file_name();
                        if supported(Path::new(&name))
                            && file.file_type().is_ok_and(|t| !t.is_dir())
                        {
                            items.push(PathBuf::from(name))
                        }
                    }
                    if !current() {
                        return;
                    }
                    sort_names(&mut items);
                    for item in &mut items {
                        if !current() {
                            return;
                        }
                        *item = folder.join(&*item);
                    }
                } else if !from_directory {
                    sort(&mut items);
                }
                if !current() {
                    return;
                }
                let start = items
                    .iter()
                    .position(|p| p == &path)
                    .or_else(|| {
                        items
                            .iter()
                            .position(|p| p.as_os_str().eq_ignore_ascii_case(path.as_os_str()))
                    })
                    .unwrap_or_else(|| {
                        items.insert(0, path);
                        0
                    });
                if current() {
                    dest.send(Answer::Album {
                        items,
                        start,
                        token: id,
                    })
                }
            });
        if spawned.is_err() {
            self.inbox.send(Answer::Album {
                items: vec![fallback],
                start: 0,
                token: id,
            });
        }
    }
    pub fn next(&self) -> Option<Answer> {
        while let Ok(msg) = self.rx.try_recv() {
            match &msg {
                Answer::Loaded { ticket, .. } if *ticket != self.epoch.load(Ordering::Acquire) => {
                    continue;
                }
                Answer::Album { token, .. } if *token != self.album.load(Ordering::Acquire) => {
                    continue;
                }
                _ => return Some(msg),
            }
        }
        None
    }
}
impl Drop for Workers {
    fn drop(&mut self) {
        self.cancel_album();
        self.load.stop();
        if let Some(idle) = &self.idle {
            idle.stop()
        }
        // No blocking joins. Closing the last top-level window exits this process.
    }
}
