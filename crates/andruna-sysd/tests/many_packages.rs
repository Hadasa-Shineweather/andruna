//! The system server's first start with many packages installed: sysd
//! tells it about every installed package (its `package`,
//! `package-signers` and `installer-source` lines) on its control channel,
//! a pipe whose buffer holds a few KiB. Written before the process that
//! reads them runs, these lines filled the pipe, the write blocked while
//! the supervisor held its start lock, and no app could start (0.1.0-alpha.2
//! with nine packages). Here every test APK of the repository is installed,
//! each with an installer choice, before the first start; then the headless
//! test APK is started and must reach onResume within a bounded time.
//!
//! Needs what tests/headless.rs needs (the ART root, the framework,
//! servicemanager and andruna-app from `cargo xtask fetch-guest` and
//! `cargo xtask stage-dev`); skipped without them unless
//! `ANDRUNA_REQUIRE_GUEST=1` / `ANDRUNA_REQUIRE_FRAMEWORK=1`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use andruna_ipc::proto::INSTALLER_ON;
use andruna_sysd::apps::store::{DatabaseStore, RecordStore};
use andruna_sysd::binder::{Binder, ServiceManagerConfig};
use andruna_sysd::framework;
use andruna_sysd::input::{InputConfig, InputServices, InputSetup};
use andruna_sysd::installer_source::{self, InstallerSources};
use andruna_sysd::supervisor::FrameworkRuntime;
use andruna_sysd::{Activity, Layout, Supervisor};

mod common;

const PACKAGE: &str = "org.andruna.headless";

/// Fewer packages than this would not show the bug reliably: their lines
/// might fit the pipe's buffer.
const MIN_PACKAGES: usize = 30;

/// The default buffer of an anonymous pipe on Windows is 4 KiB; the lines
/// sysd sends about the installed packages must be well above it (a lower
/// bound: the granted permissions are not counted).
const MIN_PACKAGE_BYTES: usize = 6 * 1024;

/// How long the start (the system server's start included) may take.
const START_TIMEOUT: Duration = Duration::from_secs(180);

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

/// Every test APK of the repository (tests/**/*.apk), sorted.
fn test_apks() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "apk") {
                out.push(p);
            }
        }
    }
    let mut v = Vec::new();
    walk(&common::repo().join("tests"), &mut v);
    v.sort();
    v
}

#[test]
fn an_app_starts_with_many_packages_installed() {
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
    // Inside the build tree, never outside the repository.
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("andruna-sysd-many-packages-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let _ = andruna_sysd::log::init(&root, "sysd");
    eprintln!("log: {}", root.join("sysd.log").display());
    let layout = Layout::new(root.clone());
    let Some(config) = common::host_config(&root, &art, true) else {
        return;
    };
    common::stage_graphics(&system, &config.exe);

    let binder = Binder::start(&format!(
        r"\\.\pipe\Andruna.binder.many-packages.{}",
        std::process::id()
    ))
    .unwrap();
    let sm = KillOnDrop(
        binder
            .start_servicemanager(&sm_cfg, &root.join("servicemanager-root"))
            .expect("servicemanager starts"),
    );
    assert!(binder.servicemanager_ready());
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

    // Every test APK that installs on this PC, each with an installer
    // choice, before the system server first starts.
    let sources = InstallerSources::new(&root.join("system"));
    let mut installed = Vec::new();
    let mut bytes = 0;
    for apk in test_apks() {
        let r = match store.install(std::slice::from_ref(&apk)) {
            Ok(r) => r.record,
            Err(e) => {
                eprintln!("not installed: {}: {e}", apk.display());
                continue;
            }
        };
        if installed.contains(&r.package) {
            continue;
        }
        sources.set(&r.package, INSTALLER_ON).unwrap();
        // At least these lines go to the system server for the package
        // (its granted permissions are a subset of `permissions`).
        bytes += framework::package_line(&r.package, r.uid, &[], &[], &[]).len()
            + framework::package_signers_line(&r.package, &r.signing.signers).len()
            + installer_source::installer_source_line(&r.package, INSTALLER_ON).len();
        installed.push(r.package);
    }
    eprintln!(
        "{} packages installed, at least {bytes} bytes of control lines about them",
        installed.len()
    );
    assert!(installed.iter().any(|p| p == PACKAGE), "{installed:?}");
    assert!(installed.len() >= MIN_PACKAGES, "{installed:?}");
    assert!(bytes >= MIN_PACKAGE_BYTES, "{bytes} bytes");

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

    // The start runs on its own thread: when it blocks, the test fails at
    // the timeout instead of hanging.
    let t = Instant::now();
    let (tx, rx) = mpsc::channel();
    let sup = supervisor.clone();
    std::thread::spawn(move || {
        let r = sup
            .start(PACKAGE)
            .map_err(|e| e.message)
            .and_then(|(pid, _)| sup.wait_resumed(PACKAGE, START_TIMEOUT).map(|r| (pid, r)));
        let _ = tx.send(r);
    });
    let (pid, resumed) = match rx.recv_timeout(START_TIMEOUT) {
        Ok(r) => r.expect("the activity resumed"),
        Err(_) => panic!(
            "the start did not return within {START_TIMEOUT:?} with {} packages installed \
             (see {})",
            installed.len(),
            root.join("sysd.log").display()
        ),
    };
    assert_eq!(resumed.pid, pid, "reported by the app's own process");
    assert_eq!(resumed.component, "org.andruna.headless/.MainActivity");
    println!(
        "many packages: {} installed; start to onResume {:.1} ms",
        installed.len(),
        resumed.at.duration_since(t).as_secs_f64() * 1000.0
    );
    supervisor.shutdown();
    drop(_inputd);
    drop(sm);
    let _ = std::fs::remove_dir_all(&root);
}
