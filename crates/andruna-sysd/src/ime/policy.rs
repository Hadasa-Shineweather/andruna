//! The decisions about IME text and keyboard layouts from an app-owned
//! window, as pure functions: no Windows calls, no channel, no clock of
//! their own. [`super::broker`] feeds them what sysd observed.

use std::fmt;
use std::time::{Duration, Instant};

/// The first uid Android gives an app (`Process.FIRST_APPLICATION_UID`).
pub const FIRST_APPLICATION_UID: u32 = 10_000;

/// The tokens a window may hold: the messages it may send at once.
pub const BURST: u32 = 256;
/// The tokens a window gets back per second. A person with an input method
/// produces a few tens of messages per second.
pub const PER_SECOND: u32 = 128;
/// What an IME message costs.
pub const COST_IME: u32 = 1;
/// What a keyboard layout report costs: sysd asks Windows for every key of
/// the layout and may rewrite the key character map.
pub const COST_LAYOUT: u32 = 32;
/// The shortest time between two log lines about one window's dropped
/// messages.
pub const LOG_EVERY: Duration = Duration::from_secs(1);

/// The foreground window as sysd read it from Windows, and the process
/// that owns it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Foreground {
    pub hwnd: isize,
    pub pid: u32,
}

/// Why sysd did not pass a message from an app's window on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Refusal {
    /// Windows has no foreground window now.
    NoForeground,
    /// The window the app registered is not the foreground window.
    NotForeground,
    /// The foreground window has the registered handle but belongs to
    /// another process: the app registered a window that is not its own.
    WindowOfAnotherProcess,
    /// sysd's window manager does not consider the window the focused task
    /// window.
    TaskNotFocused,
    /// The sender's uid is not an app's.
    SenderNotAnApp,
    /// No editor has an input connection.
    NoEditor,
    /// The editor that has the input connection belongs to another uid.
    EditorOfAnotherUid,
    /// andruna_inputd is not running.
    NoInputServices,
    /// andruna_inputd cannot check the editor's uid (an older one).
    NoUidCheck,
    /// The window sent more than its budget allows.
    RateLimited,
    /// The IME channel is full.
    ChannelFull,
    /// The IME channel is closed or failed.
    ChannelFailed,
    /// Too many committed texts of all windows wait for their editors.
    Busy,
    /// The layout is not one Windows has loaded for the user.
    UnknownLayout,
}

impl Refusal {
    /// The reason as the log has it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoForeground => "no_foreground_window",
            Self::NotForeground => "window_not_foreground",
            Self::WindowOfAnotherProcess => "window_of_another_process",
            Self::TaskNotFocused => "task_not_focused",
            Self::SenderNotAnApp => "sender_not_an_app",
            Self::NoEditor => "no_editor",
            Self::EditorOfAnotherUid => "editor_of_another_uid",
            Self::NoInputServices => "no_input_services",
            Self::NoUidCheck => "input_services_without_uid_check",
            Self::RateLimited => "rate_limited",
            Self::ChannelFull => "ime_channel_full",
            Self::ChannelFailed => "ime_channel_failed",
            Self::Busy => "too_many_commits_waiting",
            Self::UnknownLayout => "layout_not_loaded",
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A window or layout handle from the app as the value Windows gives sysd:
/// handles of 64-bit processes keep their value in 32 bits, sign-extended.
/// `None` for 0 and for a value that is not of that form.
pub fn handle_value(v: u64) -> Option<isize> {
    let s = v as i64;
    (s != 0 && s == i64::from(s as i32)).then_some(s as isize)
}

/// Whether the sender's window has the focus. `hwnd` is the window the
/// app registered and `pid` the app's process, both from sysd's records;
/// `foreground` is what sysd read from Windows now; `task_focused` is
/// whether sysd's window manager considers the window the focused task
/// window. What the app says about its focus is no input here.
pub fn check_focus(
    hwnd: isize,
    pid: u32,
    task_focused: bool,
    foreground: Option<Foreground>,
) -> Result<(), Refusal> {
    let Some(fg) = foreground else {
        return Err(Refusal::NoForeground);
    };
    if fg.hwnd != hwnd {
        return Err(Refusal::NotForeground);
    }
    if fg.pid != pid {
        return Err(Refusal::WindowOfAnotherProcess);
    }
    if !task_focused {
        return Err(Refusal::TaskNotFocused);
    }
    Ok(())
}

/// Whether text of the package with uid `sender` may go to the editor that
/// has the input connection (`editor`: the uid of its process as
/// andruna_inputd reported it, `None` without an editor).
pub fn check_editor(sender: u32, editor: Option<u32>) -> Result<(), Refusal> {
    if sender < FIRST_APPLICATION_UID {
        return Err(Refusal::SenderNotAnApp);
    }
    match editor {
        None => Err(Refusal::NoEditor),
        Some(e) if e == sender => Ok(()),
        Some(_) => Err(Refusal::EditorOfAnotherUid),
    }
}

/// The layout handle an app reported, if it is one of the layouts Windows
/// has loaded for the user (`loaded`, from `GetKeyboardLayoutList`).
pub fn check_layout(hkl: u64, loaded: &[isize]) -> Result<isize, Refusal> {
    let h = handle_value(hkl).ok_or(Refusal::UnknownLayout)?;
    if loaded.contains(&h) {
        Ok(h)
    } else {
        Err(Refusal::UnknownLayout)
    }
}

/// A window's message budget: a token bucket of [`BURST`] tokens that
/// refills at [`PER_SECOND`].
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    tokens: u32,
    /// The time the tokens were counted for.
    at: Instant,
}

impl Budget {
    pub fn new(now: Instant) -> Self {
        Self {
            tokens: BURST,
            at: now,
        }
    }

    /// Takes `cost` tokens; false when the window does not have them.
    pub fn take(&mut self, cost: u32, now: Instant) -> bool {
        let elapsed = now.saturating_duration_since(self.at);
        let gained = elapsed.as_micros() * u128::from(PER_SECOND) / 1_000_000;
        if gained >= u128::from(BURST - self.tokens) {
            self.tokens = BURST;
            self.at = now;
        } else if gained > 0 {
            // `gained` is below BURST here.
            let gained = gained as u32;
            self.tokens += gained;
            // Only the time whole tokens stand for, so no part of a token
            // is lost between two calls.
            let micros = u64::from(gained) * 1_000_000 / u64::from(PER_SECOND);
            self.at += Duration::from_micros(micros);
        }
        if self.tokens < cost {
            return false;
        }
        self.tokens -= cost;
        true
    }
}

/// Limits the log lines about one window's dropped messages to one per
/// [`LOG_EVERY`], so an app cannot fill the log.
#[derive(Clone, Copy, Debug, Default)]
pub struct LogGate {
    last: Option<Instant>,
    suppressed: u32,
}

impl LogGate {
    /// Whether to write a line now: `Some(n)` with the number of drops
    /// that were not logged since the last line, `None` to stay silent.
    pub fn pass(&mut self, now: Instant) -> Option<u32> {
        match self.last {
            Some(t) if now.saturating_duration_since(t) < LOG_EVERY => {
                self.suppressed = self.suppressed.saturating_add(1);
                None
            }
            _ => {
                self.last = Some(now);
                Some(std::mem::take(&mut self.suppressed))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HWND: isize = 0x0004_0A2C;
    const PID: u32 = 4242;

    fn fg(hwnd: isize, pid: u32) -> Option<Foreground> {
        Some(Foreground { hwnd, pid })
    }

    #[test]
    fn focus_needs_the_registered_window_in_the_foreground() {
        assert_eq!(check_focus(HWND, PID, true, fg(HWND, PID)), Ok(()));
        assert_eq!(
            check_focus(HWND, PID, true, None),
            Err(Refusal::NoForeground)
        );
        assert_eq!(
            check_focus(HWND, PID, true, fg(HWND + 4, PID)),
            Err(Refusal::NotForeground)
        );
        // Another window of the same process (a dialog of the app, an
        // extra window it opened) is not the registered one.
        assert_eq!(
            check_focus(HWND, PID, true, fg(0x77, PID)),
            Err(Refusal::NotForeground)
        );
    }

    #[test]
    fn focus_refuses_a_registered_window_of_another_process() {
        // The app registered the handle of another app's window and waits
        // for the user to focus that one.
        assert_eq!(
            check_focus(HWND, PID, true, fg(HWND, PID + 1)),
            Err(Refusal::WindowOfAnotherProcess)
        );
    }

    #[test]
    fn focus_needs_the_window_manager_to_agree() {
        assert_eq!(
            check_focus(HWND, PID, false, fg(HWND, PID)),
            Err(Refusal::TaskNotFocused)
        );
        // What Windows says is checked first, so the log names it.
        assert_eq!(
            check_focus(HWND, PID, false, fg(1, PID)),
            Err(Refusal::NotForeground)
        );
    }

    #[test]
    fn editor_must_be_of_the_senders_uid() {
        assert_eq!(check_editor(10_078, Some(10_078)), Ok(()));
        assert_eq!(
            check_editor(10_078, Some(10_079)),
            Err(Refusal::EditorOfAnotherUid)
        );
        assert_eq!(check_editor(10_078, None), Err(Refusal::NoEditor));
        // The system server's editor (uid 1000) is never an app's target.
        assert_eq!(
            check_editor(10_078, Some(1000)),
            Err(Refusal::EditorOfAnotherUid)
        );
    }

    #[test]
    fn sender_must_be_an_app() {
        assert_eq!(check_editor(1000, Some(1000)), Err(Refusal::SenderNotAnApp));
        assert_eq!(check_editor(0, Some(0)), Err(Refusal::SenderNotAnApp));
        assert_eq!(check_editor(9_999, None), Err(Refusal::SenderNotAnApp));
        assert_eq!(check_editor(10_000, Some(10_000)), Ok(()));
    }

    #[test]
    fn handle_values_are_sign_extended_32_bit() {
        assert_eq!(handle_value(0), None);
        assert_eq!(handle_value(0x040D_040D), Some(0x040D_040D));
        // A layout of an input method: the high bit of the 32-bit value
        // is set, so the 64-bit value is sign-extended.
        assert_eq!(
            handle_value(0xFFFF_FFFF_E001_0411),
            Some(0xFFFF_FFFF_E001_0411u64 as i64 as isize)
        );
        assert_eq!(handle_value(0x0000_0000_E001_0411), None);
        assert_eq!(handle_value(0x0000_0001_0409_0409), None);
        assert_eq!(handle_value(u64::MAX), Some(-1));
    }

    #[test]
    fn layout_must_be_loaded() {
        let hebrew = 0x040D_040Disize;
        let us = 0x0409_0409isize;
        let ime = 0xFFFF_FFFF_E001_0411u64 as i64 as isize;
        let loaded = [us, hebrew, ime];
        assert_eq!(check_layout(0x040D_040D, &loaded), Ok(hebrew));
        assert_eq!(check_layout(0x0409_0409, &loaded), Ok(us));
        assert_eq!(check_layout(0xFFFF_FFFF_E001_0411, &loaded), Ok(ime));
        // A layout Windows knows but the user did not load.
        assert_eq!(
            check_layout(0x0419_0419, &loaded),
            Err(Refusal::UnknownLayout)
        );
        // The same language with another layout.
        assert_eq!(
            check_layout(0x0001_040D, &loaded),
            Err(Refusal::UnknownLayout)
        );
        assert_eq!(check_layout(0, &loaded), Err(Refusal::UnknownLayout));
        assert_eq!(
            check_layout(0x1_0000_0000 | 0x0409_0409, &loaded),
            Err(Refusal::UnknownLayout)
        );
        assert_eq!(
            check_layout(0x0409_0409, &[]),
            Err(Refusal::UnknownLayout)
        );
    }

    #[test]
    fn budget_allows_a_burst_then_the_rate() {
        let t0 = Instant::now();
        let mut b = Budget::new(t0);
        for _ in 0..BURST {
            assert!(b.take(COST_IME, t0));
        }
        assert!(!b.take(COST_IME, t0));
        // One second later: the rate, not the burst.
        let t1 = t0 + Duration::from_secs(1);
        for _ in 0..PER_SECOND {
            assert!(b.take(COST_IME, t1));
        }
        assert!(!b.take(COST_IME, t1));
        // A long pause fills it, and no further.
        let t2 = t1 + Duration::from_secs(3600);
        for _ in 0..BURST {
            assert!(b.take(COST_IME, t2));
        }
        assert!(!b.take(COST_IME, t2));
    }

    #[test]
    fn budget_keeps_parts_of_a_token() {
        let t0 = Instant::now();
        let mut b = Budget::new(t0);
        assert!(b.take(BURST, t0));
        // A token takes 1/128 s; asked every millisecond, a window gets
        // 128 in a second, not none.
        let mut got = 0;
        for ms in 1..=1000u64 {
            if b.take(COST_IME, t0 + Duration::from_millis(ms)) {
                got += 1;
            }
        }
        assert!((PER_SECOND - 1..=PER_SECOND).contains(&got), "{got}");
    }

    #[test]
    fn budget_charges_a_layout_more() {
        let t0 = Instant::now();
        let mut b = Budget::new(t0);
        for _ in 0..BURST / COST_LAYOUT {
            assert!(b.take(COST_LAYOUT, t0));
        }
        assert!(!b.take(COST_LAYOUT, t0));
        // A clock that goes back changes nothing.
        assert!(!b.take(COST_LAYOUT, t0 - Duration::from_millis(1)));
    }

    #[test]
    fn log_gate_counts_what_it_holds_back() {
        let t0 = Instant::now();
        let mut g = LogGate::default();
        assert_eq!(g.pass(t0), Some(0));
        for i in 1..=500u64 {
            assert_eq!(g.pass(t0 + Duration::from_millis(i)), None);
        }
        assert_eq!(g.pass(t0 + LOG_EVERY), Some(500));
        assert_eq!(g.pass(t0 + LOG_EVERY + Duration::from_millis(1)), None);
        assert_eq!(g.pass(t0 + LOG_EVERY * 2), Some(1));
    }

    #[test]
    fn reasons_have_distinct_log_names() {
        let all = [
            Refusal::NoForeground,
            Refusal::NotForeground,
            Refusal::WindowOfAnotherProcess,
            Refusal::TaskNotFocused,
            Refusal::SenderNotAnApp,
            Refusal::NoEditor,
            Refusal::EditorOfAnotherUid,
            Refusal::NoInputServices,
            Refusal::NoUidCheck,
            Refusal::RateLimited,
            Refusal::ChannelFull,
            Refusal::ChannelFailed,
            Refusal::Busy,
            Refusal::UnknownLayout,
        ];
        let names: std::collections::HashSet<_> = all.iter().map(|r| r.to_string()).collect();
        assert_eq!(names.len(), all.len());
        assert!(names.iter().all(|n| !n.contains(' ')));
    }
}
