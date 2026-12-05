//! sysd's sensor service (ADR 0167): answers the system server's
//! [`wire::Request`]s and writes each connection's events to its event
//! channel.
//!
//! A connection is one `SensorEventQueue` of an app (the system server
//! numbers them). Its event channel is a sequenced-packet pipe: sysd
//! keeps the writing end, the system server passes the other to the app
//! as the channel of its `ISensorEventConnection` (Android's BitTube), and
//! each message is one `ASensorEvent` ([`crate::event`]). A Windows sensor
//! runs while an active connection has it enabled, at the shortest period
//! and batch latency those connections asked for; when none has, it
//! stops. A connection that is not active (its app is in the background)
//! gets no events, as Android's sensor service sends none to idle apps.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

use andruna_seqpacket::{Send as How, SeqPacket};

use crate::event::Event;
use crate::host::{self, Present, Running, SensorInfo};
use crate::wire::{EINVAL, EIO, ENODEV, Request, Response};

/// Starts a sensor: (interval µs, latency µs, sink) to a value that stops
/// it when dropped.
pub trait Starter: Send + Sync {
    fn start(&self, interval_us: u32, latency_us: u32, sink: host::Sink) -> Option<Box<dyn Send>>;
}

impl Starter for Present {
    fn start(&self, interval_us: u32, latency_us: u32, sink: host::Sink) -> Option<Box<dyn Send>> {
        Running::start(self, interval_us, latency_us, sink).map(|r| Box::new(r) as _)
    }
}

struct Entry {
    info: SensorInfo,
    starter: Arc<dyn Starter>,
}

struct Conn {
    tx: Arc<SeqPacket>,
    /// Enabled sensors: (period µs, latency µs).
    enabled: HashMap<i32, (u32, u32)>,
    active: bool,
}

/// A running sensor's (period µs, latency µs), and what stops it.
type Run = ((u32, u32), Box<dyn Send>);

#[derive(Default)]
struct State {
    conns: HashMap<u32, Conn>,
    /// Running sensors.
    running: HashMap<i32, Run>,
}

pub struct Service {
    sensors: Vec<Entry>,
    state: Mutex<State>,
    /// Starting and stopping sensors, one change at a time.
    apply: Mutex<()>,
    me: Weak<Service>,
}

/// Gives the system server the app's end of an event channel: its handle
/// value there.
pub type Give<'a> = &'a dyn Fn(&SeqPacket) -> std::io::Result<u64>;

impl Service {
    /// The service on this PC's sensors.
    pub fn new() -> Arc<Service> {
        let present = host::present();
        Self::with(
            present
                .into_iter()
                .map(|p| (p.info.clone(), Arc::new(p) as Arc<dyn Starter>))
                .collect(),
        )
    }

    /// The service on these sensors (an empty list: a PC without sensors).
    pub fn with(sensors: Vec<(SensorInfo, Arc<dyn Starter>)>) -> Arc<Service> {
        Arc::new_cyclic(|me| Service {
            sensors: sensors
                .into_iter()
                .map(|(info, starter)| Entry { info, starter })
                .collect(),
            state: Mutex::default(),
            apply: Mutex::default(),
            me: me.clone(),
        })
    }

    /// The sensors apps see.
    pub fn list(&self) -> Vec<SensorInfo> {
        self.sensors.iter().map(|e| e.info.clone()).collect()
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Answers one request's bytes.
    pub fn handle(&self, request: &[u8], give: Give<'_>) -> Vec<u8> {
        match crate::wire::Request::decode(request) {
            Ok(r) => self.call(r, give).encode(),
            Err(_) => Response::Status(EINVAL).encode(),
        }
    }

    pub fn call(&self, request: Request, give: Give<'_>) -> Response {
        match request {
            Request::List => Response::Sensors(self.list()),
            Request::Open { conn } => {
                let (ours, theirs) = match SeqPacket::pair() {
                    Ok(p) => p,
                    Err(_) => return Response::Status(EIO),
                };
                let handle = match give(&theirs) {
                    Ok(h) => h,
                    Err(_) => return Response::Status(EIO),
                };
                let old = self.state().conns.insert(
                    conn,
                    Conn {
                        tx: Arc::new(ours),
                        enabled: HashMap::new(),
                        active: true,
                    },
                );
                if let Some(old) = old {
                    self.reconcile_all(old.enabled.keys().copied());
                }
                Response::Opened { handle }
            }
            Request::Enable {
                conn,
                sensor,
                period_us,
                latency_us,
            } => {
                let Some(e) = self.sensors.iter().find(|e| e.info.handle == sensor) else {
                    return Response::Status(ENODEV);
                };
                // As fast as the sensor goes at most; an on-change sensor
                // reports changes whatever the period.
                let period = (period_us as i64).max(i64::from(e.info.min_delay_us)) as u32;
                {
                    let mut st = self.state();
                    let Some(c) = st.conns.get_mut(&conn) else {
                        return Response::Status(EINVAL);
                    };
                    c.enabled.insert(sensor, (period, latency_us));
                }
                self.reconcile(sensor);
                Response::Status(0)
            }
            Request::Disable { conn, sensor } => {
                {
                    let mut st = self.state();
                    let Some(c) = st.conns.get_mut(&conn) else {
                        return Response::Status(EINVAL);
                    };
                    c.enabled.remove(&sensor);
                }
                self.reconcile(sensor);
                Response::Status(0)
            }
            Request::Flush { conn } => {
                let st = self.state();
                let Some(c) = st.conns.get(&conn) else {
                    return Response::Status(EINVAL);
                };
                // Windows delivers batched readings as they come: nothing
                // is held back, so the flush is complete at once.
                for &h in c.enabled.keys() {
                    let _ = c.tx.send(&Event::flush_complete(h).encode(), How::NonBlock);
                }
                Response::Status(0)
            }
            Request::Close { conn } => {
                let old = self.state().conns.remove(&conn);
                match old {
                    Some(c) => {
                        c.tx.shutdown();
                        self.reconcile_all(c.enabled.keys().copied());
                        Response::Status(0)
                    }
                    None => Response::Status(EINVAL),
                }
            }
            Request::Active { conn, active } => {
                let keys: Vec<i32> = {
                    let mut st = self.state();
                    let Some(c) = st.conns.get_mut(&conn) else {
                        return Response::Status(EINVAL);
                    };
                    c.active = active;
                    c.enabled.keys().copied().collect()
                };
                self.reconcile_all(keys.into_iter());
                Response::Status(0)
            }
        }
    }

    /// Ends every connection (the system server is gone).
    pub fn reset(&self) {
        let conns = std::mem::take(&mut self.state().conns);
        let keys: Vec<i32> = conns
            .values()
            .flat_map(|c| c.enabled.keys().copied())
            .collect();
        for c in conns.values() {
            c.tx.shutdown();
        }
        self.reconcile_all(keys.into_iter());
    }

    /// Whether `sensor` runs in Windows (tests and diagnostics).
    pub fn is_running(&self, sensor: i32) -> bool {
        self.state().running.contains_key(&sensor)
    }

    fn reconcile_all(&self, sensors: impl Iterator<Item = i32>) {
        let mut v: Vec<i32> = sensors.collect();
        v.sort_unstable();
        v.dedup();
        for s in v {
            self.reconcile(s);
        }
    }

    /// Runs `sensor` as its active connections want, or stops it.
    fn reconcile(&self, sensor: i32) {
        let _one = self.apply.lock().unwrap_or_else(|e| e.into_inner());
        let Some(entry) = self.sensors.iter().find(|e| e.info.handle == sensor) else {
            return;
        };
        let (want, old) = {
            let mut st = self.state();
            let want = st
                .conns
                .values()
                .filter(|c| c.active)
                .filter_map(|c| c.enabled.get(&sensor).copied())
                .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1)));
            let current = st.running.get(&sensor).map(|(cfg, _)| *cfg);
            if current == want {
                return;
            }
            (want, st.running.remove(&sensor))
        };
        // Stopped and started outside the state lock: Windows may wait for
        // a handler in flight, which takes the lock to dispatch.
        drop(old);
        let Some((period, latency)) = want else {
            return;
        };
        let me = self.me.clone();
        let sink: host::Sink = Arc::new(move |e: Event| {
            if let Some(s) = me.upgrade() {
                s.dispatch(&e);
            }
        });
        if let Some(r) = entry.starter.start(period, latency, sink) {
            self.state().running.insert(sensor, ((period, latency), r));
        }
    }

    /// Writes `e` to every active connection that has its sensor enabled.
    /// A full channel drops the event, as Android's sensor service does
    /// when an app does not read.
    fn dispatch(&self, e: &Event) {
        let bytes = e.encode();
        let st = self.state();
        for c in st.conns.values() {
            if c.active && c.enabled.contains_key(&e.sensor) {
                let _ = c.tx.send(&bytes, How::NonBlock);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::{EVENT_SIZE, TYPE_ACCELEROMETER, TYPE_META_DATA, Values};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;

    /// A sensor started by the test: it records how it was started and
    /// hands the sink to the test.
    #[derive(Default)]
    struct Probe {
        started: Mutex<Vec<(u32, u32)>>,
        live: Arc<AtomicU32>,
        sink: Mutex<Option<host::Sink>>,
    }

    struct Live(Arc<AtomicU32>);
    impl Drop for Live {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }

    impl Starter for Probe {
        fn start(&self, i: u32, l: u32, sink: host::Sink) -> Option<Box<dyn Send>> {
            self.started.lock().unwrap().push((i, l));
            *self.sink.lock().unwrap() = Some(sink);
            self.live.fetch_add(1, Ordering::SeqCst);
            Some(Box::new(Live(self.live.clone())))
        }
    }

    fn accel_info() -> SensorInfo {
        SensorInfo {
            handle: 1,
            kind: TYPE_ACCELEROMETER,
            name: "Accelerometer".into(),
            vendor: "Windows".into(),
            version: 1,
            max_range: 78.0,
            resolution: 0.01,
            power_ma: 0.0,
            min_delay_us: 5000,
            max_delay_us: 1_000_000,
            fifo_max: 0,
            flags: 0,
            permission: String::new(),
        }
    }

    type Kept = Arc<Mutex<Vec<SeqPacket>>>;

    /// Keeps the app's ends of the channels in this process.
    fn keeper() -> (Kept, impl Fn(&SeqPacket) -> std::io::Result<u64>) {
        let kept = Arc::new(Mutex::new(Vec::new()));
        let k = kept.clone();
        let give = move |p: &SeqPacket| {
            let h = p.inheritable_handle()?;
            use std::os::windows::io::IntoRawHandle;
            let raw = h.into_raw_handle();
            // SAFETY: a new handle owned by nothing else.
            let s = SeqPacket::from_handle(unsafe {
                std::os::windows::io::FromRawHandle::from_raw_handle(raw)
            })?;
            k.lock().unwrap().push(s);
            Ok(raw as u64)
        };
        (kept, give)
    }

    #[test]
    fn a_pc_without_sensors_lists_none_and_refuses_to_enable() {
        let s = Service::with(Vec::new());
        let (_kept, give) = keeper();
        assert_eq!(s.call(Request::List, &give), Response::Sensors(Vec::new()));
        assert!(matches!(
            s.call(Request::Open { conn: 1 }, &give),
            Response::Opened { .. }
        ));
        // Accelerometer: no such sensor on this PC.
        assert_eq!(
            s.call(
                Request::Enable {
                    conn: 1,
                    sensor: 1,
                    period_us: 20_000,
                    latency_us: 0
                },
                &give
            ),
            Response::Status(ENODEV)
        );
        assert_eq!(
            s.call(Request::Flush { conn: 2 }, &give),
            Response::Status(EINVAL)
        );
    }

    #[test]
    fn sensors_run_while_an_active_connection_listens() {
        let probe = Arc::new(Probe::default());
        let s = Service::with(vec![(accel_info(), probe.clone() as Arc<dyn Starter>)]);
        let (kept, give) = keeper();
        s.call(Request::Open { conn: 1 }, &give);
        s.call(Request::Open { conn: 2 }, &give);
        // The fastest request wins; below the minimum delay, the minimum.
        s.call(
            Request::Enable {
                conn: 1,
                sensor: 1,
                period_us: 66_667,
                latency_us: 0,
            },
            &give,
        );
        s.call(
            Request::Enable {
                conn: 2,
                sensor: 1,
                period_us: 1000,
                latency_us: 200_000,
            },
            &give,
        );
        assert_eq!(*probe.started.lock().unwrap(), vec![(66_667, 0), (5000, 0)]);
        assert_eq!(probe.live.load(Ordering::SeqCst), 1);

        // An event reaches both channels as a 104-byte sensors_event_t.
        let sink = probe.sink.lock().unwrap().clone().unwrap();
        sink(Event {
            sensor: 1,
            kind: TYPE_ACCELEROMETER,
            timestamp_ns: 42,
            values: Values::Vector([0.0, 0.0, 9.8], 3),
        });
        for ch in kept.lock().unwrap().iter() {
            let m = ch.recv(Some(Duration::from_secs(1))).unwrap();
            assert_eq!(m.len(), EVENT_SIZE);
            assert_eq!(i64::from_le_bytes(m[16..24].try_into().unwrap()), 42);
        }

        // Connection 2 goes to the background: it gets nothing, and the
        // sensor runs at connection 1's rate.
        s.call(
            Request::Active {
                conn: 2,
                active: false,
            },
            &give,
        );
        assert_eq!(probe.started.lock().unwrap().last(), Some(&(66_667, 0)));
        sink(Event {
            sensor: 1,
            kind: TYPE_ACCELEROMETER,
            timestamp_ns: 43,
            values: Values::Vector([0.0; 3], 3),
        });
        let k = kept.lock().unwrap();
        assert!(k[0].recv(Some(Duration::from_secs(1))).is_ok());
        assert!(k[1].recv(Some(Duration::from_millis(100))).is_err());
        drop(k);

        // Flush: a flush-complete event for each enabled sensor.
        s.call(Request::Flush { conn: 1 }, &give);
        let m = kept.lock().unwrap()[0]
            .recv(Some(Duration::from_secs(1)))
            .unwrap();
        assert_eq!(
            i32::from_le_bytes(m[8..12].try_into().unwrap()),
            TYPE_META_DATA
        );

        // No listener left: the sensor stops.
        s.call(Request::Disable { conn: 1, sensor: 1 }, &give);
        assert_eq!(probe.live.load(Ordering::SeqCst), 0);
        assert!(!s.is_running(1));
        // Back in the foreground, connection 2 starts it again; closing it
        // stops it.
        s.call(
            Request::Active {
                conn: 2,
                active: true,
            },
            &give,
        );
        assert!(s.is_running(1));
        s.call(Request::Close { conn: 2 }, &give);
        assert!(!s.is_running(1));
        assert_eq!(probe.live.load(Ordering::SeqCst), 0);
    }
}
