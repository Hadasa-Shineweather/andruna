//! android.webkit.WebView on WebView2 in a real task window (ADR 0116),
//! through the production path: sysd's supervisor starts the app in its
//! AppContainer, the activity creates a WebView, the framework's
//! WebViewFactory loads Andruna's provider (andruna-webkit.jar), whose
//! host (andruna-webview in andruna-app) creates a WebView2 view in a
//! window that the compositor adopts into the task window.
//!
//! `tests/webview-activity/webview.apk` (`org.andruna.webview`): a header
//! and a WebView that loads `file:///android_asset/index.html`. The page
//! styles itself from an asset, logs to the console, calls the
//! `Android` interface and shows its answer; the activity then runs
//! evaluateJavascript, lets the page follow a link (offered to
//! shouldOverrideUrlLoading), goes back, loads a document with
//! loadDataWithBaseURL and sets and reads a cookie. The app reports every
//! callback at warning level ("webview: ..."), which sysd logs; the test
//! checks the reports and a screenshot of the task window (the header's
//! color above, the page's below), then makes the window larger and checks
//! that the page follows.
//!
//! Needs what tests/window_activity.rs needs, plus `andruna-webkit.jar`
//! in the ART root's framework directory (`python java/webkit/build.py
//! --stage out/guest/x64/art-root`), framework.jar with
//! `patches/frameworks/base/0008` and `libandruna_webview.so` with the
//! guest GLES libraries.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use andruna_compositor::sys::gfx::Image;
use andruna_compositor::sys::win;
use andruna_sysd::apps::store::{DatabaseStore, RecordStore};
use andruna_sysd::binder::{Binder, ServiceManagerConfig};
use andruna_sysd::input::{InputConfig, InputServices, InputSetup};
use andruna_sysd::supervisor::FrameworkRuntime;
use andruna_sysd::{Activity, Layout, Supervisor};

mod common;

const PACKAGE: &str = "org.andruna.webview";
/// MainActivity.HEADER.
const HEADER: (u8, u8, u8) = (0x00, 0x89, 0x7B);
/// style.css's body background.
const PAGE: (u8, u8, u8) = (0xFF, 0x88, 0x00);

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

/// The app's reports ("webview: ...") from sysd's log.
struct Reports {
    log: PathBuf,
    seen: usize,
}

impl Reports {
    fn all(&self) -> Vec<String> {
        let text = std::fs::read_to_string(&self.log).unwrap_or_default();
        text.lines()
            .filter(|l| l.contains("event=app_output") && l.contains(PACKAGE))
            .filter_map(|l| {
                let i = l.find("): webview: ")? + "): webview: ".len();
                let v = &l[i..];
                // sysd's log quotes the line: \" stands for \".
                Some(v.strip_suffix('"').unwrap_or(v).replace("\\\"", "\""))
            })
            .collect()
    }

    /// Waits for the next report that starts with `prefix`; the reports up
    /// to it are taken. Returns the rest of the line.
    fn wait(&mut self, prefix: &str, timeout: Duration) -> String {
        let end = Instant::now() + timeout;
        loop {
            let all = self.all();
            for (i, l) in all.iter().enumerate().skip(self.seen) {
                if let Some(rest) = l.strip_prefix(prefix) {
                    self.seen = i + 1;
                    return rest.trim().to_string();
                }
            }
            assert!(
                Instant::now() < end,
                "no report \"{prefix}\" within {timeout:?}; reports: {:?}",
                &all[self.seen.min(all.len())..]
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Whether any report so far starts with `prefix`.
    fn any(&self, prefix: &str) -> bool {
        self.all().iter().any(|l| l.starts_with(prefix))
    }
}

#[test]
fn a_webview_shows_an_asset_page_with_script_callbacks_and_an_interface() {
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
    if !art.join(r"framework\andruna-webkit.jar").is_file() {
        framework_missing("andruna-webkit.jar is not staged (java/webkit/build.py --stage)");
        return;
    }
    let Some(app) = common::app_exe_quiet() else {
        common::missing("andruna-app.exe");
        return;
    };
    let sm_cfg = ServiceManagerConfig::in_system_root(
        std::env::var_os("ANDRUNA_ELF")
            .map(PathBuf::from)
            .unwrap_or_else(|| app.with_file_name("andruna-elf.exe")),
        &system,
    );
    let Some(sm_cfg) = sm_cfg.filter(|c| c.elf_runner.is_file()) else {
        framework_missing("servicemanager or andruna-elf is not built");
        return;
    };
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("andruna-sysd-webview-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let _ = andruna_sysd::log::init(&root, "sysd");
    let log = root.join("sysd.log");
    eprintln!("log: {}", log.display());
    let layout = Layout::new(root.clone());
    let Some(mut config) = common::host_config(&root, &art, true) else {
        return;
    };
    common::stage_graphics(&system, &config.exe);
    if !config
        .exe
        .with_file_name("gles")
        .join("libandruna_webview.so")
        .is_file()
    {
        framework_missing(
            "libandruna_webview.so is not built (crates/andruna-gles/tools/build_guest.py)",
        );
        return;
    }
    if let Ok(d) = std::env::var("ANDRUNA_GLES_DEVICE") {
        config.environment.push(format!("ANDRUNA_GLES_DEVICE={d}"));
    }
    win::init_thread();

    let binder = Binder::start(&format!(
        r"\\.\pipe\Andruna.binder.webview.{}",
        std::process::id()
    ))
    .unwrap();
    let _sm = KillOnDrop(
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
        std::iter::once("servicemanager.ready=true".to_string())
            .chain(
                std::env::var("ANDRUNA_TEST_LOG_TAG")
                    .ok()
                    .map(|t| format!("log.tag={t}")),
            )
            .collect(),
    ));
    let apk =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\tests\webview-activity\webview.apk");
    let report = store.install(&[apk]).expect("install");
    assert_eq!(report.record.package, PACKAGE);

    let start = Instant::now();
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
    let img = supervisor.windows().screenshot(window).expect("screenshot");
    write_png(&root.join("0-first-frame.png"), &img);
    let mut r = Reports { log, seen: 0 };
    let t = Duration::from_secs(60);

    // The provider's user agent: Android WebView's, with WebView2's version.
    let ua = r.wait("user-agent ", t);
    assert!(ua.contains("; wv) ") && ua.contains(" Chrome/"), "{ua}");

    // The asset page: started, styled from an asset, its script's console
    // message and interface call (on the JavaBridge thread), its title.
    assert_eq!(r.wait("started ", t), "file:///android_asset/index.html");
    assert_eq!(
        r.wait("js-call greet ", t),
        "WebView 2 on JavaBridge",
        "the interface method runs on the JavaBridge thread"
    );
    let finished = r.wait("finished ", t);
    let load_ms = start.elapsed().as_millis();
    assert_eq!(
        finished,
        "file:///android_asset/index.html title=Andruna WebView"
    );
    assert!(r.any("console LOG page ready 2 @"), "{:?}", r.all());
    assert!(r.any("title Andruna WebView"), "{:?}", r.all());
    assert!(r.any("js-done script"), "{:?}", r.all());
    // evaluateJavascript: the interface's answer is on the page, the
    // asset's style applied, the unannotated method is not exposed.
    assert_eq!(
        r.wait("eval ", t),
        "\"Hello WebView x2|rgb(255, 136, 0)|undefined\""
    );

    // The task window shows the header and, below it, the page.
    std::thread::sleep(Duration::from_millis(500));
    let img = supervisor.windows().screenshot(window).expect("screenshot");
    write_png(&root.join("1-page.png"), &img);
    eprintln!("screenshot: {}", root.join("1-page.png").display());
    let (w, h) = (img.width, img.height);
    let page_px = rgb(&img, w / 2, h * 3 / 4);
    assert!(
        near(page_px, PAGE, 12),
        "the page's color below the header: {page_px:?}"
    );
    let header_found = (0..h / 2).any(|y| near(rgb(&img, 8, y), HEADER, 12));
    assert!(header_found, "the header above the page");

    // A link the page follows is offered to shouldOverrideUrlLoading.
    assert_eq!(r.wait("override ", t), "file:///android_asset/second.html");
    assert_eq!(
        r.wait("finished ", t),
        "file:///android_asset/second.html title=Second"
    );
    assert_eq!(r.wait("can-go-back ", t), "true");
    // Back.
    assert_eq!(
        r.wait("finished ", t),
        "file:///android_asset/index.html title=Andruna WebView"
    );
    r.wait("back-done", t);
    // loadDataWithBaseURL: relative URLs resolve against the asset base.
    assert_eq!(
        r.wait("finished ", t),
        "file:///android_asset/ title=Data page"
    );
    // Cookies.
    assert_eq!(r.wait("cookie-set ", t), "true");
    assert_eq!(r.wait("cookie ", t), "flavor=mint");
    r.wait("all-done", t);

    // Input: a click on the page's field and keys typed into it reach the
    // page through WebView2's own window (a child of the task window, in
    // the app's process). Real input needs the window in the foreground
    // (an interactive desktop); otherwise the step reports itself skipped.
    let focused = r.wait("focused ", t);
    let f: Vec<&str> = focused.trim_matches('"').split(' ').collect();
    assert_eq!(f[0], "field", "{focused}");
    let hwnd = win::Hwnd(supervisor.windows().native_window(window).expect("hwnd"));
    let widget = win::find_descendant(hwnd, "Chrome_RenderWidgetHostHWND")
        .expect("the WebView's window is a child of the task window");
    let foreground = supervisor.windows().focus_package(PACKAGE) == Some(true);
    if foreground {
        use andruna_compositor::sys::inject;
        let origin = win::window_rect(win::Hwnd(widget));
        let (x, y): (i32, i32) = (f[1].parse().unwrap(), f[2].parse().unwrap());
        inject::mouse_click(origin.left + x, origin.top + y).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        for scan in [0x23u16, 0x17] {
            inject::key(scan, true).unwrap();
            inject::key(scan, false).unwrap();
        }
        assert_eq!(r.wait("js-done typed hi", t), "");
        eprintln!("input: a click and two keys reached the page");
    } else {
        eprintln!("input: skipped (the task window cannot take the foreground here)");
    }

    // A larger window: the WebView follows its new frame.
    let before = win::window_rect(hwnd);
    win::set_window_rect(
        hwnd,
        andruna_compositor::geom::Rect {
            left: before.left,
            top: before.top,
            right: before.right + 200,
            bottom: before.bottom + 150,
        },
    );
    // The activity lays out at the new size, the WebView's frame follows.
    let end = Instant::now() + Duration::from_secs(15);
    let (img, px) = loop {
        std::thread::sleep(Duration::from_millis(250));
        let img = supervisor.windows().screenshot(window).expect("screenshot");
        let px = rgb(&img, img.width - 40, img.height - 40);
        if near(px, PAGE, 12) || Instant::now() > end {
            break (img, px);
        }
    };
    write_png(&root.join("2-resized.png"), &img);
    assert!(img.width > w && img.height > h, "the window grew");
    assert!(
        near(px, PAGE, 12),
        "the page fills the larger window: {px:?} at the bottom right"
    );

    eprintln!("webview activity: start to the first page finished {load_ms} ms");
    supervisor.shutdown();
}
