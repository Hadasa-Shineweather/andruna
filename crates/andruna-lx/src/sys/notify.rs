//! Directory change notification for inotify ([`crate::inotify`]):
//! `ReadDirectoryChangesExW` with extended information, overlapped, so a
//! watch can be stopped from another thread.

use windows::Win32::Foundation::{ERROR_NOTIFY_ENUM_DIR, ERROR_OPERATION_ABORTED, HANDLE};
use windows::Win32::Storage::FileSystem::{
    FILE_ACTION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY,
    FILE_NOTIFY_CHANGE_ATTRIBUTES, FILE_NOTIFY_CHANGE_CREATION, FILE_NOTIFY_CHANGE_DIR_NAME,
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SECURITY,
    FILE_NOTIFY_CHANGE_SIZE, FILE_NOTIFY_EXTENDED_INFORMATION, OPEN_EXISTING,
    ReadDirectoryChangesExW, ReadDirectoryNotifyExtendedInformation,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{INFINITE, WaitForMultipleObjects};

use super::OwnedHandle;
use crate::errno::{Errno, SysResult};

/// One change in a watched directory.
#[derive(Clone, Debug)]
pub struct Change {
    /// `FILE_ACTION_*`.
    pub action: u32,
    /// The entry's name in the directory.
    pub name: Vec<u16>,
    pub attributes: u32,
    pub write_time: i64,
    pub size: i64,
}

/// What a wait for changes ended with.
pub enum Wait {
    Changes(Vec<Change>),
    /// Changes were lost (the buffer overflowed).
    Overflow,
    /// The stop event was set.
    Stopped,
    /// The directory can no longer be watched (removed, its volume gone).
    Gone,
}

/// Opens the directory `path` (NUL-terminated `\\?\` path) for watching.
pub fn open_dir(path: &[u16]) -> SysResult<OwnedHandle> {
    super::file::create(
        path,
        FILE_LIST_DIRECTORY.0,
        OPEN_EXISTING,
        FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
    )
    .map_err(Errno::from_win32)
}

/// Watches `dir` until `stop` is set or `on` returns `false`, passing
/// every batch of changes to `on`. `ready` runs once the first wait for
/// changes is in place (changes made after it are seen), or when watching
/// failed.
pub fn watch(
    dir: &OwnedHandle,
    stop: HANDLE,
    ready: impl FnOnce(),
    mut on: impl FnMut(Wait) -> bool,
) {
    let mut ready = Some(ready);
    let Some(ev) = super::sync::create_event() else {
        if let Some(r) = ready.take() {
            r();
        }
        on(Wait::Gone);
        return;
    };
    // u64 keeps the records' 8-byte fields aligned.
    let mut buf = vec![0u64; 64 * 1024 / 8];
    let filter = FILE_NOTIFY_CHANGE_FILE_NAME
        | FILE_NOTIFY_CHANGE_DIR_NAME
        | FILE_NOTIFY_CHANGE_ATTRIBUTES
        | FILE_NOTIFY_CHANGE_SIZE
        | FILE_NOTIFY_CHANGE_LAST_WRITE
        | FILE_NOTIFY_CHANGE_CREATION
        | FILE_NOTIFY_CHANGE_SECURITY;
    loop {
        let mut ov = OVERLAPPED {
            hEvent: ev.raw(),
            ..Default::default()
        };
        // SAFETY: `buf` and `ov` outlive the operation: it completes, or is
        // cancelled and waited for, before either is touched again.
        let r = unsafe {
            ReadDirectoryChangesExW(
                dir.raw(),
                buf.as_mut_ptr().cast(),
                (buf.len() * 8) as u32,
                false,
                filter,
                None,
                Some(&mut ov),
                None,
                ReadDirectoryNotifyExtendedInformation,
            )
        };
        if let Some(r) = ready.take() {
            r();
        }
        if r.is_err() {
            on(Wait::Gone);
            return;
        }
        // SAFETY: waits on two live handles.
        let w = unsafe { WaitForMultipleObjects(&[ev.raw(), stop], false, INFINITE) };
        let mut n = 0u32;
        if w.0 != 0 {
            // Stopped (or the wait failed): cancel and wait for the
            // operation, so the buffer is free again.
            // SAFETY: cancels this operation on a live handle, then waits
            // for its completion.
            unsafe {
                let _ = CancelIoEx(dir.raw(), Some(&ov));
                let _ = GetOverlappedResult(dir.raw(), &ov, &mut n, true);
            }
            on(Wait::Stopped);
            return;
        }
        // SAFETY: the operation completed; reads its result.
        let done = unsafe { GetOverlappedResult(dir.raw(), &ov, &mut n, false) };
        let keep = match done {
            Err(e) if e.code() == ERROR_NOTIFY_ENUM_DIR.to_hresult() => on(Wait::Overflow),
            Err(e) if e.code() == ERROR_OPERATION_ABORTED.to_hresult() => {
                on(Wait::Stopped);
                false
            }
            Err(_) => {
                on(Wait::Gone);
                false
            }
            Ok(()) if n == 0 => on(Wait::Overflow),
            Ok(()) => on(Wait::Changes(parse(&buf, n as usize))),
        };
        if !keep {
            return;
        }
    }
}

/// The records of a completed read of `len` bytes.
fn parse(buf: &[u64], len: usize) -> Vec<Change> {
    let base = buf.as_ptr() as *const u8;
    let name_off = core::mem::offset_of!(FILE_NOTIFY_EXTENDED_INFORMATION, FileName);
    let mut out = Vec::new();
    let mut at = 0usize;
    while at + name_off <= len {
        // SAFETY: Windows wrote whole records into the first `len` bytes;
        // the record at `at` lies inside them. Records are only DWORD
        // aligned while the struct has 8-byte fields (LARGE_INTEGER): it
        // is copied out unaligned, never referenced in place.
        // The struct ends in a one-character name and padding, which may
        // reach past the buffer for the last record: only the bytes inside
        // it are copied.
        let rec = unsafe {
            let mut r = FILE_NOTIFY_EXTENDED_INFORMATION::default();
            let n = size_of::<FILE_NOTIFY_EXTENDED_INFORMATION>().min(size_of_val(buf) - at);
            core::ptr::copy_nonoverlapping(
                base.add(at),
                (&mut r as *mut FILE_NOTIFY_EXTENDED_INFORMATION).cast::<u8>(),
                n,
            );
            r
        };
        let nbytes = rec.FileNameLength as usize;
        if at + name_off + nbytes > len {
            break;
        }
        // SAFETY: the name follows the record, inside the written bytes.
        let name = unsafe {
            core::slice::from_raw_parts(base.add(at + name_off) as *const u16, nbytes / 2)
        }
        .to_vec();
        let FILE_ACTION(action) = rec.Action;
        out.push(Change {
            action,
            name,
            attributes: rec.FileAttributes,
            write_time: rec.LastModificationTime,
            size: rec.FileSize,
        });
        if rec.NextEntryOffset == 0 {
            break;
        }
        at += rec.NextEntryOffset as usize;
    }
    out
}
