//! The "installed from Google Play" setting in a real app process (ADR
//! 0174): `tests/installer-app` asks `getInstallerPackageName` and
//! `getInstallSourceInfo` about itself and reports the answers. With the
//! setting off it has no installer and `PACKAGE_SOURCE_UNSPECIFIED`; after
//! the setting is turned on through sysd (as the manager's
//! SetInstallerSource), the running system server answers
//! `com.android.vending` as the installing and initiating package, no
//! initiating signing info, no originating package, no update owner and
//! `PACKAGE_SOURCE_STORE`; turned off again, the first answers return.
//!
//! Needs what crates/andruna-sysd/tests/headless.rs needs and
//! `tests/installer-app/installer.apk` (`python
//! tests/installer-app/build.py`); skipped without them unless
//! `ANDRUNA_REQUIRE_GUEST=1` / `ANDRUNA_REQUIRE_FRAMEWORK=1`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use andruna_ipc::Response;
use andruna_ipc::proto::{INSTALLER_DEFAULT, INSTALLER_ON};
use andruna_sysd::apps::store::{DatabaseStore, RecordStore};
use andruna_sysd::binder::{Binder, ServiceManagerConfig};
use andruna_sysd::input::{InputConfig, InputServices, InputSetup};
use andruna_sysd::supervisor::FrameworkRuntime;
use andruna_sysd::{Activity, Context, Layout, Supervisor};

mod common;

const PACKAGE: &str = "org.andruna.installer";

/// `PackageInstaller.PACKAGE_SOURCE_UNSPECIFIED` and `PACKAGE_SOURCE_STORE`.
const FROM_A_FILE: &str = "name=null installing=null initiating=null initiating-signing=null \
                           originating=null update-owner=null source=0";
const FROM_PLAY: &str = "name=com.android.vending installing=com.android.vending \
                         initiating=com.android.vending initiating-signing=null \
                         originating=null update-owner=null source=2";

fn framework_missing(what: &str) {
    if std::env::var_os("ANDRUNA_REQUIRE_FRAMEWORK").is_some() {
        panic!("{what}");
    }
    eprintln!("skipped: {what}");
}

struct KillOnDrop(std::process::Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The app's "installer: " reports in sysd's log.
fn reports(log: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let pkg = format!("package={PACKAGE} ");
    text.lines()
        .filter(|l| l.contains("event=app_output") && l.contains(&pkg))
        .filter_map(|l| {
            let i = l.find("): installer: ")? + "): installer: ".len();
            let v = &l[i..];
            Some(v.strip_suffix('"').unwrap_or(v).to_string())
        })
        .collect()
}

/// Starts the app in a new process and returns what it reported about its
/// installer. The activity finishes but its process stays, so a process
/// left from the previous run is stopped first.
fn run(supervisor: &Arc<Supervisor>, log: &Path) -> String {
    let before = reports(log).len();
    if supervisor.host_pid(PACKAGE).is_some() {
        supervisor.stop(PACKAGE).expect("stop");
        let t = Instant::now();
        while supervisor.host_pid(PACKAGE).is_some() {
            assert!(
                t.elapsed() < Duration::from_secs(10),
                "{PACKAGE} did not stop"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    supervisor.start(PACKAGE).expect("start");
    let end = Instant::now() + Duration::from_secs(180);
    loop {
        let r: Vec<String> = reports(log).into_iter().skip(before).collect();
        if let Some(f) = r.iter().find(|l| l.starts_with("failed")) {
            panic!("{f} (reports: {r:?})");
        }
        if r.iter().any(|l| l == "ready") {
            return r
                .into_iter()
                .find(|l| l.starts_with("name="))
                .expect("no answers reported");
        }
        assert!(Instant::now() < end, "the app did not finish: {r:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn the_app_sees_google_play_as_its_installer_when_the_setting_is_on() {
    let apk = common::repo().join(r"tests\installer-app\installer.apk");
    if !apk.is_file() {
        framework_missing("tests/installer-app/installer.apk is not built");
        return;
    }
    let Some((art, _)) = common::guest() else {
        return;
    };
    let system = std::env::var_os("ANDRUNA_SYSTEM_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| common::repo().join(r"out\guest\x64\system-root"));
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
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "andruna-sysd-installer-source-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let _ = andruna_sysd::log::init(&root, "sysd");
    let log = root.join("sysd.log");
    eprintln!("log: {}", log.display());
    let layout = Layout::new(root.clone());
    let Some(config) = common::host_config(&root, &art, true) else {
        return;
    };
    common::stage_graphics(&system, &config.exe);
    let binder = Binder::start(&format!(
        r"\\.\pipe\Andruna.binder.installer-source.{}",
        std::process::id()
    ))
    .unwrap();
    let _sm = KillOnDrop(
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
    let activity = Arc::new(Activity::new(Duration::from_secs(3600)));
    let supervisor = Arc::new(
        Supervisor::with(
            config,
            layout.clone(),
            Box::new(DatabaseStore::new(
                store.clone(),
                RecordStore::new(layout.clone()),
            )),
            activity.clone(),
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
    let ctx = Context {
        layout: layout.clone(),
        activity,
        supervisor: supervisor.clone(),
        store: store.clone(),
        started: Instant::now(),
        test_dialogs: false,
        test_automation: false,
        installs: Default::default(),
    };
    store.install(&[apk]).expect("install");

    // Installed from a file: no installer, as before.
    let off = run(&supervisor, &log);
    println!("setting off: {off}");
    assert_eq!(off, FROM_A_FILE);

    // Turned on through sysd while the system server runs.
    let set = |choice: u8| {
        let r = andruna_sysd::installer_source::handle(&ctx, PACKAGE, Some(choice));
        assert!(
            matches!(r, Response::InstallerSource { choice: c, .. } if c == choice),
            "{r:?}"
        );
    };
    set(INSTALLER_ON);
    let on = run(&supervisor, &log);
    println!("setting on: {on}");
    assert_eq!(on, FROM_PLAY);

    // Off again (no choice, and the curated list is empty).
    set(INSTALLER_DEFAULT);
    let again = run(&supervisor, &log);
    println!("setting off again: {again}");
    assert_eq!(again, FROM_A_FILE);
}
