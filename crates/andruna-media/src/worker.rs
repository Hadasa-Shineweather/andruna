//! A thread that owns Media Foundation objects (an extractor's source
//! reader, a codec's transform) and runs the jobs given to it, so guest
//! threads never call COM. The thread is in the multithreaded apartment
//! with Media Foundation started for its lifetime.

use std::sync::mpsc;
use std::thread::JoinHandle;

use windows::Win32::Media::MediaFoundation::{MF_VERSION, MFSTARTUP_LITE, MFShutdown, MFStartup};

type Job<T> = Box<dyn FnOnce(&mut T) + Send>;

/// The worker; dropping it ends the thread after the jobs already given.
pub struct Worker<T: 'static> {
    tx: Option<mpsc::Sender<Job<T>>>,
    thread: Option<JoinHandle<()>>,
}

/// Media Foundation started on the current thread, shut down on drop.
pub struct MfThread {
    _com: crate::wasapi::ComThread,
    started: bool,
}

impl MfThread {
    pub fn init() -> MfThread {
        let com = crate::wasapi::ComThread::init();
        // SAFETY: balanced by MFShutdown in Drop when it succeeded.
        let started = unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) }.is_ok();
        MfThread { _com: com, started }
    }

    pub fn ok(&self) -> bool {
        self.started
    }
}

impl Drop for MfThread {
    fn drop(&mut self) {
        if self.started {
            // SAFETY: balances the successful MFStartup of this thread.
            let _ = unsafe { MFShutdown() };
        }
    }
}

impl<T: 'static> Worker<T> {
    /// Starts the thread; `init` makes its state there.
    pub fn spawn(name: &str, init: impl FnOnce() -> T + Send + 'static) -> Result<Worker<T>, i32> {
        let (tx, rx) = mpsc::channel::<Job<T>>();
        let thread = std::thread::Builder::new()
            .name(name.to_string())
            .spawn(move || {
                let mf = MfThread::init();
                if !mf.ok() {
                    return;
                }
                let mut state = init();
                for job in rx {
                    job(&mut state);
                }
                drop(state);
                drop(mf);
            })
            .map_err(|_| crate::errno::ENOMEM)?;
        Ok(Worker {
            tx: Some(tx),
            thread: Some(thread),
        })
    }

    /// Runs `f` on the thread without waiting.
    pub fn post(&self, f: impl FnOnce(&mut T) + Send + 'static) -> bool {
        self.tx
            .as_ref()
            .is_some_and(|tx| tx.send(Box::new(f)).is_ok())
    }

    /// Runs `f` on the thread and returns its result (`None` when the
    /// thread is gone).
    pub fn call<R: Send + 'static>(
        &self,
        f: impl FnOnce(&mut T) -> R + Send + 'static,
    ) -> Option<R> {
        let (rtx, rrx) = mpsc::sync_channel(1);
        if !self.post(move |s| {
            let _ = rtx.send(f(s));
        }) {
            return None;
        }
        rrx.recv().ok()
    }
}

impl<T: 'static> Drop for Worker<T> {
    fn drop(&mut self) {
        self.tx = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
