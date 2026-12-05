//! Taking the picture of a minimized app-owned window out of the app's
//! process (ADR 0172, `FromApp::Captured`).
//!
//! The app names a section handle in its own process. sysd takes it with
//! `DUPLICATE_CLOSE_SOURCE` (the app keeps no copy, whatever sysd then
//! finds), maps a view of exactly the size the answer gives (a smaller
//! section, or a handle that is not a section, fails to map), checks that
//! every page of the view is committed (a reserved page would fault when
//! read) and copies the pixels out. The app is not trusted: the value is
//! resolved in its own handle table, so it can only name its own objects,
//! and nothing of the section is used after the copy.
//!
//! All `unsafe` code of the window driver for app-owned windows is here:
//! the `DuplicateHandle` call, taking ownership of its result, and the
//! `VirtualQuery` walk over the view.

use std::ffi::c_void;
use std::io;
use std::os::windows::io::{
    AsRawHandle, BorrowedHandle, FromRawHandle, IntoRawHandle, OwnedHandle,
};
use std::sync::atomic::Ordering;

use andruna_compositor::sys::gfx::Image;
use andruna_compositor::sys::shm::{Handle, Section};
use andruna_ipc::window::{Capture, MAX_EXTENT};
use windows::Win32::Foundation::{
    DUPLICATE_CLOSE_SOURCE, DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE,
};
use windows::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, VirtualQuery};
use windows::Win32::System::Threading::GetCurrentProcess;

/// The largest picture sysd copies out of an app, in bytes (an 8K
/// display's window is about 130 MiB).
pub const MAX_PICTURE_BYTES: usize = 256 << 20;

/// Whether `value` can be a kernel handle in a process: not 0, a multiple
/// of 4, below 2^32 (which also excludes pseudo handles such as -1).
fn plausible_handle(value: u64) -> bool {
    value != 0 && value.is_multiple_of(4) && value <= u64::from(u32::MAX)
}

/// Takes the handle `value` out of the process `app` (a handle with
/// `PROCESS_DUP_HANDLE`): the app's copy is closed.
fn take_handle(app: BorrowedHandle<'_>, value: u64) -> io::Result<OwnedHandle> {
    if !plausible_handle(value) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{value:#x} is not a handle value"),
        ));
    }
    let mut local = HANDLE::default();
    // SAFETY: `app` is a process handle the caller holds for the call;
    // `value` is only a number resolved in that process's handle table (an
    // unknown value makes the call fail); `local` receives a new handle of
    // this process.
    unsafe {
        DuplicateHandle(
            HANDLE(app.as_raw_handle()),
            HANDLE(value as usize as *mut c_void),
            GetCurrentProcess(),
            &mut local,
            0,
            false,
            DUPLICATE_SAME_ACCESS | DUPLICATE_CLOSE_SOURCE,
        )
    }
    .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
    // SAFETY: a new handle of this process that nothing else owns.
    Ok(unsafe { OwnedHandle::from_raw_handle(local.0) })
}

/// Whether every page of `len` bytes at `p` (a view of this process) is
/// committed.
fn committed(p: *const u8, len: usize) -> bool {
    let end = p as usize + len;
    let mut at = p as usize;
    while at < end {
        let mut info = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: VirtualQuery reads nothing at `at`; it fills `info`, whose
        // size is passed.
        let n = unsafe {
            VirtualQuery(
                Some(at as *const c_void),
                &mut info,
                size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if n == 0 || info.State != MEM_COMMIT {
            return false;
        }
        let next = info.BaseAddress as usize + info.RegionSize;
        if next <= at {
            return false;
        }
        at = next;
    }
    true
}

/// The picture the app named in `c`, taken out of the app process `app`
/// (a handle with `PROCESS_DUP_HANDLE`). The app's handle is closed in
/// any case.
pub fn take_picture(app: BorrowedHandle<'_>, c: &Capture) -> io::Result<Image> {
    let section = take_handle(app, c.section)?;
    let invalid = |what: &str| io::Error::new(io::ErrorKind::InvalidData, what.to_string());
    let extent = 1..=MAX_EXTENT as u32;
    if !extent.contains(&c.width) || !extent.contains(&c.height) {
        return Err(invalid("the picture's size is out of range"));
    }
    let len = (c.width as usize)
        .checked_mul(c.height as usize)
        .and_then(|n| n.checked_mul(4))
        .filter(|n| *n <= MAX_PICTURE_BYTES)
        .ok_or_else(|| invalid("the picture is too large"))?;
    // SAFETY: the handle was just taken and is owned by nothing else; the
    // `Handle` closes it.
    let handle = unsafe { Handle::from_raw(section.into_raw_handle() as usize) };
    let view = Section::map(handle, len).map_err(|e| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the app's handle is not a section of the picture's size: {e}"),
        )
    })?;
    let bytes = view.bytes();
    if !committed(bytes.as_ptr().cast(), len) {
        return Err(invalid("the app's section is not committed"));
    }
    Ok(Image {
        width: c.width,
        height: c.height,
        bgra: bytes.iter().map(|b| b.load(Ordering::Relaxed)).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::io::AsHandle;

    /// A section with `bytes`, given up as an app gives it: a handle value
    /// of this process that nothing owns.
    fn given_up(bytes: &[u8]) -> u64 {
        let s = Section::create(bytes.len()).unwrap();
        for (d, b) in s.bytes().iter().zip(bytes) {
            d.store(*b, Ordering::Relaxed);
        }
        s.handle().duplicate_into(None).unwrap() as u64
    }

    fn me() -> OwnedHandle {
        crate::documents::open_process_for_handles(std::process::id()).unwrap()
    }

    #[test]
    fn a_picture_is_taken_and_the_handle_closed() {
        let px: Vec<u8> = (0..2 * 3 * 4).map(|i| i as u8).collect();
        let value = given_up(&px);
        let c = Capture {
            section: value,
            width: 2,
            height: 3,
        };
        let img = take_picture(me().as_handle(), &c).unwrap();
        assert_eq!((img.width, img.height), (2, 3));
        assert_eq!(img.bgra, px);
    }

    #[test]
    fn what_is_not_a_picture_is_refused() {
        // Not a handle value.
        for v in [0, 2, 1 << 33] {
            let c = Capture {
                section: v,
                width: 1,
                height: 1,
            };
            let e = take_picture(me().as_handle(), &c).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::InvalidInput, "{v:#x}");
        }
        // A section smaller than the picture it claims.
        let c = Capture {
            section: given_up(&[0; 16]),
            width: 64,
            height: 64,
        };
        let e = take_picture(me().as_handle(), &c).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
        // A pipe is not a section.
        let (r, _w) = std::io::pipe().unwrap();
        let c = Capture {
            section: r.into_raw_handle() as usize as u64,
            width: 1,
            height: 1,
        };
        let e = take_picture(me().as_handle(), &c).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
        // Too large, whatever the section.
        let c = Capture {
            section: given_up(&[0; 16]),
            width: MAX_EXTENT as u32,
            height: MAX_EXTENT as u32,
        };
        let e = take_picture(me().as_handle(), &c).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
    }
}
