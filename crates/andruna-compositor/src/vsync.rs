//! Vsync for Choreographer, from the compositor clock.
//!
//! On a device, SurfaceFlinger sends `DisplayEventReceiver` vsync events
//! with the vsync time, a frame id and the expected presentation time. On
//! Windows 11 the compositor (DWM) has a clock of its own:
//! `DCompositionWaitForCompositorClock` returns at each composition, and
//! `DCompositionGetStatistics` gives the frame's start, its target
//! (present) time and period, plus each display's refresh period
//! (displays may run at different rates; the compositor clock runs at the
//! fastest).
//!
//! [`VsyncSource`] runs one thread that waits on the clock while at least
//! one subscriber is listening, and sends each tick as a [`VsyncEvent`] on
//! the uptime clock. With no subscriber it sleeps on a condition variable:
//! no wakeups when no app draws.
//!
//! A process without a window (an app started for background work) has
//! no display to pace to, but Choreographer still needs a vsync source, as
//! on a device. [`VsyncSource::start_timer`] gives it one: ticks on the
//! uptime clock at a fixed period, the primary display's refresh period
//! ([`primary_period_ns`]) or 60 Hz when that is unknown (ADR 0087,
//! amendment of 2026-12-06).

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use crate::clock;
use crate::sys::vsync::{self as os, TargetId};

/// The refresh period of one display in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplayTiming {
    pub target: TargetId,
    pub period_ns: i64,
}

/// One compositor clock tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VsyncEvent {
    /// The vsync id: counts compositor clock ticks since the source
    /// started, including ticks the thread missed.
    pub frame_id: u64,
    /// When the composition started (the vsync time), uptime clock.
    pub timestamp_ns: i64,
    /// When the frame is expected on screen.
    pub expected_present_ns: i64,
    /// The compositor clock's period.
    pub period_ns: i64,
    /// Per display periods, to pace a window at its own monitor's rate.
    pub displays: Vec<DisplayTiming>,
}

impl VsyncEvent {
    /// The period of `target`, or the compositor's.
    pub fn period_for(&self, target: Option<TargetId>) -> i64 {
        target
            .and_then(|t| self.displays.iter().find(|d| d.target == t))
            .map_or(self.period_ns, |d| d.period_ns)
    }
}

#[derive(Default)]
struct Shared {
    subscribers: Vec<Sender<VsyncEvent>>,
    stop: bool,
}

/// The vsync thread.
pub struct VsyncSource {
    shared: Arc<(Mutex<Shared>, Condvar)>,
    join: Option<std::thread::JoinHandle<()>>,
}

/// The refresh period of 60 Hz, for a timer source when the primary
/// display's rate is unknown.
pub const FALLBACK_PERIOD_NS: i64 = 16_666_667;

/// The primary display's refresh period, or 60 Hz's when Windows does not
/// report a rate.
pub fn primary_period_ns() -> i64 {
    period_of_hz(os::primary_refresh_hz())
}

/// The period of a refresh rate in Hz; 60 Hz's for none.
pub fn period_of_hz(hz: Option<u32>) -> i64 {
    match hz {
        Some(hz) if hz > 1 => 1_000_000_000 / i64::from(hz),
        _ => FALLBACK_PERIOD_NS,
    }
}

impl VsyncSource {
    /// A source on the compositor clock (DWM).
    pub fn start() -> std::io::Result<VsyncSource> {
        Self::spawn(run)
    }

    /// A source ticking every `period_ns` on the uptime clock, for a
    /// process without a window.
    pub fn start_timer(period_ns: i64) -> std::io::Result<VsyncSource> {
        let period = period_ns.max(1_000_000);
        Self::spawn(move |s| run_timer(s, period))
    }

    fn spawn(
        f: impl FnOnce(Arc<(Mutex<Shared>, Condvar)>) + std::marker::Send + 'static,
    ) -> std::io::Result<VsyncSource> {
        let shared = Arc::new((Mutex::new(Shared::default()), Condvar::new()));
        let s = shared.clone();
        let join = std::thread::Builder::new()
            .name("vsync".into())
            .spawn(move || f(s))?;
        Ok(VsyncSource {
            shared,
            join: Some(join),
        })
    }

    /// A stream of vsync events; dropping the receiver unsubscribes.
    pub fn subscribe(&self) -> Receiver<VsyncEvent> {
        let (tx, rx) = channel();
        let (m, cv) = &*self.shared;
        m.lock().unwrap().subscribers.push(tx);
        cv.notify_all();
        rx
    }
}

impl Drop for VsyncSource {
    fn drop(&mut self) {
        let (m, cv) = &*self.shared;
        m.lock().unwrap().stop = true;
        cv.notify_all();
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

/// The vsync a clock tick at `now` belongs to, from the last frame the
/// compositor created. DWM creates no frame while nothing on screen
/// changes, but its clock keeps ticking: the tick's time is the last
/// frame's start plus whole periods. Returns (vsync time, present time,
/// periods since that frame), in performance counter units.
pub fn extrapolate(start: i64, target: i64, period: i64, now: i64) -> (i64, i64, i64) {
    if period <= 0 || now <= start {
        return (start, target, 0);
    }
    // The nearest tick: the wait returns just after a tick, a frame's
    // start may sit a little off the grid.
    let n = (now - start + period / 2) / period;
    (start + n * period, target + n * period, n)
}

/// Whether a tick `since_last` after the last one belongs to the same
/// refresh period (less than half a period later).
pub fn too_soon(since_last: i64, period: i64) -> bool {
    since_last < period / 2
}

/// Waits until someone subscribes; false when the source stops.
fn wait_for_subscribers(m: &Mutex<Shared>, cv: &Condvar) -> bool {
    let mut g = m.lock().unwrap();
    while g.subscribers.is_empty() && !g.stop {
        g = cv.wait(g).unwrap();
    }
    !g.stop
}

/// The tick of a timer grid starting at `origin` with `period` that comes
/// next after `now` and after tick `last`: (tick number, its time).
pub fn next_timer_tick(origin: i64, period: i64, now: i64, last: u64) -> (u64, i64) {
    let period = period.max(1);
    let since = (now - origin).max(0);
    let n = ((since / period) as u64 + 1).max(last + 1);
    (n, origin + n as i64 * period)
}

fn run_timer(shared: Arc<(Mutex<Shared>, Condvar)>, period: i64) {
    let (m, cv) = &*shared;
    let origin = clock::uptime_ns();
    let mut last = 0u64;
    loop {
        if !wait_for_subscribers(m, cv) {
            return;
        }
        let (n, ts) = next_timer_tick(origin, period, clock::uptime_ns(), last);
        let wait = ts - clock::uptime_ns();
        if wait > 0 {
            std::thread::sleep(Duration::from_nanos(wait as u64));
        }
        last = n;
        let e = VsyncEvent {
            frame_id: n,
            timestamp_ns: ts,
            expected_present_ns: ts + period,
            period_ns: period,
            displays: Vec::new(),
        };
        let mut g = m.lock().unwrap();
        if g.stop {
            return;
        }
        g.subscribers.retain(|s| s.send(e.clone()).is_ok());
    }
}

fn run(shared: Arc<(Mutex<Shared>, Condvar)>) {
    let (m, cv) = &*shared;
    let mut last_ts = i64::MIN;
    let mut vsync_id = 0u64;
    loop {
        if !wait_for_subscribers(m, cv) {
            return;
        }
        if !os::wait_for_compositor_clock(100) {
            continue;
        }
        let Some((f, targets)) = os::latest_frame() else {
            continue;
        };
        let (now, _) = crate::sys::time::qpc();
        // The grid is the frames' target present times (vblanks): a
        // frame's start is when DWM began composing it, which is not on
        // the grid while producers present (on the reference laptop DWM
        // then creates frames every 0.1 ms or so, all with the same
        // target). The vsync of a target is one period before it.
        let base = f.target - f.period;
        let (start, target, n) = extrapolate(base, f.target, f.period, now);
        // One event per refresh period: later frames for the same target
        // land on a tick already sent.
        let period = f.period.max(1);
        let _ = n;
        if last_ts != i64::MIN && too_soon(start - last_ts, period) {
            // The compositor clock wait returns at once while DWM creates
            // frames (hundreds of times per refresh on the reference
            // laptop): sleep until shortly before the next tick.
            nap(last_ts + period, now);
            continue;
        }
        // Ticks count from the first one, including ticks this thread did
        // not see (it was descheduled): ids follow time.
        vsync_id += if last_ts == i64::MIN {
            1
        } else {
            ((start - last_ts + period / 2) / period).max(1) as u64
        };
        last_ts = start;
        let e = VsyncEvent {
            frame_id: vsync_id,
            timestamp_ns: clock::qpc_to_uptime_ns(start),
            expected_present_ns: clock::qpc_to_uptime_ns(target),
            period_ns: clock::qpc_duration_ns(f.period),
            displays: targets
                .iter()
                .filter(|t| t.vblank > 0)
                .map(|t| DisplayTiming {
                    target: t.id,
                    period_ns: clock::qpc_duration_ns(t.vblank),
                })
                .collect(),
        };
        let mut g = m.lock().unwrap();
        g.subscribers.retain(|s| s.send(e.clone()).is_ok());
        drop(g);
        nap(start + period, crate::sys::time::qpc().0);
    }
}

/// Sleeps until 1 ms before `next` (performance counter units), when that
/// is more than 1.5 ms away.
fn nap(next: i64, now: i64) {
    let left_ns = clock::qpc_duration_ns(next - now);
    if left_ns > 1_500_000 {
        std::thread::sleep(Duration::from_nanos((left_ns - 1_000_000) as u64));
    }
}

/// Waits for `n` events and returns their mean period, for tests and the
/// host.
pub fn measure(rx: &Receiver<VsyncEvent>, n: usize) -> Option<(Duration, Vec<VsyncEvent>)> {
    let mut v = Vec::with_capacity(n);
    while v.len() < n {
        v.push(rx.recv_timeout(Duration::from_secs(2)).ok()?);
    }
    let span = v.last()?.timestamp_ns - v.first()?.timestamp_ns;
    Some((
        Duration::from_nanos((span / (n as i64 - 1).max(1)) as u64),
        v,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_without_new_frames_are_extrapolated() {
        // Last frame started at 1000 with an 8.33 ms (83 333 ticks) period.
        let p = 83_333;
        assert_eq!(extrapolate(1000, 1000 + p, p, 1000), (1000, 1000 + p, 0));
        assert_eq!(
            extrapolate(1000, 1000 + p, p, 1000 + p + 5),
            (1000 + p, 1000 + 2 * p, 1)
        );
        assert_eq!(
            extrapolate(1000, 1000 + p, p, 1000 + 10 * p - 1),
            (1000 + 10 * p, 1000 + 11 * p, 10)
        );
        assert_eq!(extrapolate(1000, 1100, 0, 5000), (1000, 1100, 0));
    }

    #[test]
    fn one_tick_per_refresh_period() {
        let p = 83_333;
        // Frames for the same target are not new ticks.
        assert!(super::too_soon(0, p));
        assert!(super::too_soon(41_000, p));
        // A tick a little early or late, or after missed ticks, is one.
        assert!(!super::too_soon(80_000, p));
        assert!(!super::too_soon(p, p));
        assert!(!super::too_soon(3 * p, p));
    }

    #[test]
    fn timer_ticks_follow_their_grid() {
        let p = 16_666_667;
        // The first tick after the origin, then the next one after the
        // last even when the thread woke early.
        assert_eq!(next_timer_tick(1000, p, 1000, 0), (1, 1000 + p));
        assert_eq!(next_timer_tick(1000, p, 1000 + p - 5, 1), (2, 1000 + 2 * p));
        // Missed ticks are skipped, not delivered late.
        assert_eq!(
            next_timer_tick(1000, p, 1000 + 5 * p + 3, 2),
            (6, 1000 + 6 * p)
        );
    }

    #[test]
    fn timer_rate_is_the_displays_or_60_hz() {
        assert_eq!(period_of_hz(Some(120)), 8_333_333);
        assert_eq!(period_of_hz(Some(60)), 16_666_666);
        assert_eq!(period_of_hz(None), FALLBACK_PERIOD_NS);
        assert_eq!(period_of_hz(Some(1)), FALLBACK_PERIOD_NS);
        let p = primary_period_ns();
        assert!((2_000_000..=50_000_000).contains(&p), "{p}");
    }

    #[test]
    fn a_timer_source_ticks_at_its_period() {
        let src = VsyncSource::start_timer(10_000_000).unwrap();
        let rx = src.subscribe();
        let (mean, events) = measure(&rx, 10).expect("ticks");
        assert!(events.windows(2).all(|w| w[1].frame_id > w[0].frame_id));
        assert!(events.iter().all(|e| e.period_ns == 10_000_000));
        // Timestamps are the grid's: exactly whole periods apart.
        let span = events[9].timestamp_ns - events[0].timestamp_ns;
        assert_eq!(span % 10_000_000, 0, "{span}");
        assert!(mean >= Duration::from_millis(9), "{mean:?}");
    }
}
