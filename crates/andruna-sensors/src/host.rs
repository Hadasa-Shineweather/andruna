//! The sensors Windows reports, and running them.
//!
//! [`present`] lists the sensors of this PC that Android has a type for,
//! from Windows' defaults (`GetDefault`, `GetDefaultAsync`): a sensor
//! Windows does not report is absent, never synthesized. [`Running`]
//! starts one at a report interval and batch latency and hands each
//! reading, converted, to a callback; dropping it stops the sensor.

use std::sync::{Arc, Mutex};

use windows::Devices::Sensors::{
    Accelerometer, AccelerometerReadingChangedEventArgs, Gyrometer,
    GyrometerReadingChangedEventArgs, HingeAngleSensor, HingeAngleSensorReadingChangedEventArgs,
    LightSensor, LightSensorReadingChangedEventArgs, Magnetometer,
    MagnetometerReadingChangedEventArgs, OrientationSensor,
    OrientationSensorReadingChangedEventArgs, Pedometer, PedometerReadingChangedEventArgs,
};
use windows::Foundation::{DateTime, IReference, TimeSpan, TypedEventHandler};
use windows::core::Ref;

use crate::convert::{self, Monotonic};
use crate::event::{self, Event, STATUS_ACCURACY_HIGH, Values};

/// What Android's sensor list says of a sensor.
#[derive(Clone, Debug, PartialEq)]
pub struct SensorInfo {
    /// The handle apps see (Andruna uses the Android type: one per type).
    pub handle: i32,
    /// Android's type (`Sensor.TYPE_*`).
    pub kind: i32,
    pub name: String,
    pub vendor: String,
    pub version: i32,
    /// The largest value, in Android's unit.
    pub max_range: f32,
    pub resolution: f32,
    /// mA; Windows does not report it, so 0 unless the driver does.
    pub power_ma: f32,
    /// The shortest interval between events, µs (0 for an on-change
    /// sensor).
    pub min_delay_us: i32,
    /// The longest, µs.
    pub max_delay_us: i32,
    /// Events Windows can batch (`MaxBatchSize`; 0: no batching).
    pub fifo_max: u32,
    /// `Sensor.mFlags`: the reporting mode in bits 1..3.
    pub flags: u32,
    /// The permission an app needs to use it (empty: none).
    pub permission: String,
}

/// Reporting modes (`SENSOR_FLAG_*_MODE`).
pub const FLAG_CONTINUOUS: u32 = 0;
pub const FLAG_ON_CHANGE: u32 = 1 << 1;

/// Windows' report interval when an app asks for none it can have: the
/// sensor's default (ms).
const DEFAULT_INTERVAL_MS: u32 = 0;

/// The longest interval Android apps may ask a continuous sensor for (1 s).
const MAX_DELAY_US: i32 = 1_000_000;

/// A sensor of Windows' that Android has a type for.
#[derive(Clone)]
pub enum Device {
    Accelerometer(Accelerometer),
    Gyroscope(Gyrometer),
    Magnetometer(Magnetometer),
    Light(LightSensor),
    /// The absolute orientation (with the compass): `TYPE_ROTATION_VECTOR`.
    Rotation(OrientationSensor),
    /// The relative one (no compass): `TYPE_GAME_ROTATION_VECTOR`.
    GameRotation(OrientationSensor),
    Hinge(HingeAngleSensor),
    Steps(Pedometer),
}

/// A sensor of this PC: its description and the Windows object.
#[derive(Clone)]
pub struct Present {
    pub info: SensorInfo,
    pub device: Device,
}

fn info(kind: i32, name: &str, max_range: f32, resolution: f32) -> SensorInfo {
    SensorInfo {
        handle: kind,
        kind,
        name: name.into(),
        // Windows' sensor stack, whatever the hardware's maker.
        vendor: "Windows".into(),
        version: 1,
        max_range,
        resolution,
        power_ma: 0.0,
        min_delay_us: 0,
        max_delay_us: MAX_DELAY_US,
        fifo_max: 0,
        flags: FLAG_CONTINUOUS,
        permission: String::new(),
    }
}

/// `MinimumReportInterval` (ms) as Android's minimum delay (µs).
fn min_delay(ms: windows::core::Result<u32>) -> i32 {
    ms.map(|v| (v.max(1) as i32).saturating_mul(1000))
        .unwrap_or(0)
}

/// The sensors of this PC that Android has a type for, in Android's
/// order of types. Ranges and resolutions are not reported by Windows'
/// sensor API: they are the usual values of PC sensors (documented in
/// ADR 0167), not measurements.
pub fn present() -> Vec<Present> {
    let mut v = Vec::new();
    if let Ok(s) = Accelerometer::GetDefault() {
        let mut i = info(
            event::TYPE_ACCELEROMETER,
            "Accelerometer",
            // ±8 g, the common range of laptop and tablet accelerometers.
            (8.0 * convert::STANDARD_GRAVITY) as f32,
            0.0024,
        );
        i.min_delay_us = min_delay(s.MinimumReportInterval());
        i.fifo_max = s.MaxBatchSize().unwrap_or(0);
        v.push(Present {
            info: i,
            device: Device::Accelerometer(s),
        });
    }
    if let Ok(s) = Magnetometer::GetDefault() {
        let mut i = info(event::TYPE_MAGNETIC_FIELD, "Magnetometer", 2000.0, 0.1);
        i.min_delay_us = min_delay(s.MinimumReportInterval());
        i.fifo_max = s.MaxBatchSize().unwrap_or(0);
        v.push(Present {
            info: i,
            device: Device::Magnetometer(s),
        });
    }
    if let Ok(s) = Gyrometer::GetDefault() {
        let mut i = info(
            event::TYPE_GYROSCOPE,
            "Gyroscope",
            // ±2000 degrees per second.
            2000f32.to_radians(),
            0.001,
        );
        i.min_delay_us = min_delay(s.MinimumReportInterval());
        i.fifo_max = s.MaxBatchSize().unwrap_or(0);
        v.push(Present {
            info: i,
            device: Device::Gyroscope(s),
        });
    }
    if let Ok(s) = LightSensor::GetDefault() {
        let mut i = info(event::TYPE_LIGHT, "Ambient light sensor", 100_000.0, 1.0);
        // On change: events when the light changes, no minimum delay.
        i.flags = FLAG_ON_CHANGE;
        i.max_delay_us = 0;
        i.fifo_max = s.MaxBatchSize().unwrap_or(0);
        v.push(Present {
            info: i,
            device: Device::Light(s),
        });
    }
    if let Ok(s) = OrientationSensor::GetDefault() {
        let mut i = info(event::TYPE_ROTATION_VECTOR, "Rotation vector", 1.0, 1e-5);
        i.min_delay_us = min_delay(s.MinimumReportInterval());
        i.fifo_max = s.MaxBatchSize().unwrap_or(0);
        v.push(Present {
            info: i,
            device: Device::Rotation(s),
        });
    }
    if let Ok(s) = OrientationSensor::GetDefaultForRelativeReadings() {
        let mut i = info(
            event::TYPE_GAME_ROTATION_VECTOR,
            "Game rotation vector",
            1.0,
            1e-5,
        );
        i.min_delay_us = min_delay(s.MinimumReportInterval());
        i.fifo_max = s.MaxBatchSize().unwrap_or(0);
        v.push(Present {
            info: i,
            device: Device::GameRotation(s),
        });
    }
    if let Ok(Ok(s)) = Pedometer::GetDefaultAsync().map(|o| o.join()) {
        let mut i = info(event::TYPE_STEP_COUNTER, "Step counter", f32::MAX, 1.0);
        i.flags = FLAG_ON_CHANGE;
        i.max_delay_us = 0;
        // As on Android: apps targeting API 29 or later need it.
        i.permission = "android.permission.ACTIVITY_RECOGNITION".into();
        v.push(Present {
            info: i,
            device: Device::Steps(s),
        });
    }
    if let Ok(Ok(s)) = HingeAngleSensor::GetDefaultAsync().map(|o| o.join()) {
        let mut i = info(event::TYPE_HINGE_ANGLE, "Hinge angle", 360.0, 1.0);
        i.flags = FLAG_ON_CHANGE;
        i.max_delay_us = 0;
        if let Ok(t) = s.MinReportThresholdInDegrees() {
            i.resolution = t as f32;
        }
        v.push(Present {
            info: i,
            device: Device::Hinge(s),
        });
    }
    v
}

/// Where a running sensor's events go.
pub type Sink = Arc<dyn Fn(Event) + Send + Sync>;

/// The moments needed to put a reading on the boot clock.
pub mod clock {
    use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
    use windows::Win32::System::WindowsProgramming::QueryInterruptTimePrecise;

    /// The system time, 100 ns units since 1601 (Windows' `DateTime`).
    pub fn system_100ns() -> i64 {
        // SAFETY: no arguments; returns a value.
        let f = unsafe { GetSystemTimePreciseAsFileTime() };
        ((u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)) as i64
    }

    /// Interrupt time, 100 ns units (andruna-lx's `CLOCK_BOOTTIME`).
    pub fn boot_100ns() -> i64 {
        // SAFETY: no arguments; returns a value.
        unsafe { QueryInterruptTimePrecise() as i64 }
    }

    /// The performance counter in 100 ns units (as a reading's
    /// `PerformanceCount`).
    pub fn counter_100ns() -> i64 {
        let (mut c, mut f) = (0i64, 0i64);
        // SAFETY: both are valid out pointers.
        unsafe {
            let _ = QueryPerformanceCounter(&mut c);
            let _ = QueryPerformanceFrequency(&mut f);
        }
        if f <= 0 {
            return 0;
        }
        ((c as i128) * 10_000_000 / (f as i128)) as i64
    }
}

/// A reading's time on the boot clock (ns): from its performance count
/// when the driver gave one, else from its system time.
fn stamp(time: windows::core::Result<DateTime>, count: Option<i64>) -> i64 {
    let boot = clock::boot_100ns();
    if let Some(c) = count {
        return convert::boot_time_from_counter_ns(c, clock::counter_100ns(), boot);
    }
    match time {
        Ok(t) => convert::boot_time_ns(t.UniversalTime, clock::system_100ns(), boot),
        Err(_) => boot.saturating_mul(100),
    }
}

fn count(r: windows::core::Result<IReference<TimeSpan>>) -> Option<i64> {
    r.ok()?.Value().ok().map(|t| t.Duration)
}

/// A sensor started for apps. Dropping it stops it.
pub struct Running {
    device: Device,
    token: i64,
}

impl Running {
    /// Starts `p` with readings at least `interval_us` apart and held up
    /// to `latency_us` for batching (both as far as Windows allows; 0 for
    /// the sensor's default), each converted and given to `sink`.
    pub fn start(p: &Present, interval_us: u32, latency_us: u32, sink: Sink) -> Option<Running> {
        let handle = p.info.handle;
        let kind = p.info.kind;
        let mono = Arc::new(Mutex::new(Monotonic::default()));
        let emit = move |t: i64, values: Values| {
            let t = mono.lock().unwrap_or_else(|e| e.into_inner()).next(t);
            sink(Event {
                sensor: handle,
                kind,
                timestamp_ns: t,
                values,
            });
        };
        // Windows takes milliseconds; a request below its minimum gets
        // the minimum.
        let ms = |us: u32, min: u32| {
            if us == 0 {
                DEFAULT_INTERVAL_MS
            } else {
                (us / 1000).max(min).max(1)
            }
        };
        let token = match &p.device {
            Device::Accelerometer(s) => {
                let min = s.MinimumReportInterval().unwrap_or(0);
                let _ = s.SetReportInterval(ms(interval_us, min));
                let _ = s.SetReportLatency(latency_us / 1000);
                s.ReadingChanged(&TypedEventHandler::new(
                    move |_, a: Ref<AccelerometerReadingChangedEventArgs>| {
                        let r = a.ok()?.Reading()?;
                        let v = convert::accelerometer([
                            r.AccelerationX()?,
                            r.AccelerationY()?,
                            r.AccelerationZ()?,
                        ]);
                        let t = stamp(r.Timestamp(), count(r.PerformanceCount()));
                        emit(t, Values::Vector(v, STATUS_ACCURACY_HIGH));
                        Ok(())
                    },
                ))
            }
            Device::Gyroscope(s) => {
                let min = s.MinimumReportInterval().unwrap_or(0);
                let _ = s.SetReportInterval(ms(interval_us, min));
                let _ = s.SetReportLatency(latency_us / 1000);
                s.ReadingChanged(&TypedEventHandler::new(
                    move |_, a: Ref<GyrometerReadingChangedEventArgs>| {
                        let r = a.ok()?.Reading()?;
                        let v = convert::gyroscope([
                            r.AngularVelocityX()?,
                            r.AngularVelocityY()?,
                            r.AngularVelocityZ()?,
                        ]);
                        let t = stamp(r.Timestamp(), count(r.PerformanceCount()));
                        emit(t, Values::Vector(v, STATUS_ACCURACY_HIGH));
                        Ok(())
                    },
                ))
            }
            Device::Magnetometer(s) => {
                let min = s.MinimumReportInterval().unwrap_or(0);
                let _ = s.SetReportInterval(ms(interval_us, min));
                let _ = s.SetReportLatency(latency_us / 1000);
                s.ReadingChanged(&TypedEventHandler::new(
                    move |_, a: Ref<MagnetometerReadingChangedEventArgs>| {
                        let r = a.ok()?.Reading()?;
                        let v = convert::magnetometer([
                            r.MagneticFieldX()?,
                            r.MagneticFieldY()?,
                            r.MagneticFieldZ()?,
                        ]);
                        let status = convert::magnetometer_status(
                            r.DirectionalAccuracy().map(|a| a.0).unwrap_or(0),
                        );
                        let t = stamp(r.Timestamp(), count(r.PerformanceCount()));
                        emit(t, Values::Vector(v, status));
                        Ok(())
                    },
                ))
            }
            Device::Light(s) => {
                let min = s.MinimumReportInterval().unwrap_or(0);
                let _ = s.SetReportInterval(ms(interval_us, min));
                let _ = s.SetReportLatency(latency_us / 1000);
                let first = s.GetCurrentReading().ok();
                let token = s.ReadingChanged(&TypedEventHandler::new({
                    let emit = emit.clone();
                    move |_, a: Ref<LightSensorReadingChangedEventArgs>| {
                        let r = a.ok()?.Reading()?;
                        let t = stamp(r.Timestamp(), count(r.PerformanceCount()));
                        emit(t, Values::Floats(vec![r.IlluminanceInLux()?]));
                        Ok(())
                    }
                }));
                // An on-change sensor reports its current value when it is
                // enabled, as Android's do.
                if let Some(r) = first
                    && let Ok(lux) = r.IlluminanceInLux()
                {
                    emit(
                        stamp(r.Timestamp(), count(r.PerformanceCount())),
                        Values::Floats(vec![lux]),
                    );
                }
                token
            }
            Device::Rotation(s) | Device::GameRotation(s) => {
                let heading = matches!(p.device, Device::Rotation(_));
                let min = s.MinimumReportInterval().unwrap_or(0);
                let _ = s.SetReportInterval(ms(interval_us, min));
                let _ = s.SetReportLatency(latency_us / 1000);
                s.ReadingChanged(&TypedEventHandler::new(
                    move |_, a: Ref<OrientationSensorReadingChangedEventArgs>| {
                        let r = a.ok()?.Reading()?;
                        let q = r.Quaternion()?;
                        let v = convert::rotation_vector([q.X()?, q.Y()?, q.Z()?, q.W()?], heading);
                        let t = stamp(r.Timestamp(), count(r.PerformanceCount()));
                        emit(t, Values::Floats(v));
                        Ok(())
                    },
                ))
            }
            Device::Hinge(s) => {
                let first = s.GetCurrentReadingAsync().and_then(|o| o.join()).ok();
                let token = s.ReadingChanged(&TypedEventHandler::new({
                    let emit = emit.clone();
                    move |_, a: Ref<HingeAngleSensorReadingChangedEventArgs>| {
                        let r = a.ok()?.Reading()?;
                        let t = stamp(r.Timestamp(), None);
                        emit(t, Values::Floats(vec![r.AngleInDegrees()? as f32]));
                        Ok(())
                    }
                }));
                if let Some(r) = first
                    && let Ok(a) = r.AngleInDegrees()
                {
                    emit(stamp(r.Timestamp(), None), Values::Floats(vec![a as f32]));
                }
                token
            }
            Device::Steps(s) => {
                let min = s.MinimumReportInterval().unwrap_or(0);
                let _ = s.SetReportInterval(ms(interval_us, min));
                let total = |s: &Pedometer| -> Option<u64> {
                    let map = s.GetCurrentReadings().ok()?;
                    let mut n = Vec::new();
                    for kv in map {
                        n.push(kv.Value().ok()?.CumulativeSteps().ok()?);
                    }
                    Some(convert::steps(&n))
                };
                let first = total(s);
                let token = s.ReadingChanged(&TypedEventHandler::new({
                    let emit = emit.clone();
                    move |p: Ref<Pedometer>, a: Ref<PedometerReadingChangedEventArgs>| {
                        let r = a.ok()?.Reading()?;
                        // The reading is of one step kind: report the total.
                        if let Ok(p) = p.ok()
                            && let Some(n) = total(p)
                        {
                            emit(stamp(r.Timestamp(), None), Values::Steps(n));
                        }
                        Ok(())
                    }
                }));
                if let Some(n) = first {
                    emit(clock::boot_100ns().saturating_mul(100), Values::Steps(n));
                }
                token
            }
        };
        token.ok().map(|token| Running {
            device: p.device.clone(),
            token,
        })
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let t = self.token;
        // Removing the handler stops Windows' sensor when nothing else
        // listens; the interval and latency go back to the default.
        match &self.device {
            Device::Accelerometer(s) => {
                let _ = s.RemoveReadingChanged(t);
                let _ = s.SetReportInterval(0);
            }
            Device::Gyroscope(s) => {
                let _ = s.RemoveReadingChanged(t);
                let _ = s.SetReportInterval(0);
            }
            Device::Magnetometer(s) => {
                let _ = s.RemoveReadingChanged(t);
                let _ = s.SetReportInterval(0);
            }
            Device::Light(s) => {
                let _ = s.RemoveReadingChanged(t);
                let _ = s.SetReportInterval(0);
            }
            Device::Rotation(s) | Device::GameRotation(s) => {
                let _ = s.RemoveReadingChanged(t);
                let _ = s.SetReportInterval(0);
            }
            Device::Hinge(s) => {
                let _ = s.RemoveReadingChanged(t);
            }
            Device::Steps(s) => {
                let _ = s.RemoveReadingChanged(t);
            }
        }
    }
}
