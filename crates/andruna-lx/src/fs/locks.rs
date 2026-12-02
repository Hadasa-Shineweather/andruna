//! Advisory record locks: `fcntl` `F_GETLK`, `F_SETLK`, `F_SETLKW` (POSIX
//! locks, owned by the process) and `F_OFD_GETLK`, `F_OFD_SETLK`,
//! `F_OFD_SETLKW` (owned by the open file description).
//!
//! Locks are kept per file (`st_dev`, `st_ino`) in a table of this process.
//! As on Linux, the POSIX locks of one process never conflict with each
//! other (a new lock replaces the process's own on the same bytes), OFD
//! locks conflict with every lock of another owner, a process's POSIX
//! locks on a file are released when any of its descriptors of that file
//! is closed, and an OFD lock when its description is released.
//!
//! The table is the process's own: locks are not seen by other processes.
//! An Android app's files belong to its uid and Andruna runs one process
//! per package, so no other process takes locks on them; locks across
//! processes (Windows byte-range locks are mandatory, not advisory) are not
//! implemented. SQLite's unix VFS and `FileChannel.lock` need the calls to
//! work as documented within the process.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::errno::{Errno, SysResult};
use crate::fd::OpenFile;
use crate::linux::fcntl::{SEEK_CUR, SEEK_END, SEEK_SET};
use crate::util::{UserBuf, lock};

pub const F_GETLK: i32 = 5;
pub const F_SETLK: i32 = 6;
pub const F_SETLKW: i32 = 7;
pub const F_OFD_GETLK: i32 = 36;
pub const F_OFD_SETLK: i32 = 37;
pub const F_OFD_SETLKW: i32 = 38;

pub const F_RDLCK: i16 = 0;
pub const F_WRLCK: i16 = 1;
pub const F_UNLCK: i16 = 2;

/// `struct flock` of the 64-bit ABIs (x86_64 and arm64 share it): `l_type`
/// at 0, `l_whence` at 2, `l_start` at 8, `l_len` at 16, `l_pid` at 24.
pub const FLOCK_SIZE: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Owner {
    /// The process's POSIX locks.
    Process,
    /// An open file description (its address while it lives).
    Ofd(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Lock {
    owner: Owner,
    write: bool,
    /// `[start, end)`; `end` is `u64::MAX` for "to the end of the file
    /// and beyond".
    start: u64,
    end: u64,
}

impl Lock {
    fn overlaps(&self, start: u64, end: u64) -> bool {
        self.start < end && start < self.end
    }
}

type FileKey = (u64, u64);

static LOCKS: Mutex<Option<HashMap<FileKey, Vec<Lock>>>> = Mutex::new(None);
/// Number of locks held, so that closing a descriptor costs nothing while
/// nobody uses locks.
static HELD: AtomicUsize = AtomicUsize::new(0);

/// The parsed `struct flock`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flock {
    pub kind: i16,
    pub whence: i16,
    pub start: i64,
    pub len: i64,
    pub pid: i32,
}

impl Flock {
    pub fn from_bytes(b: &[u8]) -> Self {
        let i16_at = |o: usize| i16::from_ne_bytes([b[o], b[o + 1]]);
        let i64_at = |o: usize| i64::from_ne_bytes(b[o..o + 8].try_into().unwrap());
        Self {
            kind: i16_at(0),
            whence: i16_at(2),
            start: i64_at(8),
            len: i64_at(16),
            pid: i32::from_ne_bytes(b[24..28].try_into().unwrap()),
        }
    }

    pub fn to_bytes(self) -> [u8; FLOCK_SIZE] {
        let mut b = [0u8; FLOCK_SIZE];
        b[0..2].copy_from_slice(&self.kind.to_ne_bytes());
        b[2..4].copy_from_slice(&self.whence.to_ne_bytes());
        b[8..16].copy_from_slice(&self.start.to_ne_bytes());
        b[16..24].copy_from_slice(&self.len.to_ne_bytes());
        b[24..28].copy_from_slice(&self.pid.to_ne_bytes());
        b
    }
}

fn key(file: &OpenFile) -> SysResult<FileKey> {
    let s = file.ops().stat()?;
    Ok((s.dev, s.ino))
}

/// The byte range of `l`: `l_whence` resolved against the offset or the
/// size; a negative length is the range before the start; a length of 0
/// runs to the end of the file and beyond.
fn range(file: &OpenFile, l: &Flock) -> SysResult<(u64, u64)> {
    let base: i64 = match i32::from(l.whence) {
        SEEK_SET => 0,
        SEEK_CUR => file.ops().seek(0, SEEK_CUR)? as i64,
        SEEK_END => file.ops().stat()?.size,
        _ => return Err(Errno::EINVAL),
    };
    let start = base.checked_add(l.start).ok_or(Errno::EOVERFLOW)?;
    let (start, end) = if l.len > 0 {
        (start, start.checked_add(l.len).ok_or(Errno::EOVERFLOW)?)
    } else if l.len < 0 {
        (start.checked_add(l.len).ok_or(Errno::EINVAL)?, start)
    } else {
        (start, i64::MAX)
    };
    if start < 0 {
        return Err(Errno::EINVAL);
    }
    let end = if end == i64::MAX {
        u64::MAX
    } else {
        end as u64
    };
    Ok((start as u64, end))
}

fn conflicts(a: Owner, b: Owner) -> bool {
    // A process's POSIX locks never conflict with each other.
    a != b && !(a == Owner::Process && b == Owner::Process)
}

/// The first lock of another owner that conflicts with `want`.
fn conflict(locks: &[Lock], want: &Lock) -> Option<Lock> {
    locks
        .iter()
        .find(|l| {
            conflicts(l.owner, want.owner)
                && l.overlaps(want.start, want.end)
                && (l.write || want.write)
        })
        .copied()
}

/// Removes `owner`'s locks on `[start, end)`, keeping the parts outside.
fn clear(locks: &mut Vec<Lock>, owner: Owner, start: u64, end: u64) {
    let mut out = Vec::with_capacity(locks.len() + 1);
    for l in locks.drain(..) {
        if l.owner != owner || !l.overlaps(start, end) {
            out.push(l);
            continue;
        }
        if l.start < start {
            out.push(Lock { end: start, ..l });
        }
        if l.end > end {
            out.push(Lock { start: end, ..l });
        }
    }
    *locks = out;
}

fn recount(table: &HashMap<FileKey, Vec<Lock>>) {
    HELD.store(table.values().map(Vec::len).sum(), Ordering::Relaxed);
}

/// Tries to set (or clear, with `F_UNLCK`) a lock; `Ok(false)` when a
/// conflicting lock is held.
fn try_set(k: FileKey, owner: Owner, kind: i16, start: u64, end: u64) -> bool {
    let mut g = lock(&LOCKS);
    let table = g.get_or_insert_with(HashMap::new);
    let locks = table.entry(k).or_default();
    if kind != F_UNLCK {
        let want = Lock {
            owner,
            write: kind == F_WRLCK,
            start,
            end,
        };
        if conflict(locks, &want).is_some() {
            return false;
        }
        clear(locks, owner, start, end);
        locks.push(want);
    } else {
        clear(locks, owner, start, end);
    }
    if locks.is_empty() {
        table.remove(&k);
    }
    recount(table);
    true
}

/// `fcntl` for the record lock commands. `arg` points at the caller's
/// `struct flock`.
pub fn fcntl(file: &OpenFile, cmd: i32, arg: u64) -> SysResult<i32> {
    if arg == 0 {
        return Err(Errno::EFAULT);
    }
    // SAFETY: the caller's `struct flock` (the command's contract); lx
    // reads and writes it as bytes.
    let buf = unsafe { UserBuf::new(arg as *mut u8, FLOCK_SIZE) };
    let raw = crate::pipe::copy_from_user(buf, 0, FLOCK_SIZE)?;
    let l = Flock::from_bytes(&raw);
    let ofd = matches!(cmd, F_OFD_GETLK | F_OFD_SETLK | F_OFD_SETLKW);
    if ofd && l.pid != 0 {
        return Err(Errno::EINVAL);
    }
    if !matches!(l.kind, F_RDLCK | F_WRLCK | F_UNLCK) {
        return Err(Errno::EINVAL);
    }
    let owner = if ofd {
        Owner::Ofd(file as *const OpenFile as usize)
    } else {
        Owner::Process
    };
    let (start, end) = range(file, &l)?;
    let k = key(file)?;
    match cmd {
        F_GETLK | F_OFD_GETLK => {
            if l.kind == F_UNLCK {
                return Err(Errno::EINVAL);
            }
            let want = Lock {
                owner,
                write: l.kind == F_WRLCK,
                start,
                end,
            };
            let found = lock(&LOCKS)
                .as_ref()
                .and_then(|t| t.get(&k))
                .and_then(|locks| conflict(locks, &want));
            let out = match found {
                None => Flock { kind: F_UNLCK, ..l },
                Some(c) => Flock {
                    kind: if c.write { F_WRLCK } else { F_RDLCK },
                    whence: SEEK_SET as i16,
                    start: c.start as i64,
                    len: if c.end == u64::MAX {
                        0
                    } else {
                        (c.end - c.start) as i64
                    },
                    // An OFD lock reports -1, a POSIX lock its process.
                    pid: match c.owner {
                        Owner::Process => crate::process::getpid(),
                        Owner::Ofd(_) => -1,
                    },
                },
            };
            crate::pipe::copy_to_user(buf, 0, &out.to_bytes())?;
            Ok(0)
        }
        F_SETLK | F_OFD_SETLK | F_SETLKW | F_OFD_SETLKW => {
            match l.kind {
                F_RDLCK => file.readable()?,
                F_WRLCK => file.writable()?,
                _ => {}
            }
            let wait = matches!(cmd, F_SETLKW | F_OFD_SETLKW);
            if try_set(k, owner, l.kind, start, end) {
                return Ok(0);
            }
            if !wait {
                return Err(Errno::EAGAIN);
            }
            crate::waitq::wait_until(None, || {
                Ok(try_set(k, owner, l.kind, start, end).then_some(()))
            })?;
            Ok(0)
        }
        _ => Err(Errno::EINVAL),
    }
}

fn release(which: impl Fn(&FileKey, &Lock) -> bool) {
    {
        let mut g = lock(&LOCKS);
        let Some(table) = g.as_mut() else {
            return;
        };
        for (k, locks) in table.iter_mut() {
            locks.retain(|l| !which(k, l));
        }
        table.retain(|_, v| !v.is_empty());
        recount(table);
    }
    // Waiters in F_SETLKW look again.
    crate::waitq::notify();
}

/// A descriptor of `file` is being closed: the process's POSIX locks on
/// the file are released (Linux releases them on any close).
pub fn closing(file: &OpenFile) {
    if HELD.load(Ordering::Relaxed) == 0 {
        return;
    }
    if let Ok(k) = key(file) {
        release(|fk, l| *fk == k && l.owner == Owner::Process);
    }
}

/// The open file description at `addr` is released: its OFD locks go.
pub fn released(addr: usize) {
    if HELD.load(Ordering::Relaxed) == 0 {
        return;
    }
    release(|_, l| l.owner == Owner::Ofd(addr));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(owner: Owner, write: bool, start: u64, end: u64) -> Lock {
        Lock {
            owner,
            write,
            start,
            end,
        }
    }

    #[test]
    fn flock_layout_round_trips() {
        let f = Flock {
            kind: F_WRLCK,
            whence: SEEK_END as i16,
            start: -5,
            len: 1 << 40,
            pid: 77,
        };
        let b = f.to_bytes();
        assert_eq!(&b[0..2], &1i16.to_ne_bytes());
        assert_eq!(&b[8..16], &(-5i64).to_ne_bytes());
        assert_eq!(Flock::from_bytes(&b), f);
    }

    #[test]
    fn posix_locks_of_the_process_never_conflict() {
        let locks = vec![l(Owner::Process, true, 0, 10)];
        assert_eq!(conflict(&locks, &l(Owner::Process, true, 5, 6)), None);
        // An OFD lock conflicts with the process's write lock.
        assert!(conflict(&locks, &l(Owner::Ofd(1), false, 5, 6)).is_some());
        // Readers share.
        let readers = vec![l(Owner::Ofd(1), false, 0, u64::MAX)];
        assert_eq!(conflict(&readers, &l(Owner::Ofd(2), false, 3, 4)), None);
        assert!(conflict(&readers, &l(Owner::Ofd(2), true, 3, 4)).is_some());
        // Disjoint ranges do not conflict.
        assert_eq!(conflict(&readers[..0], &l(Owner::Ofd(2), true, 3, 4)), None);
    }

    #[test]
    fn unlocking_the_middle_splits_a_lock() {
        let mut locks = vec![l(Owner::Process, true, 0, 100)];
        clear(&mut locks, Owner::Process, 40, 60);
        assert_eq!(
            locks,
            vec![
                l(Owner::Process, true, 0, 40),
                l(Owner::Process, true, 60, 100)
            ]
        );
        // Another owner's locks stay.
        let mut locks = vec![l(Owner::Ofd(9), false, 0, 100)];
        clear(&mut locks, Owner::Process, 0, u64::MAX);
        assert_eq!(locks.len(), 1);
    }
}
