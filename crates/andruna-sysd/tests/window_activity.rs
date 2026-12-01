//! Phase 3: an Activity's UI drawn into its Windows task window (ADR 0085,
//! ADR 0086, docs/plan/phase3/window-surfaces.md).
//!
//! `tests/window-activity/window.apk` (`MainActivity`: a teal background
//! and a centered TextView with a Hebrew and an English line) is installed
//! through sysd's store and started through the supervisor (StartPackage's
//! path). sysd opens the task window and hands the app process its main
//! surface; the system server's window service gets the `window` line,
//! answers `addToDisplay` (with the task window's InputChannel) and
//! `relayout` (frame, caption inset, a SurfaceControl naming the surface);
//! the app's Andruna view natives give ViewRootImpl's Surface that surface
//! and HWUI draws into it. The test waits for onResume, the window
//! service's `drawn` report and the compositor's first frame, then takes a
//! screenshot (`PrintWindow` with full content) and checks it: the
//! background at the window's edges, white text in the middle, and, when
//! `tests/window-activity/reference/window_<device>.png` exists, the whole
//! image against it (a pixel differs when a channel differs by more than
//! 16; at most 2% may differ). Without a reference the screenshot is
//! written into the test's root as the candidate.
//!
//! Needs everything `tests/headless.rs` needs, the hwui stage's outputs
//! with libandruna_view.so and libandroid.so, the guest GLES libraries and
//! ANGLE (`ANDRUNA_ANGLE_DIR`, default `out/angle/x64/bin`). Missing pieces
//! skip the test unless `ANDRUNA_REQUIRE_FRAMEWORK=1`. `ANDRUNA_GLES_DEVICE=warp`
//! selects WARP (CI).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use andruna_compositor::sys::gfx::Image;
use andruna_sysd::apps::store::{DatabaseStore, RecordStore};
use andruna_sysd::binder::{Binder, ServiceManagerConfig};
use andruna_sysd::input::{InputConfig, InputServices, InputSetup};
use andruna_sysd::supervisor::FrameworkRuntime;
use andruna_sysd::{Activity, Layout, Supervisor};

mod common;

const PACKAGE: &str = "org.andruna.window";
/// MainActivity.BACKGROUND.
const BACKGROUND: (u8, u8, u8) = (0x00, 0x89, 0x7B);

fn framework_missing(what: &str) -> bool {
    if std::env::var_os("ANDRUNA_REQUIRE_FRAMEWORK").is_some() {
        panic!("{what}");
    }
    eprintln!("skipped: {what}");
    true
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

fn copy_files(from: &Path, to: &Path, ext: &str) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        if e.path().extension().is_some_and(|x| x == ext) {
            std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}

/// The graphics libraries, the view natives, the guest GLES libraries and
/// ANGLE where the installed runtime has them (ADR 0076, ADR 0085). False
/// when a piece is missing.
fn stage_graphics(system: &Path, app_exe: &Path) -> Result<(), String> {
    let hwui = common::repo().join(r"out\guest\x64\hwui\out");
    let lib = system.join("lib64");
    for f in [
        "libhwui.so",
        "libgui.so",
        "libui.so",
        "libnativewindow.so",
        "libnativedisplay.so",
        "libandruna_overlay.so",
        "libandruna_view.so",
        "libandroid.so",
    ] {
        if !hwui.join(f).is_file() {
            return Err(format!(
                "{} is missing (the hwui stage)",
                hwui.join(f).display()
            ));
        }
        std::fs::copy(hwui.join(f), lib.join(f)).map_err(|e| e.to_string())?;
    }
    let gles = std::env::var_os("ANDRUNA_GLES_GUEST")
        .map(PathBuf::from)
        .unwrap_or_else(|| common::repo().join(r"out\gles\x64\guest"));
    if !gles.join("libandruna_window.so").is_file() {
        return Err(format!("no guest GLES libraries in {}", gles.display()));
    }
    copy_files(&gles, &app_exe.with_file_name("gles"), "so");
    let angle = std::env::var_os("ANDRUNA_ANGLE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| common::repo().join(r"out\angle\x64\bin"));
    if !angle.join("libGLESv2.dll").is_file() {
        return Err(format!("no ANGLE in {}", angle.display()));
    }
    copy_files(&angle, &app_exe.with_file_name("angle"), "dll");
    Ok(())
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn rgb(img: &Image, x: u32, y: u32) -> (u8, u8, u8) {
    let i = ((y * img.width + x) * 4) as usize;
    (img.bgra[i + 2], img.bgra[i + 1], img.bgra[i])
}

fn near(a: (u8, u8, u8), b: (u8, u8, u8), tol: u8) -> bool {
    a.0.abs_diff(b.0) <= tol && a.1.abs_diff(b.1) <= tol && a.2.abs_diff(b.2) <= tol
}

fn write_png(path: &Path, img: &Image) {
    let f = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), img.width, img.height);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let mut w = e.write_header().unwrap();
    let rgb: Vec<u8> = img
        .bgra
        .chunks_exact(4)
        .flat_map(|p| [p[2], p[1], p[0]])
        .collect();
    w.write_image_data(&rgb).unwrap();
}

fn read_png(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let d = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).ok()?));
    let mut r = d.read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).ok()?;
    if info.color_type != png::ColorType::Rgb {
        return None;
    }
    buf.truncate(info.buffer_size());
    Some((info.width, info.height, buf))
}

/// Checks the screenshot: background at the edges (below the caption),
/// white text in the middle band, and the reference when there is one.
fn check_picture(img: &Image, root: &Path) {
    let (w, h) = (img.width, img.height);
    for (x, y) in [(w / 20, h / 2), (w - w / 20, h / 2), (w / 2, h - h / 20)] {
        let c = rgb(img, x, y);
        assert!(
            near(c, BACKGROUND, 12),
            "background at ({x}, {y}) is {c:?}, want {BACKGROUND:?}"
        );
    }
    // The text: white pixels in the middle band, on the background.
    let mut white = 0;
    for y in (h * 2 / 5)..(h * 3 / 5) {
        for x in (w / 5)..(w * 4 / 5) {
            if near(rgb(img, x, y), (255, 255, 255), 40) {
                white += 1;
            }
        }
    }
    assert!(
        white > 200,
        "no text in the middle of the window ({white} white pixels)"
    );
    let candidate = root.join("window.png");
    write_png(&candidate, img);
    let device = if std::env::var("ANDRUNA_GLES_DEVICE").as_deref() == Ok("warp") {
        "warp"
    } else {
        "gpu"
    };
    let reference = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        r"..\..\tests\window-activity\reference\window_{device}.png"
    ));
    match read_png(&reference) {
        None => eprintln!(
            "no reference {}: the screenshot is {}",
            reference.display(),
            candidate.display()
        ),
        // The window's size follows the monitor and its scale: another
        // size is not compared (the checks above still ran).
        Some((rw, rh, _)) if (rw, rh) != (w, h) => eprintln!(
            "reference {} is {rw}x{rh}, the screenshot {w}x{h}: not compared",
            reference.display()
        ),
        Some((_, _, data)) => {
            // Below the caption bar (its colors follow the Windows theme),
            // which takes less than the top tenth of the window.
            let top = (h / 10) as usize;
            let mut differ = 0usize;
            for (i, p) in img.bgra.chunks_exact(4).enumerate().skip(top * w as usize) {
                let r = &data[i * 3..i * 3 + 3];
                if !near((p[2], p[1], p[0]), (r[0], r[1], r[2]), 16) {
                    differ += 1;
                }
            }
            let share = differ as f64 / ((h as usize - top) * w as usize) as f64;
            eprintln!("reference: {differ} pixels ({:.2}%) differ", share * 100.0);
            assert!(
                share <= 0.02,
                "the screenshot ({}) differs",
                candidate.display()
            );
        }
    }
}

#[test]
fn an_activity_draws_into_its_task_window() {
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
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("andruna-sysd-window-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let _ = andruna_sysd::log::init(&root, "sysd");
    eprintln!("log: {}", root.join("sysd.log").display());
    let layout = Layout::new(root.clone());
    let Some(mut config) = common::host_config(&root, &art, true) else {
        return;
    };
    if let Err(e) = stage_graphics(&system, &config.exe) {
        framework_missing(&e);
        return;
    }
    if let Ok(d) = std::env::var("ANDRUNA_GLES_DEVICE") {
        config.environment.push(format!("ANDRUNA_GLES_DEVICE={d}"));
    }

    let binder = Binder::start(&format!(
        r"\\.\pipe\Andruna.binder.window.{}",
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

    let apk = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\tests\window-activity\window.apk");
    let report = store.install(&[apk]).expect("install");
    assert_eq!(report.record.package, PACKAGE);

    let t_start = Instant::now();
    let (pid, _) = supervisor.start(PACKAGE).expect("start");
    let window = supervisor
        .windows()
        .window_of(PACKAGE)
        .expect("a task window for the package");
    let resumed = supervisor
        .wait_resumed(PACKAGE, Duration::from_secs(180))
        .expect("the activity resumed");
    assert_eq!(resumed.pid, pid);
    let server = supervisor.system_server().expect("system server");
    let drawn = server
        .wait_drawn(PACKAGE, Duration::from_secs(60))
        .expect("the window service saw the window drawn");
    let first = supervisor
        .windows()
        .first_frame(window, Duration::from_secs(60))
        .expect("the compositor showed the app's first frame");
    println!(
        "window activity: start to onResume {:.1} ms, to drawn {:.1} ms, to first frame {:.1} ms",
        ms(resumed.at.duration_since(t_start)),
        ms(drawn.duration_since(t_start)),
        ms(first.duration_since(t_start))
    );

    // The picture settles after the first frame (the splash fades).
    let end = Instant::now() + Duration::from_secs(10);
    let img = loop {
        let img = supervisor.windows().screenshot(window).expect("screenshot");
        let c = rgb(&img, img.width / 20, img.height / 2);
        if near(c, BACKGROUND, 12) || Instant::now() > end {
            break img;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    check_picture(&img, &root);

    supervisor.shutdown();
    drop(_inputd);
    drop(sm);
}
