//! The Android Keystore for apps, end to end (ADR 0091): the framework's
//! AndroidKeyStore provider in an app process, the system server's
//! `android.system.keystore2` service (java/services `KeystoreService`), the
//! broker's keystore call, sysd's andruna-keystore.
//!
//! `tests/keystore-app` is installed as two packages. `org.andruna.keystore.a`
//! generates an AES-256-GCM key and encrypts and decrypts (a changed
//! ciphertext is rejected), generates an EC P-256 key and signs (the
//! signature verifies, a wrong message does not), lists its aliases and
//! deletes the AES key. `org.andruna.keystore.b` lists its own aliases and
//! cannot load a's EC key. A third start of `a` deletes its keys. The keys
//! use the software provider (`ANDRUNA_KEYSTORE=software`), not the
//! machine's TPM. Without okhttp.jar on the guest's boot class path (ADR
//! 0111) javax.crypto cannot start, and the app skips the AES half.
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

const A: &str = "org.andruna.keystore.a";
const B: &str = "org.andruna.keystore.b";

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

/// The "ks: " reports of `package` in sysd's log (its app output).
fn reports(log: &Path, package: &str) -> Vec<String> {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let pkg = format!("package={package} ");
    text.lines()
        .filter(|l| l.contains("event=app_output") && l.contains(&pkg))
        .filter_map(|l| {
            let i = l.find("): ks: ")? + "): ks: ".len();
            let v = &l[i..];
            Some(v.strip_suffix('"').unwrap_or(v).to_string())
        })
        .collect()
}

/// Starts `package` and waits until it reports "done"; its reports of this
/// run.
fn run(supervisor: &Arc<Supervisor>, log: &Path, package: &str) -> Vec<String> {
    let before = reports(log, package).len();
    if supervisor.host_pid(package).is_some() {
        supervisor.stop(package).unwrap();
        let t = Instant::now();
        while supervisor.host_pid(package).is_some() {
            assert!(
                t.elapsed() < Duration::from_secs(10),
                "{package} did not stop"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    supervisor.start(package).expect("start");
    let end = Instant::now() + Duration::from_secs(180);
    loop {
        let r: Vec<String> = reports(log, package).into_iter().skip(before).collect();
        if let Some(f) = r.iter().find(|l| l.starts_with("failed")) {
            panic!("{package}: {f} (reports: {r:?})");
        }
        if r.iter().any(|l| l == "done") {
            return r;
        }
        assert!(Instant::now() < end, "{package} did not finish: {r:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn apps_use_the_android_keystore_and_see_only_their_own_keys() {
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
    // The software provider: the test leaves nothing in the machine's TPM.
    // SAFETY: set before any other thread of this test reads the
    // environment (the supervisor is not made yet).
    unsafe { std::env::set_var("ANDRUNA_KEYSTORE", "software") };
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("andruna-sysd-keystore-{}", std::process::id()));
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
        r"\\.\pipe\Andruna.binder.keystore.{}",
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
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\tests\keystore-app");
    for (apk, package) in [("keystore_a.apk", A), ("keystore_b.apk", B)] {
        let report = store.install(&[dir.join(apk)]).expect("install");
        assert_eq!(report.record.package, package);
    }

    // The owner: AES-GCM and EC P-256 through the AndroidKeyStore provider.
    let t = Instant::now();
    let mut a = run(&supervisor, &log, A);
    if a.iter().any(|l| l.starts_with("cleaned")) {
        // Keys of an earlier run were there: the next run starts clean.
        a = run(&supervisor, &log, A);
    }
    println!(
        "keystore: owner's run {:.1} ms: {a:?}",
        t.elapsed().as_secs_f64() * 1e3
    );
    // javax.crypto needs okhttp.jar on the boot class path (ADR 0111);
    // until the guest has it the app skips AES and deletes a second EC key.
    let wants: &[&str] = if a.iter().any(|l| l.starts_with("aes skipped")) {
        eprintln!("keystore: AES not exercised (no okhttp on the guest's boot class path)");
        &[
            "aliases at start []",
            "ec ok wrong message rejected",
            "ec2 ok wrong message rejected",
            "aliases [ec, ec2]",
            "aliases after delete [ec]",
        ]
    } else {
        &[
            "aliases at start []",
            "aes ok iv 12",
            "aes tamper rejected",
            "ec ok wrong message rejected",
            "aliases [aes, ec]",
            "aliases after delete [ec]",
        ]
    };
    for want in wants {
        assert!(a.iter().any(|l| l == want), "{want:?} missing in {a:?}");
    }

    // Another app: its own (empty) namespace; a's key is not there.
    let b = run(&supervisor, &log, B);
    println!("keystore: other app: {b:?}");
    assert!(b.iter().any(|l| l == "other aliases []"), "{b:?}");
    assert!(b.iter().any(|l| l == "other sees ec false"), "{b:?}");

    // The owner again: it deletes its keys.
    let c = run(&supervisor, &log, A);
    assert!(c.iter().any(|l| l == "cleaned []"), "{c:?}");

    supervisor.shutdown();
    drop(_inputd);
    drop(sm);
}
