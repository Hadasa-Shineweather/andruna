//! Input a window takes only from the real input path (ADR 0172, task T10
//! of `docs/plan/app-owned-window.md`).
//!
//! When the app process owns its task window, another process of the
//! user's desktop at the same or a higher integrity level can post or
//! send it a `WM_KEYDOWN`, a `WM_CHAR` or a pointer message, and the
//! compositor would pass it to the app as if the user had typed or
//! clicked. With the guard on ([`set_enabled`], off by default and so off
//! for sysd's own task windows), the window procedure drops such a message
//! where Windows lets it tell the difference ([`Guard::admit`]):
//!
//! - a message sent by another thread (`InSendMessageEx`) is never input;
//! - a key message counts when Windows names its source
//!   (`GetCurrentInputMessageSource`: hardware, injected by `SendInput`,
//!   or the system), or when the thread's key state agrees with it (a key
//!   down message for a key that is down): a posted message has no source
//!   and does not change the key state;
//! - a character (`WM_CHAR`, `WM_SYSCHAR`, `WM_DEADCHAR`) counts after a
//!   key down that counted, or after an IME result, until the next key
//!   message: that is how `TranslateMessage` and the IME make them;
//! - pointer down, up, update and wheel messages count when Windows names
//!   their source.
//!
//! Not filtered: the IME's own messages (`WM_IME_*`), focus and caption
//! (non-client) messages, `WM_CLOSE` and `WM_SYSCOMMAND`; the compositor's
//! background driver (ADR 0164) injects inside the compositor, not as
//! window messages, and UI Automation does not use them either.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
use windows::Win32::UI::Input::{GetCurrentInputMessageSource, INPUT_MESSAGE_SOURCE};
use windows::Win32::UI::WindowsAndMessaging::{
    InSendMessageEx, WM_CHAR, WM_DEADCHAR, WM_IME_CHAR, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION,
    WM_KEYDOWN, WM_KEYUP, WM_MOUSEHWHEEL, WM_MOUSEWHEEL, WM_POINTERDOWN, WM_POINTERHWHEEL,
    WM_POINTERUP, WM_POINTERUPDATE, WM_POINTERWHEEL, WM_SYSCHAR, WM_SYSDEADCHAR, WM_SYSKEYDOWN,
    WM_SYSKEYUP,
};

static ENABLED: AtomicBool = AtomicBool::new(false);

/// Turns the guard on for every window of the process from now on. The
/// app-owned window host turns it on; sysd never does.
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::SeqCst);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::SeqCst)
}

/// What a window message is to the guard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    KeyDown,
    KeyUp,
    /// A character made from keys (`WM_CHAR`, `WM_SYSCHAR`, the dead
    /// characters).
    Char,
    /// Pointer down, up and update.
    Pointer,
    /// The wheel, as a pointer or a mouse message.
    Wheel,
    /// The IME's result: characters may follow.
    ImeResult,
    /// Anything else: never filtered.
    Other,
}

pub fn kind(msg: u32) -> Kind {
    match msg {
        WM_KEYDOWN | WM_SYSKEYDOWN => Kind::KeyDown,
        WM_KEYUP | WM_SYSKEYUP => Kind::KeyUp,
        WM_CHAR | WM_SYSCHAR | WM_DEADCHAR | WM_SYSDEADCHAR => Kind::Char,
        WM_POINTERDOWN | WM_POINTERUP | WM_POINTERUPDATE => Kind::Pointer,
        WM_POINTERWHEEL | WM_POINTERHWHEEL | WM_MOUSEWHEEL | WM_MOUSEHWHEEL => Kind::Wheel,
        WM_IME_CHAR | WM_IME_COMPOSITION | WM_IME_ENDCOMPOSITION => Kind::ImeResult,
        _ => Kind::Other,
    }
}

/// What Windows says about the message being handled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// Sent by another thread (`InSendMessageEx`).
    pub sent: bool,
    /// Windows names the input's source (hardware, `SendInput` or the
    /// system); false for a posted message.
    pub from_input: bool,
    /// The message's key is down in the thread's key state now.
    pub key_down: bool,
}

/// The guard's state on one thread: whether characters are expected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Guard {
    chars: bool,
}

impl Guard {
    /// Whether a message of kind `k` with `f` is passed on; updates
    /// whether characters are expected.
    pub fn admit(&mut self, k: Kind, f: Facts) -> bool {
        let input = !f.sent;
        let ok = match k {
            Kind::Other | Kind::ImeResult => true,
            Kind::KeyDown => input && (f.from_input || f.key_down),
            Kind::KeyUp => input && (f.from_input || !f.key_down),
            Kind::Char => input && self.chars,
            Kind::Pointer | Kind::Wheel => input && f.from_input,
        };
        match k {
            Kind::KeyDown => self.chars = ok,
            Kind::KeyUp => self.chars = false,
            Kind::ImeResult => self.chars = true,
            _ => {}
        }
        ok
    }
}

thread_local! {
    static GUARD: Cell<Guard> = const { Cell::new(Guard { chars: false }) };
}

/// Any of `ISMEX_SEND`, `ISMEX_NOTIFY`, `ISMEX_CALLBACK`.
const ISMEX_SENT: u32 = 0x1 | 0x2 | 0x4;

fn facts(k: Kind, wparam: usize) -> Facts {
    let mut source = INPUT_MESSAGE_SOURCE::default();
    // SAFETY: queries of the message this thread is handling; `source` is
    // a valid out pointer.
    unsafe {
        let sent = InSendMessageEx(None) & ISMEX_SENT != 0;
        let from_input =
            GetCurrentInputMessageSource(&mut source).is_ok() && source.originId.0 != 0;
        let key_down =
            matches!(k, Kind::KeyDown | Kind::KeyUp) && GetKeyState((wparam & 0xFFFF) as i32) < 0;
        Facts {
            sent,
            from_input,
            key_down,
        }
    }
}

/// Whether the window procedure drops message `msg` (with `wparam`) on
/// this thread. Always false while the guard is off.
pub fn drops(msg: u32, wparam: usize) -> bool {
    if !enabled() {
        return false;
    }
    let k = kind(msg);
    if k == Kind::Other {
        return false;
    }
    let f = facts(k, wparam);
    GUARD.with(|g| {
        let mut guard = g.get();
        let ok = guard.admit(k, f);
        g.set(guard);
        !ok
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL: Facts = Facts {
        sent: false,
        from_input: true,
        key_down: true,
    };
    const POSTED: Facts = Facts {
        sent: false,
        from_input: false,
        key_down: false,
    };

    #[test]
    fn the_guard_is_off_by_default() {
        assert!(!enabled());
        assert!(!drops(WM_CHAR, 'a' as usize));
        assert!(!drops(WM_KEYDOWN, 0x41));
    }

    #[test]
    fn messages_are_sorted() {
        assert_eq!(kind(WM_KEYDOWN), Kind::KeyDown);
        assert_eq!(kind(WM_SYSKEYUP), Kind::KeyUp);
        assert_eq!(kind(WM_CHAR), Kind::Char);
        assert_eq!(kind(WM_SYSDEADCHAR), Kind::Char);
        assert_eq!(kind(WM_POINTERDOWN), Kind::Pointer);
        assert_eq!(kind(WM_MOUSEWHEEL), Kind::Wheel);
        assert_eq!(kind(WM_IME_CHAR), Kind::ImeResult);
        // The IME's other messages, focus and the caption are not input.
        for m in [
            windows::Win32::UI::WindowsAndMessaging::WM_IME_STARTCOMPOSITION,
            windows::Win32::UI::WindowsAndMessaging::WM_IME_SETCONTEXT,
            windows::Win32::UI::WindowsAndMessaging::WM_SETFOCUS,
            windows::Win32::UI::WindowsAndMessaging::WM_NCLBUTTONDOWN,
            windows::Win32::UI::WindowsAndMessaging::WM_POINTERCAPTURECHANGED,
        ] {
            assert_eq!(kind(m), Kind::Other, "{m:#x}");
        }
    }

    #[test]
    fn a_typed_key_and_its_characters_pass() {
        let mut g = Guard::default();
        assert!(g.admit(Kind::KeyDown, REAL));
        assert!(g.admit(Kind::Char, POSTED));
        // A dead key and the letter after it can give two characters.
        assert!(g.admit(Kind::Char, POSTED));
        assert!(g.admit(
            Kind::KeyUp,
            Facts {
                key_down: false,
                ..REAL
            }
        ));
    }

    #[test]
    fn the_key_state_vouches_for_a_key_without_a_source() {
        let mut g = Guard::default();
        let held = Facts {
            key_down: true,
            ..POSTED
        };
        assert!(g.admit(Kind::KeyDown, held));
        assert!(g.admit(Kind::Char, POSTED));
    }

    #[test]
    fn posted_keys_and_characters_are_dropped() {
        let mut g = Guard::default();
        assert!(!g.admit(Kind::Char, POSTED));
        assert!(!g.admit(Kind::KeyDown, POSTED));
        // A posted key down gives its characters no way in.
        assert!(!g.admit(Kind::Char, POSTED));
        // A character posted after the user let go of a key.
        assert!(g.admit(Kind::KeyDown, REAL));
        assert!(g.admit(Kind::KeyUp, POSTED));
        assert!(!g.admit(Kind::Char, POSTED));
    }

    #[test]
    fn sent_messages_are_never_input() {
        let mut g = Guard::default();
        let sent = Facts { sent: true, ..REAL };
        for k in [
            Kind::KeyDown,
            Kind::KeyUp,
            Kind::Char,
            Kind::Pointer,
            Kind::Wheel,
        ] {
            assert!(!g.admit(k, sent), "{k:?}");
        }
        // The IME and everything else are not filtered.
        assert!(g.admit(Kind::ImeResult, sent));
        assert!(g.admit(Kind::Other, sent));
    }

    #[test]
    fn ime_results_let_their_characters_in() {
        let mut g = Guard::default();
        assert!(g.admit(Kind::ImeResult, POSTED));
        assert!(g.admit(Kind::Char, POSTED));
        assert!(g.admit(Kind::Char, POSTED));
        // Until the next key.
        assert!(!g.admit(Kind::KeyDown, POSTED));
        assert!(!g.admit(Kind::Char, POSTED));
    }

    #[test]
    fn pointer_input_needs_a_source() {
        let mut g = Guard::default();
        assert!(g.admit(Kind::Pointer, REAL));
        assert!(g.admit(Kind::Wheel, REAL));
        assert!(!g.admit(Kind::Pointer, POSTED));
        assert!(!g.admit(Kind::Wheel, POSTED));
    }
}
