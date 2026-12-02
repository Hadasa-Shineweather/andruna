//! The hardware features the PC really has, for the system server's
//! `PackageManager.hasSystemFeature` (ADR 0138): sent once at its start as
//! the `features` control line, read once per process as on Android.
//!
//! - Touch: `android.hardware.touchscreen` and its multitouch levels by the
//!   touch points Windows reports; without a touch screen
//!   `android.hardware.faketouch`, as on Android on PCs (the mouse gives
//!   taps and drags).
//! - `android.hardware.microphone` when Windows has a default input
//!   endpoint (capture is brokered by sysd, ADR 0134).
//! - `android.hardware.location.gps` only with a GNSS device (the location
//!   service's `gps` provider, ADR 0136).
//! - `android.hardware.type.pc`: always.
//!
//! Not declared, though the PC may have the hardware: a camera (no camera
//! service yet) and a gamepad (controllers do not reach apps yet); a
//! compass (PCs have none to speak of).

/// What sysd measured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hardware {
    /// Touch points of the touch screen (0: none).
    pub touch_points: u32,
    pub microphone: bool,
    pub gnss: bool,
}

/// This PC's hardware.
pub fn detect() -> Hardware {
    Hardware {
        touch_points: touch_points(),
        microphone: andruna_media::devices::default_device(true).is_some(),
        gnss: crate::location::gnss_present(),
    }
}

fn touch_points() -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_MAXIMUMTOUCHES};
    // SAFETY: no pointers.
    let n = unsafe { GetSystemMetrics(SM_MAXIMUMTOUCHES) };
    n.max(0) as u32
}

/// The features `h` gives.
pub fn names(h: &Hardware) -> Vec<&'static str> {
    let mut v = vec!["android.hardware.type.pc"];
    if h.touch_points > 0 {
        v.push("android.hardware.touchscreen");
        v.push("android.hardware.faketouch");
        if h.touch_points >= 2 {
            v.push("android.hardware.touchscreen.multitouch");
            v.push("android.hardware.touchscreen.multitouch.distinct");
            v.push("android.hardware.faketouch.multitouch.distinct");
        }
        if h.touch_points >= 5 {
            v.push("android.hardware.touchscreen.multitouch.jazzhand");
            v.push("android.hardware.faketouch.multitouch.jazzhand");
        }
    } else {
        v.push("android.hardware.faketouch");
    }
    if h.microphone {
        v.push("android.hardware.microphone");
    }
    if h.gnss {
        v.push("android.hardware.location.gps");
    }
    v
}

/// The control line: `features <name,...>`.
pub fn line(h: &Hardware) -> String {
    format!("features {}\n", names(h).join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn features_follow_the_hardware() {
        let none = Hardware::default();
        assert_eq!(
            line(&none),
            "features android.hardware.type.pc,android.hardware.faketouch\n"
        );
        let all = Hardware {
            touch_points: 10,
            microphone: true,
            gnss: true,
        };
        let n = names(&all);
        for f in [
            "android.hardware.touchscreen",
            "android.hardware.touchscreen.multitouch.jazzhand",
            "android.hardware.microphone",
            "android.hardware.location.gps",
        ] {
            assert!(n.contains(&f), "{f}");
        }
        let two = names(&Hardware {
            touch_points: 2,
            ..Hardware::default()
        });
        assert!(two.contains(&"android.hardware.touchscreen.multitouch.distinct"));
        assert!(!two.contains(&"android.hardware.touchscreen.multitouch.jazzhand"));
    }
}
