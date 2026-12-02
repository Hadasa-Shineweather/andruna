//! Giant Stopwatch's tones through the production path (ADR 0114): the app
//! sweep's `omegacentauri.mobi.simplestopwatch` 1.31 (MIT) in its task
//! window. The app builds static AudioTracks (2000 Hz, 22050 Hz mono) in
//! onResume. With the window's focus posted (WM_SETFOCUS), Volume Down
//! (posted to the task window, as the keyboard stack would deliver it) sets a 3 s start delay, Volume Up starts the
//! stopwatch: after the countdown the app plays its 600 ms start tone
//! (`stop(); reloadStaticData(); play()`). The test captures the default
//! output by loopback and checks the tone's frequency and length.
//!
//! Needs what tests/window_interaction.rs needs, the APK in the app
//! sweep's cache (`ANDRUNA_SWEEP_CACHE`, default `.cache/app-sweep`) and an
//! active audio output; skipped without them unless
//! `ANDRUNA_REQUIRE_AUDIO=1`. It opens a window on the desktop and plays a
//! short tone.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use andruna_compositor::sys::{inject, win};
use andruna_media::analysis::{self, Loopback};
use andruna_sysd::apps::store::{DatabaseStore, RecordStore};
use andruna_sysd::binder::{Binder, ServiceManagerConfig};
use andruna_sysd::input::{InputConfig, InputServices, InputSetup};
use andruna_sysd::supervisor::FrameworkRuntime;
use andruna_sysd::{Activity, Layout, Supervisor};

mod common;

const PACKAGE: &str = "omegacentauri.mobi.simplestopwatch";
const APK: &str = "omegacentauri.mobi.simplestopwatch_31.apk";
const SHA256: &str = "a3634375d4455dc6dbb8f5347970f7e0362d52bc3da1a92d4f4ecf7f13a18e1f";
const WM_KEYDOWN: u32 = 0x100;
const WM_KEYUP: u32 = 0x101;
const WM_SETFOCUS: u32 = 0x0007;
const VK_VOLUME_DOWN: usize = 0xAE;
const VK_VOLUME_UP: usize = 0xAF;

fn skip(what: &str) {
    if std::env::var_os("ANDRUNA_REQUIRE_AUDIO").is_some() {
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

fn key(hwnd: win::Hwnd, vk: usize, scan: u16) {
    inject::post(hwnd, WM_KEYDOWN, vk, inject::key_lparam(scan, true)).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    inject::post(hwnd, WM_KEYUP, vk, inject::key_lparam(scan, false)).unwrap();
}

fn sha256(p: &Path) -> String {
    use std::process::Command;
    let o = Command::new("certutil")
        .args(["-hashfile", &p.display().to_string(), "SHA256"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase())
        .unwrap_or_default();
    o.lines().nth(1).unwrap_or("").replace(' ', "")
}

#[test]
fn giant_stopwatch_plays_its_start_tone() {
    let apk = std::env::var_os("ANDRUNA_SWEEP_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| common::repo().join(".cache").join("app-sweep"))
        .join(APK);
    if !apk.is_file() || sha256(&apk) != SHA256 {
        skip(&format!(
            "{} is not in the app sweep's cache",
            apk.display()
        ));
        return;
    }
    if andruna_media::devices::default_device(false).is_none() {
        skip("no audio output on this machine");
        return;
    }
    let Some((art, _)) = common::guest() else {
        return;
    };
    let system = std::env::var_os("ANDRUNA_SYSTEM_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| common::repo().join(r"out\guest\x64\system-root"));
    if let Err(e) = andruna_sysd::framework_files(&art) {
        skip(&format!("the framework is not staged: {e}"));
        return;
    }
    let Some(app) = common::app_exe_quiet() else {
        common::missing("andruna-app.exe");
        return;
    };
    let Some(sm_cfg) =
        ServiceManagerConfig::in_system_root(app.with_file_name("andruna-elf.exe"), &system)
            .filter(|c| c.elf_runner.is_file())
    else {
        skip("servicemanager or andruna-elf is not built");
        return;
    };
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("andruna-sysd-stopwatch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let _ = andruna_sysd::log::init(&root, "sysd");
    eprintln!("log: {}", root.join("sysd.log").display());
    let layout = Layout::new(root.clone());
    let Some(config) = common::host_config(&root, &art, true) else {
        return;
    };
    common::stage_graphics(&system, &config.exe);
    win::init_thread();

    let binder = Binder::start(&format!(
        r"\\.\pipe\Andruna.binder.stopwatch.{}",
        std::process::id()
    ))
    .unwrap();
    let sm = KillOnDrop(
        binder
            .start_servicemanager(&sm_cfg, &root.join("servicemanager-root"))
            .expect("servicemanager starts"),
    );
    let inputd = InputConfig::beside(&sm_cfg).map(|cfg| {
        Arc::new(
            InputServices::start(
                &binder,
                &cfg,
                &root.join("inputd-root"),
                &InputSetup::current(),
            )
            .expect("andruna_inputd starts"),
        )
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
    supervisor.windows().set_input_services(inputd.clone());
    supervisor.enable_framework(FrameworkRuntime::new(
        binder.server().clone(),
        system
            .join("lib64")
            .is_dir()
            .then(|| std::path::absolute(&system).unwrap()),
        vec!["servicemanager.ready=true".into()],
    ));
    let report = store.install(&[apk]).expect("install");
    assert_eq!(report.record.package, PACKAGE);

    supervisor.start(PACKAGE).expect("start");
    let window = supervisor
        .windows()
        .window_of(PACKAGE)
        .expect("a task window");
    supervisor
        .wait_resumed(PACKAGE, Duration::from_secs(180))
        .expect("the activity resumed");
    supervisor
        .windows()
        .first_frame(window, Duration::from_secs(60))
        .expect("the first frame");
    let hwnd = win::Hwnd(supervisor.windows().native_window(window).expect("hwnd"));
    // Android gives keys to the focused window only: WM_SETFOCUS, the
    // message Windows sends a window that gains the keyboard focus, posted
    // a few times (one that arrives while the window is still being set up
    // can be followed by its initial unfocused state). No other window is
    // touched and the foreground does not change.
    for _ in 0..6 {
        inject::post(hwnd, WM_SETFOCUS, 0, 0).unwrap();
        std::thread::sleep(Duration::from_millis(400));
    }

    let mut lb = Loopback::start().expect("loopback capture of the default output");
    lb.record(Duration::from_millis(300));
    // Idle: Volume Down cycles the start delay to 3 s; Volume Up starts.
    key(hwnd, VK_VOLUME_DOWN, 0xE02E);
    std::thread::sleep(Duration::from_millis(500));
    let t = Instant::now();
    key(hwnd, VK_VOLUME_UP, 0xE030);
    lb.record(Duration::from_millis(5500));
    // Stop the stopwatch.
    key(hwnd, VK_VOLUME_UP, 0xE030);
    println!("captured {} ms after the start", t.elapsed().as_millis());

    let log = std::fs::read_to_string(root.join("sysd.log")).unwrap_or_default();
    assert!(
        !log.contains(&format!("event=app_crashed package={PACKAGE}")),
        "the app crashed:\n{log}"
    );
    assert!(
        !log.contains("no audio output on this device"),
        "an AudioTrack was not created"
    );
    let s = lb.samples();
    let segs = analysis::segments(s, lb.rate, 0.005, 40);
    let mut start_tone = false;
    for &(a, b) in &segs {
        let part = &s[a..b];
        let f = analysis::frequency(part, lb.rate);
        let ms = (b - a) as f64 * 1000.0 / f64::from(lb.rate);
        println!(
            "sound at {:.3} s for {ms:.0} ms: {f:?} Hz, rms {:.4}",
            a as f64 / f64::from(lb.rate),
            analysis::rms(part)
        );
        if f.is_some_and(|f| (f - 2000.0).abs() < 20.0) && (ms - 600.0).abs() < 60.0 {
            start_tone = true;
        }
    }
    assert!(
        start_tone,
        "no 600 ms 2000 Hz start tone in the loopback capture"
    );

    supervisor.shutdown();
    drop(inputd);
    drop(sm);
    let _ = std::fs::remove_dir_all(&root);
}
