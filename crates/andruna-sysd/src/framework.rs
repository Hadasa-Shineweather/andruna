//! The framework side of sysd: the system server process and its control
//! channel ([ADR 0051](../../../docs/decisions/0051-system-server-process.md)).
//!
//! The framework's Java services (`activity`, `activity_task`, `package`,
//! `window`, ...) run in the **system server**, a host process of package
//! `android` with uid 1000 that the supervisor starts before the first app
//! with the framework entry (`org.andruna.server.SystemServer`, java/services).
//! sysd talks to it over its standard input, a pipe only sysd holds, in
//! UTF-8 lines:
//!
//! ```text
//! andruna-system 1                                    first line, protocol version
//! display <width> <height> <dpi> <refresh Hz>         the PC's primary monitor
//! package <name> <uid> <permission,...|->             a package and its granted permissions
//! launch <seq> <package> <uid> <activity|->           before the app's process starts
//! task-display <package> <width> <height> <dpi> <Hz>  the monitor of the package's task window
//! task-config <package> <changes> <configuration...>  its window's configuration (ADR 0088)
//! broker <handle>                                     the broker channel's end (ADR 0073, ADR 0089)
//! ```
//!
//! `dpi` is the monitor's effective DPI (96 at 100%); the system server
//! derives `densityDpi` from it (ADR 0031). `task-config` carries, after
//! the `ActivityInfo.CONFIG_*` bits that changed (0 for the first one),
//! the compositor's configuration: `densityDpi screenWidthDp
//! screenHeightDp smallestScreenWidthDp orientation screenLayout uiMode
//! touchscreen keyboard keyboardHidden hardKeyboardHidden navigation
//! navigationHidden fontScale bounds appBounds maxBounds windowingMode`,
//! rectangles as `left,top,right,bottom` in pixels; `task-config <package>
//! none` when the package has no task window.
//!
//! The system server answers with lines on its standard output that start
//! with `@andruna ` (everything else it writes is logged as usual):
//!
//! ```text
//! @andruna ready                                      services registered
//! @andruna attached <package> <pid> <seq>             attachApplication matched a launch
//! @andruna resumed <package> <component> <pid>        the activity reported it resumed
//! @andruna failed <package> <reason...>               a launch could not be done
//! @andruna missing <package> <name> <calls>           unimplemented service methods called
//! @andruna activity <package> <resizeable> <minW|-> <minH|-> <orientation> <sdk> <minAspect|-> <maxAspect|->
//!                                                     the launched activity's window attributes
//! @andruna configured <package> <component> <relaunch|configuration-changed> <changes hex>
//!                                                     a window configuration reached an activity
//! @andruna broker connected | failed <reason...>      the broker channel was opened (or not)
//! @andruna start <package> <activity>                 a pending intent starts an activity of a
//!                                                     package whose process is not running (ADR 0104)
//! ```
//!
//! sysd answers `activity` with the task window's `task-config` once the
//! compositor applied the attributes (a non-resizable activity's fixed
//! size), so the activity is launched with its window's configuration.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Write};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use andruna_compositor::config::{ActivitySpec, RequestedOrientation, WindowLayout};

use crate::wm::{TaskChange, TaskDisplay};

/// The system server's package name (the framework's own, as on Android).
pub const SYSTEM_PACKAGE: &str = "android";
/// Its uid (`AID_SYSTEM`).
pub const SYSTEM_UID: u32 = crate::binder::AID_SYSTEM;
/// Version of the control protocol.
pub const CONTROL_VERSION: u32 = 1;
/// Prefix of the system server's replies.
pub const REPLY_PREFIX: &str = "@andruna ";
/// How long the system server may take from `Running` to `ready`.
pub const READY_TIMEOUT: Duration = Duration::from_secs(120);

/// A reply line of the system server.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Ready,
    Attached {
        package: String,
        pid: u32,
        seq: u64,
    },
    Resumed {
        package: String,
        component: String,
        pid: u32,
    },
    Failed {
        package: String,
        reason: String,
    },
    Missing {
        package: String,
        name: String,
        calls: u64,
    },
    Activity {
        package: String,
        spec: ActivitySpec,
    },
    Configured {
        package: String,
        component: String,
        relaunch: bool,
        changes: u32,
    },
    /// The broker channel: opened, or the reason it was not.
    Broker(Result<(), String>),
    /// An app posted or updated a notification (ADR 0096).
    Notify(andruna_ipc::Notification),
    /// An app cancelled a notification.
    Unnotify {
        package: String,
        id: i32,
        tag: String,
    },
    /// An app showed a text toast.
    Toast {
        package: String,
        text: String,
        duration_ms: u32,
    },
    /// A pending intent starts `activity` (a full class name) of `package`,
    /// whose process is not running (ADR 0104).
    Start {
        package: String,
        activity: String,
    },
}

/// Bytes of a hex word (lower or upper case); `-` is empty.
fn unhex(w: &str) -> Option<Vec<u8>> {
    if w == "-" {
        return Some(Vec::new());
    }
    if w.is_empty() || !w.len().is_multiple_of(2) {
        return None;
    }
    (0..w.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(w.get(i..i + 2)?, 16).ok())
        .collect()
}

/// A UTF-8 string of a hex word.
fn unhex_str(w: &str) -> Option<String> {
    String::from_utf8(unhex(w)?).ok()
}

/// Longest PNG a notify line may carry (NotificationCodec.MAX_ICON).
pub const MAX_NOTIFICATION_ICON: usize = 64 * 1024;

fn parse_notify<'a>(w: &mut impl Iterator<Item = &'a str>) -> Option<andruna_ipc::Notification> {
    let package = w.next()?;
    if !andruna_ipc::is_valid_package_name(package) {
        return None;
    }
    let id = w.next()?.parse().ok()?;
    let tag = unhex_str(w.next()?)?;
    let channel = unhex_str(w.next()?)?;
    let importance: u8 = w.next()?.parse().ok()?;
    if importance > 5 {
        return None;
    }
    let activity = match w.next()? {
        "-" => String::new(),
        a if andruna_ipc::is_valid_activity_name(a) && !a.starts_with('.') => a.to_string(),
        _ => return None,
    };
    let title = unhex_str(w.next()?)?;
    let text = unhex_str(w.next()?)?;
    let icon_png = unhex(w.next()?)?;
    if icon_png.len() > MAX_NOTIFICATION_ICON
        || (!icon_png.is_empty() && !icon_png.starts_with(b"\x89PNG\r\n\x1a\n"))
    {
        return None;
    }
    Some(andruna_ipc::Notification {
        package: package.to_string(),
        id,
        tag,
        channel,
        title,
        text,
        importance,
        activity,
        icon_png,
    })
}

fn opt<T: std::str::FromStr>(w: &str) -> Option<Option<T>> {
    if w == "-" {
        Some(None)
    } else {
        w.parse().ok().map(Some)
    }
}

fn parse_activity<'a>(w: &mut impl Iterator<Item = &'a str>) -> Option<ActivitySpec> {
    let resizeable = match w.next()? {
        "1" => true,
        "0" => false,
        _ => return None,
    };
    let min_width_dp = opt(w.next()?)?;
    let min_height_dp = opt(w.next()?)?;
    let orientation = match w.next()? {
        "unspecified" => RequestedOrientation::Unspecified,
        "portrait" => RequestedOrientation::Portrait,
        "landscape" => RequestedOrientation::Landscape,
        _ => return None,
    };
    let target_sdk = w.next()?.parse().ok()?;
    let min_aspect_ratio = opt(w.next()?)?;
    let max_aspect_ratio = opt(w.next()?)?;
    Some(ActivitySpec {
        resizeable,
        min_width_dp,
        min_height_dp,
        orientation,
        min_aspect_ratio,
        max_aspect_ratio,
        target_sdk,
    })
}

/// Parses one output line; `None` for ordinary output and malformed replies.
pub fn parse_reply(line: &str) -> Option<Reply> {
    let rest = line.strip_prefix(REPLY_PREFIX)?;
    let mut w = rest.split(' ');
    let kind = w.next()?;
    let r = match kind {
        "ready" => Reply::Ready,
        "attached" => Reply::Attached {
            package: w.next()?.to_string(),
            pid: w.next()?.parse().ok()?,
            seq: w.next()?.parse().ok()?,
        },
        "resumed" => Reply::Resumed {
            package: w.next()?.to_string(),
            component: w.next()?.to_string(),
            pid: w.next()?.parse().ok()?,
        },
        "failed" => {
            let package = w.next()?.to_string();
            let reason = w.collect::<Vec<_>>().join(" ");
            return Some(Reply::Failed { package, reason });
        }
        "broker" => {
            return match w.next()? {
                "connected" => w.next().is_none().then_some(Reply::Broker(Ok(()))),
                "failed" => Some(Reply::Broker(Err(w.collect::<Vec<_>>().join(" ")))),
                _ => None,
            };
        }
        "missing" => Reply::Missing {
            package: w.next()?.to_string(),
            name: w.next()?.to_string(),
            calls: w.next()?.parse().ok()?,
        },
        "activity" => Reply::Activity {
            package: w.next()?.to_string(),
            spec: parse_activity(&mut w)?,
        },
        "notify" => Reply::Notify(parse_notify(&mut w)?),
        "unnotify" => {
            let package = w.next()?;
            if !andruna_ipc::is_valid_package_name(package) {
                return None;
            }
            Reply::Unnotify {
                package: package.to_string(),
                id: w.next()?.parse().ok()?,
                tag: unhex_str(w.next()?)?,
            }
        }
        "toast" => {
            let package = w.next()?;
            if !andruna_ipc::is_valid_package_name(package) {
                return None;
            }
            Reply::Toast {
                package: package.to_string(),
                text: unhex_str(w.next()?)?,
                duration_ms: w.next()?.parse().ok()?,
            }
        }
        "start" => {
            let package = w.next()?;
            let activity = w.next()?;
            if !andruna_ipc::is_valid_package_name(package)
                || !andruna_ipc::is_valid_activity_name(activity)
                || w.next().is_some()
            {
                return None;
            }
            Reply::Start {
                package: package.to_string(),
                activity: activity.to_string(),
            }
        }
        "configured" => Reply::Configured {
            package: w.next()?.to_string(),
            component: w.next()?.to_string(),
            relaunch: match w.next()? {
                "relaunch" => true,
                "configuration-changed" => false,
                _ => return None,
            },
            changes: u32::from_str_radix(w.next()?, 16).ok()?,
        },
        _ => return None,
    };
    w.next().is_none().then_some(r)
}

/// The first control line.
pub fn hello_line() -> String {
    format!("andruna-system {CONTROL_VERSION}\n")
}

/// The control line describing the display.
pub fn display_line(width: u32, height: u32, dpi: u32, hz: u32) -> String {
    format!("display {width} {height} {dpi} {hz}\n")
}

/// The control line describing a package.
pub fn package_line(package: &str, uid: u32, granted: &[String]) -> String {
    let perms: Vec<&str> = granted
        .iter()
        .map(String::as_str)
        .filter(|p| !p.is_empty() && !p.contains([' ', ',', '\n']))
        .collect();
    let perms = if perms.is_empty() {
        "-".to_string()
    } else {
        perms.join(",")
    };
    format!("package {package} {uid} {perms}\n")
}

/// The control line announcing a launch.
pub fn launch_line(seq: u64, package: &str, uid: u32, activity: Option<&str>) -> String {
    format!("launch {seq} {package} {uid} {}\n", activity.unwrap_or("-"))
}

/// The control line describing the monitor a package's task window is on.
pub fn task_display_line(package: &str, d: &TaskDisplay) -> String {
    format!(
        "task-display {package} {} {} {} {:.2}\n",
        d.width, d.height, d.dpi, d.refresh_hz
    )
}

fn rect(r: &andruna_compositor::geom::Rect) -> String {
    format!("{},{},{},{}", r.left, r.top, r.right, r.bottom)
}

/// The control line carrying a package's task window configuration.
pub fn task_config_line(package: &str, layout: &WindowLayout, changes: u32) -> String {
    let c = &layout.config;
    format!(
        "task-config {package} {changes} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}\n",
        c.density_dpi,
        c.screen_width_dp,
        c.screen_height_dp,
        c.smallest_screen_width_dp,
        c.orientation,
        c.screen_layout,
        c.ui_mode,
        c.touchscreen,
        c.keyboard,
        c.keyboard_hidden,
        c.hard_keyboard_hidden,
        c.navigation,
        c.navigation_hidden,
        c.font_scale,
        rect(&c.window.bounds),
        rect(&c.window.app_bounds),
        rect(&c.window.max_bounds),
        c.window.windowing_mode,
    )
}

/// Applies an activity's window attributes; returns its window's
/// configuration afterwards (`None`: the package has no task window).
pub type ActivityHandler = Box<dyn Fn(&str, ActivitySpec) -> Option<WindowLayout> + Send + Sync>;

/// Receives the system server's notification events (ADR 0096): sysd
/// publishes them to its event stream, which the manager shows.
pub type NotificationHandler = Box<dyn Fn(andruna_ipc::EventKind) + Send + Sync>;

/// Receives the system server's text toasts (package, text, duration in
/// ms): shown as Android's toast bubble over the app's window (ADR 0096).
pub type ToastHandler = Box<dyn Fn(&str, String, u32) + Send + Sync>;

/// Starts an activity (package, full class name) for the system server: a
/// pending intent of a package whose process is not running (ADR 0104).
pub type StartHandler = Box<dyn Fn(&str, &str) + Send + Sync>;

/// The control line passing the broker channel: the value of the pipe end
/// sysd duplicated into the system server, which opens it as
/// `/dev/andruna-handle/<handle>` (ADR 0089).
pub fn broker_line(handle: u64) -> String {
    format!("broker {handle}\n")
}

/// A resumed activity, as the system server reported it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resumed {
    pub component: String,
    pub pid: u32,
    /// When sysd read the reply.
    pub at: Instant,
}

#[derive(Default)]
struct State {
    ready: bool,
    closed: bool,
    resumed: HashMap<String, Resumed>,
    failed: HashMap<String, String>,
    /// Configuration deliveries per package: (relaunch, changes).
    configured: HashMap<String, Vec<(bool, u32)>>,
}

/// sysd's end of one system server process.
pub struct SystemServer {
    control: Mutex<Option<File>>,
    state: Mutex<State>,
    changed: Condvar,
    /// Missing-function reports go here (package, entries).
    on_missing: crate::apps::MissingSink,
    /// Activity window attributes go here (the task windows).
    on_activity: Mutex<Option<ActivityHandler>>,
    /// Notifications go here (the event stream).
    on_notification: Mutex<Option<NotificationHandler>>,
    /// Text toasts go here (the window manager's toast bubble).
    on_toast: Mutex<Option<ToastHandler>>,
    /// Activity starts go here (the supervisor).
    on_start: Mutex<Option<StartHandler>>,
}

impl SystemServer {
    pub fn new(control: File, on_missing: crate::apps::MissingSink) -> io::Result<Self> {
        let s = Self {
            control: Mutex::new(Some(control)),
            state: Mutex::default(),
            changed: Condvar::new(),
            on_missing,
            on_activity: Mutex::new(None),
            on_notification: Mutex::new(None),
            on_toast: Mutex::new(None),
            on_start: Mutex::new(None),
        };
        s.send(&hello_line())?;
        let (w, h, dpi, hz) = crate::sys::primary_display().unwrap_or((1920, 1080, 96, 60));
        crate::info!("display", width = w, height = h, dpi = dpi, hz = hz);
        s.send(&display_line(w, h, dpi, hz))?;
        Ok(s)
    }

    fn send(&self, line: &str) -> io::Result<()> {
        let mut g = self.control.lock().unwrap_or_else(|e| e.into_inner());
        let w = g
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::BrokenPipe, "the system server ended"))?;
        let r = w.write_all(line.as_bytes()).and_then(|_| w.flush());
        if r.is_err() {
            *g = None;
        }
        r
    }

    /// Handles one line of the system server's standard output.
    pub fn on_line(&self, line: &str) {
        let Some(r) = parse_reply(line) else {
            return;
        };
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        match r {
            Reply::Ready => {
                crate::info!("system_server_ready");
                s.ready = true;
            }
            Reply::Attached { package, pid, seq } => {
                crate::info!("app_attached", package = package, pid = pid, seq = seq);
            }
            Reply::Resumed {
                package,
                component,
                pid,
            } => {
                crate::info!(
                    "activity_resumed",
                    package = package,
                    component = component,
                    pid = pid
                );
                s.failed.remove(&package);
                s.resumed.insert(
                    package,
                    Resumed {
                        component,
                        pid,
                        at: Instant::now(),
                    },
                );
            }
            Reply::Failed { package, reason } => {
                crate::warn!("launch_failed", package = package, reason = reason);
                s.failed.insert(package, reason);
            }
            Reply::Notify(n) => {
                drop(s);
                crate::info!(
                    "notification_posted",
                    package = n.package,
                    id = n.id,
                    importance = n.importance
                );
                self.notification(andruna_ipc::EventKind::NotificationPosted(n));
                return;
            }
            Reply::Unnotify { package, id, tag } => {
                drop(s);
                crate::info!("notification_removed", package = package, id = id);
                self.notification(andruna_ipc::EventKind::NotificationRemoved { package, id, tag });
                return;
            }
            Reply::Toast {
                package,
                text,
                duration_ms,
            } => {
                drop(s);
                crate::info!("toast", package = package, duration_ms = duration_ms);
                if let Some(h) = self
                    .on_toast
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                {
                    h(&package, text, duration_ms);
                }
                return;
            }
            Reply::Start { package, activity } => {
                drop(s);
                crate::info!(
                    "pending_intent_start",
                    package = package,
                    activity = activity
                );
                if let Some(h) = self
                    .on_start
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                {
                    h(&package, &activity);
                }
                return;
            }
            Reply::Broker(Ok(())) => crate::info!("broker_connected"),
            Reply::Broker(Err(reason)) => crate::warn!("broker_failed", reason = reason),
            Reply::Missing {
                package,
                name,
                calls,
            } => {
                drop(s);
                (self.on_missing)(&package, &[(name, calls)]);
                return;
            }
            Reply::Configured {
                package,
                component,
                relaunch,
                changes,
            } => {
                crate::info!(
                    "activity_configured",
                    package = package,
                    component = component,
                    relaunch = relaunch,
                    changes = format!("{changes:#x}")
                );
                s.configured
                    .entry(package)
                    .or_default()
                    .push((relaunch, changes));
            }
            Reply::Activity { package, spec } => {
                drop(s);
                crate::info!(
                    "activity_window",
                    package = package,
                    resizeable = spec.resizeable,
                    target_sdk = spec.target_sdk
                );
                let layout = self
                    .on_activity
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                    .and_then(|h| h(&package, spec));
                // Always answered, so the system server does not wait for
                // a configuration that will not come; without a task window
                // it launches with the display's configuration.
                let line = match layout {
                    Some(l) => task_config_line(&package, &l, 0),
                    None => format!("task-config {package} none\n"),
                };
                let _ = self.send(&line);
                return;
            }
        }
        self.changed.notify_all();
    }

    /// An app's process ended. A launch still waiting for its activity
    /// fails with `reason` instead of waiting for a resume that cannot
    /// come.
    pub fn app_ended(&self, package: &str, reason: &str) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if !s.resumed.contains_key(package) && !s.failed.contains_key(package) {
            s.failed.insert(
                package.to_string(),
                format!("the app's process ended: {reason}"),
            );
        }
        drop(s);
        self.changed.notify_all();
    }

    /// The process ended: nothing more will arrive.
    pub fn closed(&self) {
        *self.control.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.state.lock().unwrap_or_else(|e| e.into_inner()).closed = true;
        self.changed.notify_all();
    }

    pub fn is_ready(&self) -> bool {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).ready
    }

    /// Waits for `ready`; false on timeout or when the process ended.
    pub fn wait_ready(&self, timeout: Duration) -> bool {
        let end = Instant::now() + timeout;
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        while !s.ready && !s.closed {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            s = self
                .changed
                .wait_timeout(s, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        s.ready
    }

    /// Where activity window attributes go (the task windows).
    pub fn set_activity_handler(&self, h: ActivityHandler) {
        *self.on_activity.lock().unwrap_or_else(|e| e.into_inner()) = Some(h);
    }

    /// Where the system server's activity starts go.
    pub fn set_start_handler(&self, h: StartHandler) {
        *self.on_start.lock().unwrap_or_else(|e| e.into_inner()) = Some(h);
    }

    /// Where the system server's text toasts go.
    pub fn set_toast_handler(&self, h: ToastHandler) {
        *self.on_toast.lock().unwrap_or_else(|e| e.into_inner()) = Some(h);
    }

    /// Where the system server's notifications go.
    pub fn set_notification_handler(&self, h: NotificationHandler) {
        *self
            .on_notification
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(h);
    }

    fn notification(&self, kind: andruna_ipc::EventKind) {
        if let Some(h) = self
            .on_notification
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            h(kind);
        }
    }

    /// Tells the system server about a change of a package's task window.
    pub fn task_changed(&self, package: &str, change: &TaskChange) -> io::Result<()> {
        match change {
            TaskChange::Configuration { layout, changes } => {
                self.send(&task_config_line(package, layout, *changes))
            }
            TaskChange::Display(d) => self.send(&task_display_line(package, d)),
        }
    }

    /// Describes a package (its uid and granted permissions).
    pub fn announce(&self, package: &str, uid: u32, granted: &[String]) -> io::Result<()> {
        self.send(&package_line(package, uid, granted))
    }

    /// Names the broker channel's end in the system server's process.
    pub fn give_broker(&self, handle: u64) -> io::Result<()> {
        self.send(&broker_line(handle))
    }

    /// Announces a launch; the app's process starts after this.
    pub fn launch(
        &self,
        seq: u64,
        package: &str,
        uid: u32,
        activity: Option<&str>,
    ) -> io::Result<()> {
        {
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            s.resumed.remove(package);
            s.failed.remove(package);
        }
        self.send(&launch_line(seq, package, uid, activity))
    }

    /// Waits until the system server delivered more than `seen` window
    /// configurations to activities of `package`; returns them all
    /// (relaunch, changes), oldest first.
    pub fn wait_configured(
        &self,
        package: &str,
        seen: usize,
        timeout: Duration,
    ) -> Result<Vec<(bool, u32)>, String> {
        let end = Instant::now() + timeout;
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(v) = s.configured.get(package)
                && v.len() > seen
            {
                return Ok(v.clone());
            }
            if s.closed {
                return Err("the system server ended".into());
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(format!("no configuration reached {package} in {timeout:?}"));
            }
            s = self
                .changed
                .wait_timeout(s, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    /// Waits until an activity of `package` resumed (since its last
    /// launch), the launch failed, or `timeout`.
    pub fn wait_resumed(&self, package: &str, timeout: Duration) -> Result<Resumed, String> {
        let end = Instant::now() + timeout;
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(r) = s.resumed.get(package) {
                return Ok(r.clone());
            }
            if let Some(f) = s.failed.get(package) {
                return Err(format!("the launch of {package} failed: {f}"));
            }
            if s.closed {
                return Err("the system server ended".into());
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(format!("no activity of {package} resumed in {timeout:?}"));
            }
            s = self
                .changed
                .wait_timeout(s, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn start_replies() {
        assert_eq!(
            parse_reply("@andruna start org.example.app org.example.app.Main"),
            Some(Reply::Start {
                package: "org.example.app".into(),
                activity: "org.example.app.Main".into(),
            })
        );
        assert_eq!(parse_reply("@andruna start org.example.app"), None);
        assert_eq!(parse_reply("@andruna start ..\\x org.example.Main"), None);
        assert_eq!(parse_reply("@andruna start a.b a.b.Main extra"), None);
    }

    #[test]
    fn replies() {
        assert_eq!(broker_line(420), "broker 420\n");
        assert_eq!(
            parse_reply("@andruna broker connected"),
            Some(Reply::Broker(Ok(())))
        );
        assert_eq!(
            parse_reply("@andruna broker failed no such handle"),
            Some(Reply::Broker(Err("no such handle".into())))
        );
        assert_eq!(parse_reply("@andruna broker later"), None);
        assert_eq!(parse_reply("@andruna ready"), Some(Reply::Ready));
        assert_eq!(
            parse_reply("@andruna resumed com.example.app com.example.app/.Main 42"),
            Some(Reply::Resumed {
                package: "com.example.app".into(),
                component: "com.example.app/.Main".into(),
                pid: 42
            })
        );
        assert_eq!(
            parse_reply("@andruna attached com.example.app 42 7"),
            Some(Reply::Attached {
                package: "com.example.app".into(),
                pid: 42,
                seq: 7
            })
        );
        assert_eq!(
            parse_reply("@andruna failed com.example.app no activity named .X"),
            Some(Reply::Failed {
                package: "com.example.app".into(),
                reason: "no activity named .X".into()
            })
        );
        assert_eq!(
            parse_reply("@andruna missing com.example.app activity.getTasks 3"),
            Some(Reply::Missing {
                package: "com.example.app".into(),
                name: "activity.getTasks".into(),
                calls: 3
            })
        );
        for bad in [
            "ready",
            "@andruna",
            "@andruna bogus",
            "@andruna ready extra",
            "@andruna resumed a b notapid",
            "I/ActivityThread: @andruna ready",
        ] {
            assert_eq!(parse_reply(bad), None, "{bad}");
        }
        assert_eq!(hello_line(), "andruna-system 1\n");
        assert_eq!(
            launch_line(3, "com.example.app", 10_001, None),
            "launch 3 com.example.app 10001 -\n"
        );
        assert_eq!(
            display_line(2560, 1600, 144, 120),
            "display 2560 1600 144 120\n"
        );
        assert_eq!(
            package_line(
                "com.example.app",
                10_001,
                &["android.permission.INTERNET".into(), "bad name".into()]
            ),
            "package com.example.app 10001 android.permission.INTERNET\n"
        );
        assert_eq!(package_line("a.b", 1, &[]), "package a.b 1 -\n");
    }

    #[test]
    fn activity_replies_and_task_lines() {
        assert_eq!(
            parse_reply("@andruna activity com.example.app 0 320 - portrait 34 - 2.5"),
            Some(Reply::Activity {
                package: "com.example.app".into(),
                spec: ActivitySpec {
                    resizeable: false,
                    min_width_dp: Some(320),
                    min_height_dp: None,
                    orientation: RequestedOrientation::Portrait,
                    min_aspect_ratio: None,
                    max_aspect_ratio: Some(2.5),
                    target_sdk: 34,
                },
            })
        );
        assert_eq!(
            parse_reply("@andruna configured a.b a.b/.Main relaunch 480"),
            Some(Reply::Configured {
                package: "a.b".into(),
                component: "a.b/.Main".into(),
                relaunch: true,
                changes: 0x480
            })
        );
        assert_eq!(
            parse_reply("@andruna configured a.b a.b/.Main maybe 480"),
            None
        );
        for bad in [
            "@andruna activity a 2 - - portrait 34 - -",
            "@andruna activity a 1 - - sideways 34 - -",
            "@andruna activity a 1 - - portrait x - -",
            "@andruna activity a 1 - - portrait 34 -",
            "@andruna activity a 1 - - portrait 34 - - extra",
        ] {
            assert_eq!(parse_reply(bad), None, "{bad}");
        }
        let d = TaskDisplay {
            width: 2880,
            height: 1800,
            dpi: 144,
            refresh_hz: 120.0,
        };
        assert_eq!(
            task_display_line("com.example.app", &d),
            "task-display com.example.app 2880 1800 144 120.00\n"
        );
        use andruna_compositor::config::{self, DeviceTraits, WindowMetrics};
        use andruna_compositor::geom::{Rect, Size};
        let m = WindowMetrics {
            client: Rect::from_size(100, 100, Size::new(1200, 900)),
            display: Rect::new(0, 0, 2880, 1800),
            dpi: 144,
            caption_px: 48,
        };
        let traits = DeviceTraits {
            touchscreen: false,
            keyboard: true,
            night: false,
            rtl: false,
            font_scale: 1.0,
        };
        let l = config::compute(&m, &ActivitySpec::default(), None, &traits);
        let line = task_config_line("com.example.app", &l, 0x480);
        let w: Vec<&str> = line.trim_end().split(' ').collect();
        assert_eq!(w.len(), 21, "{line}");
        assert_eq!(&w[..4], ["task-config", "com.example.app", "1152", "240"]);
        // 1200 x 900 px at 240 dpi: 800 x 600 dp, landscape.
        assert_eq!(&w[4..8], ["800", "600", "600", "2"]);
        assert_eq!(w[16], "1");
        // Bounds are the window's place on its monitor, as in freeform.
        assert_eq!(w[17], "100,100,1300,1000");
        assert_eq!(w[20], "5");
    }

    #[test]
    fn an_activity_reply_is_answered_with_the_task_configuration() {
        let (r, w) = io::pipe().unwrap();
        let s = SystemServer::new(
            File::from(std::os::windows::io::OwnedHandle::from(w)),
            Arc::new(|_: &str, _: &[(String, u64)]| {}),
        )
        .unwrap();
        let mut reader = io::BufReader::new(r);
        let mut line = String::new();
        for _ in 0..2 {
            line.clear();
            io::BufRead::read_line(&mut reader, &mut line).unwrap();
        }
        // No handler, or no task window: "none", so the launch goes on.
        s.on_line("@andruna activity com.example.app 1 - - unspecified 36 - -");
        line.clear();
        io::BufRead::read_line(&mut reader, &mut line).unwrap();
        assert_eq!(line, "task-config com.example.app none\n");
        let seen: Arc<Mutex<Vec<(String, bool)>>> = Arc::default();
        let v = seen.clone();
        s.set_activity_handler(Box::new(move |p, spec| {
            v.lock().unwrap().push((p.to_string(), spec.resizeable));
            None
        }));
        s.on_line("@andruna activity com.example.b 0 - - landscape 30 - -");
        line.clear();
        io::BufRead::read_line(&mut reader, &mut line).unwrap();
        assert_eq!(line, "task-config com.example.b none\n");
        assert_eq!(
            seen.lock().unwrap()[0],
            ("com.example.b".to_string(), false)
        );
    }

    #[test]
    fn control_and_waits() {
        let (r, w) = io::pipe().unwrap();
        let missing: Arc<Mutex<Vec<(String, String, u64)>>> = Arc::default();
        let m = missing.clone();
        let s = Arc::new(
            SystemServer::new(
                File::from(std::os::windows::io::OwnedHandle::from(w)),
                Arc::new(move |p: &str, e: &[(String, u64)]| {
                    m.lock().unwrap().push((p.into(), e[0].0.clone(), e[0].1));
                }),
            )
            .unwrap(),
        );
        s.launch(1, "com.example.app", 10_001, Some(".Main"))
            .unwrap();
        let mut text = String::new();
        let mut reader = io::BufReader::new(r);
        for _ in 0..3 {
            io::BufRead::read_line(&mut reader, &mut text).unwrap();
        }
        assert!(text.starts_with("andruna-system 1\ndisplay "), "{text}");
        assert!(
            text.ends_with("\nlaunch 1 com.example.app 10001 .Main\n"),
            "{text}"
        );
        assert!(!s.wait_ready(Duration::from_millis(10)));
        let s2 = s.clone();
        let t = std::thread::spawn(move || {
            s2.on_line("@andruna ready");
            s2.on_line("@andruna missing com.example.app window.getTasks 2");
            s2.on_line("@andruna resumed com.example.app com.example.app/.Main 9");
        });
        assert!(s.wait_ready(Duration::from_secs(5)));
        let r = s
            .wait_resumed("com.example.app", Duration::from_secs(5))
            .unwrap();
        assert_eq!((r.component.as_str(), r.pid), ("com.example.app/.Main", 9));
        t.join().unwrap();
        assert_eq!(missing.lock().unwrap().len(), 1);
        s.on_line("@andruna failed com.example.b no launcher activity");
        assert!(
            s.wait_resumed("com.example.b", Duration::from_secs(1))
                .is_err()
        );
        // An app process that ends before its activity resumed fails the
        // wait; one that resumed keeps its report.
        s.app_ended("com.example.d", "UncaughtException");
        let e = s
            .wait_resumed("com.example.d", Duration::from_secs(1))
            .unwrap_err();
        assert!(e.contains("UncaughtException"), "{e}");
        s.app_ended("com.example.app", "stopped");
        assert!(
            s.wait_resumed("com.example.app", Duration::from_secs(1))
                .is_ok()
        );
        s.closed();
        assert!(
            s.wait_resumed("com.example.c", Duration::from_secs(5))
                .is_err()
        );
        assert!(s.launch(2, "com.example.c", 1, None).is_err());
    }
}
