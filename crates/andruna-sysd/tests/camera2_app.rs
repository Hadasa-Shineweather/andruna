//! Camera2 on the PC's cameras through the real guest (ADR 0156): the test
//! APK (tests/camera2-app, targetSdk 36) lists the camera ids and their
//! characteristics, cannot open a camera without the CAMERA permission,
//! asks for it, and this test answers sysd's permission dialog with "only
//! this time". The app then opens the first camera through CameraManager,
//! configures a session with a SurfaceTexture, a YUV_420_888 ImageReader and
//! a JPEG ImageReader, runs a repeating preview request (at least 2 frames
//! with increasing timestamps), takes a still capture, saves the JPEG
//! through the media store and reads it back.
//!
//! On a PC without a camera (CI) the id list is empty and the permission
//! flow is still checked; the capture is skipped and says so. Needs what
//! crates/andruna-sysd/tests/camera_app.rs needs; skipped without it unless
//! `ANDRUNA_REQUIRE_GUEST=1` / `ANDRUNA_REQUIRE_FRAMEWORK=1`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use andruna_ipc::{DialogBody, choice};
use andruna_sysd::apps::store::{DatabaseStore, RecordStore};
use andruna_sysd::binder::{Binder, ServiceManagerConfig};
use andruna_sysd::supervisor::FrameworkRuntime;
use andruna_sysd::{Activity, Layout, Supervisor};

mod common;

const PACKAGE: &str = "org.andruna.camera2";
const CAMERA: &str = "android.permission.CAMERA";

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

/// The app's events in sysd's log: "camera2-app: <event> at <ms> ms".
fn events(log: &str) -> Vec<String> {
    log.lines()
        .filter_map(|l| {
            let s = l.split("camera2-app: ").nth(1)?;
            Some(s.split(" at ").next()?.to_string())
        })
        .collect()
}

/// Starts the app, answers its permission dialog with `answer` as the
/// manager would, waits for "done" and stops it; returns the run's events.
/// With `image`, the user allows an image in place of a camera (ADR 0175)
/// and chooses that file whenever asked.
fn run(sup: &Arc<Supervisor>, log_file: &Path, answer: u16, image: Option<&Path>) -> Vec<String> {
    let before = events(&std::fs::read_to_string(log_file).unwrap_or_default()).len();
    let (pid, _) = sup.start(PACKAGE).expect("start");
    let me = std::process::id();
    let t = Instant::now();
    let mut answered = false;
    let mut seen = Vec::new();
    while t.elapsed() < Duration::from_secs(600) {
        if !answered || image.is_some() {
            let (_, claimed) = sup.dialogs().wait(me, Duration::from_millis(200));
            if let Some(c) = claimed {
                assert_eq!(c.package, PACKAGE);
                if let Some(img) = image
                    && common::camera_image::answer(sup, me, &c, img)
                {
                    assert!(answered, "asked for the source before the permission");
                    continue;
                }
                let DialogBody::Permission(p) = &c.body else {
                    panic!("not a permission dialog: {:?}", c.body);
                };
                assert_eq!(p.group, "android.permission-group.CAMERA");
                assert_eq!(p.permissions, vec![CAMERA.to_string()]);
                assert!(p.one_time, "the camera offers \"only this time\"");
                sup.dialogs().shown(me, c.id).unwrap();
                sup.dialogs().finish(me, c.id, answer).unwrap();
                answered = true;
            }
        } else {
            std::thread::sleep(Duration::from_millis(100));
        }
        let log = std::fs::read_to_string(log_file).unwrap_or_default();
        assert!(
            !log.contains(&format!("event=app_crashed package={PACKAGE}")),
            "the app crashed:\n{log}"
        );
        seen = events(&log).split_off(before);
        if seen.iter().any(|e| e == "done") {
            break;
        }
    }
    for e in &seen {
        println!("  {e}");
    }
    assert!(answered, "no permission dialog within 120 s; seen {seen:?}");
    assert!(seen.iter().any(|e| e == "done"), "no `done`; seen {seen:?}");
    sup.stop(PACKAGE).expect("stop");
    assert!(
        sup.wait_exit(PACKAGE, pid, Duration::from_secs(30))
            .is_some(),
        "the app did not end"
    );
    seen
}

fn find<'a>(seen: &'a [String], prefix: &str) -> &'a str {
    seen.iter()
        .find(|e| e.starts_with(prefix))
        .unwrap_or_else(|| panic!("no `{prefix}`; seen {seen:?}"))
}

/// The number after `key=` in `line`.
fn num(line: &str, key: &str) -> i64 {
    line.split(' ')
        .find_map(|w| w.strip_prefix(&format!("{key}=")))
        .and_then(|v| v.split(':').next()?.parse().ok())
        .unwrap_or_else(|| panic!("no {key}= in `{line}`"))
}

#[test]
fn camera2_lists_previews_and_captures_through_sysd() {
    let Some((art, _)) = common::guest() else {
        return;
    };
    let has_camera = !andruna_media::camera::panels().is_empty();
    let system: PathBuf = std::env::var_os("ANDRUNA_SYSTEM_ROOT")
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
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("andruna-sysd-camera2-{}", std::process::id()));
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
        r"\\.\pipe\Andruna.binder.camera2.{}",
        std::process::id()
    ))
    .unwrap();
    let _sm = KillOnDrop(
        binder
            .start_servicemanager(&sm_cfg, &root.join("servicemanager-root"))
            .expect("servicemanager starts"),
    );
    assert!(binder.servicemanager_ready());
    let store = Arc::new(andruna_sysd::open_store(&layout, false).unwrap());
    let sup = Arc::new(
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
    sup.enable_framework(FrameworkRuntime::new(
        binder.server().clone(),
        system
            .join("lib64")
            .is_dir()
            .then(|| std::path::absolute(&system).unwrap()),
        vec!["servicemanager.ready=true".into()],
    ));
    let apk = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\tests\camera2-app\camera2.apk");
    let report = store.install(&[apk]).expect("install");
    assert_eq!(report.record.package, PACKAGE);
    assert!(report.record.permissions.iter().any(|p| p == CAMERA));
    let log_file = root.join("sysd.log");

    println!("run (Only this time):");
    let seen = run(&sup, &log_file, choice::ALLOW_ONCE, None);
    assert_eq!(find(&seen, "result "), format!("result 9 {CAMERA}=granted"));
    if !has_camera {
        eprintln!("no camera on this machine: the capture is not tested");
        assert_eq!(find(&seen, "ids="), "ids=;");
        find(&seen, "no camera");
        image_run(&sup, &log_file, &layout, &root, has_camera);
        return;
    }
    // A PC camera is offered as a back and a front camera, as the legacy
    // API offers it (ADR 0151).
    assert_eq!(find(&seen, "ids="), "ids=0,1;");
    for (id, facing) in [("0", 1), ("1", 0)] {
        let c = find(&seen, &format!("camera id={id} "));
        // LEGACY, BACKWARD_COMPATIBLE only, fixed focus, no flash, upright.
        for want in [
            "level=2 ".to_string(),
            format!("facing={facing} "),
            "caps=[0] ".to_string(),
            "af=[0] ".to_string(),
            "flash=false ".to_string(),
            "orientation=0 ".to_string(),
        ] {
            assert!(c.contains(&want), "{want}: {c}");
        }
        // Media Foundation's sizes, for every output kind.
        let value = |key: &str| {
            c.split(' ')
                .find_map(|w| w.strip_prefix(&format!("{key}=")))
                .unwrap_or_else(|| panic!("no {key}= in `{c}`"))
                .to_string()
        };
        assert!(!value("yuv").is_empty() && value("yuv") != "null", "{c}");
        assert_eq!(value("yuv"), value("jpeg"), "{c}");
        assert_eq!(value("yuv"), value("texture"), "{c}");
        assert!(value("fps").starts_with("[["), "{c}");
        assert!(num(c, "keys") > 20, "{c}");
    }
    assert!(
        find(&seen, "open before ").starts_with("open before threw"),
        "no camera opens without the permission: {seen:?}"
    );
    assert_eq!(find(&seen, "capture open "), "capture open opened");
    assert_eq!(find(&seen, "session "), "session configured");
    // The repeating request's frames reach the YUV reader (NV12 planes)
    // and the SurfaceTexture, with results whose times rise. A camera
    // Media Foundation reads slowly in a dim room (ADR 0151) may give few
    // of the 10 frames the app waits 60 s for.
    let yuv = find(&seen, "preview yuv=");
    assert!(num(yuv, "yuv") >= 2, "frames arrive: {yuv}");
    assert!(yuv.contains("increasing=true"), "{yuv}");
    assert!(yuv.contains("format=35 "), "YUV_420_888: {yuv}");
    assert!(yuv.contains("planes=3 strides=1,2,2 "), "{yuv}");
    let texture = find(&seen, "preview texture=");
    assert!(num(texture, "texture") >= 2, "{texture}");
    let results = find(&seen, "preview results=");
    assert!(num(results, "results") >= 2, "{results}");
    assert!(results.contains("increasing=true"), "{results}");
    assert!(
        results.contains("ae=1 af=0"),
        "AE on, AF inactive: {results}"
    );
    let still = find(&seen, "still ");
    assert!(still.contains("soi=true"), "a JPEG picture: {still}");
    assert!(num(still, "jpeg") > 1000, "{still}");
    let saved = find(&seen, "saved ");
    assert!(saved.contains("updated=1 "), "{saved}");
    assert!(
        saved.contains("path=/sdcard/DCIM/Camera/IMG_camera2.jpg "),
        "{saved}"
    );
    assert!(saved.contains("same=true"), "{saved}");
    assert_eq!(num(saved, "size"), num(still, "jpeg"), "{saved}");
    let file = andruna_sysd::appcontainer::data_dir(&layout, PACKAGE)
        .join("sdcard/DCIM/Camera/IMG_camera2.jpg");
    let bytes = std::fs::read(&file).expect("the picture is in the app's shared storage");
    assert_eq!(bytes.len() as i64, num(still, "jpeg"));
    assert_eq!(bytes[..2], [0xff, 0xd8]);
    let log = std::fs::read_to_string(&log_file).unwrap();
    assert!(log.contains("event=camera_requested package=org.andruna.camera2 allowed=false"));
    assert!(log.contains("event=camera_requested package=org.andruna.camera2 allowed=true"));
    // The process ended: so did "only this time".
    let rec = store.get(PACKAGE).unwrap();
    assert!(!rec.runtime.is_granted(CAMERA), "{:?}", rec.runtime);
    image_run(&sup, &log_file, &layout, &root, has_camera);
}

/// The user allows an image in place of a camera (ADR 0175) and chooses a
/// test image: the camera "Andruna image" is listed after the PC's cameras
/// as a back camera, and the app's preview and still capture show the
/// image.
fn image_run(sup: &Arc<Supervisor>, log_file: &Path, layout: &Layout, root: &Path, pc: bool) {
    println!("run with an image in place of the camera:");
    std::fs::create_dir_all(root.join("system")).unwrap();
    let settings = root.join("system").join("camera-settings.txt");
    std::fs::write(&settings, "image_in_place=yes\n").unwrap();
    let outside = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("andruna-camera2-image-{}", std::process::id()));
    let (image_file, image) = common::camera_image::test_image(&outside);
    let seen = run(sup, log_file, choice::ALLOW_ONCE, Some(&image_file));
    assert_eq!(find(&seen, "result "), format!("result 9 {CAMERA}=granted"));
    let (ids, id) = if pc {
        ("ids=0,1,2;", "2")
    } else {
        ("ids=0;", "0")
    };
    assert_eq!(find(&seen, "ids="), ids);
    let c = find(&seen, &format!("camera id={id} "));
    for want in ["facing=1 ", "af=[0] ", "flash=false "] {
        assert!(
            c.contains(want),
            "the image camera, back-facing: {want}: {c}"
        );
    }
    assert_eq!(find(&seen, "capture open "), "capture open opened");
    let yuv = find(&seen, "preview yuv=");
    assert!(num(yuv, "yuv") >= 2, "frames arrive: {yuv}");
    assert!(yuv.contains("increasing=true"), "{yuv}");
    let still = find(&seen, "still ");
    assert!(still.contains("soi=true"), "a JPEG picture: {still}");
    let dir = andruna_sysd::appcontainer::data_dir(layout, PACKAGE).join("sdcard/DCIM/Camera");
    let picture = common::camera_image::newest_file_of_size(&dir, num(still, "jpeg") as u64)
        .expect("the picture is in the app's shared storage");
    common::camera_image::assert_picture_shows(&std::fs::read(&picture).unwrap(), &image);
    let log = std::fs::read_to_string(log_file).unwrap();
    assert!(
        log.contains("event=camera_image_chosen package=org.andruna.camera2 width=800 height=600"),
        "sysd read the chosen image"
    );
    let _ = std::fs::remove_dir_all(&outside);
}
