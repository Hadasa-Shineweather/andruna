//! An app posts a notification through the real guest (ADR 0096): the
//! test APK (tests/notification-app) creates a channel and posts a
//! notification with a PNG icon and a content intent; the system server's
//! `notification` service writes it on the control channel and sysd
//! publishes NotificationPosted with the notification's fields.
//!
//! Needs what crates/andruna-sysd/tests/headless.rs needs (the ART root
//! with the framework and andruna-services.jar, the system root, andruna-app);
//! skipped without them unless `ANDRUNA_REQUIRE_GUEST=1` /
//! `ANDRUNA_REQUIRE_FRAMEWORK=1`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use andruna_ipc::{EventKind, Notification, Response};
use andruna_sysd::apps::store::{DatabaseStore, RecordStore};
use andruna_sysd::binder::{Binder, ServiceManagerConfig};
use andruna_sysd::input::{InputConfig, InputServices, InputSetup};
use andruna_sysd::supervisor::FrameworkRuntime;
use andruna_sysd::{Activity, Layout, Supervisor};

mod common;

const PACKAGE: &str = "org.andruna.notify";

/// The app's icon (tests/notification-app MainActivity.PNG).
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x08, 0xd7, 0x63, 0xf8, 0xcf, 0xc0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xdd, 0x8d, 0xb0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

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

#[test]
fn app_notification_is_published() {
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
        .join(format!("andruna-sysd-notify-{}", std::process::id()));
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
        r"\\.\pipe\Andruna.binder.notify.{}",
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

    let apk =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\tests\notification-app\notify.apk");
    let report = store.install(&[apk]).expect("install");
    assert_eq!(report.record.package, PACKAGE);
    assert!(
        report
            .record
            .permissions
            .iter()
            .any(|p| p == "android.permission.POST_NOTIFICATIONS"),
        "the app requests POST_NOTIFICATIONS"
    );

    let events = supervisor.events().clone();
    let t = Instant::now();
    supervisor.start(PACKAGE).expect("start");

    // The posted notification, from the event stream.
    let mut after = 0;
    let mut posted: Option<Notification> = None;
    while posted.is_none() && t.elapsed() < Duration::from_secs(180) {
        let Response::Events {
            next, events: got, ..
        } = events.wait(events.epoch(), after, Duration::from_secs(5))
        else {
            panic!("not an events response");
        };
        after = next;
        for e in got {
            match e.kind {
                EventKind::NotificationPosted(n) if n.package == PACKAGE => posted = Some(n),
                EventKind::AppCrashed {
                    package, reason, ..
                } if package == PACKAGE => {
                    panic!("the app crashed: {reason}")
                }
                _ => {}
            }
        }
    }
    let n = posted.expect("no NotificationPosted within 180 s");
    println!(
        "notification: start to NotificationPosted {:.1} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );
    assert_eq!(
        n,
        Notification {
            package: PACKAGE.into(),
            id: 42,
            tag: "chat".into(),
            channel: "messages".into(),
            title: "Hello".into(),
            text: "From Andruna".into(),
            // NotificationManager.IMPORTANCE_HIGH, the channel's.
            importance: 4,
            activity: "org.andruna.notify.ThreadActivity".into(),
            icon_png: PNG.to_vec(),
        }
    );

    supervisor.shutdown();
    drop(_inputd);
    drop(sm);
    let _ = std::fs::remove_dir_all(&root);
}
