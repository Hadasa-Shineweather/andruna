//! Phase 5: app native libraries (ADR 0112, ADR 0113).
//!
//! `tests/native-app` builds two APKs with the same code: `native.apk`
//! (native libraries extracted at install) and `native-mapped.apk`
//! (`extractNativeLibs="false"`: the linker maps them from
//! `base.apk!/lib/x86_64`). Each is installed through sysd's store and
//! started; its MainActivity loads libnativetest.so with
//! System.loadLibrary through the class loader's linker namespace, which
//! needs libnativedep.so from the app and liblog.so from the system, and
//! reports JNI_OnLoad, RegisterNatives, a native method found by name, the
//! library's path, a public system library (opened) and a private one
//! (refused) from the library's namespace, and a missing library. Then the
//! NativeActivity (libnativeactivity.so) reads an asset, gets its window
//! (ANativeWindow), draws it with EGL and GLES 2 and attaches its input
//! queue to the main thread's looper. The test checks the events in sysd's
//! log and the window's color in a screenshot.
//!
//! Needs what crates/andruna-sysd/tests/window_activity.rs needs; skipped
//! without it unless `ANDRUNA_REQUIRE_FRAMEWORK=1`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use andruna_compositor::sys::{inject, win};
use andruna_sysd::apps::store::{DatabaseStore, RecordStore};
use andruna_sysd::binder::{Binder, ServiceManagerConfig};
use andruna_sysd::input::{InputConfig, InputServices, InputSetup};
use andruna_sysd::supervisor::FrameworkRuntime;
use andruna_sysd::{Activity, Layout, Supervisor};

mod common;

/// jni/nativeactivity.c's clear color (0.75, 0.25, 0.5).
const COLOR: (u8, u8, u8) = (191, 64, 128);

fn framework_missing(what: &str) {
    if std::env::var_os("ANDRUNA_REQUIRE_FRAMEWORK").is_some() {
        panic!("{what}");
    }
    eprintln!("skipped: {what}");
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

/// The events of `package` in sysd's log ("native-app: ..." and
/// "native-activity: ..."), in order.
fn events(log: &str, package: &str) -> Vec<String> {
    let tag = format!(" package={package} ");
    log.lines()
        .filter(|l| l.contains(&tag))
        .filter_map(|l| {
            let i = l
                .find("native-app: ")
                .or_else(|| l.find("native-activity: "))?;
            let e = &l[i..];
            // A logfmt line quotes the message: drop the closing quote.
            Some(e.trim_end().trim_end_matches('"').to_string())
        })
        .collect()
}

fn near(a: (u8, u8, u8), b: (u8, u8, u8), tol: u8) -> bool {
    a.0.abs_diff(b.0) <= tol && a.1.abs_diff(b.1) <= tol && a.2.abs_diff(b.2) <= tol
}

struct Case {
    apk: &'static str,
    package: &'static str,
    /// What the library's path ends with.
    path: &'static str,
    extracted: bool,
    /// The installed ABI and its directory under lib/.
    abi: &'static str,
    isa: &'static str,
}

#[test]
fn native_libraries_jni_and_native_activity() {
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
    let cases = [
        Case {
            apk: "native.apk",
            package: "org.andruna.nativeapp",
            path: "/data/app/org.andruna.nativeapp/lib/x86_64/libnativetest.so",
            extracted: true,
            abi: "x86_64",
            isa: "x86_64",
        },
        Case {
            apk: "native-mapped.apk",
            package: "org.andruna.nativeapp.mapped",
            path: "/data/app/org.andruna.nativeapp.mapped/base.apk!/lib/x86_64/libnativetest.so",
            extracted: false,
            abi: "x86_64",
            isa: "x86_64",
        },
    ];
    // On x64 also the app with arm64 libraries only (lib/arm64-v8a): they
    // run through the arm64 translator (andruna-xlate, ADR 0118).
    let arm64 = Case {
        apk: "native-arm64.apk",
        package: "org.andruna.nativeapp.arm64",
        path: "/data/app/org.andruna.nativeapp.arm64/lib/arm64/libnativetest.so",
        extracted: true,
        abi: "arm64-v8a",
        isa: "arm64",
    };
    let cases: Vec<&Case> = cases
        .iter()
        .chain(cfg!(target_arch = "x86_64").then_some(&arm64))
        .filter(|c| std::env::var("ANDRUNA_NATIVE_APP_ONLY").map_or(true, |only| only == c.apk))
        .collect();
    // One log for the process (the logger is set up once); each case has
    // a root of its own and reads its package's lines.
    let logs = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("andruna-sysd-native-log-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&logs);
    std::fs::create_dir_all(&logs).unwrap();
    let _ = andruna_sysd::log::init(&logs, "sysd");
    let log_file = logs.join("sysd.log");
    eprintln!("log: {}", log_file.display());
    for case in cases {
        run_case(case, &art, &system, &sm_cfg, &log_file);
    }
    let _ = std::fs::remove_dir_all(&logs);
}

fn run_case(
    case: &Case,
    art: &Path,
    system: &Path,
    sm_cfg: &ServiceManagerConfig,
    log_file: &Path,
) {
    // Inside the build tree, never outside the repository.
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "andruna-sysd-native-{}-{}",
        case.package,
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let layout = Layout::new(root.clone());
    let Some(config) = common::host_config(&root, art, true) else {
        return;
    };
    common::stage_graphics(system, &config.exe);

    let binder = Binder::start(&format!(
        r"\\.\pipe\Andruna.binder.native.{}.{}",
        case.package,
        std::process::id()
    ))
    .unwrap();
    let sm = KillOnDrop(
        binder
            .start_servicemanager(sm_cfg, &root.join("servicemanager-root"))
            .expect("servicemanager starts"),
    );
    let _inputd = InputConfig::beside(sm_cfg).map(|cfg| {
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
    supervisor.enable_framework(FrameworkRuntime::new(
        binder.server().clone(),
        system
            .join("lib64")
            .is_dir()
            .then(|| std::path::absolute(system).unwrap()),
        vec!["servicemanager.ready=true".into()],
    ));

    let apk = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(r"..\..\tests\native-app")
        .join(case.apk);
    let t_install = Instant::now();
    let report = store.install(&[apk]).expect("install");
    println!(
        "{}: installed in {:.0} ms",
        case.apk,
        t_install.elapsed().as_secs_f64() * 1000.0
    );
    assert_eq!(report.record.package, case.package);
    assert_eq!(report.record.abi.as_deref(), Some(case.abi));
    let lib = store
        .app_dir(case.package)
        .join("lib")
        .join(case.isa)
        .join("libnativetest.so");
    assert_eq!(
        lib.is_file(),
        case.extracted,
        "{} extracted: {}",
        lib.display(),
        lib.is_file()
    );

    let t = Instant::now();
    supervisor.start(case.package).expect("start");
    let want_exact = [
        "native-app: JNI_OnLoad",
        "native-app: loaded",
        "native-app: onload 1",
        "native-app: add 5",
        "native-app: dep 4242",
        "native-app: public ok",
        "native-app: absent refused",
        "native-app: onload again 1",
        "native-app: power interactive true partial supported true proximity supported false",
        "native-app: wake lock held true",
        "native-app: wake lock released",
        "native-app: wifi lock held true",
        "native-app: wifi lock released true",
        // A crash reporter's SIGSEGV handler (sigaction from the app's
        // library) comes after ART's fault handler: the implicit null
        // check stays a NullPointerException.
        "native-app: segv handler installed 0",
        "native-app: null check threw NullPointerException",
        "native-app: checks done",
        "native-activity: asset hello from the assets (22 bytes)",
        "native-activity: onStart",
        "native-activity: onResume",
        "native-activity: input queue created",
    ];
    let want_prefix = [
        format!("native-app: path {}", case.path),
        format!("native-app: extract {}", case.extracted),
        "native-app: private refused: ".to_string(),
        "native-activity: onCreate sdk ".to_string(),
        "native-activity: window created ".to_string(),
        "native-activity: drawn ".to_string(),
        "native-app: bluetooth default adapter ".to_string(),
    ];
    let mut seen = Vec::new();
    let mut done = false;
    while t.elapsed() < Duration::from_secs(180) {
        let log = std::fs::read_to_string(log_file).unwrap_or_default();
        seen = events(&log, case.package);
        done = want_exact.iter().all(|w| seen.iter().any(|e| e == w))
            && want_prefix
                .iter()
                .all(|w| seen.iter().any(|e| e.starts_with(w.as_str())));
        if done {
            break;
        }
        assert!(
            !log.contains(&format!("event=app_crashed package={}", case.package)),
            "the app crashed; events {seen:#?}"
        );
        // A failed load ends the wait once the NativeActivity (started
        // anyway) had its time.
        if seen
            .iter()
            .any(|e| e.starts_with("native-app: load failed"))
            && t.elapsed() > Duration::from_secs(45)
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    for e in &seen {
        println!("  {e}");
    }
    // Bluetooth follows this PC's radio (ADR 0131 without one, 0135 with
    // one).
    if let Some(bt) = seen
        .iter()
        .find(|e| e.starts_with("native-app: bluetooth default adapter "))
    {
        match andruna_bluetooth::adapter().ok().flatten() {
            None => assert_eq!(
                bt,
                "native-app: bluetooth default adapter null manager true adapter null feature false le false"
            ),
            Some(a) => {
                assert!(!bt.contains("adapter null"), "{bt}");
                assert!(
                    bt.ends_with(&format!(" feature {} le {}", a.classic, a.low_energy)),
                    "{bt}"
                );
            }
        }
    }
    println!(
        "{}: start to all events {:.0} ms",
        case.apk,
        t.elapsed().as_secs_f64() * 1000.0
    );
    // The NativeActivity's part first (it does not depend on the JNI
    // library), then its window and input; the JNI part at the end.
    let activity_done = want_exact
        .iter()
        .filter(|w| w.starts_with("native-activity"))
        .all(|w| seen.iter().any(|e| e == w))
        && want_prefix
            .iter()
            .filter(|w| w.starts_with("native-activity"))
            .all(|w| seen.iter().any(|e| e.starts_with(w.as_str())));
    assert!(
        activity_done,
        "{}: missing NativeActivity events; seen {seen:#?}",
        case.apk
    );

    // The NativeActivity's window shows its clear color.
    let window = supervisor
        .windows()
        .window_of(case.package)
        .expect("a task window for the package");
    let end = Instant::now() + Duration::from_secs(20);
    let (c, img) = loop {
        let img = supervisor.windows().screenshot(window).expect("screenshot");
        let i = (((img.height / 2) * img.width + img.width / 2) * 4) as usize;
        let c = (img.bgra[i + 2], img.bgra[i + 1], img.bgra[i]);
        if near(c, COLOR, 12) || Instant::now() > end {
            break (c, img);
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(
        near(c, COLOR, 12),
        "window center is {c:?} ({}x{}), want {COLOR:?}",
        img.width,
        img.height
    );

    // A key reaches the native code through the AInputQueue on the main
    // thread's looper: the window gets the focus (WM_SETFOCUS, as Windows
    // sends a window that gains the keyboard focus), then 'A' (scan code
    // 0x1E) arrives as AKEYCODE_A (29).
    const WM_SETFOCUS: u32 = 0x0007;
    const WM_KEYDOWN: u32 = 0x100;
    const WM_KEYUP: u32 = 0x101;
    let hwnd = win::Hwnd(supervisor.windows().native_window(window).expect("hwnd"));
    let focused = || {
        events(
            &std::fs::read_to_string(log_file).unwrap_or_default(),
            case.package,
        )
        .iter()
        .any(|e| e == "native-activity: focus 1")
    };
    let end = Instant::now() + Duration::from_secs(20);
    while !focused() && Instant::now() < end {
        inject::post(hwnd, WM_SETFOCUS, 0, 0).unwrap();
        std::thread::sleep(Duration::from_millis(500));
    }
    assert!(focused(), "the NativeActivity's window gets the focus");
    let t_key = Instant::now();
    inject::post(hwnd, WM_KEYDOWN, 0x41, inject::key_lparam(0x1E, true)).unwrap();
    inject::post(hwnd, WM_KEYUP, 0x41, inject::key_lparam(0x1E, false)).unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    let key_seen = loop {
        let seen = events(
            &std::fs::read_to_string(log_file).unwrap_or_default(),
            case.package,
        );
        if seen.iter().any(|e| e == "native-activity: key 29 down (1)") {
            break true;
        }
        if Instant::now() > end {
            break false;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(key_seen, "the key reached the native input queue");
    println!(
        "{}: key to native code in {:.0} ms",
        case.apk,
        t_key.elapsed().as_secs_f64() * 1000.0
    );

    // The JNI library's part.
    assert!(done, "{}: missing events; seen {seen:#?}", case.apk);
    // The wifi service answers with the PC's adapter (ADR 0124): enabled
    // (3) with its address when connected, unknown (4) when present but not
    // connected, disabled (1) without one.
    let wifi = andruna_sysd::wifi::state();
    let want_wifi = format!(
        "native-app: wifi state {} ip {}",
        match wifi.link {
            andruna_sysd::wifi::Link::Connected => 3,
            andruna_sysd::wifi::Link::Disconnected => 4,
            andruna_sysd::wifi::Link::Absent => 1,
        },
        wifi.ipv4.map_or("0.0.0.0".to_string(), |a| a.to_string())
    );
    assert!(
        seen.contains(&want_wifi),
        "{}: no `{want_wifi}`; seen {seen:#?}",
        case.apk
    );
    // The app's partial wake lock kept the PC awake while it was held
    // (ADR 0123): sysd set the execution state, then cleared it.
    let log = std::fs::read_to_string(log_file).unwrap_or_default();
    let awake: Vec<&str> = log
        .lines()
        .filter(|l| l.contains("event=power_awake"))
        .collect();
    assert!(
        awake.iter().any(|l| l.contains("wake=system"))
            && awake.iter().any(|l| l.contains("wake=none")),
        "power_awake events: {awake:#?}"
    );
    // The private library's error names it.
    let private = seen
        .iter()
        .find(|e| e.starts_with("native-app: private refused: "))
        .unwrap();
    assert!(private.contains("libart.so"), "{private}");

    supervisor.shutdown();
    drop(_inputd);
    drop(sm);
    let _ = std::fs::remove_dir_all(&root);
}
