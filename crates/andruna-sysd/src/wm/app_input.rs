//! InputChannel ends that an app process created for the task window it
//! owns (ADR 0172, task T5 of `docs/plan/app-owned-window.md`).
//!
//! With `window_owner=app` the app process runs the compositor for its own
//! task window, so it creates the window's InputChannels itself
//! (`andruna_app::window_input`) and its window procedure publishes
//! pointer, key and wheel input on them in that process, with no hop
//! through sysd. The app's end of each channel must still reach
//! `ViewRootImpl` through the system server's `addToDisplay` (`@andruna
//! input-channel` and `child-input`, ADR 0086), and a process in an
//! AppContainer cannot duplicate a handle into the system server. So the
//! app gives that end up and names its handle value in its own process;
//! sysd takes it from there ([`take_from_app`]) and duplicates it into the
//! system server ([`pass_on`]), as it does with the ends its own compositor
//! creates.
//!
//! The app is not trusted. The value it names is looked up in the app's
//! own handle table, so it can only name the app's own objects. sysd takes
//! the handle with `DUPLICATE_CLOSE_SOURCE` (the app keeps no copy) and
//! passes it on only when it is an end of a message-mode pipe
//! ([`andruna_seqpacket::is_seqpacket`]); anything else is closed and
//! refused, before anything reaches the system server.
//!
//! All `unsafe` code of the module is the one `DuplicateHandle` call and
//! taking ownership of its result.

use std::ffi::c_void;
use std::io;
use std::os::windows::io::{FromRawHandle, OwnedHandle, RawHandle};

use andruna_seqpacket::SeqPacket;
use windows::Win32::Foundation::{
    DUPLICATE_CLOSE_SOURCE, DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE,
};

/// This process's pseudo handle (`GetCurrentProcess`).
pub fn current_process() -> RawHandle {
    -1isize as RawHandle
}

/// Whether `value` can be a kernel handle in a process: not 0, a multiple
/// of 4, and below 2^32 (which also excludes pseudo handles such as -1).
pub fn plausible_handle(value: u64) -> bool {
    value != 0 && value.is_multiple_of(4) && value <= u64::from(u32::MAX)
}

/// Takes the handle `value` out of the app process `app` (a handle with
/// `PROCESS_DUP_HANDLE`): the app's copy is closed whatever the handle
/// is, and the end is returned only when it is an InputChannel end (a
/// message-mode pipe).
pub fn take_from_app(app: RawHandle, value: u64) -> io::Result<SeqPacket> {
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
            HANDLE(app),
            HANDLE(value as usize as *mut c_void),
            HANDLE(current_process()),
            &mut local,
            0,
            false,
            DUPLICATE_SAME_ACCESS | DUPLICATE_CLOSE_SOURCE,
        )
    }
    .map_err(io::Error::from)?;
    // SAFETY: a new handle of this process that nothing else owns.
    let owned = unsafe { OwnedHandle::from_raw_handle(local.0) };
    SeqPacket::from_handle(owned).map_err(|e| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the app named a handle that is not an InputChannel end: {e}"),
        )
    })
}

/// [`take_from_app`], then the end duplicated into `target` (a handle
/// with `PROCESS_DUP_HANDLE`, the system server): its value there, which
/// `target` owns from now on. sysd keeps no copy.
pub fn pass_on(app: RawHandle, value: u64, target: RawHandle) -> io::Result<u64> {
    let end = take_from_app(app, value)?;
    Ok(end.duplicate_into(target, false)? as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::io::IntoRawHandle;
    use std::time::Duration;

    /// The value an app would name: its end, given up.
    fn given_up(end: SeqPacket) -> u64 {
        end.into_handle().into_raw_handle() as usize as u64
    }

    fn adopt(value: u64) -> SeqPacket {
        // SAFETY: a handle value this test owns and passes on once.
        let h = unsafe { OwnedHandle::from_raw_handle(value as usize as RawHandle) };
        SeqPacket::from_handle(h).unwrap()
    }

    #[test]
    fn handle_values_are_checked_before_windows_sees_them() {
        for v in [0, 2, 6, 1 << 33, u64::MAX] {
            let e = take_from_app(current_process(), v).err().unwrap();
            assert_eq!(e.kind(), io::ErrorKind::InvalidInput, "{v:#x}");
        }
        assert!(plausible_handle(4));
        assert!(plausible_handle(u64::from(u32::MAX) - 3));
    }

    #[test]
    fn an_input_channel_end_is_taken_and_works() {
        let (dispatcher, app) = SeqPacket::pair().unwrap();
        let taken = take_from_app(current_process(), given_up(app)).unwrap();
        dispatcher
            .send(b"key", andruna_seqpacket::Send::Block)
            .unwrap();
        assert_eq!(taken.recv(Some(Duration::from_secs(5))).unwrap(), b"key");
        taken
            .send(b"finished", andruna_seqpacket::Send::Block)
            .unwrap();
        assert_eq!(
            dispatcher.recv(Some(Duration::from_secs(5))).unwrap(),
            b"finished"
        );
    }

    #[test]
    fn passed_on_into_the_target_process() {
        let (dispatcher, app) = SeqPacket::pair().unwrap();
        let there = pass_on(current_process(), given_up(app), current_process()).unwrap();
        assert!(plausible_handle(there));
        let end = adopt(there);
        dispatcher
            .send(b"motion", andruna_seqpacket::Send::Block)
            .unwrap();
        assert_eq!(end.recv(Some(Duration::from_secs(5))).unwrap(), b"motion");
    }

    #[test]
    fn other_handles_are_refused() {
        // A byte-mode pipe is not an InputChannel end.
        let (reader, _writer) = std::io::pipe().unwrap();
        let v = reader.into_raw_handle() as usize as u64;
        let e = pass_on(current_process(), v, current_process())
            .err()
            .unwrap();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
        // Nor is a file.
        let path = std::env::temp_dir().join(format!("andruna-app-input-{}", std::process::id()));
        std::fs::write(&path, b"x").unwrap();
        let f = std::fs::File::open(&path).unwrap();
        let v = f.into_raw_handle() as usize as u64;
        let e = take_from_app(current_process(), v).err().unwrap();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
        let _ = std::fs::remove_file(&path);
    }
}
