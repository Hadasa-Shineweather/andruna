# 0164 - The background driver: input and pictures without the desktop

**Status:** proposed, 2026-12-04

Amended by [ADR 0172](0172-app-owned-window.md) (2026-12-04): with `window_owner = "app"` the
pipe, its DACL and the peer checks stay in sysd; sysd sends each step
(`Drive`) and idle query (`InputIdle`) to the app over the window
channel and the app applies them to its window. Screenshots use
`PrintWindow` from sysd; a minimized window's picture comes from the
app (`CaptureMinimized`).

## Context
Agents and tests drove apps with Windows' own input: `SendInput`,
`SetCursorPos`, posted `WM_KEYDOWN`/`WM_SETFOCUS` messages and screen
grabs. On a desktop someone is using, that moves their cursor, takes the
foreground, types into their window, and fails when the app's window is
covered, minimized or on another virtual desktop. Agents need what browser
automation gives: the app's picture and a way to give it input, while the
window stays in the background and the user's desktop is untouched.

## Decision
- **Input goes into the compositor, not into Windows.**
  `Compositor::drive(window, Step)` applies a step on the compositor's
  thread through the same trackers and delivery as Windows' input: touch
  contacts (multi-touch), the mouse (buttons, hover, wheel), keys and text.
  The app receives ordinary `MotionEvent`s and `KeyEvent`s on its
  InputChannel (touchscreen, mouse or keyboard source and device, Android
  timing), with ADR 0108's routing to dialogs and child windows. Keys a PC
  keyboard has go through `KeyTracker` with their scan code; Back, Home and
  the other system keys come as the virtual keyboard's. A key's characters
  follow the active Windows keyboard layout, as with a real keyboard
  (`KEYCODE_H` types `י` under the Hebrew layout); exact text is sent as
  text. Text (any script,
  Hebrew included) is committed to the focused editor's InputConnection, as
  an IME commits it. `drive::perform` runs timed gestures: tap, long press,
  swipe, drag, two-finger pinch, click, scroll, key chords.
- **Android focus only.** A step that needs focus gives the window
  Android's window focus (`InputEvent::Focus`), as a click on it would; the
  Windows window is never activated, raised or given keyboard focus, and
  the cursor is never moved.
- **Coordinates.** `Point` is in the window's client pixels by default
  (the pixels of a screenshot, caption bar included), or in the app
  window's pixels (`getX`/`getY`), or in dp (app pixels divided by
  `densityDpi / 160`).
- **Pictures from our own composition.** `Compositor::screenshot` prints
  the task window's client area as DWM composes it (`PrintWindow` with full
  content), never a screen grab, so a covered window or one on another
  virtual desktop (cloaked) gives its own picture. A minimized window has
  no composition; its DirectComposition tree is shown for a moment in a
  cloaked, non-activating capture host window at the restored size, printed
  there and taken back. WebView2 views (ADR 0116) are separate windows and
  are not in that tree: a minimized window's picture lacks them.
- **Interfaces.** Tests call `WindowManager::drive`, `screenshot` and
  `wait_idle` (input handled and the picture still). Tools use
  `cargo xtask drive` (`list`, `screenshot`, `tap`, `long-press`,
  `swipe`, `drag`, `pinch`, `click`, `scroll`, `key`, `text`, `focus`,
  `wait-idle`, `dump-ui`), which talks to sysd over the driver's pipe.
- **The driver's pipe is a development tool and off by default.** sysd
  creates `\\.\pipe\Andruna.drive.<user SID>.<session>.<instance>` only
  when started with `--drive` or with `ANDRUNA_DRIVE=1` in its
  environment; the installed product starts sysd with neither, so a
  shipped installation has no such pipe. Its DACL is protected and has one
  allow ACE, full access for the user's SID, after deny ACEs for
  `ALL APPLICATION PACKAGES` and `ALL RESTRICTED APPLICATION PACKAGES`;
  remote clients are refused. sysd also checks each client process: it
  must run as the same user and not in an AppContainer, or the connection
  is closed unanswered. App processes run in their package's AppContainer
  (ADR 0114), so no app can open the pipe, and none can inject input into
  another app. sysd's main pipe keeps its own rules; the driver adds no
  request to it.
- **Real input stays tested.** Tests about Windows input itself (pointer
  messages, keyboard layouts, the title bar, input latency) keep using
  Windows' input; tests of app behavior use the driver.

## Consequences
- Tests and agents run while the maintainer uses the PC, and do not depend
  on which window is in front.
- The driver's input skips what Windows adds before our window procedure
  (keyboard layout translation, touch prediction, coalescing); those paths
  are only covered by the real-input tests.
- Tests: `andruna-compositor/tests/drive.rs` (input and pictures of a
  covered, cloaked and minimized window, foreground unchanged),
  `andruna-sysd/tests/drive_security.rs` (off by default, the pipe's DACL,
  a contained process cannot open it and is not an allowed peer).
- `xtask` depends on `png` (already in the tree for the sysd tests).
