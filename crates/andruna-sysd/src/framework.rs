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
//! ```
//!
//! The system server answers with lines on its standard output that start
//! with `@andruna ` (everything else it writes is logged as usual):
//!
//! ```text
//! @andruna ready                                      services registered
//! @andruna attached <package> <pid> <seq>             attachApplication matched a launch
//! @andruna created <package> <pid> <seq>              Application.onCreate returned (finishAttachApplication)
//! @andruna resumed <package> <component> <pid>        the activity reported it resumed
//! @andruna failed <package> <reason...>               a launch could not be done
//! @andruna missing <package> <name> <calls>           unimplemented service methods called
//! ```

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Write};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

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
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Ready,
    Attached {
        package: String,
        pid: u32,
        seq: u64,
    },
    /// The app's `finishAttachApplication`, which ActivityThread calls
    /// after `Application.onCreate` returned.
    Created {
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
        "created" => Reply::Created {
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
        "missing" => Reply::Missing {
            package: w.next()?.to_string(),
            name: w.next()?.to_string(),
            calls: w.next()?.parse().ok()?,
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
}

/// sysd's end of one system server process.
pub struct SystemServer {
    control: Mutex<Option<File>>,
    state: Mutex<State>,
    changed: Condvar,
    /// Missing-function reports go here (package, entries).
    on_missing: crate::apps::MissingSink,
}

impl SystemServer {
    pub fn new(control: File, on_missing: crate::apps::MissingSink) -> io::Result<Self> {
        let s = Self {
            control: Mutex::new(Some(control)),
            state: Mutex::default(),
            changed: Condvar::new(),
            on_missing,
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
            Reply::Created { package, pid, seq } => {
                crate::info!(
                    "application_created",
                    package = package,
                    pid = pid,
                    seq = seq
                );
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
            Reply::Missing {
                package,
                name,
                calls,
            } => {
                drop(s);
                (self.on_missing)(&package, &[(name, calls)]);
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

    /// Describes a package (its uid and granted permissions).
    pub fn announce(&self, package: &str, uid: u32, granted: &[String]) -> io::Result<()> {
        self.send(&package_line(package, uid, granted))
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
    fn replies() {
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
            parse_reply("@andruna created com.example.app 42 7"),
            Some(Reply::Created {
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
