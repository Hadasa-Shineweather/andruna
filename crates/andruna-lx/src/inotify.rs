//! inotify: `inotify_init1`, `inotify_add_watch`, `inotify_rm_watch` and
//! reading events, on Windows directory change notification
//! (`ReadDirectoryChangesExW`, [`crate::sys::notify`]).
//!
//! An inotify descriptor is an lx object with a queue of Linux
//! `struct inotify_event` records; `read`, `poll`, `epoll`, `select` and
//! `FIONREAD` work on it as on Linux. Each watch has a thread that waits
//! for changes in the watched directory (for a watched file: in its
//! directory, keeping the changes to that name) and turns them into
//! events:
//!
//! | Windows | Linux |
//! | --- | --- |
//! | added | `IN_CREATE` |
//! | removed | `IN_DELETE` (`IN_DELETE_SELF` and `IN_IGNORED` for a watched file) |
//! | renamed (old and new name) | `IN_MOVED_FROM`, `IN_MOVED_TO` with one cookie |
//! | modified, write time changed | `IN_MODIFY` |
//! | modified, write time unchanged | `IN_ATTRIB` |
//! | the directory cannot be watched any more (removed) | `IN_DELETE_SELF`, `IN_IGNORED` |
//! | changes lost | `IN_Q_OVERFLOW` |
//!
//! `IN_ISDIR` is set from the entry's attributes. `IN_ONESHOT`,
//! `IN_ONLYDIR`, `IN_DONT_FOLLOW`, `IN_MASK_ADD`, `IN_MASK_CREATE` and
//! `IN_EXCL_UNLINK` (nothing to exclude: removed names are not reported
//! later) are honored; a second watch of the same file returns the same
//! watch descriptor, as on Linux. Identical events that follow each
//! other unread are merged into one, as Linux does.
//!
//! # Deviations from Linux
//!
//! - `IN_ACCESS`, `IN_OPEN`, `IN_CLOSE_WRITE`, `IN_CLOSE_NOWRITE` and
//!   `IN_MOVE_SELF` are accepted in masks but never reported: Windows does
//!   not report opens, closes or reads, nor the move of a watched
//!   directory itself.
//! - Events arrive asynchronously, a few milliseconds after the change,
//!   where Linux queues them before the system call that caused them
//!   returns.
//! - A change Windows reports as a modification is `IN_MODIFY` when the
//!   file's write time changed and `IN_ATTRIB` otherwise, so a write that
//!   does not move the write time (for example within the time
//!   resolution) is reported as `IN_ATTRIB`. A report in which neither the
//!   write time, the size nor the attributes changed is dropped (Windows
//!   repeats entries when it updates the directory's copy of their
//!   metadata), so a `chmod` (stored in an extended attribute) is not
//!   reported.
//! - Changes to a subdirectory's attributes are not reported (Windows
//!   reports a subdirectory as modified when its entries change, which
//!   Linux does not report in the parent, and lx cannot tell them apart).
//! - Each watch uses a thread.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use crate::errno::{Errno, SysResult};
use crate::fd::{FDS, FileOps, OpenFile};
use crate::linux::fcntl::{O_CLOEXEC, O_NONBLOCK, O_RDONLY};
use crate::linux::poll::*;
use crate::linux::stat::StatData;
use crate::sys::OwnedHandle;
use crate::sys::notify::{self as os, Change, Wait};
use crate::util::{UserBuf, lock};
use crate::waitq;

pub const IN_ACCESS: u32 = 0x1;
pub const IN_MODIFY: u32 = 0x2;
pub const IN_ATTRIB: u32 = 0x4;
pub const IN_CLOSE_WRITE: u32 = 0x8;
pub const IN_CLOSE_NOWRITE: u32 = 0x10;
pub const IN_OPEN: u32 = 0x20;
pub const IN_MOVED_FROM: u32 = 0x40;
pub const IN_MOVED_TO: u32 = 0x80;
pub const IN_CREATE: u32 = 0x100;
pub const IN_DELETE: u32 = 0x200;
pub const IN_DELETE_SELF: u32 = 0x400;
pub const IN_MOVE_SELF: u32 = 0x800;
pub const IN_ALL_EVENTS: u32 = 0xfff;
pub const IN_UNMOUNT: u32 = 0x2000;
pub const IN_Q_OVERFLOW: u32 = 0x4000;
pub const IN_IGNORED: u32 = 0x8000;
pub const IN_ONLYDIR: u32 = 0x0100_0000;
pub const IN_DONT_FOLLOW: u32 = 0x0200_0000;
pub const IN_EXCL_UNLINK: u32 = 0x0400_0000;
pub const IN_MASK_CREATE: u32 = 0x1000_0000;
pub const IN_MASK_ADD: u32 = 0x2000_0000;
pub const IN_ISDIR: u32 = 0x4000_0000;
pub const IN_ONESHOT: u32 = 0x8000_0000;
pub const IN_NONBLOCK: u32 = O_NONBLOCK;
pub const IN_CLOEXEC: u32 = O_CLOEXEC;

/// `/proc/sys/fs/inotify/max_queued_events`.
pub const MAX_QUEUED_EVENTS: usize = 16384;
/// `/proc/sys/fs/inotify/max_user_watches` (per descriptor here).
pub const MAX_WATCHES: usize = 8192;

/// The size of `struct inotify_event` without its name.
const EVENT_HEADER: usize = 16;

const FILE_ACTION_ADDED: u32 = 1;
const FILE_ACTION_REMOVED: u32 = 2;
const FILE_ACTION_MODIFIED: u32 = 3;
const FILE_ACTION_RENAMED_OLD_NAME: u32 = 4;
const FILE_ACTION_RENAMED_NEW_NAME: u32 = 5;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;

/// One queued event.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Event {
    wd: i32,
    mask: u32,
    cookie: u32,
    name: Vec<u8>,
}

impl Event {
    /// The `name` field's length: NUL-terminated, padded to 16 bytes.
    fn name_len(&self) -> usize {
        if self.name.is_empty() {
            0
        } else {
            (self.name.len() + 1).next_multiple_of(EVENT_HEADER)
        }
    }

    fn size(&self) -> usize {
        EVENT_HEADER + self.name_len()
    }

    fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.wd.to_ne_bytes());
        out.extend_from_slice(&self.mask.to_ne_bytes());
        out.extend_from_slice(&self.cookie.to_ne_bytes());
        let n = self.name_len();
        out.extend_from_slice(&(n as u32).to_ne_bytes());
        if n > 0 {
            out.extend_from_slice(&self.name);
            out.resize(out.len() + n - self.name.len(), 0);
        }
    }
}

#[derive(Debug)]
struct Watch {
    mask: u32,
    /// The watched file's (volume, file id).
    ident: (u64, u64),
    /// Set to stop the watch's thread.
    stop: Arc<OwnedHandle>,
}

#[derive(Debug, Default)]
struct Queue {
    events: VecDeque<Event>,
    bytes: usize,
    overflowed: bool,
}

#[derive(Debug)]
struct Inner {
    queue: Mutex<Queue>,
    watches: Mutex<HashMap<i32, Watch>>,
    next_wd: AtomicI32,
    /// Event generation for edge-triggered epoll.
    events: AtomicU64,
    ino: u64,
}

static COOKIE: AtomicU32 = AtomicU32::new(1);

impl Inner {
    fn push(&self, e: Event) {
        {
            let mut q = lock(&self.queue);
            if q.events.back() == Some(&e) {
                return;
            }
            if q.events.len() >= MAX_QUEUED_EVENTS {
                if !q.overflowed {
                    q.overflowed = true;
                    let o = Event {
                        wd: -1,
                        mask: IN_Q_OVERFLOW,
                        cookie: 0,
                        name: Vec::new(),
                    };
                    q.bytes += o.size();
                    q.events.push_back(o);
                }
            } else {
                q.bytes += e.size();
                q.events.push_back(e);
            }
        }
        self.events.fetch_add(1, Ordering::SeqCst);
        waitq::notify();
    }

    /// The watch's current mask, or `None` if it is gone.
    fn mask_of(&self, wd: i32) -> Option<u32> {
        lock(&self.watches).get(&wd).map(|w| w.mask)
    }

    /// Removes watch `wd` and queues `IN_IGNORED` for it.
    fn remove(&self, wd: i32) -> bool {
        let Some(w) = lock(&self.watches).remove(&wd) else {
            return false;
        };
        crate::sys::sync::set_event(&w.stop);
        self.push(Event {
            wd,
            mask: IN_IGNORED,
            cookie: 0,
            name: Vec::new(),
        });
        true
    }
}

/// An inotify instance.
#[derive(Debug)]
pub struct Inotify {
    inner: Arc<Inner>,
}

impl Drop for Inotify {
    fn drop(&mut self) {
        for w in lock(&self.inner.watches).values() {
            crate::sys::sync::set_event(&w.stop);
        }
    }
}

/// What one watch thread watches.
struct Target {
    wd: i32,
    /// The watched directory's Windows path (not NUL-terminated).
    dir: Vec<u16>,
    /// For a watched file, its name in the directory (Windows form).
    file: Option<Vec<u16>>,
}

impl Target {
    /// Whether the entry `name` of the directory still exists.
    fn exists(&self, name: &[u16]) -> bool {
        let sep = u16::from(b'\\');
        let mut p = self.dir.clone();
        if p.last() != Some(&sep) {
            p.push(sep);
        }
        p.extend_from_slice(name);
        p.push(0);
        crate::sys::file::attributes(&p).is_some()
    }
}

/// What lx last saw of an entry: write time, size, attributes.
type Seen = (i64, i64, u32);

fn seen(c: &Change) -> Seen {
    (c.write_time, c.size, c.attributes)
}

/// Turns one Windows change into events for the watch.
fn translate(
    inner: &Inner,
    t: &Target,
    c: &Change,
    times: &mut HashMap<Vec<u16>, Seen>,
    cookie: &mut u32,
) -> bool {
    let Some(mask) = inner.mask_of(t.wd) else {
        return false;
    };
    if let Some(f) = &t.file
        && !names_equal(f, &c.name)
    {
        return true;
    }
    let isdir = if c.attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
        IN_ISDIR
    } else {
        0
    };
    let name = if t.file.is_some() {
        Vec::new()
    } else {
        crate::fs::path::decode_component(&c.name)
    };
    let emit = |ev: u32, cookie: u32| -> bool {
        if mask & ev == 0 {
            return true;
        }
        inner.push(Event {
            wd: t.wd,
            mask: ev | isdir,
            cookie,
            name: name.clone(),
        });
        if mask & IN_ONESHOT != 0 {
            inner.remove(t.wd);
            return false;
        }
        true
    };
    match c.action {
        FILE_ACTION_ADDED => {
            times.insert(c.name.clone(), seen(c));
            emit(IN_CREATE, 0)
        }
        FILE_ACTION_REMOVED => {
            times.remove(&c.name);
            if t.file.is_some() {
                // The watched file itself went away.
                let go = emit(IN_DELETE_SELF, 0);
                if go {
                    inner.remove(t.wd);
                }
                return false;
            }
            emit(IN_DELETE, 0)
        }
        // Windows reports a subdirectory as modified when its own entries
        // change; Linux reports nothing for that in the parent.
        FILE_ACTION_MODIFIED if isdir != 0 => true,
        // Windows reports a file it deletes as modified first; Linux
        // reports only the deletion.
        FILE_ACTION_MODIFIED if !t.exists(&c.name) => true,
        FILE_ACTION_MODIFIED => {
            let now = seen(c);
            let ev = match times.insert(c.name.clone(), now) {
                // Windows reports an entry again when it updates the
                // directory's copy of its metadata (at close, for
                // example); Linux reports nothing then.
                Some(before) if before == now => return true,
                Some((w, _, _)) if w == c.write_time => IN_ATTRIB,
                _ => IN_MODIFY,
            };
            emit(ev, 0)
        }
        FILE_ACTION_RENAMED_OLD_NAME => {
            times.remove(&c.name);
            *cookie = COOKIE.fetch_add(1, Ordering::Relaxed).max(1);
            if t.file.is_some() {
                // The watched file was renamed away.
                return emit(IN_MOVE_SELF, 0);
            }
            emit(IN_MOVED_FROM, *cookie)
        }
        FILE_ACTION_RENAMED_NEW_NAME => {
            times.insert(c.name.clone(), seen(c));
            let k = core::mem::take(cookie);
            emit(IN_MOVED_TO, k)
        }
        _ => true,
    }
}

/// Windows compares names without case (ASCII is enough here: lx creates
/// names in the case it is given).
fn names_equal(a: &[u16], b: &[u16]) -> bool {
    let fold = |c: &u16| {
        if (u16::from(b'A')..=u16::from(b'Z')).contains(c) {
            c + 32
        } else {
            *c
        }
    };
    a.len() == b.len() && a.iter().map(fold).eq(b.iter().map(fold))
}

fn run_watch(
    inner: Weak<Inner>,
    dir: OwnedHandle,
    stop: Arc<OwnedHandle>,
    t: Target,
    ready: std::sync::mpsc::Sender<()>,
) {
    let mut times = HashMap::new();
    let mut cookie = 0u32;
    let ready = move || {
        let _ = ready.send(());
    };
    os::watch(&dir, stop.raw(), ready, |w| {
        let Some(inner) = inner.upgrade() else {
            return false;
        };
        match w {
            Wait::Changes(v) => v
                .iter()
                .all(|c| translate(&inner, &t, c, &mut times, &mut cookie)),
            Wait::Overflow => {
                inner.push(Event {
                    wd: -1,
                    mask: IN_Q_OVERFLOW,
                    cookie: 0,
                    name: Vec::new(),
                });
                true
            }
            Wait::Gone => {
                if inner.mask_of(t.wd).is_some() {
                    inner.push(Event {
                        wd: t.wd,
                        mask: IN_DELETE_SELF,
                        cookie: 0,
                        name: Vec::new(),
                    });
                    inner.remove(t.wd);
                }
                false
            }
            Wait::Stopped => false,
        }
    });
}

impl Inotify {
    /// `inotify_add_watch`.
    pub fn add_watch(&self, path: &[u8], mask: u32) -> SysResult<i32> {
        if mask & IN_ALL_EVENTS == 0 {
            return Err(Errno::EINVAL);
        }
        if mask & IN_MASK_ADD != 0 && mask & IN_MASK_CREATE != 0 {
            return Err(Errno::EINVAL);
        }
        let follow = mask & IN_DONT_FOLLOW == 0;
        let target = crate::fs::watch_target(path, follow)?;
        if mask & IN_ONLYDIR != 0 && !target.is_dir {
            return Err(Errno::ENOTDIR);
        }
        let keep = IN_ALL_EVENTS | IN_ONESHOT | IN_EXCL_UNLINK;
        let mut ws = lock(&self.inner.watches);
        if let Some((&wd, w)) = ws.iter_mut().find(|(_, w)| w.ident == target.ident) {
            if mask & IN_MASK_CREATE != 0 {
                return Err(Errno::EEXIST);
            }
            w.mask = if mask & IN_MASK_ADD != 0 {
                w.mask | (mask & keep)
            } else {
                mask & keep
            };
            return Ok(wd);
        }
        if ws.len() >= MAX_WATCHES {
            return Err(Errno::ENOSPC);
        }
        let dir = os::open_dir(&target.dir)?;
        let stop = Arc::new(crate::sys::sync::create_event().ok_or(Errno::ENOMEM)?);
        let wd = self.inner.next_wd.fetch_add(1, Ordering::Relaxed);
        ws.insert(
            wd,
            Watch {
                mask: mask & keep,
                ident: target.ident,
                stop: stop.clone(),
            },
        );
        drop(ws);
        let t = Target {
            wd,
            dir: target.dir[..target.dir.len() - 1].to_vec(),
            file: target.file,
        };
        let weak = Arc::downgrade(&self.inner);
        let (tx, rx) = std::sync::mpsc::channel();
        let started = std::thread::Builder::new()
            .name("lx-inotify".into())
            .spawn(move || run_watch(weak, dir, stop, t, tx));
        if started.is_err() {
            lock(&self.inner.watches).remove(&wd);
            return Err(Errno::ENOMEM);
        }
        // Changes made after this call returns are reported, as on Linux.
        let _ = rx.recv();
        Ok(wd)
    }

    /// `inotify_rm_watch`.
    pub fn rm_watch(&self, wd: i32) -> SysResult<()> {
        if self.inner.remove(wd) {
            Ok(())
        } else {
            Err(Errno::EINVAL)
        }
    }

    fn take(&self, max: usize) -> SysResult<Option<Vec<u8>>> {
        let mut q = lock(&self.inner.queue);
        let Some(first) = q.events.front() else {
            return Ok(None);
        };
        if first.size() > max {
            return Err(Errno::EINVAL);
        }
        let mut out = Vec::new();
        while let Some(e) = q.events.front() {
            if out.len() + e.size() > max {
                break;
            }
            let e = q.events.pop_front().expect("front exists");
            q.bytes -= e.size();
            if e.mask == IN_Q_OVERFLOW {
                q.overflowed = false;
            }
            e.encode(&mut out);
        }
        Ok(Some(out))
    }
}

impl FileOps for Inotify {
    fn read(&self, file: &OpenFile, buf: UserBuf) -> SysResult<usize> {
        let nonblock = file.status_flags() & O_NONBLOCK != 0;
        let data = if nonblock {
            self.take(buf.len())?.ok_or(Errno::EAGAIN)?
        } else {
            waitq::wait_until(None, || self.take(buf.len()))?
        };
        crate::pipe::copy_to_user(buf, 0, &data)?;
        Ok(data.len())
    }

    fn stat(&self) -> SysResult<StatData> {
        Ok(StatData {
            // anon_inodefs.
            dev: 0xe,
            ino: self.inner.ino,
            mode: 0o600,
            nlink: 1,
            uid: crate::process::uid(),
            gid: crate::process::gid(),
            blksize: 4096,
            ..StatData::default()
        })
    }

    fn kind_name(&self) -> &'static str {
        "inotify"
    }

    fn poll(&self) -> u32 {
        if lock(&self.inner.queue).events.is_empty() {
            0
        } else {
            POLLIN | POLLRDNORM
        }
    }

    fn poll_generation(&self) -> u64 {
        self.inner.events.load(Ordering::SeqCst)
    }

    /// `FIONREAD`: the bytes of the queued events.
    fn ioctl(&self, _file: &OpenFile, cmd: u32, arg: usize) -> SysResult<i64> {
        match cmd {
            crate::linux::ioctl::FIONREAD => {
                let n = lock(&self.inner.queue).bytes;
                crate::fd::put_int(arg, n as i32)
            }
            _ => Err(Errno::ENOTTY),
        }
    }
}

/// `inotify_init1` (`inotify_init` is `flags == 0`).
pub fn inotify_init1(flags: u32) -> SysResult<i32> {
    if flags & !(IN_NONBLOCK | IN_CLOEXEC) != 0 {
        return Err(Errno::EINVAL);
    }
    let i = Inotify {
        inner: Arc::new(Inner {
            queue: Mutex::new(Queue::default()),
            watches: Mutex::new(HashMap::new()),
            next_wd: AtomicI32::new(1),
            events: AtomicU64::new(0),
            ino: crate::pipe::next_ino(),
        }),
    };
    let file = Arc::new(OpenFile::new(Box::new(i), O_RDONLY | (flags & IN_NONBLOCK)));
    FDS.insert(file, flags & IN_CLOEXEC != 0, 0)
}

fn of(fd: i32) -> SysResult<Arc<OpenFile>> {
    let f = FDS.get(fd)?;
    if f.downcast::<Inotify>().is_none() {
        return Err(Errno::EINVAL);
    }
    Ok(f)
}

/// `inotify_add_watch`.
pub fn add_watch(fd: i32, path: &[u8], mask: u32) -> SysResult<i32> {
    let f = of(fd)?;
    f.downcast::<Inotify>()
        .expect("checked")
        .add_watch(path, mask)
}

/// `inotify_rm_watch`.
pub fn rm_watch(fd: i32, wd: i32) -> SysResult<()> {
    let f = of(fd)?;
    f.downcast::<Inotify>().expect("checked").rm_watch(wd)
}

#[cfg(test)]
mod tests;
