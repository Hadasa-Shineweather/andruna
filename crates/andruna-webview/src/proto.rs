//! The messages between the Java provider (`org.andruna.webkit`) and the
//! host: commands as JSON objects (`op` names the command) with an
//! optional binary payload, events as JSON objects (`ev` names the event).
//!
//! The Java side builds and reads them with `org.json`; this module is the
//! one place that defines their fields. Every view is named by an `id` the
//! Java side chooses; replies to an event carry the event's `token`.

use serde::Deserialize;
use serde_json::{Value, json};

/// A view's frame in its task window's client area, in pixels.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    #[serde(default)]
    pub visible: bool,
    /// The visible part of the view, relative to its frame (`[left, top,
    /// right, bottom]`); `None`: all of it.
    #[serde(default)]
    pub clip: Option<[i32; 4]>,
    /// The view is in its activity's main window (not a dialog or popup),
    /// below the task's other surfaces: it is clipped by their occluder
    /// rectangles (ADR 0116).
    #[serde(default = "yes")]
    pub main: bool,
}

fn yes() -> bool {
    true
}

/// What `WebSettings` maps to.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub javascript: bool,
    /// `None`: WebView2's own.
    pub user_agent: Option<String>,
    /// CSS pixels per device pixel: the Android density (`dp`), so pages
    /// lay out as on a device with the window's density.
    pub scale: f64,
    /// `setBuiltInZoomControls` and `setSupportZoom`.
    pub zoom: bool,
    /// `WebView.setWebContentsDebuggingEnabled`.
    pub debugging: bool,
    /// `setSupportMultipleWindows`: `window.open` goes to
    /// `WebChromeClient.onCreateWindow` instead of loading in this view.
    pub multiple_windows: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            javascript: false,
            user_agent: None,
            scale: 1.0,
            zoom: false,
            debugging: false,
            multiple_windows: false,
        }
    }
}

/// A command from the Java side.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Command {
    /// A new view. `language` is the app's locale (BCP 47), used for the
    /// environment when this is the first view.
    #[serde(rename_all = "camelCase")]
    Create {
        id: u32,
        bounds: Bounds,
        #[serde(default)]
        settings: Settings,
        #[serde(default)]
        language: Option<String>,
    },
    Bounds {
        id: u32,
        bounds: Bounds,
    },
    Settings {
        id: u32,
        settings: Settings,
    },
    /// `loadUrl`: `file://` URLs are served from the app (see
    /// [`crate::url`]).
    Load {
        id: u32,
        url: String,
        #[serde(default)]
        headers: Vec<(String, String)>,
    },
    /// `loadDataWithBaseURL`: the payload is the document, served as the
    /// response for `base_url` (or shown as a string without one).
    #[serde(rename_all = "camelCase")]
    LoadData {
        id: u32,
        #[serde(default)]
        base_url: Option<String>,
        mime: String,
        #[serde(default)]
        history_url: Option<String>,
    },
    /// Continues a navigation that `shouldOverrideUrlLoading` let through.
    Navigate {
        id: u32,
        url: String,
    },
    Eval {
        id: u32,
        token: u64,
        script: String,
    },
    Back {
        id: u32,
    },
    Forward {
        id: u32,
    },
    Reload {
        id: u32,
    },
    Stop {
        id: u32,
    },
    /// Whether navigations the page starts are first offered to
    /// `shouldOverrideUrlLoading`.
    Override {
        id: u32,
        ask: bool,
    },
    /// `addJavascriptInterface`: `methods` are the object's
    /// `@JavascriptInterface` methods.
    AddInterface {
        id: u32,
        name: String,
        methods: Vec<String>,
    },
    RemoveInterface {
        id: u32,
        name: String,
    },
    /// The answer to a `resource` event: the payload is the body.
    Resource {
        token: u64,
        status: u16,
        mime: String,
    },
    /// The answer to a `jsCall` event: `result` is JSON
    /// (`{"value": ...}` or `{"error": "..."}`).
    JsReply {
        token: u64,
        result: String,
    },
    Focus {
        id: u32,
    },
    /// A key the app's view hierarchy delivered to the focused WebView
    /// (Android's input path, while Windows' keyboard focus is elsewhere):
    /// passed to the page as the browser's own key event.
    #[serde(rename_all = "camelCase")]
    Key {
        id: u32,
        down: bool,
        /// DOM `KeyboardEvent.key`.
        key: String,
        /// DOM `KeyboardEvent.code`.
        #[serde(default)]
        code: String,
        /// The text the key types (empty for none).
        #[serde(default)]
        text: String,
        /// The Windows virtual key code.
        #[serde(default)]
        windows_key: i32,
        /// DevTools modifiers: 1 Alt, 2 Ctrl, 4 Meta, 8 Shift.
        #[serde(default)]
        modifiers: i32,
    },
    /// Text input from the WebView's `InputConnection` (the app's IME
    /// path): a DevTools `Input` domain method (`Input.insertText`,
    /// `Input.imeSetComposition`) with its JSON parameters. Other domains
    /// are refused.
    Input {
        id: u32,
        method: String,
        params: String,
    },
    /// The answer to a `newWindow` event: the view the new window shows
    /// in (`None`: no window, `window.open` returns null).
    NewWindow {
        token: u64,
        #[serde(default)]
        view: Option<u32>,
    },
    Destroy {
        id: u32,
    },
    CookieSet {
        token: u64,
        url: String,
        value: String,
    },
    CookieGet {
        token: u64,
        url: String,
    },
    #[serde(rename_all = "camelCase")]
    CookieRemove {
        token: u64,
        session_only: bool,
    },
    /// The browser's version (answered at once, not by the UI thread).
    Version,
    /// Places every view again (the task's occluders changed); sent by
    /// the host itself.
    Reclip,
}

/// Parses a command.
pub fn parse(json: &[u8]) -> Result<Command, String> {
    serde_json::from_slice(json).map_err(|e| e.to_string())
}

/// An event for the Java side.
pub fn event(name: &str, fields: Value) -> Value {
    let mut v = fields;
    if let Value::Object(m) = &mut v {
        m.insert("ev".into(), json!(name));
    }
    v
}

/// Android's `WebViewClient.ERROR_*` for a WebView2 error status.
pub fn android_error(status: i32) -> i32 {
    // COREWEBVIEW2_WEB_ERROR_STATUS values (WebView2.h).
    match status {
        // CERTIFICATE_COMMON_NAME_IS_INCORRECT .. CERTIFICATE_IS_INVALID
        1..=5 => -11, // ERROR_FAILED_SSL_HANDSHAKE
        // SERVER_UNREACHABLE
        6 => -2, // ERROR_HOST_LOOKUP
        // TIMEOUT
        7 => -8, // ERROR_TIMEOUT
        // ERROR_HTTP_INVALID_SERVER_RESPONSE
        8 => -1,
        // CONNECTION_ABORTED, CONNECTION_RESET, DISCONNECTED, CANNOT_CONNECT
        9..=12 => -6, // ERROR_CONNECT
        // HOST_NAME_NOT_RESOLVED
        13 => -2, // ERROR_HOST_LOOKUP
        // REDIRECT_FAILED
        15 => -9, // ERROR_REDIRECT_LOOP
        // VALID_AUTHENTICATION_CREDENTIALS_REQUIRED, ..._PROXY_...
        17 | 18 => -4, // ERROR_AUTHENTICATION
        _ => -1,       // ERROR_UNKNOWN
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_parse() {
        let c = parse(
            br#"{"op":"create","id":3,"bounds":{"x":1,"y":2,"width":30,"height":40,"visible":true},
                "settings":{"javascript":true,"scale":1.5},"language":"he-IL"}"#,
        )
        .unwrap();
        assert_eq!(
            c,
            Command::Create {
                id: 3,
                bounds: Bounds {
                    x: 1,
                    y: 2,
                    width: 30,
                    height: 40,
                    visible: true,
                    clip: None,
                    main: true,
                },
                settings: Settings {
                    javascript: true,
                    scale: 1.5,
                    ..Default::default()
                },
                language: Some("he-IL".into()),
            }
        );
        assert_eq!(
            parse(br#"{"op":"loadData","id":1,"baseUrl":null,"mime":"text/html"}"#).unwrap(),
            Command::LoadData {
                id: 1,
                base_url: None,
                mime: "text/html".into(),
                history_url: None
            }
        );
        assert_eq!(
            parse(br#"{"op":"cookieRemove","token":9,"sessionOnly":true}"#).unwrap(),
            Command::CookieRemove {
                token: 9,
                session_only: true
            }
        );
        assert_eq!(parse(br#"{"op":"version"}"#).unwrap(), Command::Version);
        assert!(parse(br#"{"op":"nope"}"#).is_err());
        assert!(parse(b"not json").is_err());
    }

    #[test]
    fn events_carry_their_name() {
        let e = event("title", json!({"id": 1, "title": "t"}));
        assert_eq!(e["ev"], "title");
        assert_eq!(e["title"], "t");
    }

    #[test]
    fn error_codes() {
        assert_eq!(android_error(13), -2);
        assert_eq!(android_error(7), -8);
        assert_eq!(android_error(12), -6);
        assert_eq!(android_error(0), -1);
    }
}
