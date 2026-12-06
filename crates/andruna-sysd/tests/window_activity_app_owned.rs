//! An Activity drawn by HWUI into the task window its own process owns
//! (ADR 0172, `window_owner=app`).
//!
//! As `tests/window_activity.rs`, `tests/window-activity/window.apk`
//! (`MainActivity`: a teal background and a centered TextView) is
//! installed through sysd's store and started through the supervisor, but
//! with `window_owner=app` in the window settings file: the app process
//! opens its task window itself, in its AppContainer, and its
//! Choreographer gets its vsync from that process's own compositor
//! (`__andruna_display_events_open` on the window channel the app runs).
//! The test waits for onResume, the window service's `drawn` report and
//! the first frame the app reports, then checks a screenshot of the
//! window for the activity's background.
//!
//! Needs everything `tests/window_activity.rs` needs; missing pieces skip
//! the test unless `ANDRUNA_REQUIRE_FRAMEWORK=1`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use andruna_compositor::sys::gfx::Image;
use andruna_compositor::sys::win;
use andruna_sysd::apps::store::{DatabaseStore, RecordStore};
use andruna_sysd::binder::{Binder, ServiceManagerConfig};
use andruna_sysd::input::{InputConfig, InputServices, InputSetup};
use andruna_sysd::supervisor::FrameworkRuntime;
use andruna_sysd::{Activity, Layout, Supervisor};

mod common;

const PACKAGE: &str = "org.andruna.window";
/// MainActivity.BACKGROUND.
const BACKGROUND: (u8, u8, u8) = (0x00, 0x89, 0x7B);

fn framework_missing(what: &str) -> bool {
    if std::env::var_os("ANDRUNA_REQUIRE_FRAMEWORK").is_some() {
        panic!("{what}");
    }
    eprintln!("skipped: {what}");
    true
}

fn system_root() -> PathBuf {
    std::env::var_os("ANDRUNA_SYSTEM_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| common::repo().join(r"out\guest\x64\system-root"))
}

struct KillOnDrop(std::process::Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn copy_files(from: &Path, to: &Path, ext: &str) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        if e.path().extension().is_some_and(|x| x == ext) {
            std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}

/// The graphics libraries, the view natives, the guest GLES libraries and
/// ANGLE, as `tests/window_activity.rs` stages them.
fn stage_graphics(system: &Path, app_exe: &Path) -> Result<(), String> {
    let hwui = common::repo().join(r"out\guest\x64\hwui\out");
    let lib = system.join("lib64");
    for f in [
        "libhwui.so",
        "libgui.so",
        "libui.so",
        "libnativewindow.so",
        "libnativedisplay.so",
        "libandruna_overlay.so",
        "libandruna_view.so",
    ] {
        if !hwui.join(f).is_file() {
            return Err(format!(
                "{} is missing (the hwui stage)",
                hwui.join(f).display()
            ));
        }
        std::fs::copy(hwui.join(f), lib.join(f)).map_err(|e| e.to_string())?;
    }
    let gles = std::env::var_os("ANDRUNA_GLES_GUEST")
        .map(PathBuf::from)
        .unwrap_or_else(|| common::repo().join(r"out\gles\x64\guest"));
    if !gles.join("libandruna_window.so").is_file() {
        return Err(format!("no guest GLES libraries in {}", gles.display()));
    }
    copy_files(&gles, &app_exe.with_file_name("gles"), "so");
    let angle = std::env::var_os("ANDRUNA_ANGLE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| common::repo().join(r"out\angle\x64\bin"));
    if !angle.join("libGLESv2.dll").is_file() {
        return Err(format!("no ANGLE in {}", angle.display()));
    }
    copy_files(&angle, &app_exe.with_file_name("angle"), "dll");
    Ok(())
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn rgb(img: &Image, x: u32, y: u32) -> (u8, u8, u8) {
    let i = ((y * img.width + x) * 4) as usize;
    (img.bgra[i + 2], img.bgra[i + 1], img.bgra[i])
}

fn near(a: (u8, u8, u8), b: (u8, u8, u8), tol: u8) -> bool {
    a.0.abs_diff(b.0) <= tol && a.1.abs_diff(b.1) <= tol && a.2.abs_diff(b.2) <= tol
}

#[test]
fn an_activity_draws_into_the_window_its_process_owns() {
    let Some((art, _)) = common::guest() else {
        return;
    };
    let system = system_root();
    if let Err(e) = andruna_sysd::framework_files(&art) {
        framework_missing(&format!("the framework is not staged: {e}"));
        return;
    }
    let Some(app) = common::app_exe_quiet() else {
        common::missing("andruna-app.exe");
        return;
    };
    let sm_cfg = match std::env::var_os("ANDRUNA_SERVICEMANAGER") {
        Some(_) => ServiceManagerConfig::locate(app.parent().unwrap()),
        None => ServiceManagerConfig::in_system_root(
            std::env::var_os("ANDRUNA_ELF")
                .map(PathBuf::from)
                .unwrap_or_else(|| app.with_file_name("andruna-elf.exe")),
            &system,
        ),
    };
    let Some(sm_cfg) = sm_cfg.filter(|c| c.elf_runner.is_file()) else {
        framework_missing("servicemanager or andruna-elf is not built");
        return;
    };
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("andruna-sysd-window-app-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("system")).unwrap();
    // The app owns its task window (ADR 0172).
    std::fs::write(
        root.join("system").join("window-settings.txt"),
        "window_owner=app\n",
    )
    .unwrap();
    let _ = andruna_sysd::log::init(&root, "sysd");
    eprintln!("log: {}", root.join("sysd.log").display());
    let layout = Layout::new(root.clone());
    let Some(mut config) = common::host_config(&root, &art, true) else {
        return;
    };
    if let Err(e) = stage_graphics(&system, &config.exe) {
        framework_missing(&e);
        return;
    }
    if let Ok(d) = std::env::var("ANDRUNA_GLES_DEVICE") {
        config.environment.push(format!("ANDRUNA_GLES_DEVICE={d}"));
    }
    if let Ok(p) = std::env::var("ANDRUNA_LOG_PRIORITY") {
        config.environment.push(format!("ANDRUNA_LOG_PRIORITY={p}"));
    }

    let binder = Binder::start(&format!(
        r"\\.\pipe\Andruna.binder.window-app.{}",
        std::process::id()
    ))
    .unwrap();
    let sm = KillOnDrop(
        binder
            .start_servicemanager(&sm_cfg, &root.join("servicemanager-root"))
            .expect("servicemanager starts"),
    );
    let _inputd = InputConfig::beside(&sm_cfg).map(|cfg| {
        InputServices::start(
            &binder,
            &cfg,
            &root.join("inputd-root"),
            &InputSetup::current(),
        )
        .expect("andruna_inputd starts")
    });
    let store = Arc::new(andruna_sysd::open_store(&layout, false).unwrap());
    let supervisor = Arc::new(
        Supervisor::with(
            config,
            layout.clone(),
            Box::new(DatabaseStore::new(
                store.clone(),
                RecordStore::new(layout.clone()),
            )),
            Arc::new(Activity::new(Duration::from_secs(3600))),
        )
        .unwrap(),
    );
    assert_eq!(
        supervisor.windows().window_owner(),
        andruna_sysd::wm::WindowOwner::App,
        "the window settings file did not make the app the window's owner"
    );
    supervisor.enable_framework(FrameworkRuntime::new(
        binder.server().clone(),
        system
            .join("lib64")
            .is_dir()
            .then(|| std::path::absolute(&system).unwrap()),
        vec!["servicemanager.ready=true".into()],
    ));

    let apk = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\tests\window-activity\window.apk");
    let report = store.install(&[apk]).expect("install");
    assert_eq!(report.record.package, PACKAGE);

    let t_start = Instant::now();
    let (pid, _) = supervisor.start(PACKAGE).expect("start");
    let window = supervisor
        .windows()
        .window_of(PACKAGE)
        .expect("a task window for the package");
    let resumed = supervisor
        .wait_resumed(PACKAGE, Duration::from_secs(180))
        .expect("the activity resumed");
    assert_eq!(resumed.pid, pid);
    let server = supervisor.system_server().expect("system server");
    // HWUI draws only once its Choreographer has a display event
    // connection: before the app's own window host served them, the app
    // stopped here ("Initialization of Choreographer failed").
    let drawn = server
        .wait_drawn(PACKAGE, Duration::from_secs(60))
        .expect("the window service saw the window drawn");
    let first = supervisor
        .windows()
        .first_frame(window, Duration::from_secs(60))
        .expect("the app reported its window's first frame");
    println!(
        "window activity (app-owned window): start to onResume {:.1} ms, to drawn {:.1} ms, \
         to first frame {:.1} ms",
        ms(resumed.at.duration_since(t_start)),
        ms(drawn.duration_since(t_start)),
        ms(first.duration_since(t_start))
    );
    // The window is the app process's.
    let hwnd = supervisor
        .windows()
        .native_window(window)
        .expect("the app's window has a handle");
    assert!(win::is_window_of(win::Hwnd(hwnd), pid));

    // The activity's background, once the splash has faded.
    let end = Instant::now() + Duration::from_secs(20);
    let img = loop {
        let img = supervisor.windows().screenshot(window).expect("screenshot");
        let c = rgb(&img, img.width / 20, img.height / 2);
        if near(c, BACKGROUND, 12) {
            break img;
        }
        assert!(
            Instant::now() < end,
            "the activity's background is not shown: {c:?}"
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(img.width > 0 && img.height > 0);

    supervisor.shutdown();
    drop(_inputd);
    drop(sm);
}
