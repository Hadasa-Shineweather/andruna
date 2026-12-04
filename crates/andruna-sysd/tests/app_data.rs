//! An app's data from the manager's requests, with the app running on the
//! framework (`tests/headless-activity`): Clear cache leaves the app
//! running, Clear data stops it and empties its data directory (it starts
//! again as after a fresh install), and uninstalling a running app stops it
//! first, as Android does, and forgets its window choices. The requests go
//! through `pkg`, as sysd's pipe server answers ClearPackageData and
//! UninstallPackage.
//!
//! Needs what crates/andruna-sysd/tests/headless.rs needs; skipped without
//! it unless `ANDRUNA_REQUIRE_GUEST=1` / `ANDRUNA_REQUIRE_FRAMEWORK=1`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use andruna_ipc::Response;
use andruna_sysd::apps::store::{DatabaseStore, RecordStore};
use andruna_sysd::binder::{Binder, ServiceManagerConfig};
use andruna_sysd::input::{InputConfig, InputServices, InputSetup};
use andruna_sysd::supervisor::FrameworkRuntime;
use andruna_sysd::{Activity, Context, Layout, Supervisor};

mod common;

const PACKAGE: &str = "org.andruna.headless";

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

fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(d) = std::fs::read_dir(dir) {
        for e in d.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(files_in(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

fn start_and_resume(supervisor: &Arc<Supervisor>) -> u32 {
    let (pid, _) = supervisor.start(PACKAGE).expect("start");
    supervisor
        .wait_resumed(PACKAGE, Duration::from_secs(180))
        .expect("the activity resumed");
    pid
}

#[test]
fn clear_cache_clear_data_and_uninstall_a_running_app() {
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
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("andruna-sysd-app-data-{}", std::process::id()));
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
        r"\\.\pipe\Andruna.binder.app-data.{}",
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
    let apk =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\tests\headless-activity\headless.apk");
    store.install(&[apk]).expect("install");

    let pid = start_and_resume(&supervisor);
    // The running app's data: what the framework made, and a cache file
    // and a file of its own.
    let data = store.data_dir(PACKAGE);
    let app = data.join(r"data\user\0").join(PACKAGE);
    std::fs::create_dir_all(app.join("cache")).unwrap();
    std::fs::write(app.join(r"cache\thumbs.bin"), [5u8; 4000]).unwrap();
    std::fs::create_dir_all(app.join("files")).unwrap();
    std::fs::write(app.join(r"files\note.txt"), b"keep until cleared").unwrap();

    // Clear cache: the app keeps running, its own files stay.
    match andruna_sysd::pkg::clear_data(&ctx, PACKAGE, true) {
        Response::DataCleared { freed_bytes } => assert!(freed_bytes >= 4000, "{freed_bytes}"),
        r => panic!("{r:?}"),
    }
    assert!(!app.join(r"cache\thumbs.bin").exists());
    assert!(app.join(r"files\note.txt").is_file());
    assert_eq!(supervisor.host_pid(PACKAGE), Some(pid));

    // Clear data: the app is stopped, its data directory emptied.
    let t = Instant::now();
    match andruna_sysd::pkg::clear_data(&ctx, PACKAGE, false) {
        Response::DataCleared { freed_bytes } => assert!(freed_bytes > 0),
        r => panic!("{r:?}"),
    }
    println!(
        "clear data of a running app: {:.1} ms",
        t.elapsed().as_secs_f64() * 1e3
    );
    assert_eq!(supervisor.host_pid(PACKAGE), None);
    assert!(data.is_dir());
    assert_eq!(files_in(&data), Vec::<PathBuf>::new());

    // It starts again from nothing, and uninstalling it while it runs
    // stops it first.
    start_and_resume(&supervisor);
    assert!(!app.join(r"files\note.txt").exists());
    // The manager's window choices for it (ADR 0109): uninstalling it with
    // its data forgets them; another app's stay.
    let system = root.join("system");
    std::fs::create_dir_all(system.join("window-sizes")).unwrap();
    std::fs::write(
        system.join("window-settings.txt"),
        format!("remember=yes\napp.{PACKAGE}=large\napp.org.example.other=large\n"),
    )
    .unwrap();
    std::fs::write(
        system.join(format!(r"window-sizes\{PACKAGE}.txt")),
        "left=1\ntop=2\nwidth=300\nheight=400\n",
    )
    .unwrap();
    let t = Instant::now();
    assert_eq!(
        andruna_sysd::pkg::uninstall(&ctx, PACKAGE, false),
        Response::Uninstalled
    );
    println!(
        "uninstall of a running app: {:.1} ms",
        t.elapsed().as_secs_f64() * 1e3
    );
    assert_eq!(supervisor.host_pid(PACKAGE), None);
    assert!(store.get(PACKAGE).is_none());
    assert_eq!(
        std::fs::read_to_string(system.join("window-settings.txt")).unwrap(),
        "remember=yes\napp.org.example.other=large\n"
    );
    assert!(!system.join(format!(r"window-sizes\{PACKAGE}.txt")).exists());

    supervisor.shutdown();
    drop(_inputd);
    drop(sm);
}
