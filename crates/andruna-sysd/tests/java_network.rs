//! An app's own networking code, end to end: `tests/net-app` asks the
//! connectivity service for the active network, looks a name up and makes
//! an HTTPS request through the platform's HttpURLConnection (okhttp on the
//! boot class path, Conscrypt for TLS), as apps' HTTP clients do, from its
//! AppContainer (ADR 0100). When this PC itself cannot reach the endpoint
//! (Cloudflare's `one.one.one.one`, as tests/appcontainer_network.rs), the
//! checks that need the internet are skipped, unless
//! `ANDRUNA_REQUIRE_NETWORK=1`.
//!
//! Needs what crates/andruna-sysd/tests/headless.rs needs; skipped without
//! it unless `ANDRUNA_REQUIRE_GUEST=1` / `ANDRUNA_REQUIRE_FRAMEWORK=1`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use andruna_sysd::apps::store::{DatabaseStore, RecordStore};
use andruna_sysd::binder::{Binder, ServiceManagerConfig};
use andruna_sysd::input::{InputConfig, InputServices, InputSetup};
use andruna_sysd::supervisor::FrameworkRuntime;
use andruna_sysd::{Activity, Layout, Supervisor};

mod common;

const PACKAGE: &str = "org.andruna.net";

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

/// The app's "net: " reports in sysd's log.
fn reports(log: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let pkg = format!("package={PACKAGE} ");
    text.lines()
        .filter(|l| l.contains("event=app_output") && l.contains(&pkg))
        .filter_map(|l| {
            let i = l.find("): net: ")? + "): net: ".len();
            let v = &l[i..];
            Some(v.strip_suffix('"').unwrap_or(v).to_string())
        })
        .collect()
}

#[test]
fn an_apps_name_lookup_and_https_request_work() {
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
        .join(format!("andruna-sysd-java-network-{}", std::process::id()));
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
        r"\\.\pipe\Andruna.binder.java-network.{}",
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
    let apk = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\tests\net-app\net.apk");
    store.install(&[apk]).expect("install");
    let online = std::net::TcpStream::connect_timeout(
        &"1.1.1.1:443".parse().unwrap(),
        Duration::from_secs(5),
    )
    .is_ok();

    let t = Instant::now();
    supervisor.start(PACKAGE).expect("start");
    let end = Instant::now() + Duration::from_secs(180);
    let r = loop {
        let r = reports(&log);
        if r.iter().any(|l| l == "done") {
            break r;
        }
        assert!(Instant::now() < end, "the app did not finish: {r:?}");
        std::thread::sleep(Duration::from_millis(50));
    };
    println!(
        "java network: {:.1} ms: {r:?}",
        t.elapsed().as_secs_f64() * 1e3
    );
    assert!(r.iter().any(|l| l == "network true"), "{r:?}");
    if !online {
        if std::env::var_os("ANDRUNA_REQUIRE_NETWORK").is_some() {
            panic!("this PC cannot reach 1.1.1.1:443");
        }
        eprintln!("skipped: this PC cannot reach 1.1.1.1:443");
    } else {
        assert!(
            r.iter()
                .any(|l| l.starts_with("lookup ") && !l.starts_with("lookup failed")),
            "{r:?}"
        );
        assert!(
            r.iter()
                .any(|l| l.starts_with("https ") && !l.starts_with("https failed")),
            "{r:?}"
        );
    }

    supervisor.shutdown();
    drop(_inputd);
    drop(sm);
}
