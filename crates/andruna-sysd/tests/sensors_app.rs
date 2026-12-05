//! The PC's sensors through the real guest (ADR 0167): the test APK
//! (tests/sensors-app) lists SensorManager's sensors, which must be the
//! sensors Windows reports on this PC (andruna-sensors' list, the same call
//! sysd makes) and nothing else, then listens to the first one for 3 s.
//! A continuous sensor (the accelerometer) must deliver events whose
//! timestamps are on `elapsedRealtimeNanos`' clock. On a PC without sensors
//! the list is empty.
//!
//! Needs what crates/andruna-sysd/tests/audio_app.rs needs; skipped without
//! it unless `ANDRUNA_REQUIRE_GUEST=1` / `ANDRUNA_REQUIRE_FRAMEWORK=1`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use andruna_sysd::apps::store::{DatabaseStore, RecordStore};
use andruna_sysd::binder::{Binder, ServiceManagerConfig};
use andruna_sysd::supervisor::FrameworkRuntime;
use andruna_sysd::{Activity, Layout, Supervisor};

mod common;

const PACKAGE: &str = "org.andruna.sensors";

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

/// The app's events in sysd's log: "sensors-app: <event> at <ms> ms".
fn events(log: &str) -> Vec<String> {
    log.lines()
        .filter_map(|l| {
            let s = l.split("sensors-app: ").nth(1)?;
            Some(s.split(" at ").next()?.to_string())
        })
        .collect()
}

fn find<'a>(seen: &'a [String], prefix: &str) -> &'a str {
    seen.iter()
        .find(|e| e.starts_with(prefix))
        .unwrap_or_else(|| panic!("no `{prefix}`; seen {seen:?}"))
}

#[test]
fn the_app_sees_the_pcs_sensors_and_nothing_else() {
    let Some((art, _)) = common::guest() else {
        return;
    };
    let system: PathBuf = std::env::var_os("ANDRUNA_SYSTEM_ROOT")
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
    let Some(sm_cfg) = ServiceManagerConfig::in_system_root(
        std::env::var_os("ANDRUNA_ELF")
            .map(PathBuf::from)
            .unwrap_or_else(|| app.with_file_name("andruna-elf.exe")),
        &system,
    )
    .filter(|c| c.elf_runner.is_file()) else {
        framework_missing("servicemanager or andruna-elf is not built");
        return;
    };
    // What this PC has, through the call sysd makes.
    let present: Vec<i32> = andruna_sensors::host::present()
        .iter()
        .map(|p| p.info.kind)
        .collect();
    println!("this PC: sensor types {present:?}");

    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("andruna-sysd-sensors-{}", std::process::id()));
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
        r"\\.\pipe\Andruna.binder.sensors.{}",
        std::process::id()
    ))
    .unwrap();
    let _sm = KillOnDrop(
        binder
            .start_servicemanager(&sm_cfg, &root.join("servicemanager-root"))
            .expect("servicemanager starts"),
    );
    assert!(binder.servicemanager_ready());
    let store = Arc::new(andruna_sysd::open_store(&layout, false).unwrap());
    let sup = Arc::new(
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
    sup.enable_framework(FrameworkRuntime::new(
        binder.server().clone(),
        system
            .join("lib64")
            .is_dir()
            .then(|| std::path::absolute(&system).unwrap()),
        vec!["servicemanager.ready=true".into()],
    ));
    let apk = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\tests\sensors-app\sensors.apk");
    let report = store.install(&[apk]).expect("install");
    assert_eq!(report.record.package, PACKAGE);
    let log_file = root.join("sysd.log");

    let (pid, _) = sup.start(PACKAGE).expect("start");
    let t = Instant::now();
    let mut seen = Vec::new();
    while t.elapsed() < Duration::from_secs(150) {
        std::thread::sleep(Duration::from_millis(200));
        let log = std::fs::read_to_string(&log_file).unwrap_or_default();
        assert!(
            !log.contains(&format!("event=app_crashed package={PACKAGE}")),
            "the app crashed:\n{log}"
        );
        seen = events(&log);
        if seen.iter().any(|e| e == "done") {
            break;
        }
    }
    for e in &seen {
        println!("  {e}");
    }
    assert!(seen.iter().any(|e| e == "done"), "no `done`; seen {seen:?}");
    sup.stop(PACKAGE).expect("stop");
    assert!(
        sup.wait_exit(PACKAGE, pid, Duration::from_secs(30))
            .is_some(),
        "the app did not end"
    );

    // The list is this PC's sensors, nothing invented.
    let mut want = present.clone();
    want.sort_unstable();
    let want = if want.is_empty() {
        "none".to_string()
    } else {
        want.iter()
            .map(|t| t.to_string())
            .collect::<Vec<_>>()
            .join(",")
    };
    assert_eq!(find(&seen, "list "), format!("list {want}"));
    let gyro = present.contains(&andruna_sensors::event::TYPE_GYROSCOPE);
    assert_eq!(find(&seen, "gyroscope "), format!("gyroscope {gyro}"));
    let Some(&first) = present.first() else {
        return;
    };
    assert_eq!(
        find(&seen, "register "),
        format!("register type={first} ok=true")
    );
    if first == andruna_sensors::event::TYPE_ACCELEROMETER {
        // A continuous sensor at SENSOR_DELAY_GAME (20 ms) for 3 s.
        let ev = find(&seen, "events ");
        let count: i64 = ev
            .split(' ')
            .find_map(|w| w.strip_prefix("count="))
            .and_then(|v| v.parse().ok())
            .unwrap_or_else(|| panic!("no count in `{ev}`"));
        assert!(count >= 10, "too few accelerometer events: {ev}");
        assert!(ev.ends_with("clock=true"), "{ev}");
    }
}
