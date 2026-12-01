# Quality debt to revisit after the preview

Shortcuts taken to reach the first public preview faster. Each entry says
what was simplified, why, and what the proper solution is. Agents add an
entry whenever they choose speed over the better design; the maintainer
reviews this list after the preview ships.

Format: **Area** - what was done; the proper fix; where (branch, commit, ADR).

## Runtime and framework

- **Connectivity** - the system server's `connectivity` service and
  `andruna.net.default` are snapshots taken when the framework starts;
  network changes while apps run are not delivered, and network callbacks
  use Android's unsupported path. Proper: sysd watches Windows network
  changes and forwards them; callbacks implemented. (ADR 0095)
- **Statsd** - `libstats_jni` drops every atom. Proper: decide whether
  metrics are ever collected locally (privacy review first). (startup audit)
- **android.os.Debug** - `dumpNativeHeap`, `dumpNativeMallocInfo`,
  `getUnreachableMemory` unregistered; dmabuf, GPU and Binder transaction
  counters answer -1. Proper: debuggerd client and libmemunreachable.
- **libunwindstack not built** - native crashes in apps have no native
  frames. Proper: build it so crash reports are complete.
- **Framework build stubs** - compile-only stubs (InlineMe, LoggingOnly,
  NoLogging, ChecksSdkIntAtLeast) and reproduced annotation processors in
  `aosp/framework/build.py`. Proper: build the real annotation libraries
  or keep the reproductions under test. (ADR 0075)
- **Missing classes** - BluetoothDevice and MediaStore are not on the boot
  class path (reached only by specific intents). (startup-blockers.md)
- **HardwareBuffer parcel natives** - not registered until gralloc exists
  in app processes.
- **Wide colour** - HWUI's wide colour type is fixed to RGBA8888 under
  ANDRUNA instead of asking the display. Proper: report the monitor's real
  capabilities (HDR, P3) through the compositor. (frameworks/base patch 0007)
- **ComposerService** - answers null under ANDRUNA; callers that need
  SurfaceFlinger features get nothing. Proper: route the needed calls to
  the compositor. (frameworks/native patch 0005)

- **Window resize** - the window service reports every frame change with
  `IWindow.resized(reportDraw=true)` and no buffer sync (no
  `syncWithBuffers`, no drag-resize mode): the old frame stays on screen,
  stretched by the compositor, until the app draws at the new size.
  `relayoutAsync` keeps only the title. Only task configurations are
  numbered (`TaskConfig.seq`); the global configuration's seq stays 1, so
  a global change (another monitor) relies on the activity manager's
  ConfigurationChangeItem alone. Proper: a configuration sequence for
  every configuration the system server sends, and a drawn-frame sync
  between resize and present. (p3-window-features, ADR 0088)

- **More windows per task** - dialogs and popups draw in surfaces of
  their own (ADR 0108) but get no input of their own yet (taps go to the
  activity's window), `FLAG_DIM_BEHIND` draws no dim layer, and a task
  window resize does not re-lay out them. The window test's AlertDialog
  shows its message clipped by its scroll view (the frame matches the
  size ViewRootImpl asked for; not investigated). Proper: per-window
  InputChannels with hit testing and focus in the compositor, a dim
  surface, relayout of further windows on resize. (p3-window-features)

## Performance

- **Binder without spinning** - p50 about 21 us against the 20 us target;
  adaptive spinning is the default to meet it. Proper: fewer cross-process
  wake-ups (shared-memory futex-like wait, priority hints). (ADR 0102)
- **Memory per app** - about 173 MiB private working set for a headless
  app; target is 60 MB beyond the app's own use. Not measured with a
  window yet. (docs/plan/phase4/memory.md)
- **App start** - 1.4 to 3 s to onResume or first frame in development
  runs; no optimisation done yet.

## Product

- **Toasts** - custom-view toasts (and text toasts from apps targeting
  Android 10 or older) are not shown; early `cancelToast` is not
  forwarded. (ADR 0096)
- **Notification icons** - resource icons are not converted, so most apps
  show the Andruna logo; actions and inline reply are not mapped.
- **Notification state** - channels and active notifications live in
  memory and are lost when the system server restarts.

## Tests and CI

- **Timing test tolerance** - `display_events` uses the slow-adapter bound
  on CI runners. Proper: a hardware runner for timing tests.
- **Local-only end-to-end tests** - headless, window, clipboard and
  notification tests run locally, not in CI; ARM64 not run.
- **Window reference image** - one reference screenshot with a tolerant
  comparison. Proper: per-DPI references and a pixel-diff policy.
