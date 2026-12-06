//! The host's queues and its UI thread.
//!
//! One [`Host`] per process: the Java side's commands go into a queue the
//! UI thread ([`crate::ui`]) drains after a wake-up message; its events go
//! into a queue the Java bridge thread reads ([`Host::next_event`]). The
//! UI thread never waits for the Java side, so a slow or blocked app
//! thread cannot stall the WebView2 thread (whose windows are children of
//! the task window and share its input queue).

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::proto::Command;

/// Puts a host window into the app's task window (the compositor's
/// `AdoptChild`); true when it is a child of the task window now.
pub type Adopter = Box<dyn Fn(isize) -> bool + Send + Sync>;

/// Where the views' host windows go.
pub enum Parent {
    /// They stay top-level windows of this process (tests, a process
    /// without a window).
    None,
    /// sysd owns the task window (`window_owner = "sysd"`, ADR 0055): each
    /// host window starts as a hidden popup and another process makes it a
    /// child of the task window (sysd's compositor, over the window
    /// channel).
    Adopted(Adopter),
    /// The app process owns its task window (`window_owner = "app"`, ADR
    /// 0172): each host window is created as a child of this window, the
    /// handle of a window on the same desktop at the integrity level of
    /// this process. Nothing is adopted and no other process takes part.
    Window(isize),
}

/// The process's WebView configuration, set by andruna-app at start.
pub struct Config {
    /// WebView2's user data folder: the app's own data directory
    /// (`app_webview`), so each package has its own profile.
    pub user_data: PathBuf,
    /// Where host windows go.
    pub parent: Parent,
}

static CONFIG: OnceLock<Config> = OnceLock::new();

/// The task's surfaces above its main surface, in client pixels (the
/// compositor's occluders, ADR 0116).
static OCCLUDERS: Mutex<Vec<[i32; 4]>> = Mutex::new(Vec::new());

/// Sets the occluder rectangles; views in the main window are clipped by
/// them.
pub fn set_occluders(rects: Vec<[i32; 4]>) {
    *OCCLUDERS.lock().unwrap_or_else(|e| e.into_inner()) = rects;
    if let Some(h) = HOST.get() {
        h.send(Command::Reclip, Vec::new());
    }
}

pub(crate) fn occluders() -> Vec<[i32; 4]> {
    OCCLUDERS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Where the app's area is in the task window (the compositor's content
/// area, ADR 0163): views give their frames in app pixels, their host
/// windows are placed in client pixels and kept inside the area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContentArea {
    /// Left, top, right, bottom in the task window's client pixels: below
    /// the title bar, above the bottom bar, inside a letterbox.
    pub rect: [i32; 4],
    /// App pixels to client pixels.
    pub scale: f32,
}

/// The app's area, once the compositor sent it.
static CONTENT: Mutex<Option<ContentArea>> = Mutex::new(None);

/// Sets where the app's area is in the task window (`area`: left, top,
/// right, bottom; empty while the window is not laid out) and the
/// occluder rectangles, and places the views again.
pub fn set_task_layout(area: [i32; 4], scale: f32, rects: Vec<[i32; 4]>) {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let known = area[2] > area[0] && area[3] > area[1];
    *CONTENT.lock().unwrap_or_else(|e| e.into_inner()) =
        known.then_some(ContentArea { rect: area, scale });
    set_occluders(rects);
}

pub(crate) fn content() -> Option<ContentArea> {
    *CONTENT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Sets the configuration (once; later calls are ignored).
pub fn configure(config: Config) -> bool {
    CONFIG.set(config).is_ok()
}

pub(crate) fn config() -> Option<&'static Config> {
    CONFIG.get()
}

pub(crate) struct Shared {
    commands: Mutex<VecDeque<(Command, Vec<u8>)>>,
    events: Mutex<VecDeque<Value>>,
    changed: Condvar,
    /// The UI thread's message window (0 until it exists).
    pub(crate) wake: AtomicIsize,
}

impl Shared {
    pub(crate) fn take_commands(&self) -> Vec<(Command, Vec<u8>)> {
        self.commands
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain(..)
            .collect()
    }

    pub(crate) fn emit(&self, event: Value) {
        self.events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push_back(event);
        self.changed.notify_all();
    }
}

/// The process's WebView host.
pub struct Host {
    shared: Arc<Shared>,
}

static HOST: OnceLock<Host> = OnceLock::new();

impl Host {
    /// The process's host, started on first use.
    pub fn get() -> &'static Host {
        HOST.get_or_init(|| {
            let shared = Arc::new(Shared {
                commands: Mutex::new(VecDeque::new()),
                events: Mutex::new(VecDeque::new()),
                changed: Condvar::new(),
                wake: AtomicIsize::new(0),
            });
            let s = shared.clone();
            let started = Arc::new((Mutex::new(false), Condvar::new()));
            let st = started.clone();
            let spawned = std::thread::Builder::new()
                .name("andruna-webview".into())
                .spawn(move || crate::ui::run(s, st));
            if spawned.is_ok() {
                // Wait for the message window, so the first command's
                // wake-up is not lost.
                let (m, c) = &*started;
                let g = m.lock().unwrap_or_else(|e| e.into_inner());
                let _ = c.wait_timeout_while(g, Duration::from_secs(10), |ready| !*ready);
            }
            Host { shared }
        })
    }

    /// Queues a command for the UI thread.
    pub fn send(&self, command: Command, data: Vec<u8>) {
        self.shared
            .commands
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push_back((command, data));
        crate::ui::wake(self.shared.wake.load(Ordering::Acquire));
    }

    /// The next event, waiting up to `timeout`.
    pub fn next_event(&self, timeout: Duration) -> Option<Value> {
        let end = Instant::now() + timeout;
        let mut q = self.shared.events.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(e) = q.pop_front() {
                return Some(e);
            }
            let left = end.checked_duration_since(Instant::now())?;
            q = self
                .shared
                .changed
                .wait_timeout(q, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
}
