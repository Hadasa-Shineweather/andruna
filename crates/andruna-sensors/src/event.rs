//! Android's sensor event (`sensors_event_t`, the NDK's `ASensorEvent`) as
//! the bytes an app reads from its event channel: 104 bytes, little
//! endian, as `hardware/libhardware/include/hardware/sensors.h` lays it
//! out for a 64-bit process:
//!
//! ```text
//!  0 i32 version (the struct's size, 104)
//!  4 i32 sensor (the handle)
//!  8 i32 type
//! 12 i32 reserved0
//! 16 i64 timestamp (ns, the clock of SystemClock.elapsedRealtimeNanos)
//! 24 16 x f32 data (vector: x, y, z, then i8 status at byte 12;
//!    meta_data: i32 what, i32 sensor; step counter: u64)
//! 88 u32 flags
//! 92 3 x i32 reserved1
//! ```

/// The size of one event.
pub const EVENT_SIZE: usize = 104;

/// Android's sensor types (`Sensor.TYPE_*`) Andruna offers, and the meta
/// data type of a flush-complete event.
pub const TYPE_META_DATA: i32 = 0;
pub const TYPE_ACCELEROMETER: i32 = 1;
pub const TYPE_MAGNETIC_FIELD: i32 = 2;
pub const TYPE_GYROSCOPE: i32 = 4;
pub const TYPE_LIGHT: i32 = 5;
pub const TYPE_ROTATION_VECTOR: i32 = 11;
pub const TYPE_GAME_ROTATION_VECTOR: i32 = 15;
pub const TYPE_STEP_COUNTER: i32 = 19;
pub const TYPE_HINGE_ANGLE: i32 = 36;

/// `META_DATA_FLUSH_COMPLETE` and the version of a meta data event.
pub const META_DATA_FLUSH_COMPLETE: i32 = 1;
pub const META_DATA_VERSION: i32 = 0x103;

/// Accuracy (`SensorManager.SENSOR_STATUS_*`).
pub const STATUS_UNRELIABLE: i8 = 0;
pub const STATUS_ACCURACY_LOW: i8 = 1;
pub const STATUS_ACCURACY_MEDIUM: i8 = 2;
pub const STATUS_ACCURACY_HIGH: i8 = 3;

/// One event of a sensor.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// The sensor's handle.
    pub sensor: i32,
    /// Its Android type.
    pub kind: i32,
    /// Nanoseconds on the clock of `SystemClock.elapsedRealtimeNanos`.
    pub timestamp_ns: i64,
    pub values: Values,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Values {
    /// x, y, z and the accuracy (accelerometer, gyroscope, magnetic field).
    Vector([f32; 3], i8),
    /// Plain values (light, rotation vectors, hinge angle).
    Floats(Vec<f32>),
    /// A step counter's total.
    Steps(u64),
    /// The flush of `sensor` is complete (`TYPE_META_DATA`).
    FlushComplete,
}

impl Event {
    /// The flush-complete event of the sensor `handle`.
    pub fn flush_complete(handle: i32) -> Event {
        Event {
            sensor: handle,
            kind: TYPE_META_DATA,
            timestamp_ns: 0,
            values: Values::FlushComplete,
        }
    }

    /// The event's bytes.
    pub fn encode(&self) -> [u8; EVENT_SIZE] {
        let mut b = [0u8; EVENT_SIZE];
        let put = |b: &mut [u8; EVENT_SIZE], at: usize, v: &[u8]| {
            b[at..at + v.len()].copy_from_slice(v);
        };
        let meta = matches!(self.values, Values::FlushComplete);
        let version = if meta {
            META_DATA_VERSION
        } else {
            EVENT_SIZE as i32
        };
        put(&mut b, 0, &version.to_le_bytes());
        // A meta data event names its sensor in meta_data, not in `sensor`.
        put(
            &mut b,
            4,
            &(if meta { 0 } else { self.sensor }).to_le_bytes(),
        );
        put(&mut b, 8, &self.kind.to_le_bytes());
        put(&mut b, 16, &self.timestamp_ns.to_le_bytes());
        match &self.values {
            Values::Vector(v, status) => {
                for (i, x) in v.iter().enumerate() {
                    put(&mut b, 24 + 4 * i, &x.to_le_bytes());
                }
                b[24 + 12] = *status as u8;
            }
            Values::Floats(v) => {
                for (i, x) in v.iter().take(16).enumerate() {
                    put(&mut b, 24 + 4 * i, &x.to_le_bytes());
                }
            }
            Values::Steps(n) => put(&mut b, 24, &n.to_le_bytes()),
            Values::FlushComplete => {
                put(&mut b, 24, &META_DATA_FLUSH_COMPLETE.to_le_bytes());
                put(&mut b, 28, &self.sensor.to_le_bytes());
            }
        }
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn i32_at(b: &[u8], at: usize) -> i32 {
        i32::from_le_bytes(b[at..at + 4].try_into().unwrap())
    }

    fn f32_at(b: &[u8], at: usize) -> f32 {
        f32::from_le_bytes(b[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn a_vector_event_has_the_layout_of_sensors_event_t() {
        let e = Event {
            sensor: 1,
            kind: TYPE_ACCELEROMETER,
            timestamp_ns: 0x0102_0304_0506_0708,
            values: Values::Vector([0.5, -9.80665, 1.25], STATUS_ACCURACY_HIGH),
        };
        let b = e.encode();
        assert_eq!(i32_at(&b, 0), 104);
        assert_eq!(i32_at(&b, 4), 1);
        assert_eq!(i32_at(&b, 8), TYPE_ACCELEROMETER);
        assert_eq!(
            i64::from_le_bytes(b[16..24].try_into().unwrap()),
            0x0102_0304_0506_0708
        );
        assert_eq!(f32_at(&b, 24), 0.5);
        assert_eq!(f32_at(&b, 28), -9.80665);
        assert_eq!(f32_at(&b, 32), 1.25);
        // vector.status, the byte after z.
        assert_eq!(b[36], 3);
        assert!(b[88..].iter().all(|&x| x == 0));
    }

    #[test]
    fn floats_steps_and_flush() {
        let e = Event {
            sensor: 11,
            kind: TYPE_ROTATION_VECTOR,
            timestamp_ns: 5,
            values: Values::Floats(vec![0.0, 0.0, 0.25, 0.5, -1.0]),
        };
        let b = e.encode();
        assert_eq!(f32_at(&b, 24 + 12), 0.5);
        assert_eq!(f32_at(&b, 24 + 16), -1.0);

        let s = Event {
            sensor: 19,
            kind: TYPE_STEP_COUNTER,
            timestamp_ns: 5,
            values: Values::Steps(1234),
        }
        .encode();
        assert_eq!(u64::from_le_bytes(s[24..32].try_into().unwrap()), 1234);

        let f = Event::flush_complete(5).encode();
        assert_eq!(i32_at(&f, 0), META_DATA_VERSION);
        assert_eq!(i32_at(&f, 4), 0);
        assert_eq!(i32_at(&f, 8), TYPE_META_DATA);
        assert_eq!(i32_at(&f, 24), META_DATA_FLUSH_COMPLETE);
        assert_eq!(i32_at(&f, 28), 5);
    }
}
