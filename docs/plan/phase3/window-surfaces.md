# Phase 3: app windows, the window service and surfaces

**Status:** 2026-12-01, branch `p3-window-surfaces`: on
`p2-headless-activity`, with `p3-input-java`'s input work up to ADR 0089
and the display track (`p3-display-config`: display events for
Choreographer, task window configurations, ADR 0087 and ADR 0088) merged
in, since an activity's window needs both. Decisions:
[ADR 0085](../../decisions/0085-window-surfaces-without-surfaceflinger.md)
(the compositor surface behind SurfaceControl and Surface, Andruna's view
natives, no SurfaceFlinger) and
[ADR 0086](../../decisions/0086-task-windows-in-the-window-service.md)
(task windows, frames, insets and the InputChannel in the window service),
both proposed. Builds on [compositor-in-sysd.md](compositor-in-sysd.md),
[gl-in-apps.md](gl-in-apps.md), [hwui.md](hwui.md) part 3,
[input-framework.md](input-framework.md),
[display-config.md](display-config.md) and
[headless-activity.md](../phase2/headless-activity.md).

**An Activity draws into its task window**: the end-to-end test
(`crates/andruna-sysd/tests/window_activity.rs`) installs the test APK,
starts it through sysd and checks the compositor's screenshot of the task
window against `tests/window-activity/reference/window_gpu.png` (first
passing run, 2026-12-01, on main's framework with the window branch
merged). What each run needed is under "Runs" below.

## Where the libgui-based natives live

These files keep their place; natives of further libgui-backed classes
(for example `android.hardware.OverlayProperties`) go next to them:

| What | File | Built into |
| --- | --- | --- |
| `android.view.Surface`, `SurfaceControl` (with `SurfaceControl.Transaction`), `SurfaceSession`, `android.graphics.BLASTBufferQueue`, and the default natives of those classes | `aosp/guest/view/andruna_view.cpp` (`andruna_view_register`) | `libandruna_view.so`, hwui stage (`aosp/guest/view/view.cmake`, included by `aosp/guest/hwui.cmake`) |
| `ANativeWindow_fromSurface`, `_toSurface`, the `AHardwareBuffer` conversions | `aosp/guest/view/libandroid.cpp` | `libandroid.so`, hwui stage |
| `android.hardware.OverlayProperties` (headless track) | `aosp/guest/view/overlay_register.cpp` (`andruna_overlay_register`) | `libandruna_overlay.so`, hwui stage (`aosp/guest/view/overlay.cmake`) |
| `android.view.DisplayEventReceiver` (display track, ADR 0087) | `aosp/guest/view/display_event_receiver.cpp` | `libandroid_runtime.so`, framework stage (`aosp/modules/framework_natives.cmake`) |
| Registration order | `aosp/guest/graphics/graphics_jni_loader.cpp` | `libandroid_runtime.so`: dlopens `libandruna_view.so` and calls `andruna_view_register`, then `andruna_overlay_register`, **before** libhwui's `register_android_graphics_classes`, because HardwareRenderer's registration initializes `SurfaceControl.Transaction`, whose static initializer calls `SurfaceControl`'s natives |

A class whose static initializer calls one of its natives (a
`NativeAllocationRegistry` with a native finalizer getter) must be
registered before anything looks up one of its methods: `GetMethodID`
initializes the class.


## The path

```
 StartPackage(p)          sysd: task window (splash), app process with the window channel
 host Running             wm::attach_app: main surface S over the content, handle into the app
                          sysd -> system server:  window p <pid> S <l> <t> <w> <h> <dpi> <caption>
 ActivityThread ... onResume, handleResumeActivity -> WindowManagerGlobal.addView
 ViewRootImpl.setView     IWindowSession.addToDisplay
                            system server -> sysd: @andruna input-channel <token> p
                            sysd: WindowManager::input_channel, pipe end duplicated into the server
                            sysd -> system server: input-channel <token> <handle>
                            InputChannels.fromHandle -> reply (Binder carries the pipe)
                          ADD_OKAY | ADD_FLAG_APP_VISIBLE, frames, caption inset
 performTraversals        IWindowSession.relayout: frame, InsetsState (captionBar),
                          SurfaceControl (layer id = S), RELAYOUT_RES_FIRST_TIME|SURFACE_CHANGED
                          BLASTBufferQueue (Andruna's natives) -> Surface = andruna-gles
                          ANativeWindow of S (andruna_window_surface)
                          ThreadedRenderer.setSurface: HWUI, EGL, the composition swap chain
 first frame              presented -> compositor: splash ends, first_frame
 finishDrawing            system server -> sysd: @andruna drawn p
 window resized           sysd -> system server: window p ... (new frame)
 window closed            window-closed p <pid>
```

## What is built

| Piece | Where | Verified |
| --- | --- | --- |
| `window`, `window-closed`, `input-channel` control lines; `drawn` and `input-channel` replies; `SystemServer::wait_drawn` | `crates/andruna-sysd/src/framework.rs` | unit tests (line forms, parsing, request handler, drawn per launch, `WindowInfo` from a computed layout) |
| Window notices (layout changes, closed) and `surface_of` | `crates/andruna-sysd/src/wm/mod.rs` | `tests/window_service.rs`: a real task window, main surface handed over, `window` line from its layout (640x480, density, caption 32 dp), resize to 400x600 as a notice, the InputChannel pipe, closed notice |
| Supervisor: lines for framework apps, the InputChannel request (pipe duplicated into the system server, ADR 0089) | `crates/andruna-sysd/src/supervisor.rs` | builds; runs with the framework only |
| Surfaces by id in app processes: `producer::Connection::surface`, `andruna_window_surface` (harness, stub library, andruna-app) | andruna-compositor, andruna-gles, andruna-app | unit test (`surfaces_by_id`); `crates/andruna-app/tests/gl.rs` `a_surface_named_by_its_id_is_presented_by_the_compositor`: a guest GL program in an app process takes the surface by the id on its command line, is presented upright, follows a resize, ends with the window |
| Window service: frames, caption inset, SurfaceControl with the surface id, InputChannel, drawn | `java/services/.../WindowSession.java`, `TaskWindows.java`, `Control.java` | compiles against the framework classes (`java/services/build.py`) |
| Andruna's view natives, libandroid | `aosp/guest/view`, hwui stage | compiled and linked (`-z defs`) locally against a hwui stage build of this tag; the farm's hwui stage builds them (run below) |
| libgui `Transaction::apply` without SurfaceFlinger, HWUI without a BLASTBufferQueue | `patches/frameworks/native/0003`, `patches/frameworks/base/0005` | apply on the patched tree (`git apply --check`) |
| libgui's `DisplayEventReceiver` on the compositor's display events (HWUI's render thread, AChoreographer) | `patches/frameworks/native/0004` | built by the farm; the window test's render thread gets its vsync |
| No SurfaceFlinger service lookups: `ComposerService` and `ComposerServiceAIDL` answer null at once and log each caller once (symbol and thread) | `patches/frameworks/native/0005` | built by the farm; named the render thread's `ADisplay_acquirePhysicalDisplays` |
| HWUI's wide color format without ADisplay (RGBA8888) | `patches/frameworks/base/0007` | built by the farm; the window test draws |
| Display service `getOverlaySupport`: libgui's default overlay properties (no hardware overlays) | `java/services/.../DisplayManagerService.java` | the window test passes `HardwareRenderer`'s process initializer |
| Test APK | `tests/window-activity` (teal background, TextView "שלום מאנדרונה" / "Hello from Andruna", 40 dp, white) | `crates/andruna-sysd/tests/window_activity.rs`: install, StartPackage, onResume, drawn, first frame, screenshot checks (background at the edges, white text in the middle, the reference when present); skips without the framework |

## Runs

The end-to-end test on this machine (hardware GPU), with the farm's
outputs of this branch (`cargo xtask fetch-guest --run <id>`), boot image
extension and `andruna-services.jar` built locally. Each run went further;
what stopped it, in order:

| Run (farm outputs of) | Where the app stopped | Fixed by |
| --- | --- | --- |
| 707e019 | the system server, at graphics registration: HardwareRenderer initializes `SurfaceControl.Transaction`, whose static initializer called a `SurfaceControl` native not yet registered | view natives registered before the graphics natives, their constructors looked up after registration |
| 0cceb21 | the app, in `bindApplication`: `ApplicationPackageManager`'s static cache sized by `PackageManager.SDK_FEATURE_COUNT`, 0 without the generated `SystemFeaturesMetadata` | generated (framework build) |
| 10c6b7e | `SystemFeaturesCache` from the system server's shared memory with 0 entries | one entry per SDK feature, all unavailable |
| 89db90b to af5b170 | `SystemServiceRegistry`'s static initializer, repaired into a "not built" exception (WifiNl80211Manager, ISoundTriggerService, a module initializer's IMDns, SdkLevel without `ChecksSdkIntAtLeast`) | registrations of classes that are not built left out (ADR 0075), compile-only annotation stubs (the headless track made the same fixes; this branch now takes theirs) |
| c23f5b2 | `bindApplication` reached the system context and the application's class loader: `ClassLoaderFactory.createClassloaderNamespace` had no native | patch 0006 of frameworks/base (headless track) |

| 3125ab9 (rebuilt on main) | `ViewRootImpl.setView`: `HardwareRenderer`'s process initializer dereferenced `getOverlaySupport()`, which the display service answered null | the default overlay properties |
| 4fa1e5a | no resume: HWUI's render thread waited forever for SurfaceFlinger (libgui's `DisplayEventReceiver` under AChoreographer) | `patches/frameworks/native/0004` |
| 17def42 | resumed; the first traversal: `ViewRootImpl.logColorMode` reached `HwuiStatsLog`, whose `StatsEvent` and `StatsLog` were not built (ART's preallocated `NoClassDefFoundError`, no class name; found with the startup audit seeded with the draw phase only) | framework-statsd compiled into framework.jar, atoms dropped (startup-audit track) |
| b479134 | framework.jar refused by dex2oat: the dependency fetch stamp `.commit` added twice by libphonenumber's resource patterns | the stamp left out of resource patterns (also on main) |
| 26346f4 | drawn reported, no first frame: the render thread asked for SurfaceFlinger again; `patches/frameworks/native/0005` named the caller, `ADisplay_acquirePhysicalDisplays` (HWUI `DeviceInfo::updateDisplayInfo`, the wide color format) | `patches/frameworks/base/0007` |
| 3c1a85c | **passes**: the activity's first frame is presented in its task window | |

The task window opens, gets its main surface and is announced to the
window service in every run (`window_announced ... surface=2 width=2160
height=1296 density=240` at 250 % scaling).

## Numbers

Machine: Intel Core Ultra 7 258V, Windows 11 build 26300, debug test
builds, loaded by other agents' builds.

| Measurement | Result |
| --- | --- |
| Guest GL program taking its surface by id, spawn to first frame | 268 ms (one run; the existing next-surface path: 106 to 410 ms in the same session) |
| Task window, main surface, layout notice after a resize (`window_service.rs`) | whole test 0.21 to 0.24 s |
| StartPackage to onResume of the window test's activity | 2800 ms (one run, cold: the system server starts in the same test) |
| StartPackage to the window service's drawn report | 3000 ms |
| StartPackage to the compositor's first frame of the activity | 2999 ms (the first frame is presented before the drawn report reaches sysd) |

## Not done

- **The WARP reference** (`tests/window-activity/reference/window_warp.png`)
  for the CI runner: made from the framework workflow's first passing
  window job. The comparison skips a reference of another size (the
  window follows the monitor) and the caption bar (its colors follow the
  Windows theme).
- ~~`IWindow.resized` and the configuration change when the task window is
  resized~~: done on `p3-window-features`. The window service reports a
  new frame with `IWindow.resized` (carrying the task's new configuration:
  sysd sends it before the frame), implements `relayoutAsync`, and task
  configurations are numbered so ActivityThread applies them. The window
  test resizes both a relaunching activity (`window.apk`) and one that
  handles size changes (`window_cc.apk`, onConfigurationChanged changes
  its background) and checks each picture at the new size.
- ~~Child surfaces (`SurfaceView`) and CPU rendering into windows~~: done
  on `p3-surfaceview` (ADR 0120): child surfaces on the window channel,
  the view natives' layer tree fed by every applied transaction (libgui
  hooks, `patches/frameworks/native/0006`), opaque backings so a window
  shows what is below its transparent pixels, `Surface.lockCanvas` on a
  CPU buffer of the window, and the framework's OpenGL natives
  (`android.opengl`, `com.google.android.gles_jni`) in
  `libandruna_view.so`. The window test checks a CPU-drawn window
  (`window_software.apk`), a lockCanvas `SurfaceView` with a software
  layer (`window_surfaces.apk`) and a `GLSurfaceView` (`window_gl.apk`).
- ~~`TextureView` and transaction callbacks~~: done on `p3-textureview`.
  `android.graphics.SurfaceTexture`'s and `android.view.TextureView`'s
  natives are built into `libandruna_view.so`; `Surface(SurfaceTexture)`
  is a libgui `Surface` on the SurfaceTexture's queue (EGL draws into it
  through andruna-gles' queue surfaces, ADR 0072; lockCanvas locks its
  gralloc buffers), and HWUI's texture layer shows the frames. Commit
  listeners and window infos listeners of transactions are called when
  the transaction is applied. `window_texture.apk` (a TextureView drawn
  with lockCanvas, one cleared through EGL14) and the commit listener (the
  software layer strip of SurfacesActivity gets its color from it) are in
  the window test.
- More than one window per task (dialogs, popups): only the first window
  shown gets the task window's surface; the others lay out without one
  (logged) until the compositor gives them surfaces of their own.
- arm64: not built here.
