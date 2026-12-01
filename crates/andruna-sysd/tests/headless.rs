//! Phase 2 exit: a test APK is installed through sysd's package store and
//! started through the supervisor; the system server binds it and launches
//! its activity, which reaches onResume headless (ADR 0051,
//! docs/plan/phase2/headless-activity.md).
//!
//! Needs, besides the ART root and andruna-app (tests/common):
//!
//! - the framework in the ART root (ADR 0024: `bin/andruna_app_process`,
//!   `lib64/libandroid_runtime.so` with the Binder JNI, the framework jars
//!   and `framework-res.apk` in `framework/`) and the system server's
//!   `framework/andruna-services.jar` (java/services/build.py);
//! - the system root with libbinder (`ANDRUNA_SYSTEM_ROOT`, default
//!   `out/guest/x64/system-root`, its `lib64`), when the ART root does not
//!   have it;
//! - servicemanager: `ANDRUNA_SERVICEMANAGER` (its ELF file) and
//!   `ANDRUNA_LIB_PATH`, else the system root's; andruna-elf (`ANDRUNA_ELF`,
//!   else beside andruna-app).
//!
//! Without the ART root or andruna-app the test is skipped unless
//! `ANDRUNA_REQUIRE_GUEST=1`; without the framework or servicemanager it is
//! skipped unless `ANDRUNA_REQUIRE_FRAMEWORK=1`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use andruna_sysd::apps::store::{DatabaseStore, RecordStore};
use andruna_sysd::binder::{Binder, ServiceManagerConfig};
use andruna_sysd::input::{InputConfig, InputServices, InputSetup};
use andruna_sysd::supervisor::FrameworkRuntime;
use andruna_sysd::{Activity, Layout, Supervisor};

mod common;

const PACKAGE: &str = "org.andruna.headless";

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

/// servicemanager ends with the test, also when an assertion fails.
struct KillOnDrop(std::process::Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The graphics libraries where the installed runtime has them (ADR 0076):
/// libhwui.so and the libraries it links in the system root's `lib64`, from
/// the hwui stage's output (`out/guest/x64/hwui/out`, `cargo xtask
/// fetch-guest --stage hwui`) when the system root does not have them, and
/// andruna-gles' guest libraries in `gles` beside andruna-app
/// (`ANDRUNA_GLES_GUEST`, default `out/gles/x64/guest`). Without them the
/// framework processes run without the android.graphics natives.
fn stage_graphics(system: &Path, app_exe: &Path) {
    let hwui = common::repo().join(r"out\guest\x64\hwui\out");
    let lib = system.join("lib64");
    if hwui.join("libhwui.so").is_file() && lib.is_dir() {
        for f in [
            "libhwui.so",
            "libandruna_overlay.so",
            "libgui.so",
            "libui.so",
            "libnativewindow.so",
            "libnativedisplay.so",
        ] {
            std::fs::copy(hwui.join(f), lib.join(f)).unwrap();
        }
        // Andruna's view natives and libandroid (ADR 0085), in hwui
        // outputs that have them.
        for f in ["libandruna_view.so", "libandroid.so"] {
            if hwui.join(f).is_file() {
                std::fs::copy(hwui.join(f), lib.join(f)).unwrap();
            }
        }
    }
    let gles = std::env::var_os("ANDRUNA_GLES_GUEST")
        .map(PathBuf::from)
        .unwrap_or_else(|| common::repo().join(r"out\gles\x64\guest"));
    if gles.join("libEGL.so").is_file() {
        let dst = app_exe.with_file_name("gles");
        std::fs::create_dir_all(&dst).unwrap();
        for e in std::fs::read_dir(&gles).unwrap().flatten() {
            if e.path().extension().is_some_and(|x| x == "so") {
                std::fs::copy(e.path(), dst.join(e.file_name())).unwrap();
            }
        }
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

#[test]
fn test_apk_activity_reaches_on_resume() {
    let Some((art, _)) = common::guest() else {
        return;
    };
    let system = system_root();
    if let Err(e) = andruna_sysd::framework_files(&art) {
        framework_missing(&format!("the framework is not staged: {e}"));
        return;
    }
    // servicemanager as sysd finds it: ANDRUNA_SERVICEMANAGER, else the
    // system root; andruna-elf from ANDRUNA_ELF, else beside andruna-app.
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
    // Inside the build tree, never outside the repository.
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("andruna-sysd-headless-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    // sysd's log (the hosts' output among it) stays in the root when the
    // test fails.
    let _ = andruna_sysd::log::init(&root, "sysd");
    eprintln!("log: {}", root.join("sysd.log").display());
    let layout = Layout::new(root.clone());
    let Some(config) = common::host_config(&root, &art, true) else {
        return;
    };
    stage_graphics(&system, &config.exe);

    // Binder and servicemanager, as sysd starts them.
    let binder = Binder::start(&format!(
        r"\\.\pipe\Andruna.binder.headless.{}",
        std::process::id()
    ))
    .unwrap();
    let sm = KillOnDrop(
        binder
            .start_servicemanager(&sm_cfg, &root.join("servicemanager-root"))
            .expect("servicemanager starts"),
    );
    assert!(binder.servicemanager_ready());
    // andruna_inputd (input, input_method; ADR 0054) as sysd starts it,
    // when the system root has it.
    let _inputd = match InputConfig::beside(&sm_cfg) {
        Some(cfg) => {
            let t = Instant::now();
            let s = InputServices::start(
                &binder,
                &cfg,
                &root.join("inputd-root"),
                &InputSetup::current(),
            )
            .expect("andruna_inputd starts");
            eprintln!("andruna_inputd: {:.1} ms", ms(t.elapsed()));
            Some(s)
        }
        None => {
            eprintln!("no andruna_inputd: the system server provides input_method");
            None
        }
    };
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
            .then(|| std::path::absolute(&system).unwrap()),
        vec!["servicemanager.ready=true".into()],
    ));

    // Install: parse, verify, dex2oat (when andruna-app is beside the store).
    let apk =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\tests\headless-activity\headless.apk");
    let t_install = Instant::now();
    let report = store.install(&[apk]).expect("install");
    let install = t_install.elapsed();
    assert_eq!(report.record.package, PACKAGE);

    // Start: the system server first (once), then the app.
    let t_start = Instant::now();
    let (pid, again) = supervisor.start(PACKAGE).expect("start");
    let started = t_start.elapsed();
    assert!(!again);
    let resumed = supervisor
        .wait_resumed(PACKAGE, Duration::from_secs(180))
        .expect("the activity resumed");
    let to_resume = resumed.at.duration_since(t_start);
    assert_eq!(resumed.pid, pid, "reported by the app's own process");
    assert_eq!(resumed.component, "org.andruna.headless/.MainActivity");

    // A second start of the same activity: the system server already runs.
    supervisor.stop(PACKAGE).unwrap();
    let t = Instant::now();
    while supervisor.host_pid(PACKAGE).is_some() {
        assert!(
            t.elapsed() < Duration::from_secs(10),
            "the app did not stop"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let t2 = Instant::now();
    supervisor.start(PACKAGE).expect("second start");
    let resumed2 = supervisor
        .wait_resumed(PACKAGE, Duration::from_secs(180))
        .expect("resumed again");
    let warm = resumed2.at.duration_since(t2);

    println!(
        "headless activity: install {:.1} ms (compile: {:?}); start with the system server: \
         start {:.1} ms, start to onResume {:.1} ms; second start to onResume {:.1} ms",
        ms(install),
        report.compile,
        ms(started),
        ms(to_resume),
        ms(warm)
    );
    supervisor.shutdown();
    drop(_inputd);
    drop(sm);
    let _ = std::fs::remove_dir_all(&root);
}

/// The test APK installs through sysd's store without the framework (parse,
/// signature, records; dex2oat is reported as unavailable without
/// andruna-app beside the store).
#[test]
fn test_apk_installs() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "andruna-sysd-headless-install-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let layout = Layout::new(root.clone());
    let store = andruna_sysd::open_store(&layout, false).unwrap();
    let apk =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\tests\headless-activity\headless.apk");
    let t = Instant::now();
    let report = store.install(&[apk]).expect("install");
    println!("install without dex2oat: {:.1} ms", ms(t.elapsed()));
    let r = &report.record;
    assert_eq!(r.package, PACKAGE);
    assert!(r.uid >= 10_000);
    assert!(r.has_code);
    assert_eq!(r.target_sdk, 36);
    assert_eq!(
        r.launchers
            .iter()
            .map(|l| l.activity.as_str())
            .collect::<Vec<_>>(),
        ["org.andruna.headless.MainActivity"]
    );
    let base = store.app_dir(PACKAGE).join("base.apk");
    assert!(base.is_file());
    // dex2oat of the installed APK, as the install does with andruna-app
    // beside sysd (against the boot image of the ART root).
    let art = std::env::var_os("ANDRUNA_ART_ROOT").map(PathBuf::from);
    if let (Some(exe), Some(art)) = (common::app_exe_quiet(), art) {
        let c = andruna_pkg::compile::Compiler {
            app_exe: Some(exe),
            art_root: Some(art),
            scratch: root.join("dex2oat"),
            timeout: Duration::from_secs(300),
        };
        let t = Instant::now();
        let outcome = c.compile(&base);
        println!(
            "dex2oat of the test APK: {:.1} ms, {outcome:?}",
            ms(t.elapsed())
        );
    }
    drop(store);
    let _ = std::fs::remove_dir_all(&root);
}
