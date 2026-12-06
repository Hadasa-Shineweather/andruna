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
//!
//! The window channel is either sysd's compositor's or, with sysd's
//! `window_owner` setting at `app` (ADR 0172), the one to the compositor
//! this process runs for its own window ([`crate::window_host`]). In the
//! second case the compositor thread of this process serves the
//! connection: it creates the channel's pipe pair here (under the
//! AppContainer's own pipe names, `andruna_seqpacket`) and feeds it from
//! its vsync source. [`check`] opens a connection the same way and waits
//! for vsyncs (`andruna-app --window-host --check-display-events`).

use std::os::windows::io::OwnedHandle;
use std::sync::Once;
use std::time::{Duration, Instant};

use andruna_compositor::display_event::{Event, Request};
use andruna_lx::errno::Errno;
use andruna_seqpacket::{Send as How, SeqPacket};

/// How long opening a connection waits for the compositor's answer.
const OPEN_WAIT: Duration = Duration::from_secs(5);

/// A display event connection's handle, from the process's window
/// channel.
fn open_handle() -> Result<OwnedHandle, Errno> {
    let c = crate::compositor_connection().ok_or(Errno::ENODEV)?;
    c.open_display_events(OPEN_WAIT).ok_or(Errno::EIO)
}

/// Opens a display event connection; the descriptor or `-errno`.
fn open() -> i32 {
    let h = match open_handle() {
        Ok(h) => h,
        Err(e) => return -e.0,
    };
    match andruna_lx::hostsock::adopt_handle(h, true, 0) {
        Ok(fd) => fd,
        Err(e) => -e.0,
    }
}

/// What [`check`] saw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checked {
    /// Vsync records received, one per request.
    pub vsyncs: u32,
    /// The display's refresh period the last one carried.
    pub period_ns: i64,
}

/// Opens a display event connection on the process's window channel as
/// the guest's `DisplayEventReceiver` does, and asks for `frames` vsyncs
/// one after the other, as Choreographer does while it draws. An error
/// when no connection opens or a vsync does not come within `wait`.
pub fn check(frames: u32, wait: Duration) -> Result<Checked, String> {
    let h = open_handle().map_err(|e| format!("no display event connection (errno {})", e.0))?;
    let pipe = SeqPacket::from_handle(h).map_err(|e| format!("not a display event pipe: {e}"))?;
    let mut seen = Checked {
        vsyncs: 0,
        period_ns: 0,
    };
    while seen.vsyncs < frames {
        pipe.send(&Request::Next.encode(), How::Block)
            .map_err(|e| format!("request not sent: {e}"))?;
        let end = Instant::now() + wait;
        loop {
            let left = end
                .checked_duration_since(Instant::now())
                .ok_or_else(|| format!("no vsync after {} in {wait:?}", seen.vsyncs))?;
            let m = pipe
                .recv(Some(left))
                .map_err(|e| format!("no vsync after {}: {e}", seen.vsyncs))?;
            match Event::decode(&m) {
                Some(Event::Vsync(_, v)) => {
                    seen.vsyncs += 1;
                    seen.period_ns = v.frame_interval;
                    break;
                }
                Some(Event::ModeChange(..)) => {}
                None => return Err(format!("not a display event record: {} bytes", m.len())),
            }
        }
    }
    Ok(seen)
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
