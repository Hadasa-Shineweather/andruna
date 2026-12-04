//! What the window service gets from sysd's task windows (ADR 0085, ADR
//! 0086), through sysd's real `WindowManager` and compositor thread:
//!
//! - `task_window_notices_for_the_window_service`: a task window whose app
//!   has its main surface reports the surface id and layout
//!   (`surface_of`), which become the `window` control line
//!   (`WindowInfo::from_layout`: bounds, density, caption inset); a resize
//!   of the Windows window is a `Layout` notice with the new frame; the
//!   window's `InputChannel` is a sequenced-packet pipe (what the system
//!   server's host installs as a descriptor); closing the window is a
//!   `Closed` notice.
//!
//! The end-to-end test with a framework app is `tests/window_activity.rs`.

use std::os::windows::io::BorrowedHandle;
use std::sync::mpsc;
use std::time::Duration;

use andruna_compositor::geom::Size;
use andruna_sysd::framework::WindowInfo;
use andruna_sysd::wm::{TaskSpec, WindowManager, WindowNotice};

#[test]
fn task_window_notices_for_the_window_service() {
    let wm = WindowManager::new();
    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    wm.set_listener(Some(Box::new(move |n| {
        let _ = tx.lock().unwrap().send(n);
    })));
    let task = match wm.open_task(&TaskSpec {
        package: "org.andruna.windowservice".into(),
        activity: None,
        title: "Andruna window service test".into(),
        icon: None,
        client_size: Some(Size::new(640, 480)),
        ..Default::default()
    }) {
        Ok(t) => t,
        Err(e) => {
            // No desktop (a service session): sysd runs apps headless.
            eprintln!("skipped: no compositor: {e}");
            return;
        }
    };
    let w = task.window;
    assert!(wm.surface_of(w).is_none(), "no surface before the app runs");

    // The app process: this one (any process with PROCESS_DUP_HANDLE).
    // SAFETY: the pseudo handle of the current process is always valid.
    let me = unsafe {
        BorrowedHandle::borrow_raw(windows::Win32::System::Threading::GetCurrentProcess().0)
    };
    let sid = wm
        .attach_app(w, std::process::id(), me)
        .expect("main surface");
    let (s2, layout) = wm.surface_of(w).expect("surface and layout");
    assert_eq!(s2, sid);
    let info = WindowInfo::from_layout(sid.0, &layout);
    assert_eq!(info.surface, sid.0);
    assert!(info.density >= 160, "density {}", info.density);
    // The client area holds the bottom bar below the app's window (ADR
    // 0145).
    let bar = andruna_compositor::chrome::bar_height(true, info.density * 96 / 160);
    assert_eq!((info.width, info.height), (640, 480 - bar));
    // The caption bar (ADR 0031): 32 effective pixels.
    let want_caption = (32 * info.density as i32 + 80) / 160;
    assert!(
        (info.caption - want_caption).abs() <= 1,
        "caption {} at density {}",
        info.caption,
        info.density
    );
    let line = andruna_sysd::framework::window_line("org.andruna.windowservice", 7, &info);
    assert!(
        line.starts_with(&format!("window org.andruna.windowservice 7 {} ", sid.0)),
        "{line}"
    );

    // A resize: a layout notice with the new frame, for the same surface.
    wm.compositor()
        .unwrap()
        .set_client_size(w, Size::new(400, 600))
        .unwrap();
    let n = loop {
        match rx
            .recv_timeout(Duration::from_secs(10))
            .expect("layout notice")
        {
            WindowNotice::Layout {
                surface, layout, ..
            } if layout.config.window.bounds.width() == 400 => break (surface, layout),
            _ => continue,
        }
    };
    assert_eq!(n.0, sid);
    let resized = WindowInfo::from_layout(sid.0, &n.1);
    // The bottom bar (ADR 0145) is below the app's window.
    let dpi = resized.density * 96 / 160;
    let bar = andruna_compositor::chrome::bar_height(true, dpi);
    assert_eq!((resized.width, resized.height), (400, 600 - bar));

    // The window's InputChannel for addToDisplay.
    let pipe = wm.input_channel(w).expect("input channel");
    assert!(andruna_seqpacket::is_seqpacket(pipe.as_raw_handle()));
    drop(pipe);

    // Closing the window.
    wm.close(w);
    let closed = loop {
        match rx
            .recv_timeout(Duration::from_secs(10))
            .expect("closed notice")
        {
            WindowNotice::Closed { package, pid } => break (package, pid),
            _ => continue,
        }
    };
    assert_eq!(
        closed,
        ("org.andruna.windowservice".to_string(), std::process::id())
    );
    assert!(wm.wait_closed(w, Duration::from_secs(5)));
    assert!(wm.surface_of(w).is_none());
    drop(task);
    wm.shutdown();
}
