//! Broadcasts and alarms through the real guest (ADR 0104, ADR 0105): the
//! test APK (tests/alarm-app) registers a runtime receiver, sends an ordered
//! broadcast with a result receiver and an explicit broadcast to its
//! manifest receiver, checks the exact alarm rules, then sets a 2 s
//! PendingIntent alarm that broadcasts to its receiver and a 2 s listener
//! alarm. The system server's `activity` and `alarm` services deliver them;
//! the app writes each event on standard output, which sysd logs.
//!
//! Needs what crates/andruna-sysd/tests/headless.rs needs (the ART root
//! with the framework and andruna-services.jar, the system root, andruna-app);
//! skipped without them unless `ANDRUNA_REQUIRE_GUEST=1` /
//! `ANDRUNA_REQUIRE_FRAMEWORK=1`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use andruna_sysd::apps::store::{DatabaseStore, RecordStore};
use andruna_sysd::binder::{Binder, ServiceManagerConfig};
use andruna_sysd::input::{InputConfig, InputServices, InputSetup};
use andruna_sysd::supervisor::FrameworkRuntime;
use andruna_sysd::{Activity, Layout, Supervisor};

mod common;

const PACKAGE: &str = "org.andruna.alarm";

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

/// The app's events in sysd's log: "alarm-app: <event> at <ms> ms".
fn events(log: &str) -> Vec<(String, u64)> {
    log.lines()
        .filter_map(|l| {
            let s = l.split("alarm-app: ").nth(1)?;
            let (what, rest) = s.split_once(" at ")?;
            let ms = rest.split(' ').next()?.parse().ok()?;
            Some((what.to_string(), ms))
        })
        .collect()
}

#[test]
fn broadcasts_and_alarms_are_delivered() {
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
        .join(format!("andruna-sysd-alarm-{}", std::process::id()));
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
        r"\\.\pipe\Andruna.binder.alarm.{}",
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

    let apk = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\tests\alarm-app\alarm.apk");
    let report = store.install(&[apk]).expect("install");
    assert_eq!(report.record.package, PACKAGE);

    let t = Instant::now();
    supervisor.start(PACKAGE).expect("start");

    let want = [
        "registered",
        "ordered received",
        "ordered result 7 seven",
        "manifest receiver",
        // Target API 36 without SCHEDULE_EXACT_ALARM or USE_EXACT_ALARM.
        "canScheduleExactAlarms false",
        "exact alarm refused",
        "alarms set",
        "alarm received count=1",
        "listener alarm",
    ];
    let log_file = root.join("sysd.log");
    let mut seen = Vec::new();
    while t.elapsed() < Duration::from_secs(180) {
        let log = std::fs::read_to_string(&log_file).unwrap_or_default();
        seen = events(&log);
        if want.iter().all(|w| seen.iter().any(|(e, _)| e == w)) {
            break;
        }
        assert!(
            !log.contains(&format!("event=app_crashed package={PACKAGE}")),
            "the app crashed:\n{log}"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    let at = |w: &str| {
        seen.iter()
            .find(|(e, _)| e == w)
            .map(|(_, ms)| *ms)
            .unwrap_or_else(|| panic!("no `{w}` within 180 s; seen {seen:?}"))
    };
    for w in want {
        at(w);
    }
    // An app's alarm is due no sooner than AlarmManager's minimum futurity
    // (5 s), not at the 2 s asked for.
    let set = at("alarms set");
    for w in ["alarm received count=1", "listener alarm"] {
        let d = at(w) - set;
        println!("{w}: {d} ms after the alarms were set");
        assert!((4_900..20_000).contains(&d), "{w} after {d} ms");
    }

    supervisor.shutdown();
    drop(_inputd);
    drop(sm);
    let _ = std::fs::remove_dir_all(&root);
}
