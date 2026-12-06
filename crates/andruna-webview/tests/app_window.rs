//! WebView2 in the app's own task window (`window_owner = "app"`, ADR
//! 0172, task T9): the probe (`andruna-webview-probe child`) is started in
//! a package's AppContainer as sysd starts app processes, opens a top-level
//! window of its own, as andruna-app does for its task window, and the
//! view's host window is created as a child of it ([`andruna_webview::Parent::Window`]):
//!
//! - the host window is a child of the probe's own window from the start,
//!   both are the contained process's, and nothing is offered for adoption;
//! - the page loads and shows inside the window at the view's frame;
//! - a click posted to the page's window reaches the page (pointerdown,
//!   mousedown, click), without real input;
//! - `#[ignore]`d, for a person at the PC: a real mouse click reaches the
//!   page (`cargo test -p andruna-webview --test app_window -- --ignored
//!   a_real_mouse_click --nocapture`).
//!
//! The adopted path (sysd's task window) is `tests/appcontainer.rs`.

use std::io::Read;
use std::os::windows::io::AsHandle;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use andruna_compositor::sys::{capture, win::Hwnd};
use andruna_sysd::Layout;
use andruna_sysd::appcontainer::{self, Capability, ContainedProcess, Launch, Salt, Sandbox};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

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
        let exe = root.join("install").join("andruna-webview-probe.exe");
        std::fs::copy(env!("CARGO_BIN_EXE_andruna-webview-probe"), &exe).unwrap();
        // The WebView2 loader beside it, as the installer ships it.
        let loader = Path::new(env!("CARGO_BIN_EXE_andruna-webview-probe"))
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
        let _ = appcontainer::uninstall(&Layout::new(self.root.clone()), &self.name, &self.salt);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The probe in the package's container, in `child` mode; its output lines
/// arrive on the receiver.
fn start_child(pkg: &Pkg, url: &str, linger_ms: u32) -> (ContainedProcess, mpsc::Receiver<String>) {
    let temp = pkg.data().join("tmp");
    std::fs::create_dir_all(&temp).unwrap();
    let env = appcontainer::container_environment(&temp);
    let args = vec![
        pkg.data().join("webview2").display().to_string(),
        "child".to_string(),
        url.to_string(),
        linger_ms.to_string(),
    ];
    let (mut out_r, out_w) = std::io::pipe().unwrap();
    let p = appcontainer::launch(&Launch {
        sandbox: &pkg.sb,
        capabilities: &[Capability::Runtime],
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

/// The probe's output until `f` picks a line, or `None` after `wait`. A
/// failed browser process of the view fails the test at once.
fn next_line<T>(
    rx: &mpsc::Receiver<String>,
    lines: &mut Vec<String>,
    wait: Duration,
    mut f: impl FnMut(&str) -> Option<T>,
) -> Option<T> {
    let end = Instant::now() + wait;
    loop {
        let left = end.checked_duration_since(Instant::now())?;
        let l = rx.recv_timeout(left).ok()?;
        assert!(
            !l.contains("\"ev\":\"processFailed\""),
            "a WebView2 process of the contained view failed: {l}"
        );
        lines.push(l.clone());
        if let Some(v) = f(&l) {
            return Some(v);
        }
    }
}

/// `html` as a `data:` URL.
fn data_url(html: &str) -> String {
    use std::fmt::Write;
    let mut s = String::from("data:text/html;charset=utf-8,");
    for b in html.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            s.push(b as char);
        } else {
            let _ = write!(s, "%{b:02X}");
        }
    }
    s
}

const RED_PAGE: &str = "<title>contained</title><body style='margin:0;background:#c33'></body>";

/// A page that is one big button and reports every press on it to the
/// console as `andruna-click <event> <pointer type>`.
const CLICK_PAGE: &str = "<title>click</title><body style='margin:0'>\
<button id='b' style='width:100vw;height:100vh;font-size:48px;background:#3c3'>X</button>\
<script>for (const t of ['pointerdown','mousedown','pointerup','mouseup','click'])\
 b.addEventListener(t, e => console.log('andruna-click', t, e.pointerType || '-'));</script>";

fn hwnd(h: isize) -> HWND {
    HWND(h as *mut _)
}

fn pid_of(h: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: a window query with a valid out pointer.
    let _ = unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

/// The first window of class `class` among the descendants of `parent`.
fn find_descendant(parent: HWND, class: &str) -> Option<HWND> {
    struct Search {
        class: Vec<u16>,
        found: Option<HWND>,
    }
    extern "system" fn each(h: HWND, lp: LPARAM) -> BOOL {
        // SAFETY: `lp` is the `Search` passed below, alive for the whole
        // enumeration; the class name buffer has the size passed.
        unsafe {
            let s = &mut *(lp.0 as *mut Search);
            let mut buf = [0u16; 128];
            let n = GetClassNameW(h, &mut buf) as usize;
            if buf[..n] == s.class[..] {
                s.found = Some(h);
                return BOOL(0);
            }
        }
        BOOL(1)
    }
    let mut s = Search {
        class: class.encode_utf16().collect(),
        found: None,
    };
    // SAFETY: the callback only uses `s` during the call.
    unsafe {
        let _ = EnumChildWindows(Some(parent), Some(each), LPARAM(&mut s as *mut _ as isize));
    }
    s.found
}

/// Waits until a descendant of class `class` exists.
fn wait_descendant(parent: HWND, class: &str) -> Option<HWND> {
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end {
        if let Some(h) = find_descendant(parent, class) {
            return Some(h);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

/// Positions as the probe's per-monitor DPI aware windows count them.
fn dpi_aware() {
    // SAFETY: no pointers; changes this thread's DPI awareness only.
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// The page's button presses so far, from its console lines
/// (`andruna-click <event> <pointer type>`).
fn presses(lines: &[String]) -> Vec<(String, String)> {
    lines
        .iter()
        .filter_map(|l| {
            let v: serde_json::Value = serde_json::from_str(l).ok()?;
            let m = v["message"].as_str()?;
            let mut it = m.strip_prefix("andruna-click ")?.split(' ');
            Some((it.next()?.to_string(), it.next().unwrap_or("-").to_string()))
        })
        .collect()
}

#[test]
fn a_contained_view_is_a_child_of_the_apps_own_window() {
    dpi_aware();
    let pkg = Pkg::install("own");
    let (p, rx) = start_child(&pkg, &data_url(RED_PAGE), 4000);
    let mut lines = Vec::new();
    let parent = next_line(&rx, &mut lines, Duration::from_secs(60), |l| {
        l.strip_prefix("parent ")
            .map(|h| h.parse::<isize>().unwrap())
    })
    .unwrap_or_else(|| panic!("the probe opened no window: {lines:?}"));
    let title = next_line(&rx, &mut lines, Duration::from_secs(60), |l| {
        l.strip_prefix("title ").map(str::to_string)
    });
    assert_eq!(title.as_deref(), Some("\"contained\""), "{lines:?}");
    // Nothing was offered for adoption.
    assert!(
        !lines.iter().any(|l| l.starts_with("hwnd ")),
        "a window was offered for adoption: {lines:?}"
    );

    // The parent: a top-level window of the contained process.
    let parent = hwnd(parent);
    assert_eq!(pid_of(parent), p.pid);
    // SAFETY: window queries; no pointers.
    unsafe {
        assert_eq!(GetAncestor(parent, GA_PARENT), GetDesktopWindow());
    }
    assert!(
        appcontainer::process_sid(p.process()).unwrap().is_some(),
        "the probe is not in an AppContainer"
    );

    // The view's host window: the contained process's, a child of that
    // window (not a popup made a child later), at the view's frame.
    let host = find_descendant(parent, "Andruna.WebView").expect("the view's host window");
    assert_eq!(pid_of(host), p.pid);
    let mut wr = RECT::default();
    let mut hr = RECT::default();
    let mut origin = POINT::default();
    // SAFETY: window queries with valid out pointers.
    unsafe {
        assert_eq!(GetParent(host).unwrap(), parent);
        let style = WINDOW_STYLE(GetWindowLongW(host, GWL_STYLE) as u32);
        assert!(style.contains(WS_CHILD), "{style:?}");
        assert!(!style.contains(WS_POPUP), "{style:?}");
        assert!(IsWindowVisible(host).as_bool());
        GetWindowRect(parent, &mut wr).unwrap();
        GetWindowRect(host, &mut hr).unwrap();
        assert!(ClientToScreen(parent, &mut origin).as_bool());
    }
    // The probe's view is at (20, 60), 400 x 300, in client pixels.
    assert_eq!(
        (hr.left - origin.x, hr.top - origin.y),
        (20, 60),
        "{hr:?} {origin:?}"
    );
    assert_eq!((hr.right - hr.left, hr.bottom - hr.top), (400, 300));

    // The page shows inside the window, at the view's frame.
    std::thread::sleep(Duration::from_millis(1000));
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
    let (ox, oy) = (hr.left - wr.left, hr.top - wr.top);
    for (dx, dy) in [(5, 5), (200, 150), (390, 290)] {
        assert_eq!(px(ox + dx, oy + dy), (0xcc, 0x33, 0x33), "at {dx},{dy}");
    }
    assert_eq!(p.wait(Duration::from_secs(30)).unwrap(), Some(0));
    // The profile is the package's own.
    assert!(pkg.data().join("webview2").join("EBWebView").is_dir());
}

#[test]
fn a_posted_click_reaches_a_page_in_the_apps_own_window() {
    dpi_aware();
    let pkg = Pkg::install("ownclick");
    let (p, rx) = start_child(&pkg, &data_url(CLICK_PAGE), 20000);
    let mut lines = Vec::new();
    let parent = next_line(&rx, &mut lines, Duration::from_secs(60), |l| {
        l.strip_prefix("parent ")
            .map(|h| h.parse::<isize>().unwrap())
    })
    .unwrap_or_else(|| panic!("the probe opened no window: {lines:?}"));
    next_line(&rx, &mut lines, Duration::from_secs(60), |l| {
        l.strip_prefix("title ").map(|_| ())
    })
    .unwrap_or_else(|| panic!("the page did not load: {lines:?}"));
    // The page's own window (in the browser process), under the view's
    // host window in the probe's window.
    let page =
        wait_descendant(hwnd(parent), "Chrome_RenderWidgetHostHWND").expect("the page's window");
    let mut r = RECT::default();
    // SAFETY: a window query with a valid out pointer, then two posted
    // messages to that window (a stale handle makes them fail).
    unsafe {
        GetClientRect(page, &mut r).unwrap();
        let at = LPARAM((((r.bottom / 2) as isize) << 16) | (r.right / 2) as isize);
        // wParam: MK_LBUTTON.
        PostMessageW(Some(page), WM_LBUTTONDOWN, WPARAM(1), at).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        PostMessageW(Some(page), WM_LBUTTONUP, WPARAM(0), at).unwrap();
    }
    let _ = next_line(&rx, &mut lines, Duration::from_secs(20), |l| {
        l.contains("andruna-click click").then_some(())
    });
    let got = presses(&lines);
    let names: Vec<&str> = got.iter().map(|(e, _)| e.as_str()).collect();
    for want in ["pointerdown", "mousedown", "click"] {
        assert!(names.contains(&want), "no {want} reached the page: {got:?}");
    }
    p.kill();
}

/// A real mouse click on the page in the app's own window, by the person at
/// the PC (no input is sent by the test). Run with
/// `cargo test -p andruna-webview --test app_window -- --ignored a_real_mouse_click --nocapture`.
#[test]
#[ignore = "needs a person to click with the mouse"]
fn a_real_mouse_click_reaches_a_page_in_the_apps_own_window() {
    dpi_aware();
    let pkg = Pkg::install("ownreal");
    let (p, rx) = start_child(&pkg, &data_url(CLICK_PAGE), 60000);
    let mut lines = Vec::new();
    next_line(&rx, &mut lines, Duration::from_secs(60), |l| {
        l.strip_prefix("title ").map(|_| ())
    })
    .unwrap_or_else(|| panic!("the page did not load: {lines:?}"));
    eprintln!("manual: click now app-owned");
    eprintln!("== Click the green X button in the window 'Andruna app-owned window probe'");
    eprintln!("== with the MOUSE (not the touch screen), within 50 s.");
    let _ = next_line(&rx, &mut lines, Duration::from_secs(50), |l| {
        (l.contains("andruna-click click") || l.contains("andruna-click mouseup")).then_some(())
    });
    // The rest of the press's events.
    let _ = next_line(&rx, &mut lines, Duration::from_millis(500), |_| None::<()>);
    let got = presses(&lines);
    let has = |e: &str| got.iter().any(|(n, _)| n == e);
    let pointer = got
        .iter()
        .find(|(n, _)| n == "pointerdown")
        .map_or("none", |(_, t)| t.as_str());
    eprintln!(
        "manual-result app-owned: down={} click={} pointerType={pointer} events={got:?}",
        if has("pointerdown") && has("mousedown") {
            "yes"
        } else {
            "no"
        },
        if has("click") { "yes" } else { "no" },
    );
    p.kill();
    assert!(
        has("pointerdown"),
        "the press did not reach the page: {got:?}"
    );
    assert_eq!(pointer, "mouse", "the press was not a mouse press: {got:?}");
    assert!(has("mousedown") && has("click"), "{got:?}");
}
