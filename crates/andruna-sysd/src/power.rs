//! The PC's power state for the system server's `power` service, and the
//! wake locks apps hold (ADR 0123).
//!
//! - [`state`] reads `GetSystemPowerStatus`: AC or battery, the battery
//!   level, and whether Windows' battery saver (energy saver) is on. sysd
//!   sends it to the system server as the `power` control line.
//! - The system server reports the strongest wake lock apps hold with
//!   `@andruna awake none|system|display`. [`Awake`] keeps the PC awake
//!   accordingly with `SetThreadExecutionState` (`ES_SYSTEM_REQUIRED`, plus
//!   `ES_DISPLAY_REQUIRED` for screen wake locks) on a thread of its own,
//!   since the execution state belongs to the thread that set it. The PC
//!   then does not go to sleep (or turn the display off) while an app holds
//!   the lock, as an Android device does not; the user can still put it to
//!   sleep.

use std::sync::mpsc;

/// What `GetSystemPowerStatus` reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PowerState {
    /// `Some(true)` on AC power, `Some(false)` on battery, `None` unknown.
    pub ac: Option<bool>,
    /// Battery level in percent; `None` without a battery or unknown.
    pub battery: Option<u8>,
    /// Windows' battery saver is on.
    pub saver: bool,
}

/// The PC's power state now.
pub fn state() -> PowerState {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut s = SYSTEM_POWER_STATUS::default();
    // SAFETY: `s` is a valid out pointer for the call.
    if unsafe { GetSystemPowerStatus(&mut s) }.is_err() {
        return PowerState {
            ac: None,
            battery: None,
            saver: false,
        };
    }
    from_status(
        s.ACLineStatus,
        s.BatteryFlag,
        s.BatteryLifePercent,
        s.SystemStatusFlag,
    )
}

/// [`PowerState`] of `SYSTEM_POWER_STATUS` fields.
pub fn from_status(ac_line: u8, battery_flag: u8, percent: u8, status_flag: u8) -> PowerState {
    // BATTERY_FLAG_NO_BATTERY = 128, BATTERY_FLAG_UNKNOWN = 255;
    // BatteryLifePercent 255 is unknown.
    let has_battery = battery_flag != 128 && battery_flag != 255;
    PowerState {
        ac: match ac_line {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        },
        battery: (has_battery && percent <= 100).then_some(percent),
        saver: status_flag & 1 != 0,
    }
}

/// The `power` control line: `power <ac|battery|unknown> <percent|-> <saver|normal>`.
pub fn line(s: &PowerState) -> String {
    format!(
        "power {} {} {}\n",
        match s.ac {
            Some(true) => "ac",
            Some(false) => "battery",
            None => "unknown",
        },
        s.battery.map_or("-".to_string(), |p| p.to_string()),
        if s.saver { "saver" } else { "normal" }
    )
}

/// The strongest wake lock apps hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wake {
    None,
    /// The CPU stays on (a partial wake lock).
    System,
    /// The display stays on too (screen and full wake locks).
    Display,
}

impl Wake {
    pub fn parse(w: &str) -> Option<Self> {
        match w {
            "none" => Some(Self::None),
            "system" => Some(Self::System),
            "display" => Some(Self::Display),
            _ => None,
        }
    }

    /// The `SetThreadExecutionState` flags.
    pub fn flags(self) -> u32 {
        // ES_CONTINUOUS, ES_SYSTEM_REQUIRED, ES_DISPLAY_REQUIRED.
        const CONTINUOUS: u32 = 0x8000_0000;
        const SYSTEM: u32 = 0x1;
        const DISPLAY: u32 = 0x2;
        match self {
            Self::None => CONTINUOUS,
            Self::System => CONTINUOUS | SYSTEM,
            Self::Display => CONTINUOUS | SYSTEM | DISPLAY,
        }
    }
}

/// Holds the execution state the apps' wake locks ask for.
pub struct Awake {
    tx: mpsc::Sender<Wake>,
}

impl Awake {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel::<Wake>();
        let _ = std::thread::Builder::new()
            .name("power-awake".into())
            .spawn(move || {
                use windows::Win32::System::Power::{EXECUTION_STATE, SetThreadExecutionState};
                let mut last = Wake::None;
                for w in rx {
                    if w == last {
                        continue;
                    }
                    // SAFETY: sets this thread's execution state; no
                    // pointers are involved.
                    let prev = unsafe { SetThreadExecutionState(EXECUTION_STATE(w.flags())) };
                    crate::info!(
                        "power_awake",
                        wake = format!("{w:?}").to_lowercase(),
                        ok = prev.0 != 0
                    );
                    last = w;
                }
                // The channel closed: release the state.
                // SAFETY: as above.
                unsafe { SetThreadExecutionState(EXECUTION_STATE(Wake::None.flags())) };
            });
        Self { tx }
    }

    pub fn set(&self, w: Wake) {
        let _ = self.tx.send(w);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_lines() {
        assert_eq!(line(&from_status(1, 8, 100, 0)), "power ac 100 normal\n");
        assert_eq!(line(&from_status(0, 0, 47, 1)), "power battery 47 saver\n");
        // A desktop without a battery.
        assert_eq!(line(&from_status(1, 128, 255, 0)), "power ac - normal\n");
        assert_eq!(
            line(&from_status(255, 255, 255, 0)),
            "power unknown - normal\n"
        );
        assert!(state().battery.is_none_or(|p| p <= 100));
    }

    #[test]
    fn wake_flags() {
        assert_eq!(Wake::parse("system"), Some(Wake::System));
        assert_eq!(Wake::parse("x"), None);
        assert_eq!(Wake::None.flags(), 0x8000_0000);
        assert_eq!(Wake::Display.flags(), 0x8000_0003);
    }
}
