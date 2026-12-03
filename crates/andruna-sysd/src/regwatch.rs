//! Calls a function when registry keys change: the certificate stores
//! (ADR 0148) and the proxy settings live in the registry, and Windows
//! signals a change of a key or anything below it
//! (`RegNotifyChangeKeyValue`).

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::time::Duration;

use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Registry::{
    HKEY, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME,
    REG_NOTIFY_THREAD_AGNOSTIC, RegCloseKey, RegNotifyChangeKeyValue, RegOpenKeyExW,
};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForMultipleObjects};
use windows::core::HSTRING;

/// An open registry key, closed on drop.
struct Key(HKEY);

// SAFETY: a registry key handle may be used from any thread.
unsafe impl Send for Key {}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the key is owned by this value and closed once.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

fn open(root: HKEY, path: &str) -> Option<Key> {
    let mut k = HKEY::default();
    // SAFETY: `path` is a valid string for the call; `k` receives the key.
    let r = unsafe { RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_NOTIFY, &mut k) };
    (r == ERROR_SUCCESS).then_some(Key(k))
}

fn arm(k: &Key, event: &OwnedHandle) -> bool {
    // SAFETY: a live key and a live event; the notification is
    // asynchronous and survives this thread (THREAD_AGNOSTIC).
    let r = unsafe {
        RegNotifyChangeKeyValue(
            k.0,
            true,
            REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_THREAD_AGNOSTIC,
            Some(HANDLE(event.as_raw_handle())),
            true,
        )
    };
    r == ERROR_SUCCESS
}

/// Starts a thread that calls `on_change` after any of the keys (root,
/// path below it) changes, once per burst of changes (`settle` after the
/// first). Keys that do not exist are not watched. Fails when none does.
pub fn watch(
    name: &str,
    keys: &[(HKEY, &str)],
    settle: Duration,
    mut on_change: impl FnMut() + Send + 'static,
) -> io::Result<()> {
    let mut watched = Vec::new();
    for (root, path) in keys {
        let Some(k) = open(*root, path) else {
            continue;
        };
        // SAFETY: an unnamed auto-reset event, not signaled; the handle is
        // owned below.
        let ev = unsafe { CreateEventW(None, false, false, None) }.map_err(io::Error::other)?;
        // SAFETY: a new handle that nothing else owns.
        let ev = unsafe { OwnedHandle::from_raw_handle(ev.0) };
        if arm(&k, &ev) {
            watched.push((k, ev));
        }
    }
    if watched.is_empty() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "no key to watch"));
    }
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let events: Vec<HANDLE> = watched
                .iter()
                .map(|(_, e)| HANDLE(e.as_raw_handle()))
                .collect();
            loop {
                // SAFETY: the events stay open for the thread's life.
                let r = unsafe { WaitForMultipleObjects(&events, false, INFINITE) };
                let first = r.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
                if first >= events.len() {
                    return;
                }
                std::thread::sleep(settle);
                for (i, (k, e)) in watched.iter().enumerate() {
                    // SAFETY: as above; a zero timeout only tests (and,
                    // for an auto-reset event, consumes) the signal.
                    let fired = i == first
                        || unsafe {
                            WaitForMultipleObjects(&[HANDLE(e.as_raw_handle())], false, 0)
                        } == WAIT_OBJECT_0;
                    if fired {
                        arm(k, e);
                    }
                }
                on_change();
            }
        })?;
    Ok(())
}
