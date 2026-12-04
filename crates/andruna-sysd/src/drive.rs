//! The background driver's server (ADR 0162): sysd's end of the
//! development pipe through which agents and tests see app windows as
//! composed and give their apps input while the windows stay in the
//! background, without Windows' input stack.
//!
//! Off unless asked for: `--drive` or `ANDRUNA_DRIVE=1` when sysd starts
//! ([`enabled`]). The pipe is the user's alone and refuses AppContainers
//! (`andruna_ipc::drive`); every client's process is checked again here
//! ([`andruna_ipc::drive::peer_allowed`]), so no app process can use it.
//!
//! Commands (one request each; coordinates are the window's client
//! pixels, the pixels of `screenshot`, unless `--dp` gives the app's
//! density-independent pixels or `--app` the app window's pixels):
//!
//! ```text
//! list                                  the task windows
//! screenshot <package>                  the window as composed (BGRA data)
//! tap <package> <x> <y> [--hold-ms=N]
//! long-press <package> <x> <y>
//! swipe <package> <x1> <y1> <x2> <y2> [--ms=N]
//! drag <package> <x1> <y1> <x2> <y2> [--ms=N]   (a long press, then the move)
//! pinch <package> <cx> <cy> <from> <to> [--ms=N] (two fingers, distances)
//! click <package> <x> <y> [--right]     the mouse
//! scroll <package> <x> <y> <dy> [<dx>]  the wheel, in detents (+ is up)
//! key <package> <KEY>[+<KEY>...]        e.g. BACK, ENTER, CTRL+A
//! text <package> <text>                 committed to the focused editor
//! focus <package> [off]                 Android's window focus only
//! wait-idle <package> [--timeout-ms=N]  input handled, picture still
//! dump-ui <package>                     the view hierarchy (ViewDebug)
//! ```

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use andruna_compositor::compositor::WindowId;
use andruna_compositor::drive::{Gesture, Point, Space, key_code};
use andruna_ipc::Endpoint;
use andruna_ipc::drive::{Reply, ServerConnection, encode_image};

use crate::supervisor::Supervisor;
use crate::wm::WindowManager;
use crate::{info, warn};

/// Whether sysd starts the driver: the `--drive` flag, or
/// `ANDRUNA_DRIVE=1` in its environment. Nothing else turns it on.
pub fn enabled(flag: bool) -> bool {
    enabled_with(flag, std::env::var(andruna_ipc::drive::ENV).ok().as_deref())
}

/// [`enabled`] for a given value of the environment variable.
pub fn enabled_with(flag: bool, env: Option<&str>) -> bool {
    flag || env == Some("1")
}

/// The view hierarchy of a package's windows, or why there is none.
pub type ViewDump = Box<dyn Fn(&str) -> Result<Vec<u8>, String> + Send + Sync>;

/// What the driver works on.
pub struct DriveTarget {
    pub windows: Arc<WindowManager>,
    /// The view hierarchy of a package's windows (the system server's
    /// `DumpViews`).
    pub views: ViewDump,
}

impl DriveTarget {
    pub fn of(supervisor: &Arc<Supervisor>) -> Arc<DriveTarget> {
        let s = Arc::downgrade(supervisor);
        Arc::new(DriveTarget {
            windows: supervisor.windows().clone(),
            views: Box::new(move |package| {
                let server = s
                    .upgrade()
                    .and_then(|s| s.system_server())
                    .ok_or_else(|| "the system server does not run".to_string())?;
                server.dump_views(package, Duration::from_secs(10))
            }),
        })
    }
}

/// The running driver; stops when dropped.
pub struct DriveServer {
    stop: Arc<AtomicBool>,
    waker: andruna_ipc::Waker,
    thread: Option<JoinHandle<()>>,
}

impl DriveServer {
    /// Creates the pipe and serves it on a thread of its own, one thread
    /// per client.
    pub fn start(endpoint: &Endpoint, target: Arc<DriveTarget>) -> std::io::Result<DriveServer> {
        let mut listener = andruna_ipc::drive::bind(endpoint)?;
        let waker = listener.waker();
        let stop = Arc::new(AtomicBool::new(false));
        let endpoint = endpoint.clone();
        let flag = stop.clone();
        let thread = std::thread::Builder::new()
            .name("drive".into())
            .spawn(move || {
                while !flag.load(Ordering::Relaxed) {
                    let conn = match listener.accept() {
                        Ok(c) => c,
                        Err(e) => {
                            warn!("drive_accept_failed", error = e);
                            std::thread::sleep(Duration::from_millis(100));
                            continue;
                        }
                    };
                    if flag.load(Ordering::Relaxed) {
                        break;
                    }
                    let conn = ServerConnection::new(conn);
                    if !andruna_ipc::drive::peer_allowed(&endpoint, conn.peer_pid()) {
                        warn!("drive_client_refused", pid = conn.peer_pid());
                        continue;
                    }
                    let target = target.clone();
                    let _ = std::thread::Builder::new()
                        .name("drive-client".into())
                        .spawn(move || serve(conn, &target));
                }
            })?;
        Ok(DriveServer {
            stop,
            waker,
            thread: Some(thread),
        })
    }
}

impl Drop for DriveServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.waker.wake();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn serve(mut conn: ServerConnection, target: &DriveTarget) {
    while let Ok(Some(args)) = conn.read_request() {
        let reply = handle(target, &args);
        if !reply.ok {
            info!(
                "drive_command_failed",
                command = args.first().map(String::as_str).unwrap_or(""),
                error = reply.text
            );
        }
        if conn.write_reply(&reply).is_err() {
            break;
        }
    }
}

/// Options (`--name` or `--name=value`) and positional arguments.
struct Args<'a> {
    pos: Vec<&'a str>,
    opts: Vec<(&'a str, Option<&'a str>)>,
}

impl<'a> Args<'a> {
    fn parse(args: &'a [String]) -> Args<'a> {
        let mut pos = Vec::new();
        let mut opts = Vec::new();
        for a in args {
            match a.strip_prefix("--") {
                Some(o) if !o.is_empty() => match o.split_once('=') {
                    Some((k, v)) => opts.push((k, Some(v))),
                    None => opts.push((o, None)),
                },
                _ => pos.push(a.as_str()),
            }
        }
        Args { pos, opts }
    }

    fn has(&self, name: &str) -> bool {
        self.opts.iter().any(|(k, _)| *k == name)
    }

    fn ms(&self, name: &str, default: u64) -> Result<Duration, String> {
        match self.opts.iter().find(|(k, _)| *k == name) {
            Some((_, Some(v))) => v
                .parse()
                .map(Duration::from_millis)
                .map_err(|_| format!("--{name}: not a number of milliseconds: {v}")),
            Some((_, None)) => Err(format!("--{name} needs a value (--{name}=N)")),
            None => Ok(Duration::from_millis(default)),
        }
    }

    fn space(&self) -> Space {
        if self.has("dp") {
            Space::Dp
        } else if self.has("app") {
            Space::App
        } else {
            Space::Client
        }
    }

    fn num(&self, i: usize, what: &str) -> Result<f32, String> {
        let v = self.pos.get(i).ok_or_else(|| format!("missing {what}"))?;
        v.parse::<f32>()
            .ok()
            .filter(|f| f.is_finite())
            .ok_or_else(|| format!("{what}: not a number: {v}"))
    }

    fn point(&self, i: usize) -> Result<Point, String> {
        Ok(Point {
            x: self.num(i, "x")?,
            y: self.num(i + 1, "y")?,
            space: self.space(),
        })
    }
}

/// Long press: Android's long press timeout (500 ms) and a margin.
const LONG_PRESS: Duration = Duration::from_millis(700);

/// Answers one command.
pub fn handle(target: &DriveTarget, args: &[String]) -> Reply {
    match run(target, args) {
        Ok(r) => r,
        Err(e) => Reply::error(e),
    }
}

fn run(target: &DriveTarget, args: &[String]) -> Result<Reply, String> {
    let a = Args::parse(args);
    let Some((&cmd, _)) = a.pos.split_first() else {
        return Err("no command (try `help`)".into());
    };
    let wm = &target.windows;
    if cmd == "help" {
        return Ok(Reply::ok(HELP));
    }
    if cmd == "list" {
        let fg = andruna_compositor::sys::win::foreground_and_cursor().0;
        let mut out = String::new();
        for t in wm.tasks() {
            let state = match t.native {
                Some(h)
                    if andruna_compositor::sys::win::is_minimized(
                        andruna_compositor::sys::win::Hwnd(h),
                    ) =>
                {
                    "minimized"
                }
                Some(h) if h == fg => "foreground",
                Some(_) => "background",
                None => "closing",
            };
            let size = t.size.map_or("-".to_string(), |(w, h)| format!("{w}x{h}"));
            out.push_str(&format!(
                "{}\t{}\tpid {}\t{}\t{}{}\t{}\n",
                t.package,
                t.window.0,
                t.pid.map_or("-".to_string(), |p| p.to_string()),
                size,
                state,
                if t.drawn { "" } else { " (not drawn yet)" },
                t.title
            ));
        }
        return Ok(Reply::ok(out));
    }
    let package = *a
        .pos
        .get(1)
        .ok_or_else(|| format!("{cmd}: missing the package"))?;
    let window: WindowId = wm
        .window_of(package)
        .ok_or_else(|| format!("{package} has no task window"))?;
    let drive = |g: Gesture| {
        wm.drive(window, &g)
            .map(|_| Reply::ok("ok"))
            .map_err(|e| e.to_string())
    };
    match cmd {
        "screenshot" => {
            let img = wm.screenshot(window).map_err(|e| e.to_string())?;
            Ok(Reply {
                ok: true,
                text: format!("{}x{}", img.width, img.height),
                data: encode_image(img.width, img.height, &img.bgra),
            })
        }
        "tap" => drive(Gesture::Tap {
            at: a.point(2)?,
            hold: a.ms("hold-ms", 50)?,
        }),
        "long-press" => drive(Gesture::Tap {
            at: a.point(2)?,
            hold: LONG_PRESS,
        }),
        "swipe" | "drag" => drive(Gesture::Swipe {
            from: a.point(2)?,
            to: a.point(4)?,
            duration: a.ms("ms", if cmd == "drag" { 500 } else { 300 })?,
            hold: if cmd == "drag" {
                LONG_PRESS
            } else {
                Duration::ZERO
            },
        }),
        "pinch" => {
            let c = a.point(2)?;
            let from = a.num(4, "from")? / 2.0;
            let to = a.num(5, "to")? / 2.0;
            let at = |dx: f32| Point { x: c.x + dx, ..c };
            drive(Gesture::TwoFingers {
                from: [at(-from), at(from)],
                to: [at(-to), at(to)],
                duration: a.ms("ms", 300)?,
            })
        }
        "click" => drive(Gesture::Click {
            at: a.point(2)?,
            secondary: a.has("right"),
        }),
        "scroll" => drive(Gesture::Scroll {
            at: a.point(2)?,
            vertical: a.num(4, "dy")?,
            horizontal: if a.pos.len() > 5 {
                a.num(5, "dx")?
            } else {
                0.0
            },
        }),
        "key" => {
            let spec = *a
                .pos
                .get(2)
                .ok_or("key: missing the key (BACK, ENTER, CTRL+A, ...)")?;
            let mut codes = Vec::new();
            for name in spec.split('+') {
                codes.push(key_code(name).ok_or_else(|| format!("key: unknown key {name}"))?);
            }
            let code = codes.pop().ok_or("key: missing the key")?;
            drive(Gesture::Key {
                code,
                modifiers: codes,
            })
        }
        "text" => {
            let text = a.pos[2..].join(" ");
            if text.is_empty() {
                return Err("text: missing the text".into());
            }
            drive(Gesture::Text(text))
        }
        "focus" => drive(Gesture::Focus(a.pos.get(2) != Some(&"off"))),
        "wait-idle" => {
            let timeout = a.ms("timeout-ms", 10_000)?;
            let idle = wm
                .wait_idle(window, Duration::from_millis(150), timeout)
                .map_err(|e| e.to_string())?;
            if idle {
                Ok(Reply::ok("idle"))
            } else {
                Err(format!("not idle after {} ms", timeout.as_millis()))
            }
        }
        "dump-ui" => {
            let v = (target.views)(package)?;
            Ok(Reply::ok(String::from_utf8_lossy(&v).into_owned()))
        }
        other => Err(format!("unknown command {other} (try `help`)")),
    }
}

const HELP: &str = "\
list | screenshot P | tap P X Y [--hold-ms=N] | long-press P X Y
swipe P X1 Y1 X2 Y2 [--ms=N] | drag P X1 Y1 X2 Y2 [--ms=N]
pinch P CX CY FROM TO [--ms=N] | click P X Y [--right] | scroll P X Y DY [DX]
key P KEY[+KEY...] | text P TEXT | focus P [off] | wait-idle P [--timeout-ms=N]
dump-ui P
Coordinates: client pixels (as in screenshots); --dp for the app's dp,
--app for the app window's pixels.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_unless_asked_for() {
        assert!(!enabled_with(false, None));
        assert!(!enabled_with(false, Some("0")));
        assert!(!enabled_with(false, Some("")));
        assert!(!enabled_with(false, Some("yes")));
        assert!(enabled_with(false, Some("1")));
        assert!(enabled_with(true, None));
    }

    fn target() -> DriveTarget {
        DriveTarget {
            windows: WindowManager::new(),
            views: Box::new(|_| Err("none".into())),
        }
    }

    fn call(args: &[&str]) -> Reply {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        handle(&target(), &args)
    }

    #[test]
    fn commands_without_windows() {
        let r = call(&["list"]);
        assert!(r.ok && r.text.is_empty(), "{r:?}");
        let r = call(&["tap", "org.example", "1", "2"]);
        assert!(!r.ok && r.text.contains("no task window"), "{r:?}");
        assert!(!call(&["nonsense"]).ok);
        assert!(!call(&[]).ok);
        assert!(call(&["help"]).ok);
    }

    #[test]
    fn arguments() {
        let v: Vec<String> = ["tap", "p", "10", "20.5", "--dp", "--hold-ms=80"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let a = Args::parse(&v);
        assert_eq!(a.pos, ["tap", "p", "10", "20.5"]);
        assert_eq!(
            a.point(2).unwrap(),
            Point {
                x: 10.0,
                y: 20.5,
                space: Space::Dp
            }
        );
        assert_eq!(a.ms("hold-ms", 1).unwrap(), Duration::from_millis(80));
        assert_eq!(a.ms("ms", 7).unwrap(), Duration::from_millis(7));
        assert!(a.num(4, "x").is_err());
    }
}
