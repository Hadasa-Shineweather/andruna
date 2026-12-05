//! The PC's sensors for Android's sensor service (ADR 0167), on Windows'
//! sensor APIs (WinRT, `Windows.Devices.Sensors`). App processes and the
//! system server never open a sensor: the system server's `sensorservice`
//! asks sysd, which calls this crate, and the events reach the app on the
//! event channel the system server handed it, as Android's sensor service
//! writes them into an app's BitTube.
//!
//! - [`host`]: the sensors Windows reports (only those present), started
//!   at a report interval and batch latency, and their readings.
//! - [`convert`]: Windows' readings as Android's values (units, axes,
//!   timestamps in `elapsedRealtimeNanos`).
//! - [`event`]: Android's `sensors_event_t` (`ASensorEvent`) as bytes.
//! - [`wire`]: the messages between the system server and sysd, carried
//!   by the broker channel (`Call::Sensor`, `Reply::Sensor`).
//! - [`service`]: sysd's side: the event channels of the system server's
//!   connections and the Windows sensors they need running.

pub mod convert;
pub mod event;
pub mod host;
pub mod service;
pub mod wire;
