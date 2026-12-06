//! Task windows from sysd: the supervisor starts a native GL guest program
//! (`gles_window`, a hand-installed `exec` record) in its package's
//! AppContainer; sysd's compositor opens the task window with the
//! package's label, icon and AppUserModelID, hands the main surface to
//! the contained process, and the app's frames show in the window.
//!
//! - `a_started_app_draws_into_its_task_window`: first frame (StartPackage
//!   to the compositor applying the app's first present), title and
//!   AppUserModelID, the screenshot (`PrintWindow` with full content, so a
//!   locked session works), a resize forwarded to the producer, focus, a
//!   second start focusing the running app, the user closing the window
//!   stopping the app (no crash).
//! - `a_killed_app_closes_its_window_without_a_crash`: `taskkill /F`
//!   from outside sysd closes the window and is `app_killed`, not a crash
//!   (no `AppCrashed` event, no crash dialog).
//! - `a_crashed_app_closes_its_window_and_reports_the_crash`: the host
//!   ending with a Windows exception code is a crash, with its event and
//!   dialog.
//!
//! Inputs: andruna-app (see `common`), ANGLE's DLLs (`ANDRUNA_ANGLE_DIR`,
//! default `out/angle/<arch>/bin`) and the guest GLES build
//! (`ANDRUNA_GLES_GUEST`, default `out/gles/<arch>/guest`). They are
//! copied into the test's install directory (`angle\`, `gles\` next to
//! andruna-app, the runtime layout), which sysd grants to the containers.
//! Missing inputs skip the tests unless `ANDRUNA_REQUIRE_GLES=1`.
//! `ANDRUNA_GLES_DEVICE=warp` is passed to the app (CI).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use andruna_compositor::compositor::WindowId;
use andruna_compositor::geom::Size;
use andruna_compositor::sys::gfx::Image;
use andruna_compositor::sys::{shell, win};
use andruna_ipc::{EventKind, Response};
use andruna_sysd::appcontainer::{self, Salt};
use andruna_sysd::apps::store::{InstalledPackage, Launchable, Presentation, RecordStore};
use andruna_sysd::{Activity, Layout, Supervisor};

mod common;

/// The tests share the desktop (foreground, screenshots).
static DESKTOP: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn arch() -> &'static str {
    if cfg!(target_arch = "x86_64") {
        "x64"
    } else {
        "arm64"
    }
}

fn dir_var(var: &str, default: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .unwrap_or_else(|| common::repo().join(default.replace("<arch>", arch())))
}

/// (ANGLE directory, guest GLES directory), or None (skipped).
fn gles_inputs() -> Option<(PathBuf, PathBuf)> {
    let angle = dir_var("ANDRUNA_ANGLE_DIR", "out/angle/<arch>/bin");
    let guest = dir_var("ANDRUNA_GLES_GUEST", "out/gles/<arch>/guest");
    if angle.join("libGLESv2.dll").is_file() && guest.join("gles_window").is_file() {
        return Some((angle, guest));
    }
    if std::env::var_os("ANDRUNA_REQUIRE_GLES").is_some() {
        panic!(
            "ANGLE ({}) or the guest GLES build ({}) is missing",
            angle.display(),
            guest.display()
        );
    }
    eprintln!(
        "skipped: ANGLE ({}) or gles_window ({}) not built",
        angle.display(),
        guest.display()
    );
    None
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_file() {
            std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}

/// A 32x32 32-bit icon of one color (BGRA), as an `.ico` file.
fn ico(bgra: [u8; 4]) -> Vec<u8> {
    let n = 32u32;
    let xor = (n * n * 4) as usize;
    let and = (n * n / 8) as usize;
    let size = 40 + xor + and;
    let mut v = Vec::new();
    v.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
    v.extend_from_slice(&[n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
    v.extend_from_slice(&(size as u32).to_le_bytes());
    v.extend_from_slice(&22u32.to_le_bytes());
    // BITMAPINFOHEADER, height doubled (color and mask).
    v.extend_from_slice(&40u32.to_le_bytes());
    v.extend_from_slice(&(n as i32).to_le_bytes());
    v.extend_from_slice(&(2 * n as i32).to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&32u16.to_le_bytes());
    v.extend_from_slice(&[0u8; 24]);
    for _ in 0..n * n {
        v.extend_from_slice(&bgra);
    }
    v.extend(std::iter::repeat_n(0u8, and));
    v
}

/// The log of all tests in this process (the logger is set up once).
fn log_dir() -> PathBuf {
    std::env::temp_dir().join(format!("andruna-wm-logs-{}", std::process::id()))
}

fn read_log() -> String {
    std::fs::read_to_string(log_dir().join("sysd.log")).unwrap_or_default()
}

struct Env {
    layout: Layout,
    sup: Arc<Supervisor>,
    package: String,
    salt: Salt,
    label: String,
}

impl Env {
    fn new(test: &str) -> Option<Env> {
        let (angle, guest) = gles_inputs()?;
        let root = andruna_sysd::appcontainer::ledger::test_data_dir(&format!("wm-{test}"));
        let _ = std::fs::remove_dir_all(&root);
        // The install directory: andruna-app with angle\ and gles\ beside it
        // (granted to the containers); no ART root (a native program).
        let mut config = common::host_config(&root, &root.join("no-art"), false)?;
        let install = config.exe.parent().unwrap().to_path_buf();
        copy_dir(&angle, &install.join("angle"));
        copy_dir(&guest, &install.join("gles"));
        config.environment.push("ANDRUNA_GLES_STATS=1".into());
        if let Ok(d) = std::env::var("ANDRUNA_GLES_DEVICE") {
            config.environment.push(format!("ANDRUNA_GLES_DEVICE={d}"));
        }
        let layout = Layout::new(root);
        let _ = andruna_sysd::log::init(&log_dir(), "sysd");
        let activity = Arc::new(Activity::new(Duration::from_secs(3600)));
        let sup = Arc::new(
            Supervisor::with(
                config,
                layout.clone(),
                Box::new(RecordStore::new(layout.clone())),
                activity,
            )
            .unwrap(),
        );
        // The package: the GL program, a label with Hebrew, an icon.
        let package = format!("org.andruna.test.wm{test}.p{}", std::process::id());
        let salt = Salt::generate().unwrap();
        appcontainer::install(&layout, &package, &salt).unwrap();
        let app = appcontainer::app_dir(&layout, &package);
        std::fs::copy(guest.join("gles_window"), app.join("gles_window")).unwrap();
        std::fs::write(app.join("icon.ico"), ico([0x40, 0xa0, 0x20, 0xff])).unwrap();
        RecordStore::write(
            &layout,
            &InstalledPackage {
                name: package.clone(),
                salt: salt.clone(),
                launch: Launchable::Exec {
                    program: app.join("gles_window"),
                    args: vec![],
                },
                mode: "jit".into(),
                permissions: vec![],
                uid: None,
            },
        )
        .unwrap();
        let label = "Andruna GL \u{5d7}\u{5dc}\u{5d5}\u{5df}".to_string();
        RecordStore::write_presentation(
            &layout,
            &package,
            &Presentation {
                label: Some(label.clone()),
                icon: Some(app.join("icon.ico")),
                window: true,
            },
        )
        .unwrap();
        Some(Env {
            layout,
            sup,
            package,
            salt,
            label,
        })
    }

    /// This test's lines of the log.
    fn log(&self) -> String {
        read_log()
            .lines()
            .filter(|l| l.contains(&self.package) || l.contains("compositor"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn output(&self, pid: u32) -> String {
        let mine = format!("pid={pid} ");
        read_log()
            .lines()
            .filter(|l| l.contains("event=app_output") && l.contains(&mine))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        self.sup.shutdown();
        let _ = appcontainer::uninstall(&self.layout, &self.package, &self.salt);
        let _ = std::fs::remove_dir_all(&self.layout.root);
    }
}

/// (r, g, b) at a pixel.
fn rgb(img: &Image, x: u32, y: u32) -> (u8, u8, u8) {
    let i = ((y * img.width + x) * 4) as usize;
    (img.bgra[i + 2], img.bgra[i + 1], img.bgra[i])
}

fn near(c: (u8, u8, u8), want: (u8, u8, u8)) -> bool {
    let d = |a: u8, b: u8| (a as i32 - b as i32).abs() <= 8;
    d(c.0, want.0) && d(c.1, want.1) && d(c.2, want.2)
}

/// gles_window's picture: the top half (30% of the height, below the
/// caption), the bottom half (10% of the width, 75% of the height) and its
/// yellow quad (middle, 75% of the height).
fn probes(img: &Image) -> [(u8, u8, u8); 3] {
    let (w, h) = (img.width, img.height);
    [
        rgb(img, w / 2, h * 3 / 10),
        rgb(img, w / 10, h * 3 / 4),
        rgb(img, w / 2, h * 3 / 4),
    ]
}

fn wait_for_picture(env: &Env, w: WindowId, top: (u8, u8, u8)) -> (Image, bool) {
    let mut last = None;
    for _ in 0..250 {
        let img = env.sup.windows().screenshot(w).expect("screenshot");
        let [t, b, q] = probes(&img);
        let ok = near(t, top) && near(b, (0, 0, 255)) && near(q, (255, 255, 0));
        last = Some(img);
        if ok {
            return (last.unwrap(), true);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    (last.unwrap(), false)
}

/// Starts the package and waits for its first frame: (pid, window, ms).
fn start(env: &Env) -> (u32, WindowId, f64) {
    let t0 = Instant::now();
    let (pid, again) = match env.sup.start(&env.package) {
        Ok(r) => r,
        // The host's own output says why it ended.
        Err(e) => panic!(
            "start: {e:?}; log:
{}",
            env.log()
        ),
    };
    assert!(!again);
    let wm = env.sup.windows();
    let w = wm.window_of(&env.package).expect("a task window");
    let Some(at) = wm.first_frame(w, Duration::from_secs(60)) else {
        panic!("no frame from the app; log:\n{}", env.log());
    };
    let ms = (at - t0).as_secs_f64() * 1000.0;
    eprintln!("StartPackage to first frame: {ms:.1} ms (pid {pid})");
    (pid, w, ms)
}

#[test]
fn a_started_app_draws_into_its_task_window() {
    let _g = DESKTOP.lock().unwrap_or_else(|e| e.into_inner());
    let Some(env) = Env::new("draw") else { return };
    let (pid, w, _) = start(&env);
    let wm = env.sup.windows();

    // The app runs in its package's AppContainer.
    let sid = appcontainer::pid_sid(pid).unwrap();
    assert!(sid.is_some(), "the app process is not in an AppContainer");

    // Title and AppUserModelID.
    let hwnd = wm.native_window(w).expect("window handle");
    assert_eq!(shell::window_text(hwnd), env.label);
    assert_eq!(
        shell::app_user_model_id(hwnd).as_deref(),
        Some(format!("Andruna.App.{}", env.package).as_str())
    );

    // The app's frames: red over blue with the yellow quad, upright.
    let (img, ok) = wait_for_picture(&env, w, (255, 0, 0));
    let [t, b, q] = probes(&img);
    assert!(
        ok,
        "want red over blue: {}x{} top {t:?} bottom {b:?} quad {q:?}",
        img.width, img.height
    );

    // A resize reaches the producer through sysd (configuration change,
    // main surface resized): the top half turns green at the new size.
    let t_resize = Instant::now();
    if wm.window_owner() == andruna_sysd::wm::WindowOwner::App {
        // The app's own window (ADR 0172): sysd's compositor has no such
        // window; the Windows window is resized as a user's resize would.
        let _physical = win::PhysicalPixels::enter();
        win::set_client_size(win::Hwnd(hwnd), Size::new(420, 560));
    } else {
        let c = wm.compositor().unwrap();
        c.set_client_size(w, Size::new(420, 560)).unwrap();
    }
    let (img, ok) = wait_for_picture(&env, w, (0, 255, 0));
    let [t, b, q] = probes(&img);
    assert!(
        ok,
        "want green over blue after the resize: {}x{} top {t:?} bottom {b:?} quad {q:?}",
        img.width, img.height
    );
    assert_eq!((img.width, img.height), (420, 560));
    eprintln!(
        "resize to new pixels in the screenshot: {:.1} ms",
        t_resize.elapsed().as_secs_f64() * 1000.0
    );

    // Focus (FocusWindow) and a second start (StartPackage) of the
    // running app find its window.
    env.sup.focus(&env.package).expect("focus");
    assert_eq!(env.sup.start(&env.package).unwrap(), (pid, true));
    assert_eq!(wm.count(), 1);

    // The user closes the window: the app is stopped, not crashed.
    win::post(win::Hwnd(hwnd), 0x0010 /* WM_CLOSE */);
    let r = env
        .sup
        .wait_exit(&env.package, pid, Duration::from_secs(30))
        .expect("the app ends after its window closed");
    eprintln!("{r:?}");
    assert!(r.crash.is_none(), "{r:?}\n{}", env.output(pid));
    assert!(wm.wait_closed(w, Duration::from_secs(10)));
    assert_eq!(env.sup.host_pid(&env.package), None);
    match env.sup.events().wait(0, 0, Duration::from_millis(10)) {
        Response::Events { events, .. } => assert!(events.is_empty(), "{events:?}"),
        r => panic!("{r:?}"),
    }
    let log = env.log();
    assert!(!log.contains("splash_icon_failed"), "{log}");
    assert!(log.contains("event=first_frame"), "{log}");
}

#[test]
fn a_killed_app_closes_its_window_without_a_crash() {
    let _g = DESKTOP.lock().unwrap_or_else(|e| e.into_inner());
    let Some(env) = Env::new("kill") else { return };
    let (pid, w, _) = start(&env);
    let killed = std::process::Command::new("taskkill")
        .args(["/F", "/PID", &pid.to_string()])
        .output()
        .expect("taskkill");
    assert!(killed.status.success(), "{killed:?}");
    let r = env
        .sup
        .wait_exit(&env.package, pid, Duration::from_secs(30))
        .expect("the app ends");
    // Ended from outside sysd: killed, not a crash.
    assert!(r.killed && !r.stopped && r.crash.is_none(), "{r:?}");
    assert!(
        env.sup.windows().wait_closed(w, Duration::from_secs(10)),
        "the window outlived its app"
    );
    match env.sup.events().wait(0, 0, Duration::from_millis(500)) {
        Response::Events { events, .. } => assert!(events.is_empty(), "{events:?}"),
        r => panic!("{r:?}"),
    }
    assert!(env.sup.dialogs().is_empty(), "no crash dialog");
    let log = env.log();
    assert!(
        log.contains(&format!(
            "event=app_killed package={} pid={pid}",
            env.package
        )),
        "{log}"
    );
    assert!(!log.contains("event=app_crashed"), "{log}");
}

/// The host process ending with a Windows exception code, as an access
/// violation in the host ends it (gles_window has no way to fault on
/// purpose): a crash, reported with an `AppCrashed` event and a crash
/// dialog, and its window closes.
#[test]
fn a_crashed_app_closes_its_window_and_reports_the_crash() {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    const ACCESS_VIOLATION: u32 = 0xC000_0005;
    let _g = DESKTOP.lock().unwrap_or_else(|e| e.into_inner());
    let Some(env) = Env::new("crash") else { return };
    let (pid, w, _) = start(&env);
    // SAFETY: the handle is opened, used once and closed here.
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE, false, pid).expect("open the host process");
        TerminateProcess(h, ACCESS_VIOLATION).expect("terminate");
        let _ = CloseHandle(h);
    }
    let r = env
        .sup
        .wait_exit(&env.package, pid, Duration::from_secs(30))
        .expect("the app ends");
    assert!(!r.killed && !r.stopped, "{r:?}");
    let crash = r.crash.as_ref().expect("a crash");
    assert!(crash.summary.contains("0xc0000005"), "{}", crash.summary);
    assert!(
        env.sup.windows().wait_closed(w, Duration::from_secs(10)),
        "the window outlived its app"
    );
    match env.sup.events().wait(0, 0, Duration::from_secs(5)) {
        Response::Events { events, .. } => {
            assert_eq!(events.len(), 1, "{events:?}");
            assert!(
                matches!(&events[0].kind, EventKind::AppCrashed { package, pid: p, .. }
                    if *package == env.package && *p == pid),
                "{events:?}"
            );
        }
        r => panic!("{r:?}"),
    }
    // The crash dialog waits for the manager (ADR 0070).
    assert_eq!(env.sup.dialogs().len(), 1);
}

/// `ANDRUNA_MEASURE=<runs>`: StartPackage to first frame, repeated.
#[test]
fn start_to_first_frame_times() {
    let Some(runs) = std::env::var("ANDRUNA_MEASURE")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
    else {
        return;
    };
    let _g = DESKTOP.lock().unwrap_or_else(|e| e.into_inner());
    let Some(env) = Env::new("measure") else {
        return;
    };
    let mut times = vec![];
    for _ in 0..runs {
        let (pid, w, ms) = start(&env);
        times.push(ms);
        env.sup.stop(&env.package).unwrap();
        env.sup
            .wait_exit(&env.package, pid, Duration::from_secs(30))
            .expect("stopped");
        assert!(env.sup.windows().wait_closed(w, Duration::from_secs(10)));
    }
    times.sort_by(f64::total_cmp);
    eprintln!(
        "StartPackage to first frame over {runs} runs: median {:.1} ms [{:.1}-{:.1}]",
        times[times.len() / 2],
        times[0],
        times[times.len() - 1]
    );
}
