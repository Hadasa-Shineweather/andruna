# Quality debt to revisit after the preview

Shortcuts taken to reach the first public preview faster. Each entry says
what was simplified, why, and what the proper solution is. Agents add an
entry whenever they choose speed over the better design; the maintainer
reviews this list after the preview ships.

Format: **Area** - what was done; the proper fix; where (branch, commit, ADR).

## Runtime and framework

- **Class loader namespaces** - libnativeloader's host variant with
  Andruna's namespaces (`nativeloader_andruna.cpp`): the class loader's
  `uses-native-library` libraries (sonameList) are not linked, the public
  library list is a constant (Android reads public.libraries.txt and the
  partitions' lists), and ClassLoaderFactory still reports no namespace
  (patch 0006 of frameworks/base), so the namespace is made on the first
  library and is never "shared" for system class loaders. Proper: build
  the target variant's library_namespaces against an Andruna linker
  configuration, link the uses-native-library libraries, and let
  ClassLoaderFactory call CreateClassLoaderNamespace. (p5-native-libs,
  ADR 0112)
- **Default namespace global group** - in the default namespace every
  library the executable needs stays in the global group (Andruna's
  earlier behavior); bionic's global group is the executable, its
  `LD_PRELOAD` and `DF_1_GLOBAL` libraries. Application namespaces follow
  bionic. Proper: bionic's rule in the default namespace too, after
  checking the framework processes. (p5-native-libs, ADR 0112)
- **libandroid coverage** - libandroid.so builds the native activity,
  input, looper, asset, configuration and trace functions and Andruna's
  window conversions; AChoreographer, ASurfaceControl, ASurfaceTexture,
  AStorageManager, AObb, AThermal, APerformanceHint, ASharedMemory, AFont,
  AActivityManager and APermissionManager are absent (an app that needs
  one fails to load). libandroid.so needs libnativewindow.so through a
  link-only placeholder instead of holding it. Proper: build the rest of
  libandroid on the hwui stage's libraries (one stage with the framework's
  natives), libnativewindow folded in as on Android. (p5-native-libs,
  ADR 0113)
- **Sensors** - the NDK sensor manager reports no sensors until phase 6
  reads the PC's (the Java SensorManager is unchanged). (p5-native-libs,
  ADR 0113)
- **Missing public libraries** - libjnigraphics, libmediandk, libaaudio,
  libvulkan, libsync and libamidi are not shipped; an app that needs one
  fails to load with "library not found". libOpenSLES.so loads but has no
  audio engine (slCreateEngine fails). Proper: libjnigraphics on libhwui
  (hwui stage: AOSP's bitmap.cpp links against libhwui's ABitmap API as
  is; collecting it means adding it to build_guest.py's HWUI_LIBRARIES,
  which is in the sysroot stage's key and rebuilds every stage, so it waits
  for the next change there); libOpenSLES and libaaudio on WASAPI and libmediandk on
  Media Foundation (phase 6). libstdc++.so needs libc++.so.1 (the guest
  link default); bionic's needs only libc. (p5-native-libs, ADR 0112,
  ADR 0113)

- **Connectivity** - the system server's `connectivity` service and
  `andruna.net.default` are snapshots taken when the framework starts;
  network changes while apps run are not delivered, and network callbacks
  use Android's unsupported path. Proper: sysd watches Windows network
  changes and forwards them; callbacks implemented. (ADR 0095)
- **Shortcuts** - the `shortcut` service keeps an app's dynamic shortcuts
  in memory while the system server runs; nothing shows them, manifest
  shortcuts are not read, pinning is unsupported. Proper: persist them
  and map them (and pinned shortcuts) to Start menu jump lists or
  shortcuts. (p3-app-sweep-headless)
- **Jobs** - `jobscheduler` runs an app's jobs only while its process is
  attached (no process is started for a job), keeps them in memory (lost
  when the system server restarts), and treats charging, battery not low,
  storage not low and device idle as unmet (sysd does not report power or
  storage state), so jobs with those constraints wait for their deadline.
  Content-trigger jobs and user-initiated jobs are not supported. Proper:
  sysd reports power and storage state; jobs persisted; processes started
  for jobs. (p3-app-sweep-headless)
- **Starting activities** - `startActivity` starts activities of the
  caller's own package only (component or intent filter, first match),
  in the same task window; the source activity is paused but not stopped
  and resumes when the new one finishes. Activities of other packages,
  choosers, launch modes, task flags and the back stack are not
  implemented. Proper: a task and back stack model with launch modes and
  cross-package starts through sysd. (p3-app-sweep-headless)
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

- **Broadcasts do not start processes** - a broadcast to a manifest
  receiver of a package whose process is not running is dropped (logged,
  counted as missing `activity.broadcast.startProcess`); implicit
  broadcasts reach manifest receivers only when they name the package.
  Proper: start the process through sysd (as pending intent activities
  are) and keep Android's exempt list of implicit broadcasts. (ADR 0104)
- **No sticky or protected broadcasts** - registerReceiver never returns a
  sticky intent (ACTION_BATTERY_CHANGED and the like); apps may send
  system actions. Proper: keep sticky intents the system sends and the
  framework manifest's protected-broadcast list. (ADR 0104)
- **Pending intents for services** - a PendingIntent for a service is not
  started (no service lifecycle in the activity manager yet). Proper:
  startService/bindService. (ADR 0104)
- **Alarms only while the system server runs** - no wakeup of a sleeping
  PC, no persistence across a sysd restart, no doze quotas; an alarm is
  delivered at the start of its window. Proper: a Windows waitable timer
  that wakes the PC for `_WAKEUP` alarms where the user allows it, and
  alarms kept with the package database. (ADR 0105)
- **Exact alarm permission without a setting** - SCHEDULE_EXACT_ALARM for
  apps targeting API 34+ counts as granted when sysd granted it at
  install; there is no "Alarms and reminders" switch. Proper: a per-app
  switch in the manager. (ADR 0105)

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
