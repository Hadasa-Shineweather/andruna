//! The CA stores and the proxy from an app's point of view (ADR 0148):
//! `tests/ca-app` reports the proxy the platform set, makes a cleartext
//! request through it, makes an HTTPS request to its own TLS server on
//! localhost (certificate signed by the test root of
//! `tests/ca-app/make_certs.py`) with the platform's default trust, and
//! looks for the test root in AndroidCAStore as a system and as a user
//! certificate.
//!
//! - The test root is in a test store of the user's that sysd reads as
//!   the user's trusted roots (`StoreSet::user_test`; Windows' own `Root`
//!   store asks the user before it takes a root), so the first run must
//!   succeed and list it twice. Then the root moves to the test store sysd
//!   reads as disallowed; sysd rewrites the CA stores by itself and the
//!   second run must fail the handshake and list it nowhere.
//! - The proxy is a fixed configuration (`proxy::Source::Fixed`, so the
//!   user's settings are not touched): this test's own HTTP proxy on
//!   127.0.0.1, which the app reaches only through sysd (the loopback
//!   exemption), with localhost excluded.
//!
//! Needs what crates/andruna-sysd/tests/headless.rs needs; skipped without
//! it unless `ANDRUNA_REQUIRE_GUEST=1` / `ANDRUNA_REQUIRE_FRAMEWORK=1`.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use andruna_sysd::apps::store::{DatabaseStore, RecordStore};
use andruna_sysd::binder::{Binder, ServiceManagerConfig};
use andruna_sysd::cacerts::StoreSet;
use andruna_sysd::input::{InputConfig, InputServices, InputSetup};
use andruna_sysd::proxy::{self, Source, WinConfig};
use andruna_sysd::supervisor::FrameworkRuntime;
use andruna_sysd::{Activity, Layout, Supervisor};

#[path = "common/certstore.rs"]
mod certstore;
mod common;

const PACKAGE: &str = "org.andruna.ca";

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

/// The app's "ca: " reports in sysd's log.
fn reports(log: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let pkg = format!("package={PACKAGE} ");
    text.lines()
        .filter(|l| l.contains("event=app_output") && l.contains(&pkg))
        .filter_map(|l| {
            let i = l.find("): ca: ")? + "): ca: ".len();
            let v = &l[i..];
            Some(v.strip_suffix('"').unwrap_or(v).to_string())
        })
        .collect()
}

/// An HTTP proxy that answers every request itself with 200 "proxy".
fn start_proxy() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for c in l.incoming() {
            let Ok(mut c) = c else { break };
            std::thread::spawn(move || {
                let mut head = Vec::new();
                let mut b = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") {
                    match c.read(&mut b) {
                        Ok(1) => head.push(b[0]),
                        _ => return,
                    }
                }
                eprintln!(
                    "proxy got: {}",
                    String::from_utf8_lossy(&head).lines().next().unwrap_or("")
                );
                let _ = c.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nproxy",
                );
            });
        }
    });
    port
}

/// Starts the app, waits for its "done" and returns this run's reports.
fn run(supervisor: &Arc<Supervisor>, log: &Path) -> Vec<String> {
    let before = reports(log).len();
    supervisor.start(PACKAGE).expect("start");
    let end = Instant::now() + Duration::from_secs(180);
    let r = loop {
        let r: Vec<String> = reports(log).into_iter().skip(before).collect();
        if r.iter().any(|l| l == "done") {
            break r;
        }
        assert!(Instant::now() < end, "the app did not finish: {r:?}");
        std::thread::sleep(Duration::from_millis(50));
    };
    let _ = supervisor.stop(PACKAGE);
    println!("ca app: {r:?}");
    r
}

#[test]
fn an_app_trusts_and_then_distrusts_a_root_and_uses_the_local_proxy() {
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
        .join(format!("andruna-sysd-ca-store-app-{}", std::process::id()));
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
        r"\\.\pipe\Andruna.binder.ca-store-app.{}",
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
    supervisor.enable_framework(FrameworkRuntime::new(
        binder.server().clone(),
        system
            .join("lib64")
            .is_dir()
            .then(|| std::path::absolute(&system).unwrap()),
        vec!["servicemanager.ready=true".into()],
    ));
    let trusted = certstore::TestStore::new("AndrunaAppTestRoot");
    let banned = certstore::TestStore::new("AndrunaAppTestDisallowed");
    let root_der =
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\tests\ca-app\root.der"))
            .unwrap();
    trusted.add(&root_der);
    supervisor.set_ca_stores(StoreSet::user_test(&trusted.name, &banned.name));
    let port = start_proxy();
    proxy::set_source(Source::Fixed(WinConfig {
        proxy: Some(format!("127.0.0.1:{port}")),
        bypass: Some("localhost;127.0.0.1".into()),
        ..Default::default()
    }));
    let apk = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\tests\ca-app\ca.apk");
    store.install(&[apk]).expect("install");

    let r = run(&supervisor, &log);
    let has = |r: &[String], l: &str| r.iter().any(|x| x == l);
    assert!(has(&r, &format!("proxy 127.0.0.1:{port}")), "{r:?}");
    assert!(has(&r, "http 200 proxy"), "{r:?}");
    assert!(has(&r, "https 200 ok"), "{r:?}");
    assert!(has(&r, "system-root yes"), "{r:?}");
    assert!(has(&r, "user-root yes"), "{r:?}");

    // Disallowed in Windows: sysd rewrites the stores by itself.
    banned.add(&root_der);
    let system = root.join("system").join("cacerts");
    let end = Instant::now() + Duration::from_secs(10);
    while std::fs::read_dir(&system).map_or(0, |d| d.count()) != 0 {
        assert!(
            Instant::now() < end,
            "sysd did not drop the disallowed root"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let r = run(&supervisor, &log);
    assert!(
        r.iter().any(|l| l.starts_with("https failed")),
        "the disallowed root was still trusted: {r:?}"
    );
    assert!(has(&r, "system-root no"), "{r:?}");
    assert!(has(&r, "user-root no"), "{r:?}");

    supervisor.shutdown();
    drop(_inputd);
    drop(sm);
}
