//! The compositor's `InputChannel` against Android's own consumer: the
//! test is the input dispatcher (`InputChannelPublisher` on one end of a
//! sequenced-packet pair, ADR 0053), and the guest program
//! `input_consumer_test` (aosp/guest/input/tests) runs libinput's
//! `InputConsumer` under andruna-elf on the other end, which andruna-lx
//! gives it as a socket descriptor (`--host-fd`). The guest prints what it
//! consumed; the test compares it with what it published and measures the
//! time from publishing to the finished signal.
//!
//! Covered: keys through the Hebrew key character map (the overlay the
//! compositor generates from the Windows Hebrew layout on top of
//! Generic.kcm), shifted keys, focus, touch down / batched moves with
//! history and resampling / two pointers / up, mouse hover and buttons,
//! finished signals for every sequence number, the timeline reply, and the
//! consumer seeing the channel close.
//!
//! Needs the guest build (`python aosp/tools/build_guest.py input`) and
//! andruna-elf (`cargo build -p andruna-linker`, or `ANDRUNA_ELF`); skips
//! without them unless `ANDRUNA_REQUIRE_GUEST=1`.

use std::io::{BufRead, BufReader};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use andruna_compositor::android::{key, keycode, motion, source};
use andruna_compositor::clock;
use andruna_compositor::input::kcm;
use andruna_compositor::input::{
    InputEvent, KeyEvent, MotionEvent, MotionSample, PointerCoords, PointerProperties, device,
};
use andruna_compositor::input_channel::{InputChannelPublisher, Reply};
use andruna_seqpacket::SeqPacket;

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

fn key(action: i32, code: i32, scan: i32, meta: i32, t: i64) -> InputEvent {
    InputEvent::Key(KeyEvent {
        device_id: device::KEYBOARD,
        source: source::KEYBOARD,
        action,
        flags: 0,
        key_code: code,
        scan_code: scan,
        meta_state: meta,
        repeat_count: 0,
        down_time_ns: t,
        event_time_ns: t,
    })
}

fn touch(action: i32, down: i64, samples: Vec<(i64, Vec<(f32, f32)>)>) -> InputEvent {
    let n = samples[0].1.len();
    InputEvent::Motion(MotionEvent {
        device_id: device::TOUCHSCREEN,
        source: source::TOUCHSCREEN,
        action,
        action_button: 0,
        flags: 0,
        meta_state: 0,
        button_state: 0,
        classification: 0,
        down_time_ns: down,
        raw_offset: (100.0, 50.0),
        pointers: (0..n)
            .map(|i| PointerProperties {
                id: i as i32,
                tool_type: motion::TOOL_TYPE_FINGER,
            })
            .collect(),
        samples: samples
            .into_iter()
            .map(|(t, ps)| MotionSample {
                event_time_ns: t,
                coords: ps
                    .into_iter()
                    .map(|(x, y)| PointerCoords::xy(x, y).with(motion::AXIS_PRESSURE, 1.0))
                    .collect(),
            })
            .collect(),
    })
}

fn mouse(action: i32, buttons: i32, action_button: i32, t: i64, x: f32, y: f32) -> InputEvent {
    InputEvent::Motion(MotionEvent {
        device_id: device::MOUSE,
        source: source::MOUSE,
        action,
        action_button,
        flags: 0,
        meta_state: 0,
        button_state: buttons,
        classification: 0,
        down_time_ns: t,
        raw_offset: (0.0, 0.0),
        pointers: vec![PointerProperties {
            id: 0,
            tool_type: motion::TOOL_TYPE_MOUSE,
        }],
        samples: vec![MotionSample {
            event_time_ns: t,
            coords: vec![PointerCoords::xy(x, y)],
        }],
    })
}

/// Ends the guest if the test fails before it does.
struct KillOnDrop(std::process::Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

struct Guest {
    lines: mpsc::Receiver<String>,
}

impl Guest {
    fn line(&self) -> String {
        self.lines
            .recv_timeout(Duration::from_secs(10))
            .expect("guest output")
    }

    /// The next line that starts with `prefix` (others are kept in order
    /// for nothing: the guest prints only event lines).
    fn expect(&self, prefix: &str) -> Vec<String> {
        let l = self.line();
        assert!(l.starts_with(prefix), "expected {prefix}, got {l:?}");
        l.split_whitespace().map(String::from).collect()
    }
}

fn num(v: &[String], i: usize) -> f64 {
    v[i].parse()
        .unwrap_or_else(|_| panic!("field {i} of {v:?}"))
}

#[test]
fn input_consumer_in_a_guest_process() {
    let out = repo().join("out/guest").join(arch());
    let sysroot = out.join("system-root");
    let prog = sysroot.join("bin/input_consumer_test");
    let required = std::env::var("ANDRUNA_REQUIRE_GUEST").as_deref() == Ok("1");
    let Some(elf) = andruna_elf().filter(|_| prog.exists()) else {
        assert!(!required, "guest build or andruna-elf missing");
        eprintln!("skipped: no {} or andruna-elf", prog.display());
        return;
    };
    // The Hebrew layout as Windows defines it, as the compositor's overlay.
    let Some(hebrew) = kcm::for_windows_layout("0000040D") else {
        assert!(!required, "no Hebrew keyboard layout");
        eprintln!("skipped: Windows has no Hebrew layout");
        return;
    };

    // Inside the build tree (target/tmp), never outside the repository.
    let root =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("input-guest-{}", std::process::id()));
    let kc = root.join("system/usr/keychars");
    std::fs::create_dir_all(&kc).unwrap();
    std::fs::create_dir_all(root.join("data/local/tmp")).unwrap();
    std::fs::copy(
        sysroot.join("usr/keychars/Generic.kcm"),
        kc.join("Generic.kcm"),
    )
    .unwrap();
    std::fs::write(root.join("data/local/tmp/hebrew.kcm"), &hebrew).unwrap();

    let (disp, app) = SeqPacket::pair().unwrap();
    let inherit = app.inheritable_handle().unwrap();
    drop(app);
    let (wake_tx, wake_rx) = mpsc::channel::<()>();
    let wake = std::sync::Mutex::new(wake_tx);
    let mut p = InputChannelPublisher::new(
        disp,
        Some(Box::new(move || {
            let _ = wake.lock().unwrap().send(());
        })),
    )
    .unwrap();

    let child = Command::new(&elf)
        .arg("run")
        .arg("-L")
        .arg(sysroot.join("lib64"))
        .arg("--root")
        .arg(&root)
        .arg("--host-fd")
        .arg(format!("3={}", inherit.as_raw_handle() as usize))
        .arg(&prog)
        .args([
            "3",
            "/system/usr/keychars/Generic.kcm",
            "/data/local/tmp/hebrew.kcm",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    drop(inherit);
    let (tx, rx) = mpsc::channel();
    let mut child = KillOnDrop(child);
    let stdout = child.0.stdout.take().unwrap();
    std::thread::spawn(move || {
        for l in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx.send(l).is_err() {
                break;
            }
        }
    });
    let g = Guest { lines: rx };
    assert_eq!(g.line(), "READY");

    let mut latencies: Vec<i64> = Vec::new();
    let mut collect = |p: &mut InputChannelPublisher, want: usize| -> Vec<Reply> {
        let mut v = Vec::new();
        let end = Instant::now() + Duration::from_secs(10);
        while v
            .iter()
            .filter(|r| matches!(r, Reply::Finished { .. }))
            .count()
            < want
        {
            let _ = wake_rx.recv_timeout(Duration::from_millis(50));
            v.extend(p.take_replies());
            assert!(Instant::now() < end, "replies so far: {v:?}");
        }
        for r in &v {
            if let Reply::Finished {
                latency_ns,
                handled,
                ..
            } = r
            {
                assert!(handled);
                latencies.push(*latency_ns);
            }
        }
        v
    };

    // Focus, then keys through the Hebrew map.
    let now = clock::uptime_ns;
    let focus_id = p
        .publish(&InputEvent::Focus { has_focus: true }, now())
        .unwrap();
    assert_eq!(g.expect("FOCUS"), ["FOCUS", "1"]);
    let r = collect(&mut p, 1);
    // The first event's timeline (ViewRootImpl's reportTimeline).
    let tl = r.iter().find_map(|r| match r {
        Reply::Timeline {
            event_id,
            gpu_completed_ns,
            present_ns,
        } => Some((*event_id, *gpu_completed_ns, *present_ns)),
        _ => None,
    });
    let tl = tl.or_else(|| {
        let _ = wake_rx.recv_timeout(Duration::from_secs(2));
        p.take_replies().into_iter().find_map(|r| match r {
            Reply::Timeline {
                event_id,
                gpu_completed_ns,
                present_ns,
            } => Some((event_id, gpu_completed_ns, present_ns)),
            _ => None,
        })
    });
    let (tl_id, gpu, present) = tl.expect("timeline reply");
    assert_eq!(tl_id, focus_id);
    assert!(present > gpu);

    let shift = key::META_SHIFT_ON | key::META_SHIFT_LEFT_ON;
    let keys = [
        // key code, scan code, meta, character
        (keycode::A, 30, 0, 0x05E9),     // shin
        (keycode::T, 20, 0, 0x05D0),     // alef
        (keycode::COMMA, 51, 0, 0x05EA), // tav
        (keycode::A, 30, shift, 'A' as i32),
        (keycode::NUM_1, 2, 0, '1' as i32),
        (keycode::SPACE, 57, 0, ' ' as i32),
    ];
    for &(code, scan, meta, ch) in &keys {
        let t = now();
        p.publish(&key(key::ACTION_DOWN, code, scan, meta, t), t)
            .unwrap();
        let v = g.expect("KEY");
        assert_eq!(
            v[1..]
                .iter()
                .map(|s| s.parse::<i32>().unwrap())
                .collect::<Vec<_>>(),
            [
                key::ACTION_DOWN,
                code,
                scan,
                meta,
                0,
                device::KEYBOARD,
                source::KEYBOARD as i32,
                ch
            ],
            "{v:?}"
        );
        p.publish(&key(key::ACTION_UP, code, scan, meta, t + 1000), now())
            .unwrap();
        let v = g.expect("KEY");
        assert_eq!(v[1], "1");
    }
    collect(&mut p, keys.len() * 2);

    // Touch: down, a move with three samples (one batch with history,
    // taken at the next frame), a second pointer, up.
    // Sample times in the past, as the frames that consume them come later.
    let t0 = now() - 100_000_000;
    p.publish(
        &touch(motion::ACTION_DOWN, t0, vec![(t0, vec![(10.0, 20.0)])]),
        now(),
    )
    .unwrap();
    let v = g.expect("MOTION");
    assert_eq!(
        &v[1..5],
        ["0", &(source::TOUCHSCREEN as i32).to_string(), "3", "1"]
    );
    assert_eq!((num(&v, 6), num(&v, 7)), (10.0, 20.0), "{v:?}");
    // getRawX: the window's position on the display added.
    assert_eq!((num(&v, 12), num(&v, 13)), (110.0, 70.0), "{v:?}");
    let ms = 4_000_000;
    p.publish(
        &touch(
            motion::ACTION_MOVE,
            t0,
            vec![
                (t0 + ms, vec![(12.0, 22.0)]),
                (t0 + 2 * ms, vec![(14.0, 24.0)]),
                (t0 + 3 * ms, vec![(16.0, 26.0)]),
            ],
        ),
        now(),
    )
    .unwrap();
    // One MotionEvent for the batch: the history holds the earlier samples
    // (and the current one may be resampled toward the frame time).
    let v = g.expect("MOTION");
    assert_eq!(v[1], "2", "{v:?}");
    let hist = num(&v, 5) as usize;
    assert!(hist >= 2, "batched with history: {v:?}");
    let x = num(&v, 6);
    assert!((16.0..=30.0).contains(&x), "{v:?}");
    let resampled_move = v[11] == "1";
    let t1 = t0 + 3 * ms;
    p.publish(
        &touch(
            motion::with_index(motion::ACTION_POINTER_DOWN, 1),
            t0,
            vec![(t1 + ms, vec![(16.0, 26.0), (50.0, 60.0)])],
        ),
        now(),
    )
    .unwrap();
    let v = g.expect("MOTION");
    assert_eq!((v[1].as_str(), v[4].as_str()), ("261", "2"), "{v:?}");
    assert_eq!((num(&v, 14), num(&v, 15)), (50.0, 60.0), "{v:?}");
    p.publish(
        &touch(
            motion::with_index(motion::ACTION_POINTER_UP, 1),
            t0,
            vec![(t1 + 2 * ms, vec![(16.0, 26.0), (50.0, 60.0)])],
        ),
        now(),
    )
    .unwrap();
    assert_eq!(g.expect("MOTION")[1], "262");
    p.publish(
        &touch(
            motion::ACTION_UP,
            t0,
            vec![(t1 + 3 * ms, vec![(16.0, 26.0)])],
        ),
        now(),
    )
    .unwrap();
    assert_eq!(g.expect("MOTION")[1], "1");
    collect(&mut p, 3 + 3 + 1);

    // Mouse: hover, press with the primary button, release.
    let t = now();
    p.publish(&mouse(motion::ACTION_HOVER_MOVE, 0, 0, t, 5.0, 6.0), t)
        .unwrap();
    let v = g.expect("MOTION");
    assert_eq!((v[1].as_str(), v[9].as_str()), ("7", "3"), "{v:?}");
    p.publish(
        &mouse(
            motion::ACTION_DOWN,
            motion::BUTTON_PRIMARY,
            0,
            t + 1,
            5.0,
            6.0,
        ),
        now(),
    )
    .unwrap();
    let v = g.expect("MOTION");
    assert_eq!((v[1].as_str(), v[10].as_str()), ("0", "1"), "{v:?}");
    p.publish(
        &mouse(
            motion::ACTION_BUTTON_PRESS,
            motion::BUTTON_PRIMARY,
            motion::BUTTON_PRIMARY,
            t + 2,
            5.0,
            6.0,
        ),
        now(),
    )
    .unwrap();
    assert_eq!(g.expect("MOTION")[1], "11");
    p.publish(&mouse(motion::ACTION_UP, 0, 0, t + 3, 5.0, 6.0), now())
        .unwrap();
    assert_eq!(g.expect("MOTION")[1], "1");
    collect(&mut p, 4);
    assert_eq!(p.pending(), 0);

    // Latency: publish to finished, one event at a time.
    let mut single = Vec::new();
    for i in 0..200 {
        let t = now();
        p.publish(&key(key::ACTION_DOWN, keycode::A, 30, 0, t), t)
            .unwrap();
        g.expect("KEY");
        let r = collect(&mut p, 1);
        if let Some(Reply::Finished { latency_ns, .. }) =
            r.iter().find(|r| matches!(r, Reply::Finished { .. }))
            && i >= 10
        {
            single.push(*latency_ns);
        }
        p.publish(&key(key::ACTION_UP, keycode::A, 30, 0, t), now())
            .unwrap();
        g.expect("KEY");
        collect(&mut p, 1);
    }
    single.sort_unstable();
    let pct = |v: &[i64], q: f64| v[((v.len() - 1) as f64 * q) as usize] as f64 / 1000.0;
    println!(
        "publish -> guest InputConsumer -> finished: median {:.1} us, p90 {:.1} us, p99 {:.1} us ({} keys); resampled move: {resampled_move}",
        pct(&single, 0.5),
        pct(&single, 0.9),
        pct(&single, 0.99),
        single.len()
    );

    // Closing the channel: the consumer sees DEAD_OBJECT.
    drop(p);
    assert_eq!(g.line(), "CLOSED");
    let st = child.0.wait().unwrap();
    assert!(st.success(), "{st:?}");
    let _ = std::fs::remove_dir_all(&root);
    let _ = latencies;
}
