//! IME text and keyboard layouts of app-owned windows through sysd
//! (`andruna_sysd::ime`, ADR 0172), on the production path from a window
//! channel message to the IME channel: `FromApp` messages as the app
//! encodes them, the window channel's `Session`, sysd's `ImeBroker`, and
//! the IME channel's `Channel` and `read_loop` on a sequenced-packet pipe
//! (ADR 0053) as `InputServices` sets them up.
//!
//! The test plays the two parties sysd does not trust or does not own: the
//! app (its messages and its reply pipe) and andruna_inputd (the other end
//! of the pipe: it reads what sysd forwards and sends the editor reports
//! and the answers to commits). What sysd observes of the desktop (the
//! foreground window, the loaded layouts) is set by the test.
//!
//! Checked: text of the focused window reaches andruna_inputd with the
//! sender's uid, and `ImeCommitted` follows andruna_inputd's answer; text
//! of a window that is not in the foreground, of a registered window that
//! belongs to another process, or for an editor of another uid is dropped
//! and a commit is answered at once; ids of two apps do not mix; the
//! limits (text size, waiting commits, the budget) hold and unanswered
//! commits are answered after the wait; a layout is used only when
//! Windows has it loaded and the window has the focus.
//!
//! andruna_inputd's own half (the editor's uid from Binder, the check at
//! delivery) is in `tests/ime_uid.rs`, which needs the guest.

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use andruna_ipc::window::{
    FromApp, ImeEvent, Invalid, MAX_IME_TEXT, MAX_PENDING_COMMITS, Session, ToApp,
};
use andruna_seqpacket::{Send, SeqPacket};
use andruna_sysd::ime::channel::{
    BROKERED, KIND_COMMIT_REFUSED, KIND_EDITOR, KIND_IME_FOR_UID, NO_EDITOR,
};
use andruna_sysd::ime::policy::BURST;
use andruna_sysd::ime::{
    Backend, COMMIT_WAIT, Channel, Desktop, Foreground, ImeBroker, Outcome, Refusal, Registration,
    Reply, SetLayout, WindowId, read_loop,
};
use andruna_sysd::input::KIND_COMMIT_ACK;

const UID_A: u32 = 10_078;
const UID_B: u32 = 10_079;
const HEBREW: isize = 0x040D_040D;
const US: isize = 0x0409_0409;
const WAIT: Duration = Duration::from_secs(10);

/// What sysd observes of the desktop.
#[derive(Default)]
struct Seen {
    foreground: Option<Foreground>,
    layouts: Vec<isize>,
}

struct FakeDesktop(Arc<Mutex<Seen>>);

impl Desktop for FakeDesktop {
    fn foreground(&self) -> Option<Foreground> {
        self.0.lock().unwrap().foreground
    }

    fn loaded_layouts(&self) -> Vec<isize> {
        self.0.lock().unwrap().layouts.clone()
    }

    fn overlay(&self, hkl: isize) -> String {
        format!("overlay of {hkl:#x}")
    }
}

/// An IME message as andruna_inputd reads it.
#[derive(Debug, PartialEq, Eq)]
struct Got {
    uid: u32,
    seq: u32,
    op: u8,
    cursor: i32,
    text: String,
}

fn decode(m: &[u8]) -> Got {
    let u = |at: usize| u32::from_le_bytes(m[at..at + 4].try_into().unwrap());
    assert_eq!(u(0) as usize, m.len());
    assert_eq!(u16::from_le_bytes([m[4], m[5]]), KIND_IME_FOR_UID);
    let n = u(29) as usize;
    assert_eq!(m.len(), 33 + n);
    Got {
        uid: u(12),
        seq: u(8),
        op: m[16],
        cursor: u(17) as i32,
        text: String::from_utf8(m[33..].to_vec()).unwrap(),
    }
}

fn header(kind: u16, seq: u32) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(&12u32.to_le_bytes());
    v.extend_from_slice(&kind.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&seq.to_le_bytes());
    v
}

struct Rig {
    broker: ImeBroker,
    seen: Arc<Mutex<Seen>>,
    channel: Arc<Channel>,
    /// andruna_inputd's end of the IME channel; `None` once it exited.
    inputd: Option<Arc<SeqPacket>>,
    /// What andruna_inputd read.
    received: Receiver<Vec<u8>>,
    /// The key character map overlays made current, in order.
    overlays: Arc<Mutex<Vec<String>>>,
}

impl Drop for Rig {
    fn drop(&mut self) {
        // Ends the thread that reads for andruna_inputd; sysd's reader
        // ends when this end is gone.
        if let Some(p) = &self.inputd {
            p.shutdown();
        }
    }
}

fn rig_with(uid_checks: bool) -> Rig {
    let (ours, theirs) = SeqPacket::pair().unwrap();
    let ours = Arc::new(ours);
    let inputd = Arc::new(theirs);
    let channel = Arc::new(Channel::new(ours.clone(), uid_checks));
    {
        let channel = channel.clone();
        std::thread::spawn(move || read_loop(&ours, &channel, |_| {}));
    }
    let (tx, received) = mpsc::channel();
    {
        let inputd = inputd.clone();
        std::thread::spawn(move || {
            while let Ok(m) = inputd.recv(None) {
                if tx.send(m).is_err() {
                    break;
                }
            }
        });
    }
    let seen = Arc::new(Mutex::new(Seen {
        foreground: None,
        layouts: vec![US, HEBREW],
    }));
    let overlays = Arc::new(Mutex::new(Vec::<String>::new()));
    let set_layout: SetLayout = {
        let overlays = overlays.clone();
        // As `InputServices::set_layout`: true when the overlay changed.
        Arc::new(move |overlay: &str| -> std::io::Result<bool> {
            let mut o = overlays.lock().unwrap();
            if o.last().map(String::as_str) == Some(overlay) {
                return Ok(false);
            }
            o.push(overlay.to_string());
            Ok(true)
        })
    };
    let broker = ImeBroker::new(Box::new(FakeDesktop(seen.clone())));
    broker.set_backend(Some(Backend {
        channel: channel.clone(),
        set_layout,
    }));
    Rig {
        broker,
        seen,
        channel,
        inputd: Some(inputd),
        received,
        overlays,
    }
}

fn rig() -> Rig {
    rig_with(true)
}

impl Rig {
    /// Opens a window as the window channel's owner does after
    /// `FromApp::Created`; the receiver is the app's end of its channel.
    fn open(&self, window: u64, uid: u32, pid: u32, hwnd: u64) -> Receiver<ToApp> {
        let (tx, rx) = mpsc::channel();
        let reply: Reply = Arc::new(move |m| {
            let _ = tx.send(m);
        });
        self.broker
            .open(
                WindowId(window),
                Registration {
                    package: format!("com.example.app{window}"),
                    uid,
                    pid,
                    hwnd,
                },
                reply,
            )
            .unwrap();
        rx
    }

    fn inputd(&self) -> &SeqPacket {
        self.inputd.as_deref().expect("andruna_inputd exited")
    }

    /// andruna_inputd exits: its end of the channel closes.
    fn inputd_exits(&mut self) {
        let p = self.inputd.take().expect("andruna_inputd exited");
        p.shutdown();
        // The reading thread lets go of its end.
        let t = Instant::now();
        while Arc::strong_count(&p) > 1 {
            assert!(t.elapsed() < WAIT, "the reader did not end");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Windows reports this foreground window.
    fn foreground(&self, hwnd: isize, pid: u32) {
        self.seen.lock().unwrap().foreground = Some(Foreground { hwnd, pid });
    }

    /// andruna_inputd reports the editor's uid; returns once sysd has it.
    fn editor(&self, uid: Option<u32>) {
        self.inputd()
            .send(&header(KIND_EDITOR, uid.unwrap_or(NO_EDITOR)), Send::Block)
            .unwrap();
        let t = Instant::now();
        while self.channel.editor_uid() != uid {
            assert!(t.elapsed() < WAIT, "sysd did not take the editor report");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// andruna_inputd answers a commit.
    fn answer(&self, kind: u16, seq: u32) {
        self.inputd().send(&header(kind, seq), Send::Block).unwrap();
    }

    /// The next message andruna_inputd read.
    fn got(&self) -> Got {
        decode(&self.received.recv_timeout(WAIT).expect("no IME message"))
    }

    /// andruna_inputd read nothing more.
    fn got_nothing(&self) {
        let r = self.received.recv_timeout(Duration::from_millis(150));
        assert!(
            r.is_err(),
            "andruna_inputd read {:?}",
            r.map(|m| decode(&m))
        );
    }

    fn send(&self, window: u64, message: FromApp) -> Result<Outcome, Invalid> {
        self.broker.handle(WindowId(window), true, message)
    }
}

fn dropped(reason: Refusal) -> Result<Outcome, Invalid> {
    Ok(Outcome::Dropped(reason))
}

fn commit(id: u32, text: &str) -> FromApp {
    FromApp::ImeCommit {
        id,
        text: text.into(),
    }
}

fn composing(text: &str) -> FromApp {
    FromApp::ImeEvent(ImeEvent::Composing {
        text: text.into(),
        cursor: text.encode_utf16().count() as i32,
        target: None,
    })
}

#[test]
fn text_of_the_focused_window_reaches_its_own_editor() {
    let rig = rig();
    let app = rig.open(1, UID_A, 500, 0x1000);
    rig.foreground(0x1000, 500);
    rig.editor(Some(UID_A));

    assert_eq!(
        rig.send(1, composing("\u{05E9}\u{05B8}")),
        Ok(Outcome::Forwarded)
    );
    assert_eq!(
        rig.got(),
        Got {
            uid: UID_A,
            seq: 0,
            op: 1,
            cursor: 2,
            text: "\u{05E9}\u{05B8}".into(),
        }
    );

    let hello = "\u{05E9}\u{05DC}\u{05D5}\u{05DD}";
    assert_eq!(rig.send(1, commit(7, hello)), Ok(Outcome::Forwarded));
    let got = rig.got();
    assert_eq!((got.uid, got.op, got.text.as_str()), (UID_A, 2, hello));
    assert_ne!(got.seq & BROKERED, 0);
    assert_eq!(rig.broker.waiting_commits(WindowId(1)), 1);
    // Not before the editor took it.
    assert!(app.try_recv().is_err());
    rig.answer(KIND_COMMIT_ACK, got.seq);
    assert_eq!(app.recv_timeout(WAIT), Ok(ToApp::ImeCommitted { id: 7 }));
    assert_eq!(rig.broker.waiting_commits(WindowId(1)), 0);

    assert_eq!(
        rig.send(1, FromApp::ImeEvent(ImeEvent::FinishComposing)),
        Ok(Outcome::Forwarded)
    );
    assert_eq!(rig.got().op, 3);
    assert_eq!(
        rig.send(1, FromApp::ImeEvent(ImeEvent::Commit { text: "x".into() })),
        Ok(Outcome::Forwarded)
    );
    let got = rig.got();
    assert_eq!((got.op, got.seq, got.text.as_str()), (2, 0, "x"));
    assert!(app.try_recv().is_err());
}

#[test]
fn text_of_a_window_without_the_focus_is_dropped() {
    let rig = rig();
    let app = rig.open(1, UID_A, 500, 0x1000);
    rig.editor(Some(UID_A));

    // No foreground window at all (a locked session).
    assert_eq!(rig.send(1, composing("a")), dropped(Refusal::NoForeground));
    // Another window has the foreground, also one of the same process.
    rig.foreground(0x2000, 600);
    assert_eq!(rig.send(1, commit(1, "a")), dropped(Refusal::NotForeground));
    assert_eq!(app.try_recv(), Ok(ToApp::ImeCommitted { id: 1 }));
    rig.foreground(0x1004, 500);
    assert_eq!(rig.send(1, commit(2, "a")), dropped(Refusal::NotForeground));
    assert_eq!(app.try_recv(), Ok(ToApp::ImeCommitted { id: 2 }));
    // The registered window is in the foreground, but sysd's window
    // manager does not consider it the focused task.
    rig.foreground(0x1000, 500);
    assert_eq!(
        rig.broker.handle(WindowId(1), false, commit(3, "a")),
        dropped(Refusal::TaskNotFocused)
    );
    assert_eq!(app.try_recv(), Ok(ToApp::ImeCommitted { id: 3 }));
    assert_eq!(
        rig.broker.handle(
            WindowId(1),
            false,
            FromApp::ImeEvent(ImeEvent::FinishComposing)
        ),
        dropped(Refusal::TaskNotFocused)
    );
    rig.got_nothing();
    assert_eq!(rig.channel.waiting_commits(), 0);
    // With the focus it goes through.
    assert_eq!(rig.send(1, composing("a")), Ok(Outcome::Forwarded));
    assert_eq!(rig.got().text, "a");
}

#[test]
fn a_registered_window_of_another_process_gives_no_focus() {
    let rig = rig();
    // App B (process 600) registered the window of app A (process 500)
    // and waits for the user to type there.
    let _a = rig.open(1, UID_A, 500, 0x1000);
    let b = rig.open(2, UID_B, 600, 0x1000);
    rig.foreground(0x1000, 500);
    rig.editor(Some(UID_A));
    assert_eq!(
        rig.send(2, commit(1, "typed by B")),
        Ok(Outcome::Dropped(Refusal::WindowOfAnotherProcess))
    );
    assert_eq!(b.try_recv(), Ok(ToApp::ImeCommitted { id: 1 }));
    // Nor when the editor is B's own.
    rig.editor(Some(UID_B));
    assert_eq!(
        rig.send(2, composing("b")),
        Ok(Outcome::Dropped(Refusal::WindowOfAnotherProcess))
    );
    rig.got_nothing();
}

#[test]
fn text_never_goes_to_an_editor_of_another_uid() {
    let rig = rig();
    let app = rig.open(1, UID_A, 500, 0x1000);
    rig.foreground(0x1000, 500);

    // No editor yet.
    assert_eq!(
        rig.send(1, commit(1, "a")),
        Ok(Outcome::Dropped(Refusal::NoEditor))
    );
    assert_eq!(app.try_recv(), Ok(ToApp::ImeCommitted { id: 1 }));
    // The editor of another app has the input connection (it started
    // input while A's window has the focus).
    rig.editor(Some(UID_B));
    assert_eq!(
        rig.send(1, commit(2, "secret")),
        Ok(Outcome::Dropped(Refusal::EditorOfAnotherUid))
    );
    assert_eq!(app.try_recv(), Ok(ToApp::ImeCommitted { id: 2 }));
    assert_eq!(
        rig.send(1, composing("secret")),
        Ok(Outcome::Dropped(Refusal::EditorOfAnotherUid))
    );
    // The system's editor is no app's target either.
    rig.editor(Some(1000));
    assert_eq!(
        rig.send(1, composing("secret")),
        Ok(Outcome::Dropped(Refusal::EditorOfAnotherUid))
    );
    rig.editor(None);
    assert_eq!(
        rig.send(1, composing("secret")),
        Ok(Outcome::Dropped(Refusal::NoEditor))
    );
    rig.got_nothing();

    // The editor changes after sysd's check: andruna_inputd refuses, and
    // the app is told that the commit is done with.
    rig.editor(Some(UID_A));
    assert_eq!(rig.send(1, commit(3, "late")), Ok(Outcome::Forwarded));
    let got = rig.got();
    assert_eq!(got.uid, UID_A);
    rig.answer(KIND_COMMIT_REFUSED, got.seq);
    assert_eq!(app.recv_timeout(WAIT), Ok(ToApp::ImeCommitted { id: 3 }));
    assert_eq!(rig.broker.waiting_commits(WindowId(1)), 0);
    assert_eq!(rig.channel.waiting_commits(), 0);
}

#[test]
fn a_sender_that_is_not_an_app_is_refused() {
    let rig = rig();
    let _app = rig.open(1, 1000, 500, 0x1000);
    rig.foreground(0x1000, 500);
    rig.editor(Some(1000));
    assert_eq!(
        rig.send(1, composing("a")),
        Ok(Outcome::Dropped(Refusal::SenderNotAnApp))
    );
    rig.got_nothing();
}

#[test]
fn commits_of_two_apps_with_the_same_id_do_not_mix() {
    let rig = rig();
    let a = rig.open(1, UID_A, 500, 0x1000);
    let b = rig.open(2, UID_B, 600, 0x2000);

    rig.foreground(0x1000, 500);
    rig.editor(Some(UID_A));
    assert_eq!(rig.send(1, commit(1, "a")), Ok(Outcome::Forwarded));
    let of_a = rig.got();
    assert_eq!((of_a.uid, of_a.text.as_str()), (UID_A, "a"));

    rig.foreground(0x2000, 600);
    rig.editor(Some(UID_B));
    assert_eq!(rig.send(2, commit(1, "b")), Ok(Outcome::Forwarded));
    let of_b = rig.got();
    assert_eq!((of_b.uid, of_b.text.as_str()), (UID_B, "b"));
    assert_ne!(of_a.seq, of_b.seq);

    // A lost the focus: its next commit is dropped and answered, the
    // first one still waits.
    assert_eq!(
        rig.send(1, commit(2, "a2")),
        Ok(Outcome::Dropped(Refusal::NotForeground))
    );
    assert_eq!(a.try_recv(), Ok(ToApp::ImeCommitted { id: 2 }));
    assert!(a.try_recv().is_err());

    rig.answer(KIND_COMMIT_ACK, of_b.seq);
    assert_eq!(b.recv_timeout(WAIT), Ok(ToApp::ImeCommitted { id: 1 }));
    assert!(a.try_recv().is_err());
    rig.answer(KIND_COMMIT_ACK, of_a.seq);
    assert_eq!(a.recv_timeout(WAIT), Ok(ToApp::ImeCommitted { id: 1 }));
    assert!(b.try_recv().is_err());
}

#[test]
fn waiting_commits_are_bounded_and_answered_after_the_wait() {
    let rig = rig();
    let app = rig.open(1, UID_A, 500, 0x1000);
    rig.foreground(0x1000, 500);
    rig.editor(Some(UID_A));
    let window = WindowId(1);
    let t0 = Instant::now();
    let at = |i: u32| t0 + Duration::from_millis(u64::from(i) * 4);

    // andruna_inputd answers none of them.
    for i in 0..MAX_PENDING_COMMITS {
        assert_eq!(
            rig.broker.handle_at(window, true, commit(i, "a"), at(i)),
            Ok(Outcome::Forwarded),
            "commit {i}"
        );
    }
    assert_eq!(
        rig.broker.waiting_commits(window),
        MAX_PENDING_COMMITS as usize
    );
    let mut seqs = Vec::new();
    for _ in 0..MAX_PENDING_COMMITS {
        seqs.push(rig.got().seq);
    }
    // One more is a violation of the protocol, as the window channel's
    // `Session` has it.
    let over = at(MAX_PENDING_COMMITS);
    assert_eq!(
        rig.broker.handle_at(window, true, commit(999, "a"), over),
        Err(Invalid::OutOfOrder("too many IME commits waiting"))
    );
    assert!(app.try_recv().is_err());
    rig.got_nothing();

    // After the wait sysd answers them itself, oldest first, and the
    // window can commit again.
    let late = over + COMMIT_WAIT;
    assert_eq!(
        rig.broker.handle_at(window, true, commit(1000, "b"), late),
        Ok(Outcome::Forwarded)
    );
    for i in 0..MAX_PENDING_COMMITS {
        assert_eq!(app.try_recv(), Ok(ToApp::ImeCommitted { id: i }));
    }
    assert!(app.try_recv().is_err());
    assert_eq!(rig.broker.waiting_commits(window), 1);
    assert_eq!(rig.channel.waiting_commits(), 1);
    let new = rig.got();
    assert_eq!(new.text, "b");
    // An answer that arrives after all is for nothing; the new commit's
    // answer is the next thing the app hears.
    rig.answer(KIND_COMMIT_ACK, seqs[0]);
    rig.answer(KIND_COMMIT_REFUSED, seqs[1]);
    rig.answer(KIND_COMMIT_ACK, new.seq);
    assert_eq!(app.recv_timeout(WAIT), Ok(ToApp::ImeCommitted { id: 1000 }));
    assert!(app.try_recv().is_err());
}

#[test]
fn the_tick_answers_unanswered_commits_of_a_quiet_window() {
    let rig = rig();
    let app = rig.open(1, UID_A, 500, 0x1000);
    rig.foreground(0x1000, 500);
    rig.editor(Some(UID_A));
    let window = WindowId(1);
    let t0 = Instant::now();
    assert_eq!(
        rig.broker.handle_at(window, true, commit(1, "a"), t0),
        Ok(Outcome::Forwarded)
    );
    let got = rig.got();
    // Before the wait the tick leaves it alone.
    rig.broker.tick_at(t0 + COMMIT_WAIT / 2);
    assert!(app.try_recv().is_err());
    assert_eq!(rig.broker.waiting_commits(window), 1);
    // After it, the app hears of it without sending anything more.
    rig.broker.tick_at(t0 + COMMIT_WAIT);
    assert_eq!(app.try_recv(), Ok(ToApp::ImeCommitted { id: 1 }));
    assert_eq!(rig.broker.waiting_commits(window), 0);
    assert_eq!(rig.channel.waiting_commits(), 0);
    // andruna_inputd's late answer is for nothing.
    rig.answer(KIND_COMMIT_ACK, got.seq);
    assert!(app.recv_timeout(Duration::from_millis(150)).is_err());
}

#[test]
fn a_flood_is_dropped_without_a_wait() {
    let rig = rig();
    let app = rig.open(1, UID_A, 500, 0x1000);
    rig.foreground(0x1000, 500);
    rig.editor(Some(UID_A));
    let window = WindowId(1);
    let now = Instant::now();
    let started = Instant::now();
    let mut forwarded = 0;
    let mut limited = 0;
    for _ in 0..20_000 {
        match rig.broker.handle_at(window, true, composing("flood"), now) {
            Ok(Outcome::Forwarded) => forwarded += 1,
            Ok(Outcome::Dropped(Refusal::RateLimited)) => limited += 1,
            // The pipe to andruna_inputd is full: also a drop, no wait.
            Ok(Outcome::Dropped(Refusal::ChannelFull)) => {}
            other => panic!("{other:?}"),
        }
    }
    assert!(forwarded <= BURST, "{forwarded}");
    assert_eq!(limited, 20_000 - BURST);
    assert!(started.elapsed() < WAIT);
    // A commit over the budget is dropped too, and answered.
    assert_eq!(
        rig.broker.handle_at(window, true, commit(5, "a"), now),
        Ok(Outcome::Dropped(Refusal::RateLimited))
    );
    assert_eq!(app.try_recv(), Ok(ToApp::ImeCommitted { id: 5 }));
    // The budget comes back with time.
    let later = now + Duration::from_secs(1);
    assert_eq!(
        rig.broker.handle_at(window, true, commit(6, "a"), later),
        Ok(Outcome::Forwarded)
    );
}

#[test]
fn text_over_the_protocols_limit_is_a_violation() {
    let rig = rig();
    let app = rig.open(1, UID_A, 500, 0x1000);
    rig.foreground(0x1000, 500);
    rig.editor(Some(UID_A));
    let long = "x".repeat(MAX_IME_TEXT + 1);
    assert_eq!(rig.send(1, commit(1, &long)), Err(Invalid::Field("text")));
    assert_eq!(rig.send(1, composing(&long)), Err(Invalid::Field("text")));
    assert_eq!(rig.send(1, commit(1, "")), Err(Invalid::Field("text")));
    assert!(app.try_recv().is_err());
    rig.got_nothing();
    // The largest text goes through whole.
    let most = "x".repeat(MAX_IME_TEXT);
    assert_eq!(rig.send(1, commit(2, &most)), Ok(Outcome::Forwarded));
    assert_eq!(rig.got().text.len(), MAX_IME_TEXT);
}

#[test]
fn without_input_services_or_their_uid_check_nothing_is_forwarded() {
    // An andruna_inputd that does not check the editor's uid.
    let old = rig_with(false);
    let app = old.open(1, UID_A, 500, 0x1000);
    old.foreground(0x1000, 500);
    old.editor(Some(UID_A));
    assert_eq!(
        old.send(1, commit(1, "a")),
        Ok(Outcome::Dropped(Refusal::NoUidCheck))
    );
    assert_eq!(app.try_recv(), Ok(ToApp::ImeCommitted { id: 1 }));
    old.got_nothing();

    // No andruna_inputd.
    let rig = rig();
    let app = rig.open(1, UID_A, 500, 0x1000);
    rig.foreground(0x1000, 500);
    rig.editor(Some(UID_A));
    rig.broker.set_backend(None);
    assert_eq!(
        rig.send(1, commit(1, "a")),
        Ok(Outcome::Dropped(Refusal::NoInputServices))
    );
    assert_eq!(app.try_recv(), Ok(ToApp::ImeCommitted { id: 1 }));
    assert_eq!(
        rig.send(1, FromApp::KeyboardLayout { hkl: HEBREW as u64 }),
        Ok(Outcome::LayoutKept)
    );
    rig.got_nothing();
}

#[test]
fn a_layout_is_used_only_when_windows_has_it_loaded() {
    let rig = rig();
    let _app = rig.open(1, UID_A, 500, 0x1000);
    rig.foreground(0x1000, 500);
    let layout = |hkl: u64| rig.send(1, FromApp::KeyboardLayout { hkl });
    let current = || rig.overlays.lock().unwrap().last().cloned();

    assert_eq!(layout(HEBREW as u64), Ok(Outcome::LayoutApplied));
    assert_eq!(current().as_deref(), Some("overlay of 0x40d040d"));
    assert_eq!(layout(HEBREW as u64), Ok(Outcome::LayoutUnchanged));

    // Russian exists in Windows, but the user did not load it; the map
    // stays the Hebrew one.
    assert_eq!(
        layout(0x0419_0419),
        Ok(Outcome::Dropped(Refusal::UnknownLayout))
    );
    // Not a handle value at all.
    assert_eq!(
        layout(0x1234_5678_0409_0409),
        Ok(Outcome::Dropped(Refusal::UnknownLayout))
    );
    assert_eq!(current().as_deref(), Some("overlay of 0x40d040d"));
    assert_eq!(rig.overlays.lock().unwrap().len(), 1);

    // The user loads it: now it is one of Windows' layouts.
    rig.seen.lock().unwrap().layouts.push(0x0419_0419);
    assert_eq!(layout(0x0419_0419), Ok(Outcome::LayoutApplied));
    assert_eq!(current().as_deref(), Some("overlay of 0x4190419"));
    assert_eq!(layout(US as u64), Ok(Outcome::LayoutApplied));
    assert_eq!(current().as_deref(), Some("overlay of 0x4090409"));
}

#[test]
fn the_map_follows_the_window_that_has_the_focus() {
    let rig = rig();
    let _a = rig.open(1, UID_A, 500, 0x1000);
    let _b = rig.open(2, UID_B, 600, 0x2000);
    let current = || rig.overlays.lock().unwrap().last().cloned();
    rig.foreground(0x1000, 500);
    assert_eq!(
        rig.send(1, FromApp::KeyboardLayout { hkl: US as u64 }),
        Ok(Outcome::LayoutApplied)
    );
    // B is in the background: its layout is noted, the map stays A's.
    assert_eq!(
        rig.send(2, FromApp::KeyboardLayout { hkl: HEBREW as u64 }),
        Ok(Outcome::LayoutKept)
    );
    assert_eq!(current().as_deref(), Some("overlay of 0x4090409"));
    // Told of a focus that Windows does not show, sysd changes nothing.
    assert_eq!(rig.broker.focused(WindowId(2), true), Outcome::LayoutKept);
    assert_eq!(current().as_deref(), Some("overlay of 0x4090409"));
    // B takes the focus.
    rig.foreground(0x2000, 600);
    assert_eq!(
        rig.broker.focused(WindowId(2), true),
        Outcome::LayoutApplied
    );
    assert_eq!(current().as_deref(), Some("overlay of 0x40d040d"));
    // Back to A without a word from the window manager: A's first text
    // brings its map back.
    rig.foreground(0x1000, 500);
    rig.editor(Some(UID_A));
    assert_eq!(rig.send(1, composing("a")), Ok(Outcome::Forwarded));
    assert_eq!(current().as_deref(), Some("overlay of 0x4090409"));
    assert_eq!(rig.overlays.lock().unwrap().len(), 3);
    assert_eq!(rig.send(1, composing("ab")), Ok(Outcome::Forwarded));
    assert_eq!(rig.overlays.lock().unwrap().len(), 3);
    // A layout flood costs the budget, not sysd's time.
    let now = Instant::now();
    let mut applied = 0;
    for _ in 0..1000 {
        let m = FromApp::KeyboardLayout { hkl: US as u64 };
        match rig.broker.handle_at(WindowId(1), true, m, now) {
            Ok(Outcome::LayoutUnchanged) => applied += 1,
            Ok(Outcome::Dropped(Refusal::RateLimited)) => {}
            other => panic!("{other:?}"),
        }
    }
    assert!(applied <= 8, "{applied}");
}

#[test]
fn windows_open_once_and_closed_windows_hear_nothing() {
    let rig = rig();
    let app = rig.open(1, UID_A, 500, 0x1000);
    rig.foreground(0x1000, 500);
    rig.editor(Some(UID_A));
    let reply: Reply = Arc::new(|_| {});
    let again = Registration {
        package: "com.example.other".into(),
        uid: UID_B,
        pid: 600,
        hwnd: 0x2000,
    };
    assert_eq!(
        rig.broker.open(WindowId(1), again.clone(), reply.clone()),
        Err(Invalid::OutOfOrder("second Created"))
    );
    // A window handle that is none.
    for hwnd in [0, 0x1_0000_0000] {
        let r = Registration {
            hwnd,
            ..again.clone()
        };
        assert_eq!(
            rig.broker.open(WindowId(3), r, reply.clone()),
            Err(Invalid::Field("hwnd"))
        );
    }
    assert!(matches!(
        rig.send(9, composing("a")),
        Err(Invalid::OutOfOrder(_))
    ));
    assert!(matches!(
        rig.send(9, FromApp::KeyboardLayout { hkl: US as u64 }),
        Err(Invalid::OutOfOrder(_))
    ));
    // Other messages are not this module's.
    assert_eq!(rig.send(1, FromApp::CloseRequested), Ok(Outcome::NotIme));
    assert_eq!(rig.send(9, FromApp::Shown), Ok(Outcome::NotIme));

    assert_eq!(rig.send(1, commit(1, "a")), Ok(Outcome::Forwarded));
    let got = rig.got();
    rig.broker.close(WindowId(1));
    assert_eq!(rig.channel.waiting_commits(), 0);
    rig.answer(KIND_COMMIT_ACK, got.seq);
    // The window's number can be used again, and the old answer is not
    // the new window's.
    let new = rig.open(1, UID_A, 500, 0x1000);
    assert_eq!(rig.send(1, commit(1, "b")), Ok(Outcome::Forwarded));
    let got = rig.got();
    rig.answer(KIND_COMMIT_ACK, got.seq);
    assert_eq!(new.recv_timeout(WAIT), Ok(ToApp::ImeCommitted { id: 1 }));
    assert!(new.try_recv().is_err());
    assert!(app.try_recv().is_err());
}

#[test]
fn andruna_inputd_going_away_releases_the_commits() {
    let mut rig = rig();
    let app = rig.open(1, UID_A, 500, 0x1000);
    rig.foreground(0x1000, 500);
    rig.editor(Some(UID_A));
    assert_eq!(rig.send(1, commit(4, "a")), Ok(Outcome::Forwarded));
    rig.got();
    rig.inputd_exits();
    assert_eq!(app.recv_timeout(WAIT), Ok(ToApp::ImeCommitted { id: 4 }));
    assert_eq!(rig.channel.editor_uid(), None);
    assert_eq!(rig.broker.waiting_commits(WindowId(1)), 0);
    // Without an editor nothing is forwarded any more.
    assert_eq!(rig.send(1, commit(5, "a")), dropped(Refusal::NoEditor));
    assert_eq!(app.try_recv(), Ok(ToApp::ImeCommitted { id: 5 }));
}

/// The path the window channel's owner runs for each frame of an app: the
/// bytes through `decode_untrusted` and the window's `Session`, then the
/// broker; answers go out through the `Session` again.
#[test]
fn frames_of_the_window_channel_drive_the_broker() {
    let rig = rig();
    let session = Arc::new(Mutex::new(Session::new()));
    let (tx, to_app) = mpsc::channel();
    let reply: Reply = {
        let session = session.clone();
        Arc::new(move |m| {
            // `Session::sent` counts the answered commit.
            assert!(session.lock().unwrap().sent(&m));
            let _ = tx.send(ToApp::decode(&m.encode()).unwrap());
        })
    };
    let frame = |m: FromApp| -> Result<Outcome, Invalid> {
        let m = FromApp::decode_untrusted(&m.encode())?;
        session.lock().unwrap().accept(&m)?;
        if let FromApp::Created { hwnd } = m {
            let r = Registration {
                package: "com.example.editor".into(),
                uid: UID_A,
                pid: 500,
                hwnd,
            };
            rig.broker.open(WindowId(1), r, reply.clone())?;
            return Ok(Outcome::NotIme);
        }
        rig.broker.handle(WindowId(1), true, m)
    };
    rig.editor(Some(UID_A));
    rig.foreground(0x000A_0B0C, 500);

    // Nothing before the window exists.
    assert!(matches!(
        frame(commit(1, "early")),
        Err(Invalid::OutOfOrder(_))
    ));
    assert_eq!(
        frame(FromApp::Created { hwnd: 0x000A_0B0C }),
        Ok(Outcome::NotIme)
    );
    assert_eq!(
        frame(FromApp::KeyboardLayout { hkl: HEBREW as u64 }),
        Ok(Outcome::LayoutApplied)
    );
    assert_eq!(frame(composing("\u{05D0}")), Ok(Outcome::Forwarded));
    assert_eq!(rig.got().text, "\u{05D0}");
    assert_eq!(frame(commit(1, "\u{05D0}\u{05D1}")), Ok(Outcome::Forwarded));
    let got = rig.got();
    rig.answer(KIND_COMMIT_ACK, got.seq);
    assert_eq!(to_app.recv_timeout(WAIT), Ok(ToApp::ImeCommitted { id: 1 }));
    // What the protocol's validation refuses never reaches the broker.
    assert_eq!(frame(commit(2, "a\u{0}b")), Err(Invalid::Field("text")));
    assert_eq!(
        frame(FromApp::KeyboardLayout { hkl: 0 }),
        Err(Invalid::Field("hkl"))
    );
    rig.got_nothing();
}
