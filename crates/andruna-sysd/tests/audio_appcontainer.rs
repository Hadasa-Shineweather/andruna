//! Audio output from inside a package's AppContainer (ADR 0114): the
//! `andruna-audio` tool (andruna-media) plays a tone through WASAPI in the
//! container, with no capability beyond the runtime one, and the test
//! process captures the default output by loopback and checks the tone's
//! frequency. Also: the container's session volume is readable, and what
//! the container does not stop: it captures another process's sound by
//! loopback and opens the microphone (ADR 0114).
//!
//! Needs `andruna-audio.exe` (`cargo build -p andruna-media`) next to the
//! test's target directory and an active audio output; skipped without
//! them unless `ANDRUNA_REQUIRE_AUDIO=1`.

use std::io::Read;
use std::os::windows::io::AsHandle;
use std::path::{Path, PathBuf};
use std::time::Duration;

use andruna_media::analysis::{self, Loopback};
use andruna_sysd::Layout;
use andruna_sysd::appcontainer::{self, Capability, Launch, Salt, Sandbox};

fn skip(what: &str) {
    if std::env::var_os("ANDRUNA_REQUIRE_AUDIO").is_some() {
        panic!("{what}");
    }
    eprintln!("skipped: {what}");
}

fn audio_exe() -> Option<PathBuf> {
    // target/<profile>/deps/<test>.exe -> target/<profile>/andruna-audio.exe
    let exe = std::env::current_exe().ok()?;
    let p = exe.parent()?.parent()?.join("andruna-audio.exe");
    p.is_file().then_some(p)
}

struct Pkg {
    layout: Layout,
    name: String,
    salt: Salt,
    sb: Sandbox,
}

impl Drop for Pkg {
    fn drop(&mut self) {
        let _ = appcontainer::uninstall(&self.name, &self.salt);
        let _ = std::fs::remove_dir_all(&self.layout.root);
    }
}

fn run(pkg: &Pkg, exe: &Path, args: &[&str]) -> (Option<u32>, String, String) {
    let caps = appcontainer::capabilities_for::<&str>(&[]);
    run_as(pkg, exe, args, &caps, Some(false))
}

/// Runs `exe` in the package's container with these capabilities, as a
/// less privileged container (LPAC) or not.
fn run_as(
    pkg: &Pkg,
    exe: &Path,
    args: &[&str],
    caps: &[Capability],
    less_privileged: Option<bool>,
) -> (Option<u32>, String, String) {
    let (mut out_r, out_w) = std::io::pipe().unwrap();
    let (mut err_r, err_w) = std::io::pipe().unwrap();
    let data = appcontainer::data_dir(&pkg.layout, &pkg.name);
    let temp = data.join("tmp");
    std::fs::create_dir_all(&temp).unwrap();
    let mut env = appcontainer::container_environment(&temp);
    if std::env::var_os("ANDRUNA_AUDIO_TRACE").is_some() {
        env.push("ANDRUNA_AUDIO_TRACE=1".into());
    }
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let p = appcontainer::launch(&Launch {
        sandbox: &pkg.sb,
        capabilities: caps,
        exe,
        args: &args,
        stdio: [None, Some(out_w.as_handle()), Some(err_w.as_handle())],
        inherit: &[],
        job: None,
        environment: Some(&env),
        handle_env: None,
        current_dir: Some(&data),
        suspended: false,
        less_privileged,
    })
    .unwrap();
    drop((out_w, err_w));
    let t = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err_r.read_to_string(&mut s);
        s
    });
    let mut stdout = String::new();
    let _ = out_r.read_to_string(&mut stdout);
    let code = p.wait(Duration::from_secs(60)).unwrap();
    if code.is_none() {
        p.kill();
    }
    let stderr = t.join().unwrap();
    eprintln!("{args:?}: exit {code:?}\n--- stdout\n{stdout}--- stderr\n{stderr}");
    (code, stdout, stderr)
}

#[test]
fn a_contained_process_plays_through_wasapi() {
    let Some(src) = audio_exe() else {
        skip("andruna-audio.exe is not built (cargo build -p andruna-media)");
        return;
    };
    if andruna_media::devices::default_device(false).is_none() {
        skip("no audio output on this machine");
        return;
    }
    let name = format!("org.andruna.test.audio.p{}", std::process::id());
    // Inside the build tree, never outside the repository.
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("andruna-audio-ac-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let layout = Layout::new(root.clone());
    let salt = Salt::generate().unwrap();
    let sb = appcontainer::install(&layout, &name, &salt).unwrap();
    let pkg = Pkg {
        layout,
        name,
        salt,
        sb,
    };
    let install = root.join("install");
    std::fs::create_dir_all(&install).unwrap();
    let exe = install.join("andruna-audio.exe");
    std::fs::copy(&src, &exe).unwrap();
    appcontainer::grant_runtime(&install).unwrap();

    let mut lb = Loopback::start().expect("loopback capture of the default output");
    let (code, stdout, _) = run(
        &pkg,
        &exe,
        &[
            "tone", "--hz", "660", "--ms", "700", "--amp", "0.05", "--rate", "48000",
        ],
    );
    lb.record(Duration::from_millis(200));
    assert_eq!(code, Some(0));
    assert!(stdout.contains("played 33600 frames"), "{stdout}");
    let s = lb.samples();
    let f = analysis::frequency(s, lb.rate).expect("a tone in the loopback capture");
    println!("loopback: {} samples, {f:.2} Hz", s.len());
    assert!((f - 660.0).abs() < 3.0, "{f} Hz");
    // The tone's own stretch (the capture also has silence around it).
    let segs = analysis::segments(s, lb.rate, 0.005, 100);
    let (a, b) = *segs.iter().max_by_key(|(a, b)| b - a).expect("a sound");
    let r = analysis::tone_ratio(&s[a..b], lb.rate, 660.0);
    println!(
        "tone ratio {r:.3} over {} ms",
        (b - a) * 1000 / lb.rate as usize
    );
    assert!(r > 0.8, "{r}");

    // The session volume (the app's entry in the volume mixer).
    let (code, stdout, _) = run(&pkg, &exe, &["volume"]);
    assert_eq!(code, Some(0));
    assert!(stdout.contains("session Some("), "{stdout}");

    // What the container does not stop (ADR 0114, "Capture and the
    // container"): with no capability beyond the runtime one, a contained
    // process captures what another process plays (loopback of the default
    // output) and opens the default microphone. Andruna's host functions
    // refuse capture to guest code for this reason; this check records the
    // Windows behavior the ADR's analysis rests on, so that a change in it
    // (a Windows update, a token change) is noticed.
    let player = std::thread::spawn(|| {
        let s = andruna_media::Stream::open(andruna_media::Config {
            direction: andruna_media::Direction::Output,
            rate: 48_000,
            channels: 1,
            encoding: andruna_media::Encoding::Pcm16,
            capacity_frames: 0,
            low_latency: false,
            disconnect_on_change: false,
        })
        .unwrap();
        let pcm = analysis::sine_i16(770.0, 48_000, 0.05, 48_000 * 3, 1);
        let b: Vec<u8> = pcm.iter().flat_map(|v| v.to_le_bytes()).collect();
        s.start();
        s.write(&b, None).unwrap();
        s.stop();
        std::thread::sleep(Duration::from_millis(500));
    });
    std::thread::sleep(Duration::from_millis(300));
    let (code, out, _) = run(&pkg, &exe, &["record", "--ms", "1500"]);
    assert_eq!(code, Some(0));
    assert!(
        out.contains("Some(770.0) Hz"),
        "the container did not capture another process's sound: {out}"
    );
    let (code, out, _) = run(&pkg, &exe, &["capture", "--ms", "500"]);
    assert_eq!(code, Some(0), "the microphone did not open: {out}");
    assert!(out.contains("capture: 24000 frames"), "{out}");
    player.join().unwrap();
}

/// Plays a 770 Hz tone from this (uncontained) process for about 3 s, so a
/// loopback capture has something to hear.
fn play_770() -> std::thread::JoinHandle<()> {
    std::thread::spawn(|| {
        let s = andruna_media::Stream::open(andruna_media::Config {
            direction: andruna_media::Direction::Output,
            rate: 48_000,
            channels: 1,
            encoding: andruna_media::Encoding::Pcm16,
            capacity_frames: 0,
            low_latency: false,
            disconnect_on_change: false,
        })
        .unwrap();
        let pcm = analysis::sine_i16(770.0, 48_000, 0.05, 48_000 * 3, 1);
        let b: Vec<u8> = pcm.iter().flat_map(|v| v.to_le_bytes()).collect();
        s.start();
        s.write(&b, None).unwrap();
        s.stop();
        std::thread::sleep(Duration::from_millis(500));
    })
}

/// A package installed with andruna-audio.exe in its install directory.
fn lpac_package(tag: &str) -> Option<(Pkg, PathBuf, PathBuf)> {
    let Some(src) = audio_exe() else {
        skip("andruna-audio.exe is not built (cargo build -p andruna-media)");
        return None;
    };
    if andruna_media::devices::default_device(false).is_none() {
        skip("no audio output on this machine");
        return None;
    }
    let name = format!("org.andruna.test.{tag}.p{}", std::process::id());
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("andruna-audio-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let layout = Layout::new(root.clone());
    let salt = Salt::generate().unwrap();
    let sb = appcontainer::install(&layout, &name, &salt).unwrap();
    let install = root.join("install");
    std::fs::create_dir_all(&install).unwrap();
    let exe = install.join("andruna-audio.exe");
    std::fs::copy(&src, &exe).unwrap();
    appcontainer::grant_runtime(&install).unwrap();
    let pkg = Pkg {
        layout,
        name,
        salt,
        sb,
    };
    Some((pkg, exe, root))
}

/// A less privileged AppContainer (LPAC, ADR 0114) plays: with
/// [`appcontainer::LPAC_CAPABILITIES`], which `launch` adds, output and
/// the app's session volume work.
#[test]
fn a_less_privileged_container_plays() {
    let Some((pkg, exe, _root)) = lpac_package("lpac") else {
        return;
    };
    let plain = appcontainer::capabilities_for::<&str>(&[]);
    let mut lb = Loopback::start().expect("loopback capture of the default output");
    let (code, stdout, _) = run_as(
        &pkg,
        &exe,
        &[
            "tone", "--hz", "660", "--ms", "700", "--amp", "0.05", "--rate", "48000",
        ],
        &plain,
        Some(true),
    );
    lb.record(Duration::from_millis(200));
    assert_eq!(code, Some(0), "no output in LPAC: {stdout}");
    assert!(stdout.contains("played 33600 frames"), "{stdout}");
    let f = analysis::frequency(lb.samples(), lb.rate).expect("a tone in the loopback capture");
    println!("lpac output: {f:.2} Hz");
    assert!((f - 660.0).abs() < 3.0, "{f} Hz");
    let (code, stdout, _) = run_as(&pkg, &exe, &["volume"], &plain, Some(true));
    assert_eq!(code, Some(0));
    assert!(stdout.contains("session Some("), "{stdout}");
}

/// The measurement behind ADR 0114's maintainer decision, run by hand
/// (`--ignored`, it plays a tone): in a less privileged container,
/// without and with the `microphone` capability, whether loopback capture
/// of another process's sound and the default microphone open. Measured
/// 2026-12-02: both open in every case (the audio service does not check
/// the token of a process without a package identity), so LPAC does not
/// guard capture and sysd brokers it instead.
#[test]
#[ignore]
fn lpac_capture_measurement() {
    let Some((pkg, exe, _root)) = lpac_package("lpacm") else {
        return;
    };
    let plain = appcontainer::capabilities_for::<&str>(&[]);
    let player = play_770();
    std::thread::sleep(Duration::from_millis(300));
    for mic in [false, true] {
        let mut caps = plain.clone();
        if mic {
            caps.push(Capability::Named("microphone"));
        }
        for args in [
            &["record", "--ms", "300"][..],
            &["capture", "--ms", "300"][..],
        ] {
            let (code, out, err) = run_as(&pkg, &exe, args, &caps, Some(true));
            println!(
                "lpac, microphone capability {mic}, {}: {code:?} {} {}",
                args[0],
                out.trim().replace('\n', " | "),
                err.trim().replace('\n', " | ")
            );
        }
    }
    player.join().unwrap();
}
