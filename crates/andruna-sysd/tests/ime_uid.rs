//! IME text of app-owned windows against the real andruna_inputd
//! (ADR 0054, ADR 0172): sysd's broker and servicemanager, andruna_inputd
//! as sysd starts it (`InputServices`, the production path), the guest
//! program `input_service_test` as an app with an editor, and sysd's
//! `ImeBroker` fed with window channel messages.
//!
//! Checked: andruna_inputd reports the uid Binder gives it for the process
//! that started input; text of a window of another package is dropped by
//! sysd while that editor has the input connection; text that names
//! another uid and reaches andruna_inputd all the same is refused there
//! and never reaches the editor; text of the editor's own package arrives
//! as `setComposingText` and `commitText`, and `ImeCommitted` follows the
//! editor's answer to andruna_inputd's probe.
//!
//! The foreground window is set by the test: no app-owned window exists
//! in this test (`tests/ime_broker.rs` has the focus rules).
//!
//! Needs the guest system root with an andruna_inputd built from this
//! tree (the guest farm's `input` stage run on this branch, then
//! `cargo xtask fetch-guest`) and andruna-elf (`cargo build -p
//! andruna-linker`, or `ANDRUNA_ELF`). Skips without them unless
//! `ANDRUNA_REQUIRE_GUEST=1`:
//!
//! ANDRUNA_REQUIRE_GUEST=1 cargo test -p andruna-sysd --test ime_uid -- --nocapture

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use andruna_compositor::input::ImeEvent as EditorEvent;
use andruna_ipc::window::{FromApp, ImeEvent, ToApp};
use andruna_sysd::binder::{Binder, ServiceManagerConfig};
use andruna_sysd::ime::{
    CommitOutcome, Desktop, Foreground, ImeBroker, Outcome, Refusal, Registration, Reply, WindowId,
};
use andruna_sysd::input::{InputConfig, InputServices, InputSetup};

const APP_UID: u32 = 10_078;
const OTHER_UID: u32 = 10_079;
const WAIT: Duration = Duration::from_secs(30);

struct KillOnDrop(std::process::Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    }
}

fn andruna_elf() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("ANDRUNA_ELF") {
        return Some(p.into());
    }
    let exe = std::env::current_exe().ok()?;
    let profile = exe.parent()?.parent()?;
    [
        profile.join("andruna-elf.exe"),
        profile.parent()?.join("release").join("andruna-elf.exe"),
        profile.parent()?.join("debug").join("andruna-elf.exe"),
    ]
    .into_iter()
    .find(|p| p.exists())
}

/// Lines of a child's stdout.
fn lines(child: &mut std::process::Child) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    let out = child.stdout.take().unwrap();
    std::thread::spawn(move || {
        for l in BufReader::new(out).lines().map_while(Result::ok) {
            if tx.send(l).is_err() {
                break;
            }
        }
    });
    rx
}

fn until(rx: &mpsc::Receiver<String>, prefix: &str, seen: &mut Vec<String>) -> String {
    loop {
        let l = rx
            .recv_timeout(WAIT)
            .unwrap_or_else(|_| panic!("no {prefix} line; got:\n{}", seen.join("\n")));
        seen.push(l.clone());
        if l.starts_with(prefix) {
            return l;
        }
    }
}

/// The foreground window the test sets.
struct TestDesktop(Arc<Mutex<Option<Foreground>>>);

impl Desktop for TestDesktop {
    fn foreground(&self) -> Option<Foreground> {
        *self.0.lock().unwrap()
    }

    fn loaded_layouts(&self) -> Vec<isize> {
        Vec::new()
    }

    fn overlay(&self, _hkl: isize) -> String {
        String::new()
    }
}

fn open(broker: &ImeBroker, window: u64, package: &str, uid: u32, pid: u32) -> mpsc::Receiver<ToApp> {
    let (tx, rx) = mpsc::channel();
    let reply: Reply = Arc::new(move |m| {
        let _ = tx.send(m);
    });
    let registration = Registration {
        package: package.into(),
        uid,
        pid,
        hwnd: window * 0x1000,
    };
    broker.open(WindowId(window), registration, reply).unwrap();
    rx
}

#[test]
fn text_reaches_only_an_editor_of_the_senders_uid() {
    let system = repo().join("out/guest").join(arch()).join("system-root");
    let app = system.join("bin/input_service_test");
    let required = std::env::var("ANDRUNA_REQUIRE_GUEST").as_deref() == Ok("1");
    let sm = andruna_elf().and_then(|elf| ServiceManagerConfig::in_system_root(elf, &system));
    let cfg = sm.as_ref().and_then(InputConfig::beside);
    let (Some(sm), Some(cfg)) = (sm, cfg.filter(|_| app.is_file())) else {
        assert!(!required, "guest system root or andruna-elf missing");
        eprintln!(
            "skipped: no andruna_inputd in {} or no andruna-elf",
            system.display()
        );
        return;
    };

    // Inside the build tree, never outside the repository.
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("ime-uid-{}", std::process::id()));
    let name = format!(r"\\.\pipe\Andruna.binder.imeuid.{}", std::process::id());
    let binder = Binder::start(&name).unwrap();
    let _sm = KillOnDrop(
        binder
            .start_servicemanager(&sm, &root.join("servicemanager"))
            .expect("servicemanager"),
    );
    let services = Arc::new(
        InputServices::start(
            &binder,
            &cfg,
            &root.join("inputd-root"),
            &InputSetup::current(),
        )
        .expect("andruna_inputd"),
    );
    let channel = services.ime_channel().clone();
    if !channel.checks_uid() {
        assert!(
            !required,
            "the andruna_inputd in {} does not check the editor's uid",
            system.display()
        );
        eprintln!(
            "skipped: the andruna_inputd in {} is older than this tree (no uid=1)",
            system.display()
        );
        return;
    }

    // The editor's calls: composing, commit, andruna_inputd's probe.
    let ar = root.join("app");
    std::fs::create_dir_all(&ar).unwrap();
    let mut acmd = binder.native_command(
        &sm.elf_runner,
        &app,
        &["3".to_string()],
        &sm.lib_dirs,
        &ar,
    );
    acmd.stdout(Stdio::piped());
    let child = acmd.spawn().unwrap();
    binder.allow(child.id(), APP_UID);
    let mut app_proc = KillOnDrop(child);
    let arx = lines(&mut app_proc.0);
    let mut out = Vec::new();
    until(&arx, "IME_READY", &mut out);

    // andruna_inputd reports the uid Binder gave it for the editor's
    // process.
    let t = Instant::now();
    while channel.editor_uid() != Some(APP_UID) {
        assert!(
            t.elapsed() < WAIT,
            "editor uid: {:?}",
            channel.editor_uid()
        );
        std::thread::sleep(Duration::from_millis(5));
    }

    let foreground = Arc::new(Mutex::new(None));
    let broker = ImeBroker::new(Box::new(TestDesktop(foreground.clone())));
    broker.set_input_services(Some(services.clone()));
    let other = open(&broker, 2, "com.example.other", OTHER_UID, 600);
    let own = open(&broker, 1, "com.example.editor", APP_UID, 500);
    let stolen = "typed in another app";

    // The other app's window has the focus while this app's editor has
    // the input connection: sysd drops its text.
    *foreground.lock().unwrap() = Some(Foreground {
        hwnd: 0x2000,
        pid: 600,
    });
    let commit = FromApp::ImeCommit {
        id: 1,
        text: stolen.into(),
    };
    assert_eq!(
        broker.handle(WindowId(2), true, commit),
        Ok(Outcome::Dropped(Refusal::EditorOfAnotherUid))
    );
    assert_eq!(other.try_recv(), Ok(ToApp::ImeCommitted { id: 1 }));

    // Text that names the other uid and reaches andruna_inputd all the
    // same (the editor changed after sysd's check) is refused there.
    let composing = EditorEvent::Composing {
        text: stolen.into(),
        cursor: 0,
        target: None,
    };
    channel.send_event(OTHER_UID, composing).unwrap();
    let (tx, refused) = mpsc::channel();
    channel
        .send_commit(
            OTHER_UID,
            stolen.into(),
            Box::new(move |_, outcome| {
                let _ = tx.send(outcome);
            }),
        )
        .unwrap();
    assert_eq!(refused.recv_timeout(WAIT), Ok(CommitOutcome::Refused));

    // The editor's own window has the focus: its text arrives, and the
    // app hears of the commit once the editor took it.
    *foreground.lock().unwrap() = Some(Foreground {
        hwnd: 0x1000,
        pid: 500,
    });
    let hello = "\u{05E9}\u{05DC}\u{05D5}\u{05DD}";
    let composing = FromApp::ImeEvent(ImeEvent::Composing {
        text: "\u{05E9}\u{05B8}".into(),
        cursor: 2,
        target: None,
    });
    assert_eq!(
        broker.handle(WindowId(1), true, composing),
        Ok(Outcome::Forwarded)
    );
    let commit = FromApp::ImeCommit {
        id: 3,
        text: hello.into(),
    };
    assert_eq!(
        broker.handle(WindowId(1), true, commit),
        Ok(Outcome::Forwarded)
    );
    // No later message expires the wait, so this is the editor's answer.
    assert_eq!(own.recv_timeout(WAIT), Ok(ToApp::ImeCommitted { id: 3 }));
    assert_eq!(broker.waiting_commits(WindowId(1)), 0);

    let mut calls = Vec::new();
    until(&arx, "DONE", &mut calls);
    let text = calls.join("\n");
    println!("{text}");
    let ic: Vec<&String> = calls.iter().filter(|l| l.starts_with("IC ")).collect();
    assert_eq!(ic.len(), 3, "{text}");
    assert!(
        ic[0].starts_with("IC setComposingText") && ic[0].ends_with("text=\u{05E9}\u{05B8}"),
        "{text}"
    );
    assert!(
        ic[1].starts_with("IC commitText") && ic[1].ends_with(&format!("text={hello}")),
        "{text}"
    );
    assert!(ic[2].starts_with("IC getTextBeforeCursor"), "{text}");
    assert!(!text.contains(stolen), "{text}");

    let st = app_proc.0.wait().unwrap();
    assert!(st.success(), "{st:?}");
    broker.set_input_services(None);
    drop(services);
    let _ = std::fs::remove_dir_all(&root);
}
