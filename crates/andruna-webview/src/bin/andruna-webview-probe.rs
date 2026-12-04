//! A test program for the host outside an app: loads one URL in one view
//! and prints the host's events as JSON lines, for the AppContainer tests
//! (`tests/appcontainer.rs`), which run it inside a package's container.
//!
//! ```text
//! andruna-webview-probe <user data folder> <adopt|top> <url> [linger ms]
//! ```
//!
//! With `adopt`, the view's window is offered for adoption: the probe
//! prints `hwnd <value>` and waits (up to 20 s) until another process made
//! it a child window, as sysd's compositor does. After the page finished
//! it prints the document's title (`title <json>`), keeps the window
//! for `linger` milliseconds (default 0) and exits with 0, or with 1 when
//! the view could not be created.
//!
//! With `click` (adopted as with `adopt`), the page is a click test: the
//! probe prints every event and keeps the view until it is ended (at most
//! 5 minutes, then exits with 4). After each click the page reports
//! (`event click` in its console) it loads the page again a second later,
//! so the overlay is back for the next click.

use std::io::Write;
use std::time::{Duration, Instant};

use andruna_webview::proto::{Bounds, Command, Settings};
use andruna_webview::{Config, Host, configure};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{GA_PARENT, GetAncestor, GetDesktopWindow};

fn adopt(raw: isize) -> bool {
    println!("hwnd {raw}");
    let _ = std::io::stdout().flush();
    let h = HWND(raw as *mut _);
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end {
        // SAFETY: queries of a window handle; no pointers.
        let child = unsafe { GetAncestor(h, GA_PARENT) != GetDesktopWindow() };
        if child {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        eprintln!("usage: andruna-webview-probe <user data> <adopt|top> <url> [linger ms]");
        std::process::exit(2);
    }
    let linger = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(0u64);
    configure(Config {
        user_data: args[1].clone().into(),
        adopter: (args[2] == "adopt" || args[2] == "click")
            .then(|| Box::new(adopt) as andruna_webview::Adopter),
    });
    let host = Host::get();
    host.send(
        Command::Create {
            id: 1,
            bounds: Bounds {
                x: 20,
                y: 60,
                width: 400,
                height: 300,
                visible: true,
                clip: None,
                main: true,
            },
            settings: Settings {
                javascript: true,
                ..Default::default()
            },
            language: None,
        },
        Vec::new(),
    );
    host.send(
        Command::Load {
            id: 1,
            url: args[3].clone(),
            headers: Vec::new(),
        },
        Vec::new(),
    );
    let click = args[2] == "click";
    let mut reload: Option<Instant> = None;
    let end = Instant::now()
        + if click {
            Duration::from_secs(300)
        } else {
            Duration::from_secs(60)
        };
    while Instant::now() < end {
        if reload.is_some_and(|r| Instant::now() > r) {
            reload = None;
            host.send(
                Command::Load {
                    id: 1,
                    url: args[3].clone(),
                    headers: Vec::new(),
                },
                Vec::new(),
            );
        }
        let Some(e) = host.next_event(Duration::from_millis(100)) else {
            continue;
        };
        println!("{e}");
        let _ = std::io::stdout().flush();
        match e["ev"].as_str() {
            Some("created") if e["ok"] != true => std::process::exit(1),
            Some("console") if click && e["message"] == "event click" => {
                reload = Some(Instant::now() + Duration::from_millis(1000));
            }
            _ if click => {}
            Some("pageFinished") => {
                host.send(
                    Command::Eval {
                        id: 1,
                        token: 1,
                        script: "document.title".into(),
                    },
                    Vec::new(),
                );
            }
            Some("evalResult") => {
                println!("title {}", e["result"].as_str().unwrap_or(""));
                let _ = std::io::stdout().flush();
                std::thread::sleep(Duration::from_millis(linger));
                std::process::exit(0);
            }
            _ => {}
        }
    }
    std::process::exit(if click { 4 } else { 3 });
}
