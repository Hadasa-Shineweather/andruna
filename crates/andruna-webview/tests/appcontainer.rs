//! WebView2 inside a package's AppContainer (ADR 0116), with the probe
//! program (`andruna-webview-probe`) started as sysd starts app
//! processes:
//!
//! - a page loads and runs script in the container; the WebView2 profile
//!   is created in the package's data directory;
//! - the view's window, a top-level window of the contained process, is
//!   made a child of a window of this (higher integrity) process by
//!   `andruna_compositor::sys::win::adopt_child`, as sysd's compositor
//!   does with a task window, and the page shows inside it (screenshot);
//! - without the `internetClient` capability (no `INTERNET` permission)
//!   a page cannot reach a host on the internet.

use std::io::Read;
use std::os::windows::io::AsHandle;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use andruna_compositor::sys::{capture, win::Hwnd};
use andruna_sysd::Layout;
use andruna_sysd::appcontainer::{self, Capability, ContainedProcess, Launch, Salt, Sandbox};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

struct Pkg {
    root: PathBuf,
    name: String,
    salt: Salt,
    sb: Sandbox,
    exe: PathBuf,
}

impl Pkg {
    fn install(test: &str) -> Pkg {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("andruna-webview-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("install")).unwrap();
        // The install directory, readable through the runtime capability
        // as sysd grants it.
        let exe = root.join("install").join("andruna-webview-probe.exe");
        std::fs::copy(env!("CARGO_BIN_EXE_andruna-webview-probe"), &exe).unwrap();
        // The WebView2 loader beside it, as the installer ships it (the GNU
        // builds open it there; build.rs puts it beside the probe).
        let loader = std::path::Path::new(env!("CARGO_BIN_EXE_andruna-webview-probe"))
            .with_file_name("WebView2Loader.dll");
        if loader.is_file() {
            std::fs::copy(&loader, root.join("install").join("WebView2Loader.dll")).unwrap();
        }
        appcontainer::grant_runtime(&root.join("install")).unwrap();
        let name = format!("org.andruna.test.webview.{test}.p{}", std::process::id());
        let salt = Salt::generate().unwrap();
        let sb = appcontainer::install(&Layout::new(root.clone()), &name, &salt).unwrap();
        Pkg {
            root,
            name,
            salt,
            sb,
            exe,
        }
    }

    fn data(&self) -> PathBuf {
        appcontainer::data_dir(&Layout::new(self.root.clone()), &self.name)
    }
}

impl Drop for Pkg {
    fn drop(&mut self) {
        let _ = appcontainer::uninstall(&self.name, &self.salt);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Starts the probe in the package's container; its output lines arrive
/// on the receiver.
fn start(
    pkg: &Pkg,
    caps: &[Capability],
    mode: &str,
    url: &str,
    linger_ms: u32,
) -> (ContainedProcess, mpsc::Receiver<String>) {
    let temp = pkg.data().join("tmp");
    std::fs::create_dir_all(&temp).unwrap();
    let env = appcontainer::container_environment(&temp);
    let args = vec![
        pkg.data().join("webview2").display().to_string(),
        mode.to_string(),
        url.to_string(),
        linger_ms.to_string(),
    ];
    let (mut out_r, out_w) = std::io::pipe().unwrap();
    let p = appcontainer::launch(&Launch {
        sandbox: &pkg.sb,
        capabilities: caps,
        exe: &pkg.exe,
        args: &args,
        stdio: [None, Some(out_w.as_handle()), Some(out_w.as_handle())],
        inherit: &[],
        job: None,
        environment: Some(&env),
        handle_env: None,
        current_dir: Some(&pkg.data()),
        suspended: false,
        less_privileged: None,
    })
    .unwrap();
    drop(out_w);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut pending = String::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = out_r.read(&mut buf).unwrap_or(0);
            if n == 0 {
                break;
            }
            pending.push_str(&String::from_utf8_lossy(&buf[..n]));
            while let Some(i) = pending.find('\n') {
                let line = pending[..i].trim_end().to_string();
                pending.drain(..=i);
                eprintln!("probe: {line}");
                let _ = tx.send(line);
            }
        }
    });
    (p, rx)
}

/// Fails the test with what the runtime reported when a browser process
/// of the view failed (kind, reason, exit code and module), rather than
/// waiting for an event that will not come.
fn fail_on_process_failure(line: &str) {
    assert!(
        !line.contains("\"ev\":\"processFailed\""),
        "a WebView2 process of the contained view failed: {line}"
    );
}

/// Pumps this thread's messages (the parent window's) until `f` returns
/// a value or 60 s passed.
fn pump_until<T>(mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let end = Instant::now() + Duration::from_secs(60);
    let mut msg = MSG::default();
    while Instant::now() < end {
        // SAFETY: the standard message pump of this thread.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if let Some(v) = f() {
            return Some(v);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}

extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: forwarding the message as received.
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

/// A window like a task window: DirectComposition style (no redirection
/// bitmap), per-monitor DPI aware.
fn parent_window() -> HWND {
    parent_window_ex(WS_EX_NOREDIRECTIONBITMAP)
}

/// The parent window with extended style `ex` (a plain window with a
/// redirection bitmap and a background when `ex` is empty, so a person
/// sees it).
fn parent_window_ex(ex: WINDOW_EX_STYLE) -> HWND {
    // SAFETY: class registration and window creation with static strings.
    unsafe {
        windows::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
        let inst = GetModuleHandleW(None).unwrap();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: inst.into(),
            lpszClassName: w!("AndrunaWebViewTestParent"),
            // COLOR_WINDOW + 1: the system window background.
            hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(6usize as *mut _),
            ..Default::default()
        };
        RegisterClassW(&wc);
        CreateWindowExW(
            ex,
            w!("AndrunaWebViewTestParent"),
            w!("WebView test parent"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            100,
            100,
            640,
            480,
            None,
            None,
            Some(inst.into()),
            None,
        )
        .unwrap()
    }
}

const RED_PAGE: &str =
    "data:text/html,<title>contained</title><body style='margin:0;background:%23c33'>";

#[test]
fn a_contained_view_is_adopted_into_another_process_window() {
    let pkg = Pkg::install("adopt");
    let parent = parent_window();
    let (p, rx) = start(&pkg, &[Capability::Runtime], "adopt", RED_PAGE, 3000);
    let mut lines = Vec::new();
    let child: isize = pump_until(|| {
        let l = rx.try_recv().ok()?;
        fail_on_process_failure(&l);
        lines.push(l.clone());
        l.strip_prefix("hwnd ").map(|h| h.parse().unwrap())
    })
    .expect("the probe offers its window");
    andruna_compositor::sys::win::adopt_child(Hwnd(parent.0 as isize), child, p.pid).unwrap();
    let title = pump_until(|| {
        let l = rx.try_recv().ok()?;
        fail_on_process_failure(&l);
        lines.push(l.clone());
        l.strip_prefix("title ").map(str::to_string)
    });
    assert_eq!(title.as_deref(), Some("\"contained\""), "{lines:?}");

    // The page shows inside the parent, at the view's frame (20, 60 in
    // the client area, 400 x 300).
    let mut wr = RECT::default();
    let mut cr = RECT::default();
    // SAFETY: queries of windows this test and the probe own.
    unsafe {
        let _ = GetWindowRect(parent, &mut wr);
        let _ = GetWindowRect(HWND(child as *mut _), &mut cr);
        assert_eq!(GetParent(HWND(child as *mut _)).unwrap(), parent);
    }
    // The title comes with the document; its first frame may follow.
    let settle = Instant::now() + Duration::from_millis(1000);
    pump_until(|| (Instant::now() > settle).then_some(()));
    let img = capture::window(
        Hwnd(parent.0 as isize),
        wr.right - wr.left,
        wr.bottom - wr.top,
    )
    .unwrap();
    let px = |x: i32, y: i32| {
        let i = ((y as u32 * img.width + x as u32) * 4) as usize;
        (img.bgra[i + 2], img.bgra[i + 1], img.bgra[i])
    };
    let (ox, oy) = (cr.left - wr.left, cr.top - wr.top);
    for (dx, dy) in [(5, 5), (200, 150), (390, 290)] {
        assert_eq!(px(ox + dx, oy + dy), (0xcc, 0x33, 0x33), "at {dx},{dy}");
    }
    assert_eq!(p.wait(Duration::from_secs(30)).unwrap(), Some(0));

    // The profile is the package's own.
    assert!(pkg.data().join("webview2").join("EBWebView").is_dir());
    // SAFETY: this test's window.
    unsafe {
        let _ = DestroyWindow(parent);
    }
}

#[test]
fn a_window_of_another_process_is_not_adopted() {
    let parent = parent_window();
    // A window of this process offered as if another process owned it.
    let r = andruna_compositor::sys::win::adopt_child(
        Hwnd(parent.0 as isize),
        parent.0 as isize,
        std::process::id() + 1,
    );
    assert!(r.is_err());
    // SAFETY: this test's window.
    unsafe {
        let _ = DestroyWindow(parent);
    }
}

#[test]
fn without_internet_a_contained_page_cannot_reach_the_network() {
    let pkg = Pkg::install("offline");
    let (p, rx) = start(
        &pkg,
        &[Capability::Runtime],
        "top",
        "https://example.com/",
        0,
    );
    let error = pump_until(|| {
        let l = rx.try_recv().ok()?;
        fail_on_process_failure(&l);
        l.contains("\"ev\":\"error\"").then_some(l)
    })
    .expect("an error event");
    // The name does not resolve without the internetClient capability.
    assert!(error.contains("\"code\":-2"), "{error}");
    let _ = p.wait(Duration::from_secs(30));
    p.kill();
}

/// The WebView test app's click page (an overlay with a small close
/// button) as a data URL, with its `Android` interface as console reports.
fn click_page() -> String {
    let html = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(r"..\..\tests\webview-activity\src\assets\click.html"),
    )
    .unwrap();
    let shim = "<script>window.Android = { event: function (t) { console.log('event ' + t); }, \
                button: function (x, y) { console.log('button ' + x + ' ' + y); } };</script>";
    let page = html.replacen("<head>", &format!("<head>{shim}"), 1);
    let mut url = String::from("data:text/html;charset=utf-8,");
    for b in page.bytes() {
        if b.is_ascii_alphanumeric() {
            url.push(b as char);
        } else {
            url.push_str(&format!("%{b:02X}"));
        }
    }
    url
}

/// The console message of a probe line (`{"ev":"console",...}`).
fn console_message(line: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    (v["ev"] == "console").then(|| v["message"].as_str().unwrap_or("").to_string())
}

/// Takes the page's reports (`event ...`, `button ...`) the probe printed
/// so far.
fn take_events(rx: &mpsc::Receiver<String>, events: &mut Vec<String>) {
    while let Ok(l) = rx.try_recv() {
        fail_on_process_failure(&l);
        if let Some(m) =
            console_message(&l).filter(|m| m.starts_with("event ") || m.starts_with("button "))
        {
            events.push(m);
        }
    }
}

/// Issue #2, the integrity question: the click page in a view whose host
/// runs in a package's AppContainer (low integrity, as andruna-app runs),
/// adopted into a window of this medium-integrity process. A click posted
/// to the browser's window must bring the press to the page. With
/// ANDRUNA_TEST_MANUAL_CLICK=1, the person at the PC then clicks the button
/// (no input from the test) and the result line says whether the press and
/// the click reached the page.
#[test]
fn a_click_reaches_a_contained_view_adopted_into_another_process_window() {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::ScreenToClient;
    let pkg = Pkg::install("click");
    // A plain window (with a redirection bitmap and a background), so the
    // person at the PC sees the window and the page in it.
    let parent = parent_window_ex(WINDOW_EX_STYLE(0));
    let (p, rx) = start(&pkg, &[Capability::Runtime], "click", &click_page(), 0);
    let child: isize = pump_until(|| {
        let l = rx.try_recv().ok()?;
        fail_on_process_failure(&l);
        l.strip_prefix("hwnd ").map(|h| h.parse().unwrap())
    })
    .expect("the probe offers its window");
    andruna_compositor::sys::win::adopt_child(Hwnd(parent.0 as isize), child, p.pid).unwrap();
    let button = |rx: &mpsc::Receiver<String>| -> (i32, i32) {
        pump_until(|| {
            let l = rx.try_recv().ok()?;
            fail_on_process_failure(&l);
            let m = console_message(&l)?;
            let v: Vec<i32> = m
                .strip_prefix("button ")?
                .split(' ')
                .filter_map(|s| s.parse().ok())
                .collect();
            Some((v[0], v[1]))
        })
        .expect("the page reports its button")
    };
    let (bx, by) = button(&rx);
    let host = HWND(child as *mut _);
    let mut r = RECT::default();
    // SAFETY: a query of the probe's window.
    unsafe {
        let _ = GetWindowRect(host, &mut r);
    }
    let (x, y) = (r.left + bx, r.top + by);

    // A click posted to the browser's window at the button: no real input.
    let mut target = host;
    loop {
        let mut pt = POINT { x, y };
        // SAFETY: a window handle and a valid point.
        let c = unsafe {
            let _ = ScreenToClient(target, &mut pt);
            ChildWindowFromPointEx(target, pt, CWP_SKIPINVISIBLE)
        };
        if c.0.is_null() || c == target {
            break;
        }
        target = c;
    }
    let mut pt = POINT { x, y };
    // SAFETY: posting to a window; a valid point.
    unsafe {
        let _ = ScreenToClient(target, &mut pt);
        let lp = LPARAM(((pt.y as isize & 0xFFFF) << 16) | (pt.x as isize & 0xFFFF));
        let _ = PostMessageW(Some(target), WM_LBUTTONDOWN, WPARAM(1), lp);
        std::thread::sleep(Duration::from_millis(80));
        let _ = PostMessageW(Some(target), WM_LBUTTONUP, WPARAM(0), lp);
    }
    let mut events = Vec::new();
    let settle = Instant::now() + Duration::from_secs(3);
    pump_until(|| {
        take_events(&rx, &mut events);
        (Instant::now() > settle).then_some(())
    });
    eprintln!("contained: posted click: {events:?}");
    assert!(
        events.iter().any(|e| e == "event pointerdown"),
        "a posted press did not reach the contained page: {events:?}"
    );
    // After a click the page comes back with its overlay (the probe loads
    // it again), and the parent shows it: the panel's color beside the
    // button, in a capture of the parent window.
    if events.iter().any(|e| e == "event click")
        && !events
            .iter()
            .skip_while(|e| *e != "event click")
            .any(|e| e.starts_with("button "))
    {
        let _ = button(&rx);
    }
    let settle = Instant::now() + Duration::from_millis(1500);
    pump_until(|| (Instant::now() > settle).then_some(()));
    let mut wr = RECT::default();
    // SAFETY: a query of this test's window.
    unsafe {
        let _ = GetWindowRect(parent, &mut wr);
    }
    let img = capture::window(
        Hwnd(parent.0 as isize),
        wr.right - wr.left,
        wr.bottom - wr.top,
    )
    .unwrap();
    let (px, py) = (r.left - wr.left + bx * 5 / 2, r.top - wr.top + by);
    let i = ((py as u32 * img.width + px as u32) * 4) as usize;
    let rgb = (img.bgra[i + 2], img.bgra[i + 1], img.bgra[i]);
    let near = |a: u8, b: u8| a.abs_diff(b) <= 24;
    eprintln!("contained: the panel at {px},{py} of the parent: {rgb:?}");
    assert!(
        near(rgb.0, 0x2c) && near(rgb.1, 0x31) && near(rgb.2, 0x3c),
        "the contained page does not show in its parent: {rgb:?} where the panel is"
    );

    if std::env::var("ANDRUNA_TEST_MANUAL_CLICK").as_deref() == Ok("1") {
        events.clear();
        // SAFETY: this test's window; a refused request is harmless.
        unsafe {
            let _ = SetForegroundWindow(parent);
        }
        eprintln!("manual: click now adopted-appcontainer");
        let end = Instant::now() + Duration::from_secs(30);
        let mut grace: Option<Instant> = None;
        pump_until(|| {
            take_events(&rx, &mut events);
            if grace.is_none()
                && events
                    .iter()
                    .any(|e| e == "event click" || e == "event pointerup")
            {
                grace = Some(Instant::now() + Duration::from_millis(500));
            }
            (Instant::now() > end || grace.is_some_and(|g| Instant::now() > g)).then_some(())
        });
        let yes = |b: bool| if b { "yes" } else { "no" };
        let down = events
            .iter()
            .any(|e| e == "event pointerdown" || e == "event mousedown");
        let click = events.iter().any(|e| e == "event click");
        eprintln!(
            "manual-result adopted-appcontainer: down={} click={}",
            yes(down),
            yes(click)
        );
        eprintln!("manual adopted-appcontainer: {events:?}");
    }
    p.kill();
    // SAFETY: this test's window.
    unsafe {
        let _ = DestroyWindow(parent);
    }
}
