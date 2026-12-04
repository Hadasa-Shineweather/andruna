# 0170 - An app's WebView is hosted by a broker at the task window's integrity

**Status:** draft, 2026-12-04 (not implemented; for the maintainer's decision)

## Context
ADR 0116 runs the WebView2 controller in the app's process, inside its
AppContainer (low integrity), and has sysd's compositor make the host
window a child of the task window (`SetParent` across processes and
integrity levels). Issue #2 showed that on a real mouse press on such a
WebView the task window is deactivated (`WM_ACTIVATE` `WA_INACTIVE` with
no other window) and the browser drops the press: the page sees only the
release, so no HTML button in any app's WebView can be clicked. Keys,
scrolling and hover work; a click posted to the browser's window works.

Measured with `tests/webview-activity/real-click.ps1 -Manual` (a person
clicks): the same view, the same host code and the same adoption into a
plain Win32 window of a medium-integrity process take the click, both as
a top-level window and adopted. Only the variant in which the host runs at
a lower integrity level than its parent loses the press (the fourth
variant, `adopted-appcontainer`, confirms this before this ADR is
accepted). Windows does not let a lower-integrity thread activate a
higher-integrity window (UIPI), and the activation Chromium makes for the
press fails half-way. `MA_NOACTIVATE` from the host window and the task
window activating itself on `WM_PARENTNOTIFY` did not change that:
Chromium's own windows answer `WM_MOUSEACTIVATE` themselves.

## Decision
Each app's WebView2 environment and controllers are hosted by a WebView
broker process that sysd starts per app at the task window's integrity
level (medium), under a restricted token of its own, not inside the
app's AppContainer. The broker runs `andruna-webview`'s host unchanged;
the app keeps talking to it over the existing `andruna-webview` protocol
(`proto.rs`), carried over a pipe that sysd hands to both processes
instead of the in-process queue. The host windows are created by the
broker and adopted by the compositor as now, now at equal integrity.

## Consequences for isolation
- WebView2 runs its renderers in its own sandbox (Chromium's renderer
  sandbox, AppContainer or low-integrity per process type) regardless of
  the process that hosts the controller; untrusted web content does not
  gain rights. What changes is the controller and the browser process:
  they run with the broker's token instead of the app's container token.
- The broker's token must keep what the container gave: no access to the
  user's files outside the app's data directory, and network access only
  when the app holds `INTERNET` (ADR 0116 relies on the container's
  `internetClient` capability for that; the broker needs an explicit
  equivalent, for example WebView2's proxy settings pointed at a refusing
  proxy, or a firewall rule per broker, both to be measured).
- ADR 0158 (app origins never reach the PC) is unaffected: the resolver
  rules are switches of the environment, which the broker creates.
- `shouldInterceptRequest`, cookies and the script bridge cross the pipe
  as they cross the in-process queue now; the extra hop is measured
  before acceptance (the 50-subresource bench of the WebView test).
- One more process per app that uses a WebView; it starts with the first
  WebView and ends with the app.

## Alternatives
1. **Keep the host in the container and drive input ourselves**: the
   compositor takes the pointer messages for the WebView's area and sends
   them with `ICoreWebView2CompositionController::SendMouseInput` (or
   `SendPointerInput`). Needs the composition controller, whose visual
   cannot cross processes (ADR 0116); the pixels would have to reach the
   task window another way (a shared texture per frame). Large, and every
   input type (touch, pen, wheel, IME, drag) becomes ours to forward.
2. **Raise the app's integrity** to medium. Removes the container from
   the whole app, including its Android code. Rejected: the container is
   the app's sandbox (spec 06).
3. **Host WebView2 in sysd itself**. Rejected by ADR 0116: every app's
   web content would run with sysd's token.
4. **A low-integrity task window** for apps with a WebView (the
   compositor's window at the app's level). The compositor and its
   DirectComposition tree live in sysd; splitting a task window into a
   low-integrity process is a rewrite of the compositor's window model.
