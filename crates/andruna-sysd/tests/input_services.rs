//! The system input services (andruna_inputd, ADR 0054) as an app sees
//! them through Binder: sysd's broker and servicemanager, andruna_inputd
//! as the `system` uid with the compositor's device descriptions, its
//! key character map overlay generated from the Windows Hebrew layout and
//! an IME channel (a sequenced-packet pipe, ADR 0053), and the guest
//! program `input_service_test` as an app (aosp/guest/input/tests).
//!
//! Checked: device ids, every device's Java `InputDevice` parcel read to
//! its end (its key character map through libinput, Hebrew letters
//! unshifted and Latin capitals with Shift), motion ranges, a missing
//! device, Android's unsupported-operation reply for an unimplemented
//! method, and IME text the compositor sends (Hebrew composition, commit,
//! finish) arriving on the editor's `IRemoteInputConnection` as one-way
//! calls with the Java proxy's parcels.
//!
//! Needs the guest system root (`python aosp/tools/build_guest.py input`)
//! and andruna-elf (`cargo build -p andruna-linker`, or `ANDRUNA_ELF`).
//! Skips without them unless `ANDRUNA_REQUIRE_GUEST=1`.

use std::io::{BufRead, BufReader};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use andruna_binder::transport::PIPE_ENV;
use andruna_compositor::input::{ImeEvent, InputEvent, devices, kcm};
use andruna_compositor::wire::{self, Message};
use andruna_seqpacket::{Send, SeqPacket};
use andruna_sysd::binder::{AID_SYSTEM, Binder, READY_PROPERTY, ServiceManagerConfig};

const APP_UID: u32 = 10_078;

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
            .recv_timeout(Duration::from_secs(30))
            .unwrap_or_else(|_| panic!("no {prefix} line; got:\n{}", seen.join("\n")));
        seen.push(l.clone());
        if l.starts_with(prefix) {
            return l;
        }
    }
}

#[test]
fn input_and_input_method_services() {
    let system = repo().join("out/guest").join(arch()).join("system-root");
    let inputd = system.join("bin/andruna_inputd");
    let app = system.join("bin/input_service_test");
    let required = std::env::var("ANDRUNA_REQUIRE_GUEST").as_deref() == Ok("1");
    let cfg = andruna_elf().and_then(|elf| ServiceManagerConfig::in_system_root(elf, &system));
    let Some(cfg) = cfg.filter(|_| inputd.is_file() && app.is_file()) else {
        assert!(!required, "guest system root or andruna-elf missing");
        eprintln!("skipped: no {} or andruna-elf", inputd.display());
        return;
    };
    let Some(hebrew) = kcm::for_windows_layout("0000040D") else {
        assert!(!required, "no Hebrew keyboard layout");
        eprintln!("skipped: Windows has no Hebrew layout");
        return;
    };

    // Inside the build tree, never outside the repository.
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("input-services-{}", std::process::id()));
    let name = format!(r"\\.\pipe\Andruna.binder.inputtest.{}", std::process::id());
    let binder = Binder::start(&name).unwrap();
    let _sm = KillOnDrop(
        binder
            .start_servicemanager(&cfg, &root.join("servicemanager"))
            .expect("servicemanager"),
    );

    // andruna_inputd's files, at the paths it is given in its guest root.
    let r = root.join("inputd");
    for d in ["system/usr/keychars", "data/local/tmp"] {
        std::fs::create_dir_all(r.join(d)).unwrap();
    }
    std::fs::copy(
        system.join("usr/keychars/Generic.kcm"),
        r.join("system/usr/keychars/Generic.kcm"),
    )
    .unwrap();
    std::fs::write(r.join("data/local/tmp/hebrew.kcm"), &hebrew).unwrap();
    std::fs::write(
        r.join("data/local/tmp/devices.txt"),
        devices::to_config(&devices::all(1920, 1080)),
    )
    .unwrap();
    let (ime, ime_app) = SeqPacket::pair().unwrap();
    let inherit = ime_app.inheritable_handle().unwrap();
    drop(ime_app);
    let mut cmd = Command::new(&cfg.elf_runner);
    cmd.arg("run");
    for d in &cfg.lib_dirs {
        cmd.arg("-L").arg(d);
    }
    cmd.arg("--prop")
        .arg(format!("{READY_PROPERTY}=true"))
        .arg("--root")
        .arg(&r)
        .arg("--host-fd")
        .arg(format!("3={}", inherit.as_raw_handle() as usize))
        .arg(&inputd)
        .args([
            "--devices",
            "/data/local/tmp/devices.txt",
            "--kcm",
            "/data/local/tmp/hebrew.kcm",
            "--ime-fd",
            "3",
        ])
        .env(PIPE_ENV, binder.pipe_name())
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    let child = cmd.spawn().unwrap();
    binder.allow(child.id(), AID_SYSTEM);
    drop(inherit);
    let mut inputd_proc = KillOnDrop(child);
    let srx = lines(&mut inputd_proc.0);
    let mut seen = Vec::new();
    assert_eq!(
        until(&srx, "INPUTD_READY", &mut seen),
        "INPUTD_READY devices=5"
    );

    let ar = root.join("app");
    std::fs::create_dir_all(&ar).unwrap();
    let mut acmd = binder.native_command(
        &cfg.elf_runner,
        &app,
        &["3".to_string()],
        &cfg.lib_dirs,
        &ar,
    );
    acmd.stdout(Stdio::piped());
    let child = acmd.spawn().unwrap();
    binder.allow(child.id(), APP_UID);
    let mut app_proc = KillOnDrop(child);
    let arx = lines(&mut app_proc.0);
    let mut out = Vec::new();
    until(&arx, "IME_READY", &mut out);
    let text = out.join("\n");
    println!("{text}");

    assert!(text.contains("IDS -1 1 2 3 4"), "{text}");
    assert!(
        text.contains("DEVICE id=1 kcmDevice=1 name=Andruna keyboard descriptor=andruna:1 virtual=0 sources=257 keyboard=2 display=-1 enabled=1 ranges=0 kcm=yes"),
        "{text}"
    );
    // The Hebrew layout through the device's key character map.
    assert!(
        text.contains("KCM device=1 A=1513 shiftA=65 T=1488"),
        "{text}"
    );
    assert!(
        text.contains("DEVICE id=3 kcmDevice=3 name=Andruna touchscreen"),
        "{text}"
    );
    assert!(
        text.contains("RANGE device=3 axis=0 source=4098 min=0.00 max=1919.00"),
        "{text}"
    );
    assert!(
        text.contains("RANGE device=2 axis=9 source=8194 min=-1.00 max=1.00"),
        "{text}"
    );
    assert!(text.contains("MISSING_DEVICE null=1"), "{text}");
    // EX_UNSUPPORTED_OPERATION.
    assert!(text.contains("UNSUPPORTED exception=-7"), "{text}");
    assert!(!text.contains("parcel longer"), "{text}");

    // IME text from the compositor to the focused editor.
    let send = |e: ImeEvent| {
        let m = Message::Event {
            seq: 0,
            event: InputEvent::Ime(e),
        };
        ime.send(&wire::encode(&m), Send::Block).unwrap();
    };
    send(ImeEvent::Composing {
        text: "\u{05E9}\u{05B8}".into(),
        cursor: 2,
        target: None,
    });
    send(ImeEvent::Commit {
        text: "\u{05E9}\u{05DC}\u{05D5}\u{05DD}".into(),
    });
    send(ImeEvent::FinishComposing);
    let mut calls = Vec::new();
    until(&arx, "DONE", &mut calls);
    let calls = calls.join("\n");
    println!("{calls}");
    assert!(
        calls.contains("IC setComposingText session=0 flags=oneway cursor=1 text=\u{05E9}\u{05B8}"),
        "{calls}"
    );
    assert!(
        calls.contains(
            "IC commitText session=0 flags=oneway cursor=1 text=\u{05E9}\u{05DC}\u{05D5}\u{05DD}"
        ),
        "{calls}"
    );
    assert!(
        calls.contains("IC finishComposingText session=0 flags=oneway"),
        "{calls}"
    );
    let st = app_proc.0.wait().unwrap();
    assert!(st.success(), "{st:?}");
    let _ = std::fs::remove_dir_all(&root);
}
