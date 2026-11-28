# Phase 3/4: the compositor in sysd

**Status:** 2026-11-28, branch `p3-compositor-sysd`. Starting an app from
sysd opens its Windows window. Decisions:
[ADR 0055](../../decisions/0055-compositor-in-sysd.md) (task windows in
sysd) and [ADR 0056](../../decisions/0056-host-protocol-2-window-and-native-entry.md)
(host protocol 2: window channel in `Attach`, native programs). Both are
proposed. Builds on [compositor.md](compositor.md),
[gl-in-apps.md](gl-in-apps.md) and
[app-lifecycle.md](../phase2/app-lifecycle.md).

## What works

```
 StartPackage(p)
   supervisor: package record, presentation (label, icon, window)
   wm::open_task            compositor thread (first time), task window:
                            title = label, icon.ico on caption/taskbar,
                            AppUserModelID Andruna.App.<p>, icon splash,
                            window channel (attach_input)
   appcontainer::launch     andruna-app --host, suspended, in p's container;
                            handle list: 2 host pipes + 3 window channel handles
   Attach                   ... window = "<section:capacity:to_app:to_compositor>"
                            (the values the child got)
   host: Running            andruna-app opens the window channel (as --compositor)
   wm::attach_app           main surface over the content, handle duplicated
                            into the contained process, attach on the channel
   app: eglCreateWindowSurface, first present   ── presented ─►  splash ends,
                                                                 first_frame
 window resized             configuration to the app (compositor), main surface
                            resized (wm)
 user closes the window     supervisor stop (not a crash), window closed
 app ends / crashes         window closed; a crash publishes AppCrashed as before
 FocusWindow, StartPackage  task window restored and brought forward
 on a running app
```

- **sysd module `wm/`**: `WindowManager` owns the compositor (started with
  the first window), the tasks by window, the event thread (configuration,
  first frame, close requests, destroyed windows). API for the window
  service: `open_task(TaskSpec)`, `attach_app(window, pid, process)`,
  `focus_package`, `close_package`, `first_frame`, `wait_closed`,
  `screenshot`, `native_window`, `compositor()` for further surfaces.
- **Presentation** (`apps/store.rs`): `PackageStore::presentation`. A
  database package always gets a window, titled with its label for the UI
  language (`he`/`iw`, else the default label) and its `icon.ico`.
  Hand-installed records name `label=`, `icon=`, `window=` (default: yes
  for `exec=` native programs, no for `main=` programs, so the console
  tests keep running without windows).
- **Compositor additions**: `WindowSpec.app_user_model_id` and
  `WindowSpec.icon` (set before the window is shown), `Compositor::focus`,
  `Compositor::add_app_surface` (create and hand over without a local copy
  of the handle), `InputChannel::handles` and `capacity` for launch handle
  lists, `sys::shell` (AppUserModelID through the window's property store,
  icons, the icon as a premultiplied bitmap for the splash).
- **Host**: `Entry::Exec` runs a native guest program (no ART root
  needed); `Attach.window` opens the window channel before the guest
  starts. `ANDRUNA_HOST_CHANNEL` may list more values than the two pipes.
- **Crash reports** read signal deaths from the exit code
  (`andruna_lx::signal::decode_exit_code`, ADR 0040): `0xE0A0008B` is a
  native fault by signal 11 even without output.

## Inside the AppContainer

The app process runs in its package's AppContainer with only the
`andrunaRuntime` capability, and the whole path works there:

- The window channel's section and two events are inherited through the
  launch handle list. Inherited handles carry the access they were
  created with, so the objects need no ACE for the container; nothing is
  named, so nothing else can open them.
- The composition surface handle is duplicated into the contained process
  by sysd (`DuplicateHandle` with the process handle from
  `CreateProcess`); the app's D3D11 device (ANGLE) binds a swap chain to
  it (`CreateSwapChainForCompositionSurfaceHandle`) and presents. No
  security attributes were needed on the surface handle.
- ANGLE's DLLs and the guest GLES libraries are read from `angle\` and
  `gles\` next to `andruna-app.exe`, which sysd grants to the runtime
  capability (the install directory).

## Verification

Machine: Intel Core Ultra 7 258V, Intel Arc 140V, 120 Hz panel at 150%,
Windows 11 build 26300. Target `x86_64-pc-windows-gnullvm`.

| Test | What it shows |
| --- | --- |
| `crates/andruna-sysd/tests/window.rs` `a_started_app_draws_into_its_task_window` | The supervisor starts `gles_window` (an `exec` record with a Hebrew label and an icon) in its AppContainer (token SID checked); the window has the label as title and `Andruna.App.<package>` as AppUserModelID; the screenshot (`PrintWindow` with full content) shows the app's frame upright (red over blue with the shader quad); a resize reaches the producer through sysd (green on top, 420x560); `FocusWindow` succeeds and a second start returns the running process; `WM_CLOSE` on the window stops the app (no crash report, no event), the window is gone |
| `a_killed_app_closes_its_window_and_reports_a_crash` | `taskkill /F` on the app: the exit report has a crash, the window closes, one `AppCrashed` event for the package and pid |
| `start_to_first_frame_times` | With `ANDRUNA_MEASURE=<runs>`: StartPackage to first frame, repeated in one sysd |
| andruna-compositor `tests/window.rs` `app_user_model_id_icon_and_focus` | AppUserModelID read back from the window's property store, title, the `.ico` as splash bitmap, focus of a missing window refused |
| Unit tests | Host protocol 2 round trips (exec entry, window field) and truncations; `exec` records, presentation keys, label choice by language; host options for `Exec` with a window; channel values after extra handles; crash kinds from signal exit codes |
| CI | `.github/workflows/gles.yml` runs `tests/window.rs` on WARP after the ANGLE build (x64 and arm64 runners), with 5 measured runs |

## Numbers

StartPackage to first frame: from the supervisor's `start` call to the
compositor applying the app's first `presented` (its first `Present`).
`andruna-app` release build, sysd as a debug test build, hardware GPU,
warm file cache, native program `gles_window`, default window size
(2160x1296 client at 150%). 15 runs in one sysd:

| Measurement | Result |
| --- | --- |
| StartPackage to first frame | median 237.6 ms [209.3-481.5] |
| Opening the task window (window, splash, channel) | 21 to 35 ms (77 ms for the first window of a sysd) |
| Start to `Running` (process creation in the container to the host's `Running`) | 35 to 100 ms |
| Compositor thread start (first window only) | 56 to 114 ms |
| First start in a new sysd (compositor, runtime grants, container profile) | 421 to 790 ms |
| Resize to new pixels in a screenshot | 180 ms (screenshots every 20 ms) |

With a debug `andruna-app`: median 269.6 ms [210.8-580.1] over 10 runs.
The rest of the time after `Running` is the guest program's start and
ANGLE (DLLs, Direct3D 11 device, display, shaders) and the first present,
as measured for app processes in [gl-in-apps.md](gl-in-apps.md) (171 to
188 ms there, at 640x480 without a container).

## Fixed on the way

- **Heap corruption when setting the AppUserModelID.** Passing a
  `VT_LPWSTR` variant that points at a Rust buffer to the window's
  property store corrupted the heap: the variant's string must come from
  `CoTaskMemAlloc`, as `InitPropVariantFromString` makes it, and is freed
  with `PropVariantClear` after `SetValue`.

## Not done

- **Framework apps**: a database package gets its window, but the host
  refuses the framework entry, so the window closes again right away.
  The window service (activity manager) will open windows per activity and
  answer relayouts with `attach_app`/`compositor()`; the main-surface rule
  here is the placeholder for `ViewRootImpl`'s surface.
- **Input** reaches the app over the same channel (the compositor
  attaches it), but the native program does not read it; the framework
  input track (InputChannel) builds on this channel.
- **Splash** uses the `.ico` image on the backdrop; the theme's
  `windowSplashScreenBackground`, adaptive icons and caption colors come
  with the framework.
- **Taskbar**: no relaunch command or jump list properties on the window
  (the Start menu shortcut carries the same AppUserModelID, so pinning
  goes through it); no badges.
- **Session 0 / no desktop**: sysd without a desktop logs
  `compositor_failed` and runs apps without windows; not tested.
- **arm64**: CI only.
- The numbers were taken in one session; whether it was locked during the
  runs was not recorded (DWM throttles presents of a locked session, see
  gl-in-apps.md, which would lengthen the resize number, not the first
  frame).
