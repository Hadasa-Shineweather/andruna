//! Display events for guest code (ADR 0087).
//!
//! The framework's `DisplayEventReceiver` (Choreographer) gets its vsync
//! from the compositor: guest code calls the host function
//! `__andruna_display_events_open(flags)`, which asks the compositor for a
//! display event connection on the window channel (`--compositor`) and
//! installs its end as a sequenced-packet socket of the guest
//! (`andruna_lx::hostsock`). The socket carries libgui's
//! `DisplayEventReceiver::Event` records one way and the receiver's
//! requests the other (`andruna_compositor::display_event`).
//!
//! The result is the descriptor, or a negative errno: `-ENODEV` when the
//! process has no window channel (no display to pace to), `-EIO` when the
//! compositor did not answer.

use std::sync::Once;
use std::time::Duration;

use andruna_lx::errno::Errno;

/// How long opening a connection waits for the compositor's answer.
const OPEN_WAIT: Duration = Duration::from_secs(5);

/// Opens a display event connection; the descriptor or `-errno`.
fn open() -> i32 {
    let Some(c) = crate::compositor_connection() else {
        return -Errno::ENODEV.0;
    };
    let Some(h) = c.open_display_events(OPEN_WAIT) else {
        return -Errno::EIO.0;
    };
    match andruna_lx::hostsock::adopt_handle(h, true, 0) {
        Ok(fd) => fd,
        Err(e) => -e.0,
    }
}

macro_rules! guest_fn {
    ($name:ident($($a:ident: $t:ty),*) -> $r:ty $body:block) => {
        #[cfg(target_arch = "x86_64")]
        unsafe extern "sysv64" fn $name($($a: $t),*) -> $r $body
        #[cfg(not(target_arch = "x86_64"))]
        unsafe extern "C" fn $name($($a: $t),*) -> $r $body
    };
}

guest_fn! {
    // `int __andruna_display_events_open(uint32_t flags)`: `flags` are
    // the receiver's `EventRegistration` bits (unused: every connection
    // gets vsync and mode changes; the receiver drops what it did not
    // register for).
    display_events_open(_flags: u32) -> i32 {
        andruna_linker::host::guard(-Errno::EIO.0, open)
    }
}

/// Adds `__andruna_display_events_open` to the linker's host table (once,
/// before the guest starts).
pub fn register() {
    static R: Once = Once::new();
    R.call_once(|| {
        andruna_linker::host::register(&[(
            "__andruna_display_events_open",
            display_events_open as usize as u64,
        )])
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_window_channel_there_is_no_display() {
        // No `--compositor` in the test process.
        assert_eq!(open(), -Errno::ENODEV.0);
        register();
        register();
    }
}
