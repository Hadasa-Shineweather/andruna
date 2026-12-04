//! Windows' sensor readings as Android's sensor values.
//!
//! Axes: Windows and Android both use the device's coordinate system in
//! its natural orientation (x to the right, y up the screen, z out of the
//! screen toward the user), so no axis is swapped. Units and signs:
//!
//! | Sensor | Windows | Android |
//! | --- | --- | --- |
//! | Accelerometer | g, the acceleration of the device: (0, 0, -1) lying face up | m/s², the force on it: (0, 0, +9.81) face up, so `-g x 9.80665` |
//! | Gyroscope | degrees per second | radians per second (both counter-clockwise positive) |
//! | Magnetometer | µT | µT |
//! | Light | lux | lux |
//! | Orientation | quaternion (x, y, z, w) | rotation vector (x, y, z, w, heading accuracy in radians, -1 when unknown) |
//! | Hinge angle | degrees | degrees |
//! | Pedometer | cumulative steps per step kind | steps (one total) |
//!
//! Timestamps: Android's are nanoseconds of `elapsedRealtimeNanos`
//! (`CLOCK_BOOTTIME`), which andruna-lx takes from Windows' interrupt time
//! (`QueryInterruptTimePrecise`, counting sleep). A reading carries the
//! system time it was taken at (and on some drivers a performance
//! counter); its age at delivery is taken off the interrupt time of the
//! moment it arrives.

use crate::event::{STATUS_ACCURACY_HIGH, STATUS_ACCURACY_MEDIUM, STATUS_UNRELIABLE};

/// Standard gravity, m/s² (`SensorManager.STANDARD_GRAVITY`).
pub const STANDARD_GRAVITY: f64 = 9.80665;

/// An accelerometer reading (g) as Android's values (m/s²).
pub fn accelerometer(g: [f64; 3]) -> [f32; 3] {
    g.map(|v| (-v * STANDARD_GRAVITY) as f32)
}

/// A gyrometer reading (degrees per second) as Android's (rad/s).
pub fn gyroscope(degrees_per_s: [f64; 3]) -> [f32; 3] {
    degrees_per_s.map(|v| v.to_radians() as f32)
}

/// A magnetometer reading: microtesla on both sides.
pub fn magnetometer(microtesla: [f32; 3]) -> [f32; 3] {
    microtesla
}

/// Windows' `MagnetometerAccuracy` (Unknown 0, Unreliable 1, Approximate
/// 2, High 3) as Android's accuracy.
pub fn magnetometer_status(accuracy: i32) -> i8 {
    match accuracy {
        3 => STATUS_ACCURACY_HIGH,
        2 => STATUS_ACCURACY_MEDIUM,
        _ => STATUS_UNRELIABLE,
    }
}

/// A quaternion (x, y, z, w) as Android's rotation vector: normalized,
/// with `w >= 0` (q and -q are the same rotation), and the heading
/// accuracy unknown (-1: Windows reports a class, not an angle). The game
/// rotation vector has no fifth value.
pub fn rotation_vector(q: [f32; 4], with_heading_accuracy: bool) -> Vec<f32> {
    let n = q.iter().map(|v| v * v).sum::<f32>().sqrt();
    let mut v = if n > 0.0 {
        q.map(|x| x / n)
    } else {
        [0.0, 0.0, 0.0, 1.0]
    };
    if v[3] < 0.0 {
        v = v.map(|x| -x);
    }
    let mut out = v.to_vec();
    if with_heading_accuracy {
        out.push(-1.0);
    }
    out
}

/// The total of a pedometer's cumulative steps (each step kind counts
/// separately on Windows; Android's step counter is one total).
pub fn steps(cumulative: &[i32]) -> u64 {
    cumulative.iter().map(|&n| n.max(0) as u64).sum()
}

/// The time of a reading taken at system time `reading_100ns` (Windows'
/// `DateTime`, 100 ns units since 1601), delivered when the system time
/// was `now_100ns` and the interrupt time `now_boot_100ns`: nanoseconds of
/// `elapsedRealtimeNanos`. A reading from the future (the system clock was
/// set back) counts as taken now.
pub fn boot_time_ns(reading_100ns: i64, now_100ns: i64, now_boot_100ns: i64) -> i64 {
    let age = now_100ns.saturating_sub(reading_100ns).max(0);
    now_boot_100ns
        .saturating_sub(age)
        .max(0)
        .saturating_mul(100)
}

/// The same from performance counter values (`PerformanceCount`, in 100 ns
/// units): the age is measured on the counter.
pub fn boot_time_from_counter_ns(
    reading_100ns: i64,
    now_counter_100ns: i64,
    now_boot_100ns: i64,
) -> i64 {
    boot_time_ns(reading_100ns, now_counter_100ns, now_boot_100ns)
}

/// Timestamps of one sensor that only go forward, as Android requires of
/// a sensor's events.
#[derive(Debug, Default)]
pub struct Monotonic {
    last: i64,
}

impl Monotonic {
    pub fn next(&mut self, t: i64) -> i64 {
        let t = if t <= self.last { self.last + 1 } else { t };
        self.last = t;
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn a_pc_lying_face_up_reads_plus_g_on_z() {
        // Windows reports the device's acceleration: -1 g on z face up.
        let a = accelerometer([0.0, 0.0, -1.0]);
        assert!(close(a[0], 0.0) && close(a[1], 0.0) && close(a[2], 9.80665));
        // A laptop's screen leaning back (as measured on the development
        // PC): Windows (-0.031, -0.684, -0.766) g; Android's y and z are
        // positive, as for a phone held up and tilted back.
        let a = accelerometer([-0.03125, -0.683593, -0.765625]);
        assert!(close(a[0], 0.306_458) && close(a[1], 6.703_786) && close(a[2], 7.508_215));
    }

    #[test]
    fn gyroscope_in_radians_magnetometer_unchanged() {
        let w = gyroscope([180.0, -90.0, 57.29578]);
        assert!(close(w[0], std::f32::consts::PI));
        assert!(close(w[1], -std::f32::consts::FRAC_PI_2));
        assert!(close(w[2], 1.0));
        assert_eq!(magnetometer([22.5, -5.0, -40.25]), [22.5, -5.0, -40.25]);
        assert_eq!(magnetometer_status(0), STATUS_UNRELIABLE);
        assert_eq!(magnetometer_status(1), STATUS_UNRELIABLE);
        assert_eq!(magnetometer_status(2), STATUS_ACCURACY_MEDIUM);
        assert_eq!(magnetometer_status(3), STATUS_ACCURACY_HIGH);
    }

    #[test]
    fn rotation_vectors_are_unit_quaternions_with_w_not_negative() {
        let r = rotation_vector([0.0, 0.0, -1.0, -1.0], true);
        assert_eq!(r.len(), 5);
        assert!(close(r[2], std::f32::consts::FRAC_1_SQRT_2));
        assert!(close(r[3], std::f32::consts::FRAC_1_SQRT_2));
        assert_eq!(r[4], -1.0);
        let g = rotation_vector([0.0, 0.0, 0.0, 0.0], false);
        assert_eq!(g, vec![0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn steps_are_one_total() {
        assert_eq!(steps(&[120, 30, 0]), 150);
        assert_eq!(steps(&[-1]), 0);
    }

    #[test]
    fn timestamps_are_on_the_boot_clock() {
        // A reading 5 ms old arrives when the interrupt time is 10 s.
        let now = 133_000_000_000_000_000i64;
        let t = boot_time_ns(now - 50_000, now, 100_000_000);
        assert_eq!(t, 10_000_000_000 - 5_000_000);
        // A reading stamped after "now" (the clock moved): taken now.
        assert_eq!(boot_time_ns(now + 10, now, 100_000_000), 10_000_000_000);
        // Never before boot.
        assert_eq!(boot_time_ns(0, now, 100), 0);
        assert_eq!(
            boot_time_from_counter_ns(1_000, 1_500, 100_000),
            (100_000 - 500) * 100
        );
    }

    #[test]
    fn timestamps_only_go_forward() {
        let mut m = Monotonic::default();
        assert_eq!(m.next(100), 100);
        assert_eq!(m.next(100), 101);
        assert_eq!(m.next(50), 102);
        assert_eq!(m.next(200), 200);
    }
}
