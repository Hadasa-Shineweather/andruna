//! The app's own task window (ADR 0172, `window_owner = "app"`): this test
//! stands in for sysd. It installs a throwaway package, starts
//! `andruna-app --window-host` in the package's AppContainer the way sysd
//! starts app processes, with the window channel as two inherited pipes,
//! sends the window spec and reads the window's reports.
//!
//! It checks that the window exists and belongs to the app process, that
//! the process runs at low integrity, that the window paints (its splash
//! and its caption in the app's color, read with `PrintWindow`), carries
//! the title, AppUserModelID and an icon from bytes, and that a resize,
//! maximize and restore reach the app as configuration changes. The window
//! is moved with `SetWindowPos` and posted `WM_SYSCOMMAND`s only: no real
//! input is sent. The contained process also opens a display event
//! connection on its own window channel (`--check-display-events`), as the
//! guest's Choreographer does, and the test sees its vsyncs arrive.

use std::io::{PipeReader, PipeWriter};
use std::os::windows::io::{AsHandle, AsRawHandle};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use andruna_compositor::sys::gfx::Image;
use andruna_compositor::sys::win::{self, Hwnd};
use andruna_compositor::sys::{capture, shell};
use andruna_ipc::window::{self as w, FromApp, Session, ToApp};
use andruna_sysd::Layout;
use andruna_sysd::appcontainer::{self, Capability, Launch, Salt, Sandbox};

/// The caption (title bar) color and the splash background the spec asks
/// for, 0xRRGGBB.
const CAPTION: u32 = 0x20_60A0;
const SPLASH: u32 = 0x30_A050;
/// The icon's color, 0xRRGGBB (its BGRA pixels in [`ico`]).
const ICON: u32 = 0xC0_8040;
const TITLE: &str = "Andruna window owner test";

/// A throwaway package with andruna-app in its install directory.
struct Pkg {
    root: PathBuf,
    name: String,
    salt: Salt,
    sandbox: Sandbox,
    exe: PathBuf,
}

impl Pkg {
    fn install() -> Pkg {
        let root =
            Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("aow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let install = root.join("install");
        std::fs::create_dir_all(&install).unwrap();
        let exe = install.join("andruna-app.exe");
        std::fs::copy(env!("CARGO_BIN_EXE_andruna-app"), &exe).unwrap();
        appcontainer::grant_runtime(&install).unwrap();
        let name = format!("org.andruna.test.aow.p{}", std::process::id());
        let salt = Salt::generate().unwrap();
        let sandbox = appcontainer::install(&Layout::new(root.clone()), &name, &salt).unwrap();
        Pkg {
            root,
            name,
            salt,
            sandbox,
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

/// An `.ico` file with one 32-bit image of each size, all one color.
fn ico(sizes: &[u32], bgra: [u8; 4]) -> Vec<u8> {
    let mut images = Vec::new();
    for &px in sizes {
        let mut img = Vec::new();
        img.extend_from_slice(&40u32.to_le_bytes());
        img.extend_from_slice(&(px as i32).to_le_bytes());
        img.extend_from_slice(&(2 * px as i32).to_le_bytes());
        img.extend_from_slice(&1u16.to_le_bytes());
        img.extend_from_slice(&32u16.to_le_bytes());
        img.extend_from_slice(&[0u8; 24]);
        for _ in 0..px * px {
            img.extend_from_slice(&bgra);
        }
        img.extend(std::iter::repeat_n(
            0u8,
            (px.div_ceil(32) * 4 * px) as usize,
        ));
        images.push((px, img));
    }
    let mut out = vec![0, 0, 1, 0];
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len();
    for (px, img) in &images {
        let side = if *px >= 256 { 0 } else { *px as u8 };
        out.extend_from_slice(&[side, side, 0, 0, 1, 0, 32, 0]);
        out.extend_from_slice(&(img.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += img.len();
    }
    for (_, img) in &images {
        out.extend_from_slice(img);
    }
    out
}

fn spec(package: &str) -> w::Spec {
    w::Spec {
        title: TITLE.into(),
        activity: w::ActivitySpec {
            resizeable: true,
            min_width_dp: None,
            min_height_dp: None,
            orientation: w::Orientation::Unspecified,
            min_aspect_ratio: None,
            max_aspect_ratio: None,
            target_sdk: 35,
        },
        caption_color: Some(CAPTION),
        splash: Some(w::Splash {
            light: w::SplashColors {
                background: Some(SPLASH),
                icon_background: None,
            },
            dark: w::SplashColors {
                background: Some(SPLASH),
                icon_background: None,
            },
        }),
        client_size: Some((480, 720)),
        size_preset: w::SizePreset::PhonePortrait,
        placement: None,
        no_activate: true,
        app_user_model_id: format!("Andruna.App.{package}"),
        icon: ico(&[16, 32, 48], [0x40, 0x80, 0xC0, 0xFF]),
        starting_window: None,
        bottom_bar: true,
        chrome_text: w::ChromeText {
            back: "Back".into(),
            back_tip: "Back".into(),
            location: "Location".into(),
            location_tip: "Location".into(),
            rtl: false,
        },
        settings: w::Settings {
            app_title_bar: true,
        },
    }
}

/// The test's end of the window channel.
struct Channel {
    to_app: Option<PipeWriter>,
    reports: mpsc::Receiver<FromApp>,
    session: Session,
}

impl Channel {
    fn send(&mut self, m: ToApp) {
        assert!(self.session.sent(&m), "sysd's side refused its own {m:?}");
        w::send(self.to_app.as_mut().unwrap(), &m.encode()).unwrap();
    }

    /// The next report the test is waiting for (`want` picks it), checking
    /// every report against the session's order rules.
    fn wait<T>(&mut self, what: &str, mut want: impl FnMut(&FromApp) -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            let left = end
                .checked_duration_since(Instant::now())
                .unwrap_or_else(|| panic!("no {what} from the app's window"));
            let m = self
                .reports
                .recv_timeout(left)
                .unwrap_or_else(|_| panic!("no {what} from the app's window"));
            self.session
                .accept(&m)
                .unwrap_or_else(|e| panic!("the app broke the protocol ({e}): {m:?}"));
            if let Some(v) = want(&m) {
                return v;
            }
        }
    }

    /// The next configuration change; its app bounds' size.
    fn changed(&mut self, what: &str) -> (i32, i32) {
        self.wait(what, |m| match m {
            FromApp::Configuration {
                layout, changes, ..
            } if *changes != 0 => {
                let b = layout.config.app_bounds;
                Some((b.right - b.left, b.bottom - b.top))
            }
            _ => None,
        })
    }
}

/// The process's integrity level (`SECURITY_MANDATORY_*_RID`).
fn integrity_level(process: std::os::windows::io::BorrowedHandle<'_>) -> u32 {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
        TOKEN_QUERY, TokenIntegrityLevel,
    };
    use windows::Win32::System::Threading::OpenProcessToken;
    // SAFETY: a live process handle; the token is closed below; the buffer
    // has the size passed and holds a TOKEN_MANDATORY_LABEL whose SID
    // points into it.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(HANDLE(process.as_raw_handle()), TOKEN_QUERY, &mut token).unwrap();
        let mut buf = vec![0u64; 16];
        let mut len = 0u32;
        let r = GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(buf.as_mut_ptr().cast()),
            (buf.len() * 8) as u32,
            &mut len,
        );
        let _ = CloseHandle(token);
        r.unwrap();
        let label = &*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL);
        let sid = label.Label.Sid;
        let n = *GetSidSubAuthorityCount(sid);
        *GetSidSubAuthority(sid, u32::from(n) - 1)
    }
}

fn post_syscommand(h: Hwnd, command: u32) {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_SYSCOMMAND};
    // SAFETY: a window handle; a stale one makes the call fail.
    unsafe {
        PostMessageW(
            Some(h.raw()),
            WM_SYSCOMMAND,
            WPARAM(command as usize),
            LPARAM(0),
        )
    }
    .unwrap();
}

fn resize(h: Hwnd, width: i32, height: i32) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos,
    };
    // SAFETY: a window handle; a stale one makes the call fail.
    unsafe {
        SetWindowPos(
            h.raw(),
            None,
            0,
            0,
            width,
            height,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
    .unwrap();
}

/// Whether the window has a big (taskbar) icon.
fn has_icon(h: Hwnd) -> bool {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        ICON_BIG, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_GETICON,
    };
    let mut icon = 0usize;
    // SAFETY: a window handle and a valid out pointer.
    unsafe {
        SendMessageTimeoutW(
            h.raw(),
            WM_GETICON,
            WPARAM(ICON_BIG as usize),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            5000,
            Some(&mut icon),
        );
    }
    icon != 0
}

/// The pixel at `(x, y)`, 0xRRGGBB.
fn pixel(img: &Image, x: i32, y: i32) -> u32 {
    let i = ((y as u32 * img.width + x as u32) * 4) as usize;
    let p = &img.bgra[i..i + 4];
    u32::from(p[2]) << 16 | u32::from(p[1]) << 8 | u32::from(p[0])
}

fn near(a: u32, b: u32) -> bool {
    (0..3).all(|i| ((a >> (8 * i)) & 0xFF).abs_diff((b >> (8 * i)) & 0xFF) <= 8)
}

/// What `PrintWindow` shows of the window, once the app's colors are in.
fn painted(h: Hwnd) -> Image {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let r = win::window_rect(h);
        let img = capture::window(h, r.width(), r.height()).unwrap();
        let (cx, cy) = (r.width() / 8, r.height() / 2);
        if near(pixel(&img, cx, cy), SPLASH) || Instant::now() > end {
            return img;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn an_app_process_owns_and_draws_its_task_window() {
    win::init_thread();
    let pkg = Pkg::install();
    let (to_app_r, to_app_w) = std::io::pipe().unwrap();
    let (from_app_r, from_app_w): (PipeReader, PipeWriter) = std::io::pipe().unwrap();
    let (err_r, err_w) = std::io::pipe().unwrap();
    let data = pkg.data();
    let mut env = appcontainer::container_environment(&data);
    // The window channel is the first pair of inherited handles (sysd
    // names its position among the host channel's handles).
    env.push("ANDRUNA_WINDOW_CHANNEL=0".into());
    // The host also opens a display event connection on its window
    // channel, as the guest's Choreographer does, and says what came.
    let args = vec![
        "--window-host".to_string(),
        "--check-display-events".to_string(),
    ];
    let process = appcontainer::launch(&Launch {
        sandbox: &pkg.sandbox,
        capabilities: &[Capability::Runtime],
        exe: &pkg.exe,
        args: &args,
        stdio: [None, Some(err_w.as_handle()), Some(err_w.as_handle())],
        inherit: &[to_app_r.as_handle(), from_app_w.as_handle()],
        job: None,
        environment: Some(&env),
        handle_env: Some("ANDRUNA_HOST_CHANNEL"),
        current_dir: Some(&data),
        suspended: false,
        less_privileged: Some(false),
    })
    .unwrap();
    drop((to_app_r, from_app_w, err_w));
    let (display_tx, display_events) = mpsc::channel();
    std::thread::spawn(move || {
        use std::io::BufRead;
        for line in std::io::BufReader::new(err_r).lines().map_while(Result::ok) {
            eprintln!("app: {line}");
            if line.contains("display events") {
                let _ = display_tx.send(line);
            }
        }
    });
    let (tx, reports) = mpsc::channel();
    std::thread::spawn(move || {
        let mut r = from_app_r;
        while let Ok(Some(m)) = w::recv_from_app(&mut r) {
            if tx.send(m).is_err() {
                break;
            }
        }
    });
    let mut ch = Channel {
        to_app: Some(to_app_w),
        reports,
        session: Session::new(),
    };

    ch.send(ToApp::Spec(Box::new(spec(&pkg.name))));
    let hwnd = ch.wait("Created", |m| match m {
        FromApp::Created { hwnd } => Some(*hwnd as isize),
        _ => None,
    });
    let h = Hwnd(hwnd);
    let first = ch.wait("first configuration", |m| match m {
        FromApp::Configuration {
            layout,
            changes: 0,
            display,
        } => Some((*layout, *display)),
        _ => None,
    });

    // The window is the app process's, and the process is contained.
    assert!(win::is_window(h));
    assert!(
        win::is_window_of(h, process.pid),
        "the window does not belong to the app process {}",
        process.pid
    );
    assert!(
        appcontainer::process_sid(process.process())
            .unwrap()
            .is_some(),
        "the app process is not in an AppContainer"
    );
    assert_eq!(
        integrity_level(process.process()),
        0x1000,
        "not low integrity"
    );

    // Display events (vsync) come from the app's own compositor, inside
    // the AppContainer: a connection opens on the window channel and
    // every requested vsync arrives, as Choreographer needs to start.
    let line = display_events
        .recv_timeout(Duration::from_secs(90))
        .expect("the app said nothing about display events");
    assert!(
        line.contains("display events: 30 vsyncs"),
        "display events in the app's window host: {line}"
    );

    // What sysd decided: title, AppUserModelID, the icon from bytes.
    assert_eq!(shell::window_text(hwnd), TITLE);
    assert_eq!(
        shell::app_user_model_id(hwnd).as_deref(),
        Some(format!("Andruna.App.{}", pkg.name).as_str())
    );
    assert!(has_icon(h), "the window has no icon");
    assert!(
        first.1.dpi >= 96,
        "no display in the configuration: {first:?}"
    );
    let b = first.0.config.app_bounds;
    assert!(b.right - b.left > 0 && b.bottom - b.top > 0, "{first:?}");

    // It paints: the splash over the content, the caption in the app's
    // color.
    let img = painted(h);
    let (cw, ch_) = (img.width as i32, img.height as i32);
    // The splash's background beside its icon, the icon (from the spec's
    // bytes) in the middle.
    assert!(
        near(pixel(&img, cw / 8, ch_ / 2), SPLASH),
        "the splash is not drawn: {:06x}",
        pixel(&img, cw / 8, ch_ / 2)
    );
    assert!(
        near(pixel(&img, cw / 2, ch_ / 2), ICON),
        "the splash icon is not drawn: {:06x}",
        pixel(&img, cw / 2, ch_ / 2)
    );
    let caption_px = pixel(&img, cw / 4, 12);
    assert!(
        near(caption_px, CAPTION),
        "the caption is not in the app's color: {caption_px:06x}"
    );

    // sysd's messages apply.
    ch.send(ToApp::SetTitle("Renamed".into()));
    let end = Instant::now() + Duration::from_secs(5);
    while shell::window_text(hwnd) != "Renamed" && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(shell::window_text(hwnd), "Renamed");
    ch.send(ToApp::InputIdle { id: 7 });
    let idle = ch.wait("Idle", |m| match m {
        FromApp::Idle { id: 7, idle } => Some(*idle),
        _ => None,
    });
    assert!(idle, "a window without input is not idle");

    // The driver's steps apply in the app's window (ADR 0164): Android's
    // window focus, and an error for a key code no device has.
    ch.send(ToApp::Drive {
        id: 8,
        step: w::Step::Focus(true),
    });
    let error = ch.wait("Driven", |m| match m {
        FromApp::Driven { id: 8, error } => Some(error.clone()),
        _ => None,
    });
    assert_eq!(error, None);
    ch.send(ToApp::Drive {
        id: 9,
        step: w::Step::Key {
            code: 9999,
            down: true,
        },
    });
    let error = ch.wait("Driven", |m| match m {
        FromApp::Driven { id: 9, error } => Some(error.clone()),
        _ => None,
    });
    assert!(error.is_some(), "an unknown key code was applied");

    // Resize, maximize, restore.
    let before = (b.right - b.left, b.bottom - b.top);
    let r = win::window_rect(h);
    // Shrink, so that maximize grows the window on any screen size (a CI
    // runner's work area can be smaller than a grown window).
    resize(h, r.width() - 80, r.height() - 60);
    let resized = ch.changed("configuration after the resize");
    assert_eq!(resized.0, before.0 - 80, "{before:?} -> {resized:?}");
    post_syscommand(h, 0xF030); // SC_MAXIMIZE
    let maximized = ch.changed("configuration after maximize");
    assert!(win::is_maximized(h));
    assert!(
        maximized.0 > resized.0 && maximized.1 > resized.1,
        "{resized:?} -> {maximized:?}"
    );
    post_syscommand(h, 0xF120); // SC_RESTORE
    let restored = ch.changed("configuration after restore");
    assert!(!win::is_maximized(h));
    assert_eq!(restored, resized);

    // The resumed activity has a fixed size: the window lays out again
    // with its content at that size (size compatibility, letterboxed).
    ch.send(ToApp::Activity(w::ActivitySpec {
        resizeable: false,
        ..spec(&pkg.name).activity
    }));
    let fixed = ch.changed("configuration after a fixed-size activity");
    assert_ne!(fixed, restored, "the fixed-size activity changed nothing");

    // Minimized, the window's picture comes from the app: its content
    // composed in a cloaked capture host, in a section of the app's
    // process that sysd takes out of it.
    let client = capture::client(h).unwrap();
    // sysd's window watcher takes the capture host (cloaked, of the app's
    // process) for the app's own, as it takes the task window.
    let watcher =
        andruna_sysd::hardening::watcher::Watcher::start(Some(Duration::from_millis(50))).unwrap();
    watcher.watch(&pkg.name, process.pid, None);
    watcher.sanction(&pkg.name, h.0);
    post_syscommand(h, 0xF020); // SC_MINIMIZE
    let end = Instant::now() + Duration::from_secs(5);
    while !win::is_minimized(h) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(win::is_minimized(h));
    ch.send(ToApp::CaptureMinimized { id: 10 });
    let cap = ch.wait("Captured", |m| match m {
        FromApp::Captured { id: 10, capture } => Some(*capture),
        _ => None,
    });
    let cap = cap.expect("no picture of the minimized window");
    let app = andruna_sysd::documents::open_process_for_handles(process.pid).unwrap();
    let img = andruna_sysd::wm::app_drive::picture::take_picture(app.as_handle(), &cap).unwrap();
    assert_eq!(
        (img.width, img.height),
        (client.width, client.height),
        "a minimized window at its restored size"
    );
    assert!(
        img.bgra.chunks(4).any(|p| p[..3] != [0, 0, 0]),
        "the minimized picture is black"
    );
    assert!(win::is_minimized(h), "the capture restored the window");
    // Where DWM's caption buttons are on the window itself, the picture
    // has the caption's color, not black.
    let px = |x: u32, y: u32| {
        let i = ((y * img.width + x) * 4) as usize;
        u32::from_le_bytes([img.bgra[i], img.bgra[i + 1], img.bgra[i + 2], 0])
    };
    assert_eq!(
        px(img.width - 4, 4),
        CAPTION,
        "the caption buttons' area of the minimized picture"
    );
    // The capture host stays after the capture: sweeps after it log no
    // window of the app.
    let sweeps = watcher.sweeps();
    let end = Instant::now() + Duration::from_secs(5);
    while watcher.sweeps() < sweeps + 3 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(watcher.sweeps() >= sweeps + 3, "the watcher sweeps");
    assert_eq!(watcher.seen(), vec![], "windows the watcher acted on");
    drop(watcher);

    // sysd closes the window; the process ends when the channel closes.
    ch.send(ToApp::Close);
    ch.wait("Destroyed", |m| {
        matches!(m, FromApp::Destroyed).then_some(())
    });
    // `Destroyed` leaves during WM_DESTROY, while Windows still finishes
    // destroying the window.
    let end = Instant::now() + Duration::from_secs(5);
    while win::is_window(h) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!win::is_window(h));
    drop(ch.to_app.take());
    assert_eq!(
        process.wait(Duration::from_secs(10)).unwrap(),
        Some(0),
        "the app process did not end cleanly"
    );
}
