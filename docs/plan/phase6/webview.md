# Phase 6: WebView on WebView2

**Status:** 2026-12-02, branch `p6-webview2`. Decisions:
[ADR 0116](../../decisions/0116-webview-on-webview2.md) (the controller in
the app process inside its AppContainer, its window adopted into the task
window, the Java provider) and
[ADR 0117](../../decisions/0117-webview-defaults-visible-to-apps.md)
(defaults apps can observe), both proposed.

## The path

```
 new WebView(context)        WebViewFactory.getProvider: android.software.webview declared
                             getProviderClass: /system/framework/andruna-webkit.jar exists
                               PathClassLoader(jar, /system/lib64/andruna) -> org.andruna.webkit.Provider
 WebViewImpl.init            HostBridge (libandruna_webview.so -> andruna-webview in andruna-app)
                               {"op":"create"} -> WebView2 thread of the process
 host                        environment (user data <package data>\webview2), hidden popup
                             AdoptChild over the window channel -> compositor: SetParent into the task window
                             controller in the host window, settings, event handlers
 layout / scroll / resize    ViewTreeObserver -> {"op":"bounds"}: location in window, size, visible part
 loadUrl(file:///android_asset/x)
                             https://file.andruna.invalid/android_asset/x, WebResourceRequested (deferral)
                             {"ev":"resource"} -> JavaBridge thread: AssetManager -> {"op":"resource"}
 page script                 Android.greet(...) -> sync XHR to https://bridge.andruna.invalid/Android/greet
                             {"ev":"jsCall"} -> JavaBridge thread: @JavascriptInterface method -> {"op":"jsReply"}
 events                      NavigationStarting/Completed, title, history, DevTools console
                             -> {"ev":...} -> main thread: WebViewClient / WebChromeClient
 link the page follows       cancelled; {"ev":"override"} -> shouldOverrideUrlLoading false -> {"op":"navigate"}
 input                       Windows -> WebView2's window (keys, mouse, IME, wheel); the task window
                             keeps Android's window focus, takes the keyboard back on a click in its content
```

## What is built

| Piece | Where | Verified |
| --- | --- | --- |
| Host: environment per process, views in host windows, URL mapping, interface bridge, console, cookies, errors | `crates/andruna-webview` | unit tests; `tests/host.rs` on the real runtime (asset page with script, style and interface, eval, console error, override and navigate, 404 as an HTTP error, back, loadDataWithBaseURL, cookies set, get and removed, an unresolvable host as `ERROR_HOST_LOOKUP`) |
| WebView2 in a package's AppContainer, adoption from a higher-integrity process, no network without `internetClient`, the profile in the package's data | `crates/andruna-webview/tests/appcontainer.rs` with `andruna-webview-probe` | 3 tests pass (page shown inside the other process's window by screenshot) |
| Window channel `AdoptChild` / `ChildAdopted`; `adopt_child`; non-topmost target; focus kept and taken back | `crates/andruna-compositor` (wire, producer, compositor, sys/win, sys/gfx) | wire round trip; the WebView test |
| andruna-app: host symbols, configuration per package, `/system/lib64/andruna` mount | `crates/andruna-app` | the WebView test |
| `libandruna_webview.so` | `crates/andruna-webview/guest`, built by `crates/andruna-gles/tools/build_guest.py` (gles farm stage) | the WebView test |
| Provider `org.andruna.webkit` (WebViewProvider, WebSettings, CookieManager, statics) | `java/webkit`, `andruna-webkit.jar` (`python java/webkit/build.py --stage <art root>`, also `guest-dev services`) | the WebView test |
| WebViewFactory loads the built-in provider | `patches/frameworks/base/0008` | `git apply --check`; the WebView test (framework.jar from `guest-dev framework-java`) |
| `android.software.webview` declared | `java/services` (`SystemFeatures`) | the WebView test |
| Test APK | `tests/webview-activity` | `crates/andruna-sysd/tests/webview_activity.rs` |

## Runs

Machine: Intel Core Ultra 7 258V, Windows 11 build 26300, WebView2
runtime 158.0.4370.45, debug builds.

**Passing run** (farm run 46779482529 of this branch for gles, hwui,
input, framework-java and boot-image; debug builds): every step of
`webview_activity.rs` passes, start to the first page finished 2762 ms;
the screenshot shows the header and, below it, the page (the asset's
style, the interface's answer), and after the window grew by 200 x 150 px
the page fills the larger window. The input step (a real click and keys)
needs the task window in the foreground: on this shared desktop it
reported itself skipped, so typing into a page is not verified by a test
yet. Keys posted to WebView2's window without the foreground do not reach
the page.

Staging note: `stage-dev` installed the framework natives stage of
another branch's run with the same key, whose ART root copy of
framework.jar lacks patch 0008 (the framework stage stages the jars of
its own framework-java dependency, which its key does not cover); the
passing run used `out/framework/*.jar` of this branch's framework-java
stage copied into the ART root.

**Diary** (`cargo xtask app-sweep --app org.billthefarmer.diary --stage
interact`, release builds): before, onCreate failed in
`WebViewFactory.getProvider` (no WebView); now every step is reached
(onResume 5374 ms, first frame, survived, typed), and the app's WebView2
environment runs with its profile in
`data\org.billthefarmer.diary\webview2`. The sweep takes no screenshot,
so Diary's Markdown view itself was not checked by eye.

The end-to-end test, first run on main's framework at 34da382 with the
patched framework.jar built locally: every callback arrived in order
(started, title, console `page ready 2 @14`, `greet WebView 2` on the
JavaBridge thread, finished with the title, evaluateJavascript's result,
override, the second page, back, the data page, cookie set and read).
The screenshot showed the page below the header; one run showed the
header black, the partial-redraw problem that main fixed meanwhile
(buffer age), and the larger window was not laid out again without
declared configuration changes (the test app declares them now).

## Follow-ups (branch `p6-webview-followups`)

`webview_activity.rs` now runs every step without the foreground (debug
builds, the merged main's farm outputs with andruna-webkit.jar built locally,
start to the first page finished 2088 ms): two keys posted to the task
window reach the page's field through the focused WebView; the back key
(Alt+Left) goes back in the WebView's history; a file input gets the file
the app's `onShowFileChooser` returned (`pick.txt 11 picked text`); a
download link reaches the `DownloadListener` with the app's URL; a popup
opens in the WebView of `onCreateWindow` and `window.close` reaches
`onCloseWindow`; location and camera requests end with
`PERMISSION_DENIED` and `NotAllowedError`.

App sweep (release builds, `--stage interact`): Diary reaches every step
(onResume 2504 ms). Metro (`io.github.muntashirakon.Music` 6.1.0, from the
wide sweep's list) stops before its first activity:
`WallpaperManager.getWallpaperColors` throws a NullPointerException in
`Application.onCreate` (no wallpaper service), so neither its WebView nor
its use of `MediaStore.Audio` was reached; both remain to check once a
wallpaper service answers.

## IME and z order (branch `p6-webview-ime-zorder`)

`webview_activity.rs` (debug builds, main's farm outputs at 7210bd1,
andruna-webkit.jar built locally, no foreground): Hebrew keys (the window's
thread on the Hebrew layout, A K U O) reach the page's field as the
characters of Android's key character map; a committed character
(`WM_CHAR` alef, as an IME commits text) reaches it through the WebView's
`InputConnection`; the Hebrew part of the text lays out right to left
(`:dir(rtl)` and `direction: rtl`). An `AlertDialog` over the WebView is
drawn above the page (the WebView's window is cut by the dialog surface's
rectangle, screenshot `3-dialog.png`), and the page shows there again once
the back key dismissed it. An IME composition (`setComposingText`) is
implemented but needs an installed IME to drive, as in the window tests.

## Request interception (branch `p6-webview-intercept`)

`WebViewClient.shouldInterceptRequest` (both overloads and the deprecated
`String` one, through the platform defaults), `onLoadResource` and
`ServiceWorkerClient.shouldInterceptRequest` are offered every request of
a WebView whose client (or service worker client) overrides them, found by
reflection; other WebViews keep the narrow `android_asset` filter. The
host defers WebView2's `WebResourceRequested` (all contexts and source
kinds), sends a `resource` event with the method, headers, main frame,
gesture, redirect and worker flags, and the provider calls the app on an
IO pool (never the WebView2 UI thread). The answer carries the app's
status (0 becomes 200, as on a device), reason, headers, mime and
encoding; its body is streamed in 128 KB chunks through an `IStream` that
WebView2 reads off its UI thread, with backpressure at 4 MB. A `null`
answer lets WebView2 load the request. App-served origins
(`https://localhost`, `appassets.androidplatform.net`) never resolve on the
PC (ADR 0158), so nothing contacts the PC's port 443.

Measured (debug builds, median, 50 subresources): the host test
(`tests/intercept.rs`, loopback HTTP server, 20 alternating loads) takes
54.3 ms without the filter and 58.9 ms with every request offered and
passed back (+4.6 ms; +5.7 ms on an earlier run); served by the app it is
28.4 ms. In the guest (`webview_activity.rs`, three runs each) the same
page from `android_asset` takes 42 ms with a plain client and 95 ms when
the client intercepts (every request round trips through Java), and 63 ms
from `https://localhost` served by `shouldInterceptRequest`.

`webview_activity.rs` checks on the production path: the page at
`https://localhost/` from assets and generated responses (custom header,
a 404, a POST echo, a 3 MB streamed body), XHR and fetch intercepted,
secure-context cookies, `localStorage` and a service worker whose script
and fetches reach `ServiceWorkerClient`, the `appassets` origin, the
`String` overload and `onLoadResource`, and `https://example.com/` still
loading through WebView2 (tolerated offline). A Capacitor app
(`androidScheme: https`) installed from a local APK now renders its page
instead of `ERR_CONNECTION_REFUSED`.
