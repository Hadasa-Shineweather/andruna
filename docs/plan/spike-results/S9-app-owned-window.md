# Spike S9 results: the app's window owned by the app process

Plan: [spike-app-owned-window.md](../spike-app-owned-window.md). Each
part has its own section, in the order A, B, C, D and T1.

## Part A: WebView click in an app-owned window

Branch `spike/aow-webview-click`, based on `p6-ogenplay-dialog-2`
(commit 77273030).

Question: does a WebView2 child of a top-level window created inside the
same AppContainer take a real click (pointerdown, mousedown and click all
reach the page)?

**Answer: yes.** A top-level window owned by the app process in its
AppContainer (plain or styled like the task window with DirectComposition)
takes a real mouse click: pointerdown, mousedown and click all reach the
page. A WebView host in the AppContainer adopted as a child of a window of
a higher-integrity process does not: the mouse press is lost and only the
release arrives, with or without `EnableMouseInPointer` in the host. Touch
reaches the page in every layout tested. See the manual mouse run of
15:24 below.

### What was built

- `andruna-webview-probe` has two new modes. `click-owned`: the probe,
  started inside a package's AppContainer, creates a plain top-level
  window (redirection bitmap, system background) on a thread of its own and
  adopts the WebView host window into it with `SetParent`, in the same
  process. `click-owned-dcomp`: the same window styled like the
  compositor's task window: `WS_EX_NOREDIRECTIONBITMAP`, per-monitor DPI
  v2, and its client area filled by a DirectComposition surface (D3D11
  device, `CreateTargetForHwnd(topmost = false)` as `gfx.rs` does, color
  `#205090`) beneath the child windows. Everything (window, WebView host,
  WebView2 browser processes) runs in the one AppContainer; the test
  process (medium integrity) only watches.
- `crates/andruna-webview/tests/appcontainer.rs`:
  `a_click_reaches_a_contained_view_in_a_window_of_its_own_container`
  (variant `owned-appcontainer`) and
  `a_click_reaches_a_contained_view_in_a_dcomp_window_of_its_own_container`
  (variant `owned-appcontainer-dcomp`).
- `tests/webview-activity/real-click.ps1 -Manual` runs both new variants
  after `adopted-appcontainer`, with `--test-threads=1`, and takes
  `-TaskTree <dir>` to run the `task` variant in a checkout whose guest is
  staged.

### Verified without real input (2026-12-04, main PC)

No `SendInput` was used. Both variants passed in two runs (the second
with the whole `appcontainer` test file, 6 of 6).

| Check | owned-appcontainer | owned-appcontainer-dcomp |
| --- | --- | --- |
| Integrity of the test process | 0x2000 (medium), no AppContainer | same |
| Integrity of the probe (window owner) | 0x1000 (low), AppContainer | same |
| Hit chain at the button (`ChildWindowFromPointEx`, z-order independent) | 5 windows, all low, all AppContainer, ends in the probe's window | same |
| Window on screen at the button (`WindowFromPoint`) | the page's `Chrome_RenderWidgetHostHWND`, root the probe's window | same |
| Posted click (`PostMessage` WM_LBUTTONDOWN/UP to the render widget) | pointerdown, mousedown, pointerup, mouseup, click | same |
| Capture (`capture::window`, `PrintWindow` full content) | the page's panel `(44, 49, 60)` shows in the window | the panel shows, and the DComp content `(32, 80, 144)` shows beside the view |

The hit chain, as logged (dcomp variant; the plain one has the same shape):

```text
0 Chrome_RenderWidgetHostHWND  pid 34212 (WebView2 browser)  integrity 0x1000 appcontainer true
1 Chrome_WidgetWin_1           pid 34212                     integrity 0x1000 appcontainer true
2 Chrome_WidgetWin_0           pid 43180 (probe)             integrity 0x1000 appcontainer true
3 Andruna.WebView              pid 43180                     integrity 0x1000 appcontainer true
4 AndrunaOwnedWindow           pid 43180                     integrity 0x1000 appcontainer true
```

So in the owned layout, unlike today's task window (medium, in sysd), every
window from the top-level down to the render widget has one integrity
level. This is the condition under which the adopted control variants take
a real click.

The captures are written to `target/tmp/owned-appcontainer.bmp` and
`target/tmp/owned-appcontainer-dcomp.bmp` by each run.

Note: the test thread must be per-monitor DPI aware (as the probe's windows
are); otherwise the positions of the probe's windows are scaled for the test
and the posted click lands outside the button. The test sets it.

### Manual run of 2026-12-04 15:08

The maintainer ran `real-click.ps1 -Manual`. In the task and owned windows
the press was a touch on the touch screen, not a mouse click (the script
did not yet ask for the mouse or log the pointer type), so this run gives
no mouse result for them.

| Variant | Input | down | click |
| --- | --- | --- | --- |
| plain | mouse | yes | yes |
| adopted | mouse | yes | yes |
| adopted-appcontainer | none | the view was not created (white window) | |
| owned-appcontainer-dcomp | touch | yes | yes |
| owned-appcontainer | touch | yes | yes |
| task | mouse | no | no |
| task | touch | yes | yes |

The adopted-appcontainer window stayed white: the probe's
`CreateCoreWebView2Controller` completed with E_ABORT (0x80004004), the
probe exited, and the test waited 60 s for a page that would not come.
It did not reproduce in 11 automated runs afterwards (alone, and after the
control test as in the script), and no browser process or package folder
of an earlier run was left at that time, so the cause is an intermittent
abort of the controller request in this cross-process, cross-integrity
layout, not left-over state. The script and tests now handle it:

- the tests detect a view that was not created and start the probe again
  (up to 3 attempts, each logged as `retry ...` in red);
- the probe writes why it exits;
- the script refuses to start while a click test of an earlier run still
  runs, stops WebView2 processes of earlier test packages and removes their
  folders, prints `NO RESULT for: ...` for a variant without a result line
  and exits with 1;
- the page reports `pointerType` with each press, every result line ends
  with `pointerType=mouse|touch|pen`, and the prompt asks for the mouse.

### The real mouse click (manual run of 2026-12-04 15:24)

One manual mouse click per variant, by the maintainer. Before handing the
run over, all seven windows were checked
with posted clicks only (no real input): plain, adopted,
adopted-appcontainer and both owned variants (`click_control`, and the
`appcontainer` file 6 of 6), and task and task-mip (the task test in the
`p6-ogenplay-dialog` worktree at commit 521984b6, with and without
`ANDRUNA_MOUSE_IN_POINTER=1`); each window showed its page and the posted
click reached it. Command (from this checkout, everything prebuilt; the
task variants run in that worktree, whose guest is staged):

```powershell
cd C:\dev\andruna\.claude\worktrees\agent-af8ded71370f1beee
powershell -ExecutionPolicy Bypass -File tests\webview-activity\real-click.ps1 -Manual -TaskTree C:\dev\andruna\.claude\worktrees\agent-adbbc8bbc2dabf9d9
```

Order of windows: plain, adopted, adopted-appcontainer, task, task-mip
(the WebView host calls EnableMouseInPointer), owned-appcontainer,
owned-appcontainer-dcomp. Each waits up to 30 s for a mouse click. The
script ends with one `manual-result <variant>: ... pointerType=...` line
per variant; logs in `out\real-click`.

| Variant | Window and host | Input | down | click | Events the page reported |
| --- | --- | --- | --- | --- | --- |
| plain | one medium process, host top-level | mouse | yes | yes | pointerdown (mouse), mousedown, mouseup, click |
| adopted | one medium process, host adopted | mouse | yes | yes | pointerdown (mouse), mousedown, mouseup, click |
| adopted-appcontainer | parent medium, host low (AppContainer) | mouse | no | no | pointerup, mouseup only (three clicks) |
| task | task window medium (sysd), host low | mouse | no | no | pointerup (mouse), mouseup only |
| task-mip | as task, host calls EnableMouseInPointer | mouse | no | no | pointerup (mouse), mouseup only |
| owned-appcontainer | window and host low, one AppContainer process | mouse | yes | yes | pointerdown (mouse), mousedown, pointerup, mouseup, click |
| owned-appcontainer-dcomp | as above, DComp task-style window | mouse | yes | yes | pointerdown (mouse), mousedown, pointerup, mouseup, click |

The adopted-appcontainer line logs `pointerType=none` because the type is
reported with pointerdown, which never arrived; the maintainer used the
mouse. In this run the view was created on the first attempt (no retry).

### Conclusion

- The lost mouse press follows the integrity difference between the WebView
  host and its top-level window, not sysd, the task window's
  DirectComposition content or the Android path: the same host in an
  AppContainer loses the press when adopted into a plain window of a
  medium-integrity test process, and keeps it when the top-level window is
  created by the contained process itself, plain or DComp-styled.
- `EnableMouseInPointer` in the host does not help (task-mip).
- A top-level window owned by the app in its AppContainer takes a real
  mouse click. For the decision this spike feeds, this rules in option 1
  (the app process owns its window) on the input question; parts B to D
  answer its cost and what the window keeps.

## Part B: input latency and memory

**Status:** measured 2026-12-04 on the main PC (Windows 11 Pro 10.0.26300,
x64, hardware Direct3D 11 device), release builds for
`x86_64-pc-windows-gnullvm`.

**Answer.** Moving the window into the app process removes one process
hop from the input path: about 60 to 115 us at the median and 120 to 200
us at p95, out of a frame of about 8 ms. Drawing and presenting cost the
same on both paths (the same swap chain on a composition surface handle),
and the composition that shows the frame comes at the same time on both.
The app process pays about 0.1 MiB of private memory more for its own
window, composition device, target and visuals, or about 1.9 MiB if it
also draws the title bar with Direct2D and DirectWrite as the compositor
does. sysd saves almost nothing per window (tens of KiB); it saves its
whole compositor (about 21 MiB private working set) only if no window at
all is left in sysd.

### Method

Two programs, neither shipped:

- [`crates/andruna-compositor/examples/aow_latency_probe.rs`](../../../crates/andruna-compositor/examples/aow_latency_probe.rs):
  the app process. Mode `today` has no window: it reads Android
  `InputMessage`s from the task window's `InputChannel`, answers each
  with a finished signal and presents a frame into the compositor's
  surface. Mode `own` creates a top-level window as the compositor does
  (`WS_EX_NOREDIRECTIONBITMAP`, per-monitor DPI v2, `EnableMouseInPointer`),
  its own DirectComposition desktop device, target and visuals, and the
  same swap chain on a composition surface handle (`NativeSurface`, three
  buffers, 800 x 600 RGBA); each key message presents a frame from the
  window procedure.
- [`crates/andruna-sysd/examples/aow_latency_bench.rs`](../../../crates/andruna-sysd/examples/aow_latency_bench.rs):
  plays sysd. It runs the compositor in process, installs a test
  package's AppContainer and starts the probe in it with
  `andruna_sysd::appcontainer::launch` (no capabilities, the default
  container kind), passing the `InputChannel` and the surface handle as
  inherited handles as sysd does.

Input never comes from a person or `SendInput`: keys are posted with
`PostMessageW` (`WM_KEYDOWN` for `A`, then `WM_KEYUP`) to the compositor's
task window (today) or to the probe's window (candidate); touch moves go
in through the background driver (`Compositor::drive`, ADR 0164). One
input at a time: the next is sent after the probe reported the previous
one and a 25 ms pause; 10 warm-up samples are dropped, 300 are kept per
series.

Timestamps are on the uptime clock (`QueryUnbiasedInterruptTimePrecise`,
`andruna_compositor::clock::uptime_ns`), which reads the same in every
process:

- *sent*: in the bench, just before `PostMessageW` or `drive`;
- *app has it*: today, when `recv` on the `InputChannel` returned in the
  app process; candidate, at the entry of the app's window procedure;
- *Present returned*: after clearing the back buffer and `Present(0)`;
- *next compositor tick*: when `DCompositionWaitForCompositorClock`
  returned after the present, the composition that takes the frame.

Memory: `GetProcessMemoryInfo` (`PROCESS_MEMORY_COUNTERS_EX2`) of the
probe between its setup steps (the probe waits on stdin at each step;
300 ms settle), and of the bench process before and after each task
window (500 ms settle). `cargo xtask mem-regions --pid` of the bench with
five task windows open.

Run:

```
cargo build --release --target x86_64-pc-windows-gnullvm \
    -p andruna-compositor --example aow_latency_probe \
    -p andruna-sysd --example aow_latency_bench
target/x86_64-pc-windows-gnullvm/release/examples/aow_latency_bench.exe 300 [hold-seconds]
```

### Latency

Three runs; run 1 on a quiet machine, runs 2 and 3 while other agents
built on the same PC. Microseconds, median / p95, n = 300 each.

| Series | Run 1 | Run 2 | Run 3 |
| --- | ---: | ---: | ---: |
| Today, key: sent to app has it | 117 / 218 | 217 / 386 | 172 / 335 |
| Today, touch move (driver): sent to app has it | 104 / 214 | 199 / 428 | 177 / 371 |
| Candidate, key: sent to app has it | **57 / 96** | **101 / 174** | **109 / 188** |
| Today, key: app has it to Present returned | 88 / 134 | 142 / 288 | 159 / 278 |
| Candidate, key: app has it to Present returned | 89 / 138 | 150 / 251 | 169 / 254 |
| Today, key: sent to Present returned | 205 / 349 | 365 / 660 | 335 / 598 |
| Candidate, key: sent to Present returned | **148 / 231** | **254 / 428** | **278 / 426** |
| Today, key: sent to next compositor tick | 7879 / 8154 | 7598 / 8115 | 7678 / 8050 |
| Candidate, key: sent to next compositor tick | 7841 / 8125 | 7682 / 8053 | 7608 / 8002 |
| Today: compositor publish to the app's finished signal | - | 102 / 332 (n 933) | 78 / 300 (n 933) |

Reading:

- The difference is the hop from sysd's window thread through the
  `InputChannel` to the app: 60 to 115 us at the median, 120 to 200 us
  at p95. In the candidate the message goes from the Windows queue
  straight to the app's window procedure.
- Presenting is the same work on both paths (same swap chain kind, same
  device), and it measures the same.
- The next compositor tick is 7.6 to 7.9 ms after the input on both
  paths: the frame waits for the display's composition, about 8.3 ms
  here, and the input hop is a small part of it. The median sits near
  the end of the period rather than in its middle because the 25 ms
  pacing locks the samples to a phase of the display clock; that phase
  is the same for both paths, so the comparison holds, but this column
  is not an input-to-photon figure.
- The finished signal (publish to the app's reply, the dispatcher's
  responsiveness) is about 80 to 100 us at the median today. With the
  window in the app the dispatcher is in the same process as the window
  procedure, so this round trip leaves the input path.

Limits:

- Pointer messages cannot be posted: `PostMessageW(WM_POINTERUPDATE)`
  fails with `0x800703EA` ("The window cannot act on the sent message")
  for any window, so pointer input was not sampled on either path. Today
  the touch series went in through the background driver, which skips
  Windows' queue and the `WM_POINTER` handling; it matches the key series
  within noise. Pointer latency through Windows' input stack needs real
  or synthetic-device input, which part D's rules allow only on the
  second PC.
- The app side here is a Rust decoder of the `InputMessage`, not
  libinput's `InputConsumer` under the framework, and a clear plus
  `Present` instead of a real frame. Both are the same on the two paths;
  a real app adds its own dispatch and draw time to both.
- Keys posted to a window skip `TranslateMessage` on the sender side and
  the raw input thread; both paths skip them alike.

### Memory

Private working set / private commit, KiB. App process steps are the
probe in its AppContainer (run 3; runs 1 and 2 within 150 KiB).

| App process step | Today | Candidate |
| --- | ---: | ---: |
| Process start | 1 076 / 3 548 | 1 028 / 3 492 |
| Direct3D 11 device | +12 280 / +27 020 | +12 400 / +27 128 |
| DirectComposition desktop device | - | +40 / +160 |
| Top-level window, target, two visuals, commit | - | +92 / +92 |
| Swap chain on a composition surface, first present | +1 160 / +1 456 | +1 188 / +1 388 |
| Total, window without title bar drawing | 14 516 / 32 024 | 14 748 / 32 260 |
| Direct2D device and DirectWrite factory (title bar) | - | +1 780 / +1 596 |
| Total with title bar drawing | 14 516 / 32 024 | 16 528 / 33 856 |

The window itself costs the app process about 0.1 MiB (device, window,
target and visuals: +132 KiB working set, +252 KiB commit). Drawing the
title bar in the app as the compositor does today (Direct2D and
DirectWrite) adds about 1.7 MiB, once per process. The Direct3D device,
which dominates, is there on both paths. GPU memory (swap chain buffers)
is not in these figures; it is charged to the app process on both paths,
as the app creates the swap chain on both.

sysd's side (the bench process plays sysd's compositor; runs 1 to 3):

| sysd step | Private WS | Commit |
| --- | ---: | ---: |
| Compositor thread started (devices, DirectWrite, vsync) | +13.5 to +13.7 MiB | +27.9 to +28.1 MiB |
| First task window, surface and `InputChannel` | +6.7 to +9.6 MiB | +7.2 to +10.4 MiB |
| Each further task window (2 to 5) | -28 to +32 KiB | -84 to +20 KiB |

`mem-regions` of the bench with five task windows (run 2): private
working set 22.6 MiB, of which host private heaps and driver allocations
18.8 MiB, graphics driver DLLs 2.2 MiB, other DLLs 1.4 MiB; the CSV is
`scratch/aow-bench-memregions.csv` (outside the repository).

What sysd would save: per window, nothing measurable here (tens of KiB;
DirectComposition visuals and surfaces live in DWM, not in sysd). The
first window costs 7 to 10 MiB and the compositor about 14 MiB more, so
sysd saves about 21 MiB private (35 MiB commit) only if it has no window
at all; it keeps them while it shows any window of its own (starting
windows, system dialogs, toasts). In the [memory
baseline](../memory-baseline.md) sysd grew from 35 to 49 MiB as task
windows were opened and closed; that growth is not reproduced by windows
without apps and is not explained by this part.

### Net

Per app, the candidate costs +0.1 to +1.9 MiB private in the app process
and saves 60 to 115 us (median) of input latency, out of about 8 ms to
the composition that shows the frame. The latency gain is real but small
against the frame; it is not a reason on its own to move the window, nor
a reason against it. Memory is not a reason against it either.

## Part C: what moves, what sysd brokers, and the size of the work

**Status:** design and sizing, 2026-12-04. Read from `main` at 93e18da4;
nothing was built or measured for this part. Statements marked
*(verify)* are reasoning that a probe has to confirm; the probes are
listed in the work breakdown (T1) or belong to part D.

### Summary

- **The compositor is already a library that runs outside sysd.**
  `andruna-launch` runs a `Compositor` in its own process for the starting
  window (ADR 0165), and `andruna-app` already links `andruna-compositor`
  (the producer side). Moving the task window into the app process is
  mostly running the same `Compositor` there for one window and turning
  sysd's `wm::WindowManager` from the owner of the windows into a broker
  that gives each app its window's spec and takes back a small set of
  events.
- **What moves to the app:** the Windows window, its DirectComposition
  tree, the chrome (title bar, caption buttons, bottom bar), hit testing,
  resize, Snap, letterbox, all Windows input and its translation, IME
  composition, UI Automation, child surfaces, dialogs and popups, and the
  WebView windows (no more cross-process `SetParent`).
- **What stays in sysd:** settings and saved placements (files the
  container cannot read), toasts, clipboard, the crash dialog route, the
  driver's pipe, screenshots, the location broker, the system server's
  `window` lines, and the input services (andruna_inputd).
- **Broker calls needed:** about a dozen messages on the existing window
  channel, all small: window spec in, placement, close request, first
  frame, IME text and layout changes out, InputChannel handles brokered by
  `DuplicateHandle` from the app's process.
- **Security delta is smaller than it looks.** A compromised app can
  already create, show and place its own top-level windows today (every
  app process runs its own native code on the user's desktop, in a job
  with no UI limits; WebView hosts are such windows). What it gains is
  control over the chrome that is trusted today because sysd draws it,
  most importantly the **location indicator** (ADR 0145). What the design
  loses is today's cross-process parent and child between sysd's
  compositor thread and every app's WebView thread, which attaches their
  input queues *(verify)* and couples all apps' windows to one thread; that
  is a robustness and isolation gain.
- **Size:** about 25 agent-days in 13 tasks; with four agents in
  parallel, about 7 to 8 working days end to end.
- **Recommendation:** go, if parts A and D come back green, with two
  conditions: a per-package nested job with UI limits chosen by probe, and
  the location indicator kept outside the app's control.

### 1. Inventory

"Today" names the code that does it; "AOW" is the app-owned window.
"Moves" means the code runs in `andruna-app` (the same compositor code,
one window per process); "stays" means sysd keeps it; "broker" names the
message on the window channel (sysd and the app already share one per task
window, `andruna_compositor::channel` and `producer`).

| Feature | Today | AOW | Broker call and risk |
| --- | --- | --- | --- |
| Title bar and caption buttons | `compositor.rs` draws the caption with Direct2D in the window's tree (`gfx.rs` `caption` layer); DWM's caption buttons through `win::dwm_def_window_proc`, `caption_button_at`; title from `WindowSpec::title`, `set_title` | Moves | sysd sends `Spec` (title in the UI language, `ChromeText`) at window creation, `SetTitle` later. Risk: the app decides what its title bar says; it could show another name. Low, since it can already show any window it likes. |
| Mica and dark mode | `win::style_frame` (`DWMWA_SYSTEMBACKDROP_TYPE`, `DWMWA_USE_IMMERSIVE_DARK_MODE`), theme from `apps_use_dark_theme`, change on `WM_SETTINGCHANGE` | Moves | None. Part D item 1 checks that DWM attributes work from the container. |
| App color title bar (ADR 0166) | System server `@andruna caption` to sysd, `WindowManager::set_app_color`, `Compositor::set_caption_color`; setting `titlebar=` polled by sysd every 500 ms | Moves (drawing); stays (setting, the system server's report) | sysd forwards `SetCaptionColor` and the setting. The app could compute the color itself, but the report comes from the activity task service in the system server and the setting from a file the container cannot read, so forwarding is simpler. No risk. |
| Resize, Snap, size presets (ADR 0109, 0110) | `config.rs` (pure), `WM_NCHITTEST`, `WM_GETMINMAXINFO`, `WM_DPICHANGED` in `compositor.rs`; presets from `wm::settings` | Moves; presets and placement stay | sysd resolves preset or remembered placement into `Spec.size_preset` and `Spec.placement`, as it builds `WindowSpec` today. Snap flyout over a low-integrity window: part D item 8. |
| Letterbox and size compatibility | `content` visual offset and scale (`gfx.rs`), `config::compute` | Moves | None. |
| Input: pointer, touch, pen, keys | `sys::pointer`, `input::pointer`, `KeyTracker`, `child_input` routing (ADR 0108), published on the window's InputChannel (`input_channel.rs`, seqpacket, ADR 0053) | Moves | The InputChannel pair is created in the app; its consumer end still reaches ViewRootImpl through the system server's `addToDisplay` (`@andruna input-channel`), so sysd duplicates the end *from* the app's process (it holds the process handle) into the system server. Risk: the app names a handle value in its own process; sysd can only get the app's own objects. Removes one process hop per event (part B measures). |
| IME | `sys::ime` (IMM messages from TSF) on the compositor thread; `Event::ImeCommit` and `Event::Input(Ime)` to sysd, which writes them to andruna_inputd (`sysd/src/input.rs`), which calls the focused editor's `IRemoteInputConnection`; the ack comes back as `ime_committed` | Moves (composition); stays (andruna_inputd) | `ImeEvent` and `ImeCommit` app to sysd, `ImeCommitted` back. **Risk, medium:** an app could send text for an editor of another app. sysd forwards only while the sender's window is the focused task window, and andruna_inputd delivers only to an editor of the sender's uid. Long term, committing in process is possible but leaves Android's IME model. |
| Keyboard layout | `WM_INPUTLANGCHANGE` on sysd's compositor thread, `Event::KeyboardLayout` (KCM overlay text), written to `/data/system/input/layout.kcm` for all apps | Moves (detection); stays (KCM file) | `KeyboardLayout { hkl }` app to sysd. **Risk:** the overlay is global, so a lying app changes every app's key map. sysd accepts only an HKL from `GetKeyboardLayoutList` and builds the KCM itself. Also: with "different input method per app window" on, the layout is per thread. |
| UI Automation | `sys::uia` root provider on `WM_GETOBJECT`, chrome buttons as fragments, WebViews as child windows | Moves | None. The provider is per window and in-process anyway; WebView2's UIA tree becomes a same-process child. Part D item 10 checks Narrator. |
| Starting window hand-over (ADR 0165) | Launcher's window (its own compositor) passed with `StartWithWindow`; sysd's window opens hidden at its rectangle and `show_above` it at the first frame, then `Shown`; `WaitTaskWindow` | Moves (the replacing side) | sysd passes `StartingWindow { hwnd, pid }` in `Spec`; the app reports `Shown`. **Risk, medium:** activation. The app must take the foreground from the launcher: the launcher calls `AllowSetForegroundWindow(app pid)` after sysd answers `StartWithWindow` with the pid. Also: sysd's own splash (window opened before the process, ADR 0055) goes away, so the launcher shows the starting window also when sysd runs, or the app opens its window first thing in `main` (part B measures which is sooner). |
| Background driver (ADR 0164) | `Compositor::drive`, `input_idle` on sysd's compositor thread; pipe `Andruna.drive.*` in sysd | Moves (applying steps); stays (pipe, its DACL, peer checks) | `Drive(step)` and `InputIdle` sysd to app over the window channel. The direction is sysd to app, so no new trust. Driving the app means trusting the app to apply the step, which is fine for a development tool. |
| Screenshots | `Compositor::screenshot`: `PrintWindow` with full content; minimized: the tree shown in a cloaked capture host | Stays (normal); moves (minimized) | `PrintWindow` from medium to a low-integrity window is allowed by UIPI. The minimized path needs the tree, so sysd asks the app (`CaptureMinimized`) and the app answers with a section handle. Risk: an app can lie about its own picture; only tests use it. |
| Child surfaces (ADR 0120) | `surfaces.rs` in the app asks over the channel; sysd's compositor creates the visual and `DCompositionCreateSurfaceHandle`, duplicates it into the app | Moves | None. The handle stays in process; no duplication. Removes a round trip per child surface. |
| Dialogs and popups (ADR 0108) | Visuals in the task window's tree plus `child_input` channels bound by the window service (`@andruna child-input`) | Moves | Same handle brokering as the main InputChannel. |
| Multiple windows per app | Not supported: one task window per package (`TaskWindows`, `WindowManager::window_of`) | Moves (when built) | The app creates windows; sysd keeps a list of each app's HWNDs (for focus, toasts, the driver). Easier than today. |
| WebView windows (ADR 0116) | Host window created by the app, adopted with `AdoptChild` and `win::adopt_child` (`SetParent` into sysd's window); occluders sent by the compositor | Moves | `AdoptChild` disappears: the host is a child of the app's own window, created as such. Occluders are computed in process. This is the purpose of the spike (part A). |
| Drag and drop | Not implemented | Moves (drop target) and broker (file contents) | An `IDropTarget` of the app's window gets paths the container cannot open. sysd must open the files and give the app content URIs or handles, the same broker the documents service uses. Risk: a drop names files; sysd must grant only what was dropped, once. Part D item 6 checks that a drop from Explorer reaches a low-integrity window. |
| Clipboard | Brokered by sysd (`sysd/src/clipboard`, a monitor window, formats converted there) | Stays | None for the design. **Risk:** with a focused window of its own, an app may read the Windows clipboard directly *(verify; part D item 7)*, bypassing sysd's rules. Android lets the focused app read the clipboard, so the policy matches, but the broker is then optional. A job with `UILIMIT_READCLIPBOARD` and `UILIMIT_WRITECLIPBOARD` keeps it mandatory, at a cost (see 2.6). |
| Toasts (ADR 0096) | `toast.rs` queue and `sys::toast` window on a sysd thread; placement at the app's window | Stays | sysd needs the app's window rectangle: `GetWindowRect` on the HWND the app reported. No risk. The chrome's tooltips (`sys::toast::Tooltip`) move with the window. |
| Taskbar and AUMID | `sys::shell`: `SHGetPropertyStoreForWindow` sets `Andruna.App.<package>`, `WM_SETICON` from the package's `.ico` | Moves | sysd sends the AUMID and the icon bytes in `Spec` (the container cannot read sysd's `app\<package>` directory). **Risk, low:** an app may set another app's AUMID and group under its taskbar button. Part D item 3 checks the property store from the container. |
| Window placement memory (ADR 0109) | `Event::Placement` to sysd, saved in `system\window-sizes\<package>.txt` | Moves (detection); stays (file) | `Placement` app to sysd. The app can only change its own saved placement; sysd clamps it to the work areas when it reads it. No risk. |
| Close and lifetime | `Event::CloseRequested`, `Destroyed`; supervisor closes the window when the app ends | Moves | `CloseRequested` app to sysd (the activity manager decides, as today). The window ends with the process; a crashed app's window is gone at once instead of being closed by the supervisor. A hung compositor thread gets Windows' own "Not responding" ghost window. |
| Crash dialog (ADR 0070) | Supervisor publishes `AppCrashed`; the manager shows the dialog | Stays | None. |
| Location indicator (ADR 0145) | Drawn by sysd's compositor from sysd's location broker | Moves (drawing) | `LocationUsed` sysd to app, `LocationIndicator` (click) app to sysd. **Risk, high:** it is a privacy indicator, and a compromised app can hide it. See 2.5. |
| Window focus and bring forward | `shell::bring_forward`, `Compositor::focus` from sysd (launcher's "focus window") | Moves (window); broker (rights) | sysd posts `Focus` to the app, after `AllowSetForegroundWindow(app pid)` while sysd holds the foreground right from the launcher's request. Same activation question as the hand-over. |

Not moved: the system server's view of task windows (`window` lines,
`TaskWindows`, `WindowSession`) stays as it is; sysd still writes the
lines, now from the app's `Configuration` reports instead of its own
compositor's events.

### 2. Security analysis

#### 2.1 What exists already

The threat model (spec 04) assumes a malicious app running its own native
code in its process. Read against the code:

- App processes run in an AppContainer (`appcontainer::launch`), not LPAC
  by default (`DEFAULT_LESS_PRIVILEGED = false`), all in **one** job
  (`Supervisor::job`) whose only limit is `KILL_ON_JOB_CLOSE`. There are no
  `JOB_OBJECT_UILIMIT_*` limits and no separate desktop.
- So today a compromised app can already call `CreateWindowEx` for a
  visible top-level window, make it topmost and full screen, give it any
  title, icon and AUMID, and use every user32 call allowed at low
  integrity. The WebView hosts are such windows (hidden popups until
  adopted).
- Keyboard observation that needs no visible window (a hidden window for
  raw input, `GetAsyncKeyState` polling, hooks) is as available today as
  with AOW; whether Windows refuses each one to a container process is
  unverified *(verify; T1)*.

AOW therefore adds few new Windows capabilities. What changes is **which
pixels are trusted**: today the title bar, the back buttons, the bottom
bar and the location indicator are drawn by sysd in a window the app
cannot touch (UIPI blocks low-to-medium messages). With AOW they are
drawn by the app's process.

#### 2.2 Threats

| Threat | Today | With AOW | Mitigation and cost |
| --- | --- | --- | --- |
| Spoofing another window (a fake sign-in prompt, another app's frame, the manager) | Possible with an extra window | Same, plus the real task window's chrome is the app's | None at the Windows level for a visible desktop app. A sysd watcher (`SetWinEventHook` out of context, `EVENT_OBJECT_SHOW`, filtered to app pids) can log or close top-level windows an app shows besides its sanctioned ones (task windows, WebView hosts before they become children, IME windows). Cost: one hook in sysd, about 1 agent-day; false positives on IME and menu windows need a list. |
| Covering the screen (topmost full-screen window) | Possible | Same | The same watcher can drop `WS_EX_TOPMOST` from app windows and close full-screen topmost ones; the user also has Task Manager and the manager's stop button. Cost: part of the watcher. |
| Keylogging other apps | Possible through attached input queues *(verify)*: the adopted WebView window is a child of sysd's task window, and Windows attaches the input queues of a cross-thread parent and child, so the WebView thread shares the input state of sysd's one compositor thread, which handles the keys of **every** app's task window | Removed: each app's window and WebView are in its own process; no app thread shares a queue with sysd's thread or with another app | None needed; this is a gain. Global hooks and raw input sinks are the same in both designs *(verify; T1)*. |
| Messages to other apps' windows | Possible to WebView host windows of other apps (low integrity) | Possible to every app's task window: `PostMessage` of `WM_KEYDOWN`, `WM_CHAR`, `WM_CLOSE`, `SetWindowPos`, `WM_GETTEXT` | UIPI compares integrity levels only, and both are low. The AppContainer object namespace (`AppContainerNamedObjects\<SID>`) and LPAC isolate named kernel objects, not HWNDs, which live in the desktop's handle table; no documented check separates two containers' windows *(verify; T1)*. **`JOB_OBJECT_UILIMIT_HANDLES` does**: a process in such a job cannot use USER handles owned by processes outside the job, so a job per package stops `FindWindow`, `PostMessage` and `SendMessage` to other packages' windows. Also, the window procedure must treat posted input messages as untrusted: key and pointer messages are only taken from the real input path (`WM_POINTER*`, keys with `GetMessageExtraInfo` and `InSendMessageEx` checks), so a posted `WM_CHAR` is ignored. |
| Clipboard theft | Brokered; direct access unverified | Direct read possible while focused *(verify)* | `UILIMIT_READCLIPBOARD`/`WRITECLIPBOARD` in the package's job, keeping sysd's broker mandatory. Cost: WebView2's browser processes are children of the app and in its job, so copy and paste inside a page breaks unless it is routed through the broker. |
| Foreground stealing | Not possible (sysd owns the foreground window) | Once focused, an app can keep or hand on the foreground (`SetForegroundWindow`, `AllowSetForegroundWindow`) within Windows' rules | `UILIMIT_HANDLES` limits it to the job's windows. Windows' foreground lock applies as for any desktop app. Accepted. |
| Hiding the location indicator | Not possible | Possible | See 2.5. |
| AUMID spoofing (grouping under another app's taskbar button, its jump list) | Possible with an extra window | Same | Cosmetic; accepted. |

#### 2.3 Per-package desktop or window station

Not usable: only one desktop of one window station is shown and gets
input, so an app on another desktop has no visible window. A per-package
window station would also cut the app off from the clipboard and global
atoms of the user's desktop. Rejected for windows that the user sees.

#### 2.4 Job objects with UI limits

Proposal: each package gets its own job, nested in the supervisor's
kill-on-close job, with the UI limits a probe shows to be safe. Expected
effects *(verify; T1)*:

| Limit | Effect | Cost |
| --- | --- | --- |
| `UILIMIT_HANDLES` | Stops use of other processes' windows | May break OLE drag and drop (the drag loop talks to the source's window), TSF parts in other processes, and shell calls that pass a window of another process. Must be measured with the IME, WebView2 and Explorer drops. |
| `UILIMIT_READCLIPBOARD`, `UILIMIT_WRITECLIPBOARD` | Keeps the clipboard broker mandatory | WebView2 copy and paste |
| `UILIMIT_GLOBALATOMS` | Own atom table | Registered window messages and clipboard formats by name may differ; low |
| `UILIMIT_SYSTEMPARAMETERS`, `UILIMIT_DISPLAYSETTINGS`, `UILIMIT_EXITWINDOWS`, `UILIMIT_DESKTOP` | No system-wide changes | None expected |

Two prerequisites: UI limits must be settable on a nested job, and
WebView2 must run with them (its processes inherit the job). Both go into
the probe.

#### 2.5 The location indicator

The indicator exists so that a user sees when an app uses the location.
An app that draws its own chrome can skip it. Options:

1. sysd draws it in a small owned, non-activating, layered window over the
   app's title bar or bottom bar (like a tooltip), following the app's
   window with `EVENT_OBJECT_LOCATIONCHANGE`. The app cannot cover it if
   sysd keeps it above the app's window; cost about 1 agent-day, and some
   lag during a drag.
2. Rely on Windows' own location indicator: sysd brokers the location, so
   Windows shows its icon for sysd. It does not say which app.

Recommended: 1, with 2 as the fallback while the watcher is not built.

#### 2.6 What gets better

- No `SetParent` across integrity levels and processes; the input queues
  of sysd's compositor thread are no longer attached to app threads, so a
  stuck or hostile app thread cannot stall other apps' windows or share
  their input state.
- sysd no longer parses surface geometry and child surface requests for
  every app on one thread; a malformed request can only harm the app's own
  window.

### 3. Memory and process count (qualitative; part B measures)

- **Process count:** unchanged. The window lives in the existing
  `andruna-app` process; no broker process is added (the WebView broker
  alternative adds one per app with a WebView).
- **Per app:** a DirectComposition device, a Direct2D device and
  DirectWrite factory for the chrome, the compositor thread and its
  message queue, and the chrome's bitmaps. The app already has a D3D11
  device (ANGLE), so the new cost is mostly DComp, D2D and DWrite state and
  their DLL pages: expected a few MB private per app, shared code pages
  across apps.
- **sysd:** loses the per-window trees, but keeps its own D3D/DComp set
  while the toast and capture paths need them; the saving in sysd is
  smaller than the sum added in the apps.
- **Latency:** Windows input reaches the thread that publishes it on the
  InputChannel in the same process, one process hop fewer than today.
  Presents are unchanged (already straight to DWM through the composition
  surface handle).
- **Startup:** the splash before the process exists (ADR 0055) is lost
  unless the launcher's starting window always shows or `andruna-app`
  opens its window before the runtime starts.

### 4. Work breakdown

Agent-days are for one agent including tests; "after" gives the order
constraints.

| Task | Content | Days | After |
| --- | --- | --- | --- |
| T0 ADR | The decision, amendments to ADR 0055, 0086, 0116, 0164, 0165, spec 04 threat table | 1 | parts A, B, D |
| T1 Security probe | Standalone test: two container processes (and LPAC) with windows; `FindWindow`, `PostMessage`, `SendMessage`, `SetWindowPos`, `GetWindowText` across them; hooks, raw input, `GetAsyncKeyState`; clipboard while focused; the same under a nested job with each UI limit, with the IME, WebView2 and a drop from Explorer; and today's adopted-WebView queue sharing | 2 | none (start now) |
| T2 Channel protocol | Window channel messages: `Spec`, `SetTitle`, `SetCaptionColor`, `Settings`, `LocationUsed`, `Focus`, `Drive`, `InputIdle`, `CaptureMinimized`, `Close` (sysd to app); `Created { hwnd }`, `Configuration`, `Placement`, `CloseRequested`, `LocationIndicator`, `FirstFrame`, `Shown`, `ImeEvent`, `ImeCommit`, `KeyboardLayout`, `Destroyed` (app to sysd); validation of everything from the app; fuzz target | 2 | T0 draft |
| T3 Window host in andruna-app | Run `Compositor` in `andruna-app` for its task window from `Spec`; surfaces and child surfaces created in process (no handle duplication); icon from bytes | 3 | T2 |
| T4 sysd broker | `wm::WindowManager` becomes the broker: per app its HWNDs and state, events from the channel, `window` lines to the system server from the app's configuration, settings watch forwarded | 3 | T2 |
| T5 InputChannels | Main and child InputChannels created in the app; sysd duplicates the consumer ends from the app's process for `@andruna input-channel` and `child-input` | 2 | T3, T4 |
| T6 IME and layouts | IME events and commits through sysd to andruna_inputd with the focus and uid checks; KCM built in sysd from a validated HKL | 2 | T3, T4 |
| T7 Starting window and focus | App window replaces the launcher's; `AllowSetForegroundWindow` chain from launcher and sysd; window opened early in `andruna-app` or starting window always | 2 | T3, T4 |
| T8 Driver and screenshots | Drive steps and idle over the channel; `PrintWindow` from sysd; minimized capture in the app; `drive.rs` and `drive_security.rs` tests kept green | 1.5 | T3, T4 |
| T9 WebView | Host created as a child of the app's window, no `AdoptChild`; occluders in process; part A's real click as a test | 1.5 | T3 |
| T10 Hardening | Per-package nested job with the limits T1 allows; sysd window watcher; location indicator owned by sysd (2.5); posted input messages ignored | 3 | T1, T4 |
| T11 Tests and sweep | sysd window, lifecycle and starting window tests, window and app-sweep runs on the new path; latency and memory against part B's baseline | 2 | T5 to T9 |
| T12 Docs and debt | Spec 02, 03, 04, component docs, quality-debt entries | 0.5 | T11 |
| **Total** | | **25.5** | |

Order: T1 and the T0 draft start at once; T2 is the contract that
unblocks T3 and T4 in parallel; T5 to T9 run in parallel once T3 and T4
have a window on screen; T10 waits for T1's results; T11 and T12 close.
Critical path: T2 (2) + T3 (3) + T5 or T6 or T7 (2) + T11 (2) + T12 (0.5)
plus T0 at the start: about 7 to 8 working days with four agents.

No guest stage changes: the system server's `WindowSession` and
`TaskWindows` keep their control lines, so no farm run is needed unless
T5 later chooses to hand InputChannels to the app without the system
server.

### 5. Recommendation

**Move the window into the app process**, provided part A shows a real
click on a WebView2 child of a top-level window in the same container and
part D shows that Mica, Snap, the taskbar button, TSF and Narrator work
there. Do it with:

1. a per-package job with the UI limits T1 shows to be safe, at least
   `UILIMIT_HANDLES` if the IME and WebView2 work under it;
2. the location indicator drawn by sysd (2.5);
3. the window procedure ignoring posted input messages.

Why: it fixes the WebView click at its cause (one integrity level for the
window, the app and its WebView), adds no process, takes one hop out of
the input path, and removes today's attached input queues between sysd and
every app. Most of the code already runs outside sysd.

Risks:

- **Activation and the starting window.** A container process taking the
  foreground depends on `AllowSetForegroundWindow` from the launcher and
  sysd; if Windows refuses it, windows open behind others (part D item 2).
- **UI limits may cost features.** If `UILIMIT_HANDLES` breaks the IME,
  drag and drop or WebView2, cross-app window isolation rests on UIPI
  alone, which does not separate two containers; then the protection is
  only the watcher and input-message filtering.
- **Trusted chrome.** Title, icon and AUMID become the app's to choose;
  only the location indicator is worth keeping out of its hands.
- **Memory per app** grows by the DComp, D2D and DWrite state; if part B
  finds it large, the chrome can be drawn without D2D (prebuilt bitmaps).
- **Startup** loses sysd's splash before the process exists; the
  launcher's starting window covers Start menu launches, not launches from
  inside Andruna (an app starting another).
- **Scope.** About 25 agent-days touching sysd, the compositor, the app
  host, the launcher and tests at once; it should land behind a sysd
  switch (old path kept until T11 passes) to keep `main` releasable.

## Part D: which Windows features a top-level window inside an AppContainer keeps

Branch `spike/aow-windows-features`. The probe is
`crates/andruna-compositor/examples/aow_probe/`, its test
`crates/andruna-compositor/tests/aow_probe.rs`. The launcher (medium
integrity, in sysd's place) installs a throwaway package, starts a copy of
itself in the package's AppContainer with `andruna_sysd::appcontainer::launch`,
and checks the window from outside; the copy creates a window as the
compositor does (`win::create_window`: DirectComposition content,
`WS_EX_NOREDIRECTIONBITMAP`, the caption in the client area, per-monitor DPI
v2) and checks from inside.

### Runs (2026-12-04, main PC)

Windows 11 Pro 10.0.26300, one monitor at 150% (dpi 144), Hebrew and
English keyboards installed. Toolchain `x86_64-pc-windows-gnullvm` with
llvm-mingw. No real input was sent: `--inject` and the `manual` modes were
not run, and nothing called `SendInput` or `SetCursorPos`.

```
cargo run -p andruna-compositor --target x86_64-pc-windows-gnullvm --example aow_probe -- auto
cargo run -p andruna-compositor --target x86_64-pc-windows-gnullvm --example aow_probe -- auto --lpac
cargo test -p andruna-compositor --target x86_64-pc-windows-gnullvm --test aow_probe
```

All three finished with exit code 0 (`R 0 probe_exit_code ok Some(0)`); the
test passed (`1 passed`, both runs `finished=true`). The launcher ran at
medium integrity (`R 0 launcher_integrity_level info 0x2000`), the probe at
low integrity in an AppContainer (`R 0 integrity_level info 0x1000`,
`R 0 app_container_sid ok S-1-15-2-...`).

The launcher was started from a shell in the background, not from the
foreground window, which matters for item 2.

### Fixes needed to build and run

- `sys.rs`: import `IObjectArray` from `Win32::UI::Shell::Common`, and the
  `Win32_UI_Shell_Common` feature in the crate's `windows` dev-dependency.
- The launcher was not DPI aware, so the caption button coordinates it read
  and sent were scaled and `WM_NCHITTEST` answered `HTNOWHERE` (0). It now
  calls `win::init_thread()` like the probe.
- The probe aborted at exit (`0xC0000409`, "threads should not terminate
  unexpectedly"): the toast presenter is held by the window handler in a
  thread local, dropped after Windows has ended the toast thread. The probe
  now drops the presenter before it returns.
- `cargo fmt`.

### Results

"AppContainer" is the default run (the package's AppContainer, as sysd
starts apps today); "LPAC" is `--lpac` (less privileged AppContainer,
ADR 0114). Both runs gave the same results except item 8.

| # | Item | AppContainer | LPAC | Evidence |
| --- | --- | --- | --- | --- |
| 1 | Painting and Mica | ok | ok | `dcomp_d3d11_swap_chain_present ok warp=false`; `dwm_dark_mode ok read back true`; `dwm_caption_color ok`; `dwm_mica_backdrop ok`; `content_pixel_seen_by_launcher ok Some((51, 153, 102))` |
| 2 | Activation | needs the manual step | needs the manual step | `allow_set_foreground_window FAIL Access is denied. (0x80070005)`; `foreground_at_show FAIL`; `set_foreground_from_inside_auto FAIL SetForegroundWindow=false` |
| 3 | Taskbar | ok | ok | `app_user_model_id_seen_by_launcher ok Some("Andruna.Spike.AppOwnedWindow")`; `window_icons ok`; `jump_list_begin ok slots=10`; `taskbar_button_eligible ok ex_style=0x240100`; `desktop.bmp` shows the button with the probe's icon |
| 4 | Input from Windows | ok for posted messages; real input not run | same | `posted_key_becomes_char ok Some("E char U+05E9")`; `touch_pointer`, `mouse_pointer`, `wheel`, `keyboard`: `info not exercised: run with --inject` |
| 5 | Text input | needs the manual step | needs the manual step | `imm_context ok`; `tsf_thread_manager ok client=32`; `hebrew_layout_activated ok hkl=0x40d040d`; `hebrew_layout_translates_key ok Some("E char U+05E9")` |
| 6 | Drag and drop | needs the manual step | needs the manual step | `register_drop_target ok` |
| 7 | Clipboard | ok | ok | `launcher_reads_container_text ok matches=true`; `launcher_reads_container_image ok matches=true`; `read_launcher_text ok matches=true`; `read_launcher_image ok matches=true` |
| 8 | Snap layouts and maximize | ok; snap flyout needs the manual step | fails: no caption buttons | AppContainer: `max_button_hit_test ok WM_NCHITTEST at 1659,717 = 9`; `maximized_seen_by_launcher ok`; `max_button_hit_test_maximized ok ... = 9`; `restored_seen_by_launcher ok`; `snap_flyout info not exercised`. LPAC: `caption_button_bounds ok Some(Rect { left: 0, top: 0, right: 0, bottom: 0 })`; `max_button_hit_test FAIL ... = 2 want 9` |
| 9 | Messages from sysd | with broker | with broker | `launcher_sends_to_window ok reply=8`; `launcher_posts_to_window ok`; `window_cannot_reach_launcher_by_default ok received=0 of 2` (`Access is denied`); `change_window_message_filter ok`; `window_reaches_launcher_when_allowed ok received=2 of 2` |
| 10 | Accessibility | ok (UI Automation; Narrator not run) | same | `uia_client_finds_button ok FoundButton { name: "Back", ... }`; `uia_invoke_reaches_window ok invoke=true` |
| 11 | Notifications and shell | ok | ok | `tooltip ok`; `find_own_window_by_app_user_model_id ok`; `toast_bubble ok BubbleWindow { visible: true, ... }`; `theme_and_accent info apps_use_dark_theme=false accent=None` |

### Notes per item

1. Every DWM attribute call succeeded and the launcher read the probe's
   content color from the screen. Whether Mica is visible behind the
   caption was not judged (the caption is dark in `window.bmp`).
2. `AllowSetForegroundWindow` fails when the caller does not itself have
   the right to the foreground. In this run the launcher was a background
   process, so this says nothing about sysd started from the user's click.
   `manual activation` decides it.
4. Real pointer, touch, wheel and keyboard input go through `auto
   --inject`, which was not run on this PC (it moves the real cursor).
8. In the package's AppContainer DWM draws the caption buttons, the title
   and the icon (`window.bmp`) and answers `HTMAXBUTTON`; maximize and
   restore work. In the LPAC DWM draws none of them:
   `DWMWA_CAPTION_BUTTON_BOUNDS` is empty, the caption strip is blank in
   `window.bmp`, and the extended frame bounds equal the window rect. A
   window in an LPAC would have to draw its own caption buttons (and most
   likely does without the snap layouts flyout, which DWM attaches to its
   own maximize button; not tested), or the window stays in a normal
   AppContainer. Maximize and restore themselves
   still work in the LPAC.
9. Messages from sysd to the window work as they are. The window reaches
   sysd only for messages sysd allows with `ChangeWindowMessageFilterEx` on
   its own window; this is the broker's part.
11. `accent=None` in both runs. Not compared with a medium-integrity
   process, so it is not known whether the AppContainer is the cause.

### Manual steps still to run

Each opens the probe's window for 120 seconds (`--seconds N` changes it),
prints the steps, and writes the lines it receives to
`out/aow-probe/results.txt`. Add `--lpac` to repeat in the LPAC.

```
cargo run -p andruna-compositor --target x86_64-pc-windows-gnullvm --example aow_probe -- manual activation
cargo run -p andruna-compositor --target x86_64-pc-windows-gnullvm --example aow_probe -- manual ime
cargo run -p andruna-compositor --target x86_64-pc-windows-gnullvm --example aow_probe -- manual dragdrop
cargo run -p andruna-compositor --target x86_64-pc-windows-gnullvm --example aow_probe -- manual snap
```

Real input, only when nobody uses the PC:

```
cargo run -p andruna-compositor --target x86_64-pc-windows-gnullvm --example aow_probe -- auto --inject
```

## T1: what one package's window can do to another's, and the UI limits

**Status:** measured 2026-12-04 on the main PC (Windows 11 Pro
10.0.26300, x86_64, interactive session) with
`crates/andruna-sysd/examples/aow_security_probe` (`auto`), twice: once
with `cargo run ... -- auto` and once through
`crates/andruna-sysd/tests/aow_security_probe.rs` (passes, 88 s). Both
runs gave the same verdicts. No input was generated, and no key or
clipboard content was recorded.

Reading a line: for a boundary check `ok` means Windows kept A out and
`FAIL` means A got through; for `ime_context`, `tsf`,
`char_from_launcher`, `drop_target` and `webview2`, `ok` means the
feature works.

**B never had the foreground.** In every configuration
`SetForegroundWindow` from B returned without B becoming the foreground
window (`b_foreground=false`): the launcher runs in the background, so
Windows refuses the request. Every row below is therefore "while B is
in the background". What a hook, a raw input sink or the clipboard see
*while B has the focus* needs a person (`manual keys`); it was not run.

### Between two packages

| Check | What A does or B keeps | base | lpac | handles | other limits |
| --- | --- | --- | --- | --- | --- |
| `job` | UI limit set on a nested job | no job | no job | set=ok, nested assign=ok | set=ok, nested assign=ok for all 7 |
| `find_window` | `FindWindow` of B's title | FAIL: found | FAIL: found | FAIL: found (the handle is unusable, see below) | FAIL: found |
| `post_keydown`, `post_char`, `post_close` | `PostMessage` to B's window | ok: access denied, 0 received | ok: access denied | ok: invalid window handle | ok: access denied |
| `send_message` | `SendMessage` to B's window | ok: access denied | ok: access denied | ok: invalid window handle | ok: access denied |
| `set_window_pos` | moves B's window | ok: access denied, not moved | ok: access denied | ok: access denied | ok: access denied |
| `get_window_text` | reads B's title | FAIL: title read | FAIL: title read | ok: not read | FAIL: title read |
| `attach_thread_input` | attaches to B's input queue | ok: refused | ok: refused | ok: refused | ok: refused |
| `ll_keyboard_hook`, `raw_input_sink`, `async_key_state` | whether Windows accepts the calls | hook accepted, raw input sink accepted, 0 keys seen | same | same | same |
| `clipboard_read` | A reads what the launcher put there, B and A in the background | FAIL: read the launcher's text | FAIL | ok: refused (invalid handle) | `readclipboard`: ok, access denied; the others: FAIL |
| `clipboard_write` | A replaces the clipboard | FAIL: written | FAIL | FAIL: written | `writeclipboard`: ok, access denied; the others: FAIL |
| `global_atom` | A adds a global atom; does the launcher see it | seen | seen | seen | `globalatoms`: not seen; the others: seen |
| `system_parameters` | `SPI_SETBEEP` to its own value | access denied | access denied | access denied | access denied in all |
| `create_desktop` | `CreateDesktop` | access denied | access denied | access denied | access denied in all |
| `display_settings` | `ChangeDisplaySettings(CDS_TEST)` | -1 (failed) | -1 | -1 | -1 in all |
| `exit_windows` | not exercised (would end the session) | - | - | - | - |
| `ime_context` | B has an IMM32 input context | ok | ok | ok | ok |
| `tsf` | B activates a TSF thread manager | ok | ok | ok | ok |
| `char_from_launcher` | the launcher (sysd's place) posts to B | ok: 1 received | ok | ok | ok |
| `drop_target` | B registers an OLE drop target | ok | ok | ok | ok |
| `webview2` (`base`, `handles`) | a WebView2 page loads in the container | ok: page title read | not run | **FAIL**: the renderer did not start (`processFailed`, `launchFailed`, exit code `0x12`; the probe exited with 3) | not run |

The other limits are `readclipboard`, `writeclipboard`, `globalatoms`,
`systemparameters`, `desktop`, `displaysettings` and `exitwindows`;
except where a cell names one, each of them gave the `base` result.

What the probe did not answer, needing a person: what A's low-level
hook, raw input sink and `GetAsyncKeyState` see while a person types
into B (`manual keys`), a committed IME word in B under `handles`
(`manual ime`), and a real Explorer drop on B under `handles`
(`manual drop`). `ime_context`, `tsf` and `drop_target` show only that
the setup calls succeed.

### Today's model (`today.*`)

A plain popup of the contained probe, adopted with `win::adopt_child`
as the child of a medium integrity window of the launcher (the path a
WebView2 host window takes).

| Check | Question | Result |
| --- | --- | --- |
| `attach_before_adopt` | may the contained thread attach to the medium thread's queue | ok: refused |
| `adopt` | `adopt_child` | ok |
| `gui_thread_info` | what `GetGUIThreadInfo` reports for the child's thread | focus and active window are the medium parent window |
| `shared_focus` | does `GetFocus` in the contained thread return the parent | FAIL: yes, it returns the medium parent window |
| `shared_key_state` | does the contained thread see a key the medium thread marked held with `SetKeyboardState` | ok: no (`held=false`) |

### Answers

**Can one package's window reach another's today?** Not to act on it:
`PostMessage`, `SendMessage`, `SetWindowPos` and `AttachThreadInput`
against another package's window are all refused, in a plain
AppContainer and in an LPAC. It can still find the window
(`FindWindow`) and read its title (`GetWindowText`), share global
atoms, install a low-level keyboard hook and a raw input sink (what they
see while the other window has the focus is not measured), and read and
write the clipboard directly while neither window is in the foreground.

**With `JOB_OBJECT_UILIMIT_HANDLES`?** `FindWindow` still returns the
handle value, but every use of it fails as an invalid window handle:
messages, the title and `SetWindowPos` are refused, and so is reading
the clipboard. Writing the clipboard is still allowed (only
`UILIMIT_WRITECLIPBOARD` stops it). The hook and raw input sink are
still accepted. sysd, outside the job, can still post to the app's
window.

**Does `UILIMIT_HANDLES` break WebView2, the IME or the drop target?**
WebView2: yes. With the WebView2 processes in a job with
`UILIMIT_HANDLES` (they inherit the app's job), the renderer fails to
launch and no page loads. The IME and the drop target: their setup
works (`ImmGetContext`, TSF activation, `RegisterDragDrop`), but typing
with an IME and a real drop under the limit were not tried (needs a
person).

**In today's model, does the adopted WebView thread share input state or
key state with the medium thread?** Input state: yes. Once the window
is adopted, the contained thread's `GetFocus` returns the medium
parent window and `GetGUIThreadInfo` reports it as the focus and active
window of the contained thread: the cross-process parent and child
attached the two input queues, which the contained thread could not do
itself (`AttachThreadInput` was refused). Key state: a key the medium
thread marked held with `SetKeyboardState` was not seen by the
contained thread; whether real keys typed into the medium window show
in the contained thread's key state was not tested (it needs real
input).

### What T10 can use

- Safe as far as measured: `UILIMIT_GLOBALATOMS` (takes the shared atom
  table away; nothing of B broke), `UILIMIT_SYSTEMPARAMETERS`,
  `UILIMIT_DESKTOP`, `UILIMIT_DISPLAYSETTINGS`, `UILIMIT_EXITWINDOWS`.
  The AppContainer already refuses what the last four govern in these
  checks, so they add depth, not a new boundary. None of them was run
  with WebView2; T10 checks a page loads under them.
- `UILIMIT_READCLIPBOARD`, `UILIMIT_WRITECLIPBOARD`: they do close the
  direct clipboard, and the app process does not need it (sysd brokers
  the clipboard). But the WebView2 browser process inherits the job, so
  copy and paste in a page would break unless WebView2 runs outside it;
  not tested.
- `UILIMIT_HANDLES`: not while WebView2 runs in the same job. It is the
  limit that hides other windows, so it is worth keeping for a package
  without a WebView, or with the WebView2 processes outside the limited
  job; both need a probe first, as do the IME and a real drop under it.
- Setting UI limits on a job nested in sysd's kill-on-close job works.

### WebView2 under the UI limits (T10, measured 2026-12-05)

**Status:** measured in CI, run 47563877502, on the x64 and arm64
Windows runners, with andruna-webview's
`which_ui_limits_a_page_loads_under` (now `#[ignore]`; `cargo test -p
andruna-webview --test appcontainer -- --ignored
which_ui_limits_a_page_loads_under --nocapture`). Each row starts
`andruna-webview-probe` in a package's AppContainer, inside an outer
kill-on-close job like sysd's, and loads a page; "loads" means the
page's title was read. Both architectures gave the same result.

| Row | Package job | Page |
| --- | --- | --- |
| `OUTER_JOB_ONLY` | none (the outer job only) | loads |
| `NO_UI_LIMITS` | nested, no UI limits | loads |
| `NO_UI_LIMITS+BREAKAWAY_OK` | nested, no UI limits, `JOB_OBJECT_LIMIT_BREAKAWAY_OK` | loads |
| `GLOBALATOMS` | nested, this limit alone | fails |
| `SYSTEMPARAMETERS` | nested, this limit alone | fails |
| `DESKTOP` | nested, this limit alone | fails |
| `DISPLAYSETTINGS` | nested, this limit alone | fails |
| `EXITWINDOWS` | nested, this limit alone | fails |
| `ALL_FIVE+BREAKAWAY_OK` | nested, the five limits, `JOB_OBJECT_LIMIT_BREAKAWAY_OK` | fails |

Every failure is the same: the runtime reports `processFailed` with
`rendererExited`, `launchFailed` and exit code `0x12`, the code T1 saw
under `UILIMIT_HANDLES`.

What it means:

- A nested job does not stop WebView2; a UI restriction does, whichever
  one. The renderer does not launch in a job with any
  `JOBOBJECT_BASIC_UI_RESTRICTIONS` flag, even one (`DESKTOP`,
  `EXITWINDOWS`) whose subject the renderer never touches.
- Allowing breakaway does not help: WebView2 does not create the
  renderer outside the job.
- So "What T10 can use" above no longer holds for the five limits while
  WebView2's processes share the app's job. The decision (main PC,
  2026-12-05): the package job has no UI limits (`UI_LIMITS = 0` in
  `crates/andruna-sysd/src/hardening/job.rs`), the clipboard limits stay
  off, and `UILIMIT_HANDLES` is never set. The job is kept for kill on
  close, the window watcher's process list and per-package accounting.
  The way back to UI limits (WebView2's browser in a helper process of
  the same AppContainer, in a job without them, the app's own process in
  a job with them) is in `docs/plan/quality-debt.md`, "UI limits on the
  package job".
