//! IME text and keyboard layouts of an app-owned window with what sysd
//! really observes of Windows (`andruna_sysd::ime::SystemDesktop`, ADR
//! 0172): a real top-level window of this process stands for the app's
//! window, the foreground window and the loaded layouts come from
//! Windows, and the key character map is built from the layout.
//! andruna_inputd is played by the other end of the IME channel, as in
//! `tests/ime_broker.rs`.
//!
//! Needs an interactive desktop (the window must be able to take the
//! foreground), so it is ignored by default:
//!
//! cargo test -p andruna-sysd --test ime_desktop -- --ignored --nocapture

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use andruna_compositor::geom::Size;
use andruna_compositor::input::kcm;
use andruna_compositor::sys::{ime, win};
use andruna_ipc::window::{FromApp, ToApp};
use andruna_seqpacket::{Send, SeqPacket};
use andruna_sysd::ime::channel::{KIND_EDITOR, KIND_IME_FOR_UID};
use andruna_sysd::ime::{
    Backend, Channel, Desktop, ImeBroker, Outcome, Refusal, Registration, Reply, SetLayout,
    SystemDesktop, WindowId, read_loop,
};
use andruna_sysd::input::KIND_COMMIT_ACK;

const UID: u32 = 10_078;
const WAIT: Duration = Duration::from_secs(10);
const HEBREW: isize = 0x040D_040D;

fn header(kind: u16, seq: u32) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(&12u32.to_le_bytes());
    v.extend_from_slice(&kind.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&seq.to_le_bytes());
    v
}

#[test]
#[ignore = "needs an interactive desktop"]
fn hebrew_text_of_the_foreground_window_reaches_the_ime_channel() {
    win::init_thread();
    let h = win::create_window("Andruna IME test", Size::new(320, 200), 96).unwrap();
    let t = Instant::now();
    while !win::is_foreground(h) {
        assert!(
            t.elapsed() < WAIT,
            "the test window did not take the foreground; run it from an interactive desktop"
        );
        win::show(h, true);
        std::thread::sleep(Duration::from_millis(50));
    }

    // The IME channel, with this test as andruna_inputd.
    let (ours, inputd) = SeqPacket::pair().unwrap();
    let ours = Arc::new(ours);
    let channel = Arc::new(Channel::new(ours.clone(), true));
    {
        let channel = channel.clone();
        std::thread::spawn(move || read_loop(&ours, &channel, |_| {}));
    }
    let overlays = Arc::new(Mutex::new(Vec::<String>::new()));
    let set_layout: SetLayout = {
        let overlays = overlays.clone();
        Arc::new(move |overlay: &str| -> std::io::Result<bool> {
            overlays.lock().unwrap().push(overlay.to_string());
            Ok(true)
        })
    };
    let broker = ImeBroker::system();
    broker.set_backend(Some(Backend {
        channel: channel.clone(),
        set_layout,
    }));
    let (tx, app) = mpsc::channel();
    let reply: Reply = Arc::new(move |m| {
        let _ = tx.send(m);
    });
    let window = WindowId(1);
    let registration = Registration {
        package: "com.example.editor".into(),
        uid: UID,
        pid: std::process::id(),
        hwnd: h.0 as u64,
    };
    broker.open(window, registration, reply).unwrap();
    inputd
        .send(&header(KIND_EDITOR, UID), Send::Block)
        .unwrap();
    let t = Instant::now();
    while channel.editor_uid() != Some(UID) {
        assert!(t.elapsed() < WAIT, "sysd did not take the editor report");
        std::thread::sleep(Duration::from_millis(2));
    }

    // Hebrew text of the foreground window goes to andruna_inputd with the
    // window's uid; the app hears of the commit after the editor's answer.
    let hello = "\u{05E9}\u{05DC}\u{05D5}\u{05DD}";
    let commit = FromApp::ImeCommit {
        id: 1,
        text: hello.into(),
    };
    assert_eq!(broker.handle(window, true, commit), Ok(Outcome::Forwarded));
    let m = inputd.recv(Some(WAIT)).unwrap();
    assert_eq!(u16::from_le_bytes([m[4], m[5]]), KIND_IME_FOR_UID);
    assert_eq!(u32::from_le_bytes(m[12..16].try_into().unwrap()), UID);
    assert_eq!(&m[33..], hello.as_bytes());
    let seq = u32::from_le_bytes(m[8..12].try_into().unwrap());
    inputd.send(&header(KIND_COMMIT_ACK, seq), Send::Block).unwrap();
    assert_eq!(app.recv_timeout(WAIT), Ok(ToApp::ImeCommitted { id: 1 }));

    // The layout Windows uses now is a loaded one, and its map is the one
    // sysd builds for its own task windows.
    let desktop = SystemDesktop;
    let loaded = desktop.loaded_layouts();
    let current = ime::current_layout();
    assert!(loaded.contains(&current), "{current:#x} not in {loaded:x?}");
    let hkl = current as i64 as u64;
    assert_eq!(
        broker.handle(window, true, FromApp::KeyboardLayout { hkl }),
        Ok(Outcome::LayoutApplied)
    );
    let expected = kcm::generate(|scan, mods| ime::key_output(current, scan, mods));
    assert_eq!(overlays.lock().unwrap().last(), Some(&expected));
    if loaded.contains(&HEBREW) {
        let hebrew = FromApp::KeyboardLayout {
            hkl: HEBREW as u64,
        };
        assert_eq!(
            broker.handle(window, true, hebrew),
            Ok(Outcome::LayoutApplied)
        );
        let map = overlays.lock().unwrap().last().cloned();
        assert_eq!(map, kcm::for_windows_layout("0000040D"));
    } else {
        println!("the Hebrew layout is not loaded; its map was not checked");
    }
    // A layout the user did not load is refused.
    let missing = [0x0419_0419isize, 0x0408_0408, 0x041F_041F, 0x0412_0412]
        .into_iter()
        .find(|l| !loaded.contains(l));
    if let Some(l) = missing {
        let m = FromApp::KeyboardLayout { hkl: l as u64 };
        assert_eq!(
            broker.handle(window, true, m),
            Ok(Outcome::Dropped(Refusal::UnknownLayout))
        );
    }

    // Once the window is gone it has no focus: text is dropped and the
    // commit answered at once.
    win::destroy(h);
    let commit = FromApp::ImeCommit {
        id: 2,
        text: hello.into(),
    };
    assert!(matches!(
        broker.handle(window, true, commit),
        Ok(Outcome::Dropped(
            Refusal::NoForeground | Refusal::NotForeground
        ))
    ));
    assert_eq!(app.try_recv(), Ok(ToApp::ImeCommitted { id: 2 }));
    assert!(inputd.recv(Some(Duration::from_millis(150))).is_err());
}
