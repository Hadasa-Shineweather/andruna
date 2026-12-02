//! Phase 5: the NDK's graphics paths for native games (ADR 0121).
//!
//! `tests/native-graphics` builds one NativeActivity in two packages:
//! `native-graphics-cpu.apk` draws with `ANativeWindow_lock` in RGB_565 and
//! `native-graphics-egl.apk` with EGL and GLES 2. In both, the window's
//! buffers are a quarter of the window in each direction
//! (`ANativeWindow_setBuffersGeometry`, stretched by the compositor), every
//! frame is drawn from an `AChoreographer` frame callback, and the right
//! half of the picture is green only when an `android.graphics.Bitmap`
//! filled through libjnigraphics' `AndroidBitmap_lockPixels` reads back
//! its color. The test checks the left half (blue) and the right half
//! (green) of each window's screenshot, away from the middle, so a buffer
//! shown unstretched (in the top left quarter) fails.
//!
//! Needs what crates/andruna-sysd/tests/native_app.rs needs; skipped
//! without it unless `ANDRUNA_REQUIRE_FRAMEWORK=1`.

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

const BLUE: (u8, u8, u8) = (0, 0, 255);
const GREEN: (u8, u8, u8) = (0, 255, 0);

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

fn rgb(img: &Image, x: u32, y: u32) -> (u8, u8, u8) {
    let i = ((y * img.width + x) * 4) as usize;
    (img.bgra[i + 2], img.bgra[i + 1], img.bgra[i])
}

fn near(a: (u8, u8, u8), b: (u8, u8, u8), tol: u8) -> bool {
    a.0.abs_diff(b.0) <= tol && a.1.abs_diff(b.1) <= tol && a.2.abs_diff(b.2) <= tol
}

/// Blue at three quarters down the left half, green at three quarters
/// down the right half (outside the buffer's quarter if it were not
/// stretched).
fn drawn(img: &Image) -> Result<(), String> {
    let (w, h) = (img.width, img.height);
    for (x, y, want, what) in [
        (w / 4, h * 3 / 4, BLUE, "left half"),
        (w * 3 / 4, h * 3 / 4, GREEN, "right half (the bitmap check)"),
    ] {
        let c = rgb(img, x, y);
        if !near(c, want, 16) {
            return Err(format!("{what} at ({x}, {y}): {c:?}, want {want:?}"));
        }
    }
    Ok(())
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

#[test]
fn native_window_choreographer_and_bitmaps() {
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
    let Some(sm_cfg) = ServiceManagerConfig::in_system_root(
        std::env::var_os("ANDRUNA_ELF")
            .map(PathBuf::from)
            .unwrap_or_else(|| app.with_file_name("andruna-elf.exe")),
        &system,
    )
    .filter(|c| c.elf_runner.is_file()) else {
        framework_missing("servicemanager or andruna-elf is not built");
        return;
    };
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "andruna-sysd-native-graphics-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let _ = andruna_sysd::log::init(&root, "sysd");
    eprintln!("log: {}", root.join("sysd.log").display());
    let layout = Layout::new(root.clone());
    let Some(config) = common::host_config(&root, &art, true) else {
        return;
    };
    common::stage_graphics(&system, &config.exe);
    let binder = Binder::start(&format!(
        r"\\.\pipe\Andruna.binder.native-graphics.{}",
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

    for mode in ["cpu", "egl"] {
        let package = format!("org.andruna.nativegraphics.{mode}");
        let apk = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(r"..\..\tests\native-graphics")
            .join(format!("native-graphics-{mode}.apk"));
        let report = store.install(&[apk]).expect("install");
        assert_eq!(report.record.package, package);
        let t = Instant::now();
        supervisor.start(&package).expect("start");
        let window = supervisor
            .windows()
            .window_of(&package)
            .expect("a task window for the package");
        let end = Instant::now() + Duration::from_secs(120);
        let shot = loop {
            let log = std::fs::read_to_string(root.join("sysd.log")).unwrap_or_default();
            assert!(
                !log.contains(&format!("event=app_crashed package={package}")),
                "{package} crashed (log {})",
                root.join("sysd.log").display()
            );
            if let Ok(img) = supervisor.windows().screenshot(window) {
                match drawn(&img) {
                    Ok(()) => break img,
                    Err(e) if Instant::now() > end => {
                        let failed = root.join(format!("{mode}_failed.png"));
                        write_png(&failed, &img);
                        panic!("{package}: {e} ({})", failed.display());
                    }
                    Err(_) => {}
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        write_png(&root.join(format!("{mode}.png")), &shot);
        println!(
            "native graphics {mode}: start to the stretched frame with the bitmap check on screen {:.1} ms",
            t.elapsed().as_secs_f64() * 1000.0
        );
    }

    supervisor.shutdown();
    drop(_inputd);
    drop(sm);
}
