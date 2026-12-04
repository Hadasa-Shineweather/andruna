# 0167 - The PC's sensors for Android's sensor service

**Status:** proposed, 2026-12-04

## Context
Apps find sensors through `SensorManager` (Java) and `ASensorManager`
(NDK). Until now both listed none. Many PCs (convertibles, tablets,
some laptops) have an accelerometer, an ambient light sensor and
sometimes a gyroscope, a magnetometer, a fused orientation sensor, a
hinge angle sensor or a pedometer, reported by Windows'
`Windows.Devices.Sensors`. App processes run in an AppContainer and do
not call Windows; the compatibility policy forbids a synthetic sensor.

## Decision
- **sysd reads the sensors** (`andruna-sensors`, through the `windows`
  crate). A sensor is listed only when Windows' default for it exists:
  accelerometer (`TYPE_ACCELEROMETER`), gyrometer (`TYPE_GYROSCOPE`),
  magnetometer (`TYPE_MAGNETIC_FIELD`), light sensor (`TYPE_LIGHT`),
  absolute and relative orientation sensors (`TYPE_ROTATION_VECTOR`,
  `TYPE_GAME_ROTATION_VECTOR`), hinge angle sensor (`TYPE_HINGE_ANGLE`)
  and pedometer (`TYPE_STEP_COUNTER`). Nothing else is derived or
  synthesized. One sensor per type; its handle is its type.
- **Conversion**: g to m/s² with the sign of Android's convention
  (Windows reports the device's acceleration, Android the force on it),
  degrees per second to radians per second, µT and lux unchanged,
  quaternions normalized with `w >= 0` and an unknown heading accuracy
  (-1), the pedometer's step kinds summed. Both platforms use the same
  device axes. Timestamps are on `elapsedRealtimeNanos`'s clock (Windows'
  interrupt time): the reading's performance count when the driver gives
  one, else its system time, as an age subtracted from the moment of
  delivery; each sensor's timestamps only go forward.
- **The system server's `sensorservice`** speaks the native
  `ISensorServer` and `ISensorEventConnection` interfaces and asks sysd
  over the broker channel (`SENSOR`, `SENSOR_REPLY`, andruna-sensors'
  wire format, golden-tested from Rust and Java). Each event queue is a
  connection; sysd creates its event channel (a sequenced-packet pipe,
  one 104-byte `sensors_event_t` per message, Android's BitTube), keeps
  the writing end and hands the other to the system server, which gives
  it to the app as the BitTube descriptor. The app never reaches sysd.
- **Android's rules in the system server**: the step counter needs
  `ACTIVITY_RECOGNITION` for apps targeting API 29 or later; apps
  targeting API 31 or later without `HIGH_SAMPLING_RATE_SENSORS` get the
  accelerometer, gyroscope and magnetometer at 200 Hz at most (the list's
  minimum delay is capped too); a connection's events stop while its app
  has no visible activity and no foreground service (process state above
  `IMPORTANT_FOREGROUND`, so a minimized app gets none) and resume when it
  returns; a dead process's connections end.
- **sysd runs a Windows sensor only while an active connection has it
  enabled**, at the shortest requested period (never below Windows'
  `MinimumReportInterval`) and the shortest batch latency (Windows'
  `ReportLatency`, only for sensors with a batch size). With no listener
  it removes its handler and resets the interval, and Windows stops the
  sensor. A flush answers at once with a flush-complete event: Windows
  delivers batches as they arrive, so nothing is held back.
- **Guest natives**: `SystemSensorManager` and its `BaseEventQueue` and
  libandroid's `ASensor*` functions use a small client of these
  interfaces (`aosp/guest/jni/sensor_client.cpp`) instead of AOSP's
  libsensor, which needs libpermission, virtual device AIDL and aconfig
  libraries Andruna does not build.
- **Features**: `android.hardware.sensor.accelerometer`, `.gyroscope`,
  `.compass`, `.light`, `.stepcounter` and `.hinge_angle` are declared
  only for the sensors Windows reports.

## Consequences
- On a PC without sensors (or a system without sysd's broker channel)
  the list is empty, `getDefaultSensor` answers null and enabling fails,
  as on a device without them.
- Ranges and resolutions are typical PC values: Windows' sensor API does
  not report them (quality debt). Power is reported as 0.
- Not offered: direct channels, data injection, dynamic and virtual
  device sensors, additional info events, wake-up sensors, posture
  (Windows reports it only through the dual-screen APIs) and the derived
  sensors Android computes in software (gravity, linear acceleration,
  orientation without a fused sensor).
- The app-state check polls process states every 500 ms while a
  connection has a sensor enabled (quality debt: an event from the
  activity manager would be immediate).
