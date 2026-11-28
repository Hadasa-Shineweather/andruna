# Phase 2: a test APK's Activity reaches onResume headless

**Status:** 2026-11-29, x64. The end-to-end test now runs on the
framework build of branch `p2-framework` (framework.jar, libandroid_runtime
with the Binder JNI) and the binder stage: the system server starts through
sysd (package `android`, uid 1000, its AppContainer), its services
register with servicemanager and it reports `ready`; the app's host process
then starts `ActivityThread.main` with its Binder channel. **onResume is not
reached yet**: the first blockers are outside this track (see "First run on
the framework build" below). Decisions:
[ADR 0051](../../decisions/0051-system-server-process.md) (the system
server process and its control channel) and
[ADR 0052](../../decisions/0052-framework-services-coverage.md) (what each
service implements, the unsupported path, counters), both proposed.

## The path

1. `StartPackage` (or `StartActivity`) for a package installed from an APK
   reaches the supervisor. With the framework enabled (servicemanager runs
   and the ART root holds the framework and `andruna-services.jar`), the
   supervisor starts the **system server** if it does not run: package
   `android`, uid 1000, its own AppContainer, `/data/app` read-only, its
   standard input a control pipe from sysd. It waits for `@andruna ready`.
2. sysd sends `package <name> <uid> <permissions>` and
   `launch <seq> <name> <uid> <activity|->` to the system server, then
   creates the app's host process (suspended, AppContainer, boot image
   view) with a private Binder channel (its handle value in `Attach::binder`) registered with the package's uid,
   `servicemanager.ready=true`, and `/data/app/<package>` mounted.
3. The host runs `andruna_app_process --application ... android.app.ActivityThread seq=<n>`:
   the VM with the framework's boot class path, the framework's natives,
   the Binder thread pool, then `ActivityThread.main`, which calls
   `IActivityManager.attachApplication(thread, seq)`.
4. The system server matches the call to the launch (sequence number and
   calling uid), parses the APK with the framework's PackageParser, calls
   `bindApplication` (ApplicationInfo with Andruna's paths, the display's
   Configuration, the application shared memory, an empty provider list),
   then sends one ClientTransaction with LaunchActivityItem and
   ResumeActivityItem.
5. The app creates the Application and the Activity; onCreate, onStart and
   onResume run. ResumeActivityItem's post-execute calls
   `IActivityClientController.activityResumed`; the system server writes
   `@andruna resumed <package> <component> <pid>`, which sysd logs as
   `activity_resumed` and `Supervisor::wait_resumed` returns.

## Services

All in `java/services/src/org/andruna/server`; every other method of each
interface is Android's unsupported path and is counted (ADR 0052).

| Service (name) | Interface | Implemented |
| --- | --- | --- |
| `activity` | IActivityManager | attachApplication, finishAttachApplication, getContentProvider (settings), refContentProvider, removeContentProvider, checkPermission, handleApplicationWtf, getCurrentUserId, setRenderThread |
| `activity_task` | IActivityTaskManager | getActivityClientController |
| (from `activity_task`) | IActivityClientController | activityIdle, activityResumed, activityTopResumedStateLost, activityPaused, activityStopped, activityDestroyed, reportSizeConfigurations, getDisplayId |
| `package` | IPackageManager | getPackageInfo, getApplicationInfo, getActivityInfo, getPackagesForUid, getNameForUid, resolveIntent, hasSystemFeature (false: no features declared yet) |
| `window` | IWindowManager | openSession, getCurrentAnimatorScale (1), hasNavigationBar (false) |
| (from `window`) | IWindowSession | addToDisplay, addToDisplayAsUser (ADD_OKAY, an input channel with no input yet), relayout (display frame, no surface), finishDrawing, remove, setOnBackInvokedCallbackInfo |
| `display` | IDisplayManager | getDisplayInfo (display 0: the primary monitor's size, DPI and refresh rate from sysd), getDisplayIds, registerCallback, registerCallbackWithEventMask, getPreferredWideGamutColorSpaceId (sRGB), getOverlaySupport (none) |
| `input_method` | IInputMethodManager | addClient, getInputMethodList and getEnabledInputMethodList (empty), getCurrentInputMethodInfoAsUser (none), startInputOrWindowGainedFocus (nothing to bind): no IME installed |
| `permissionmgr` | IPermissionManager | checkPermission, checkUidPermission |
| `appops` | IAppOpsService | checkOperation, noteOperation (Android's default mode of each op), checkPackage |
| `user` | IUserManager | getUserInfo (user 0: main, primary, admin), getProfileIds, getUserSerialNumber, isUserRunning, isUserUnlocked, isUserUnlockingOrUnlocked |
| `settings` provider | IContentProvider (ContentProvider) | `call` GET_*: not set (callers use their defaults); LIST_*: empty; writes refused |

servicemanager is the one from AOSP (binder stage, ADR 0041).

## Verified

- `cargo test -p andruna-ipc -p andruna-app --lib`: host protocol 3 (on top of ADR 0056's version 2: the
  system entry, start sequence, uid, system root, mounts, properties)
  round trips; the framework start plans (`andruna_app_process
  --application`, ActivityThread with `seq=`, the system server's class
  path, missing pieces named).
- `cargo test -p andruna-sysd --lib`: the control and reply lines, waits for
  `ready` and `resumed`, failed launches, the closed channel.
- `cargo test -p andruna-sysd --test lifecycle --test server` with the ART
  root and `ANDRUNA_REQUIRE_GUEST=1`: the main-class lifecycle is unchanged
  and the framework entry is still refused honestly when the framework is
  not in the ART root.
- `cargo test -p andruna-sysd --test headless`: `test_apk_installs`
  installs `tests/headless-activity/headless.apk` (aapt2, d8, apksigner
  v2+v3; `MainActivity` prints `headless: onCreate/onStart/onResume`)
  through sysd's store and, with andruna-app and the ART root, compiles it
  with dex2oat. `test_apk_activity_reaches_on_resume` is the end-to-end test;
  it skips without the framework (below).
- The Java services compile against the framework's sources:
  `python java/services/build.py --framework-out <framework build out>
  --check-sources <its javac.args>` reports no error in Andruna's files
  (and in the generated bases); the remaining errors are in framework
  sources the framework build still repairs. An error placed in a service
  is reported, so the check covers them.

## Numbers

Machine: Core Ultra 7 258V, Windows 11 build 26300, loaded (other agents
building). Debug test build, release andruna-app.

| | |
| --- | ---: |
| Install of headless.apk without dex2oat (parse, verify, records, AppContainer) | 59 / 93 / 139 / 285 / 70 ms (5 runs) |
| dex2oat of headless.apk (boot image of the 5 ART jars) | 883 ms (first), 305 / 318 / 565 ms |
| System server start to `ready` (AppContainer, ART with framework.jar, 9 services registered) | 647 / 741 ms (2 runs) |
| App host process created, to `Hello` | 30 ms, 18 ms |
| Start to onResume | not reached yet (below) |

## Running the end-to-end test

```
python aosp/framework/build.py                     # framework.jar, framework-classes.jar
cargo xtask fetch-guest --stage binder --arch x64  # libbinder, servicemanager (CI-built): out/guest/x64/system-root
                                                   # (or: python aosp/tools/build_guest.py binder)
python aosp/tools/build_guest.py framework         # andruna_app_process, libandroid_runtime (Binder JNI)
python java/services/build.py --stage out/guest/x64/art-root
cargo build -p andruna-app -p andruna-linker --release   # andruna-app.exe, andruna-elf.exe
set ANDRUNA_APP_EXE=%CD%\target\release\andruna-app.exe
set ANDRUNA_REQUIRE_GUEST=1
set ANDRUNA_REQUIRE_FRAMEWORK=1
cargo test -p andruna-sysd --test headless -- --nocapture
```

The test prints install time, start time and start to onResume (with the
system server's start, then a second start with it running).
servicemanager comes from `ANDRUNA_SERVICEMANAGER` (with
`ANDRUNA_LIB_PATH`) or the system root (`ANDRUNA_SYSTEM_ROOT`, default
`out/guest/x64/system-root`); its `lib64` is also searched for libbinder
by the framework processes.

`andruna_app_process --application` (the Binder thread pool before
`main`) is a change to the framework branch's files
(aosp/guest/andruna_app_process.cpp, framework.cmake, linking the binder
stage's libbinder as its natives already do). It is on branch
`p2-app-process-application`: `p2-framework` (cd389f6) and two commits, the
`--application` switch and the ApplicationSharedMemory and
PropertyInvalidatedCache JNI registrations, for that branch to take. This
branch's andruna-app passes `--application` and the framework's
`andruna-app --framework` code comes from `p2-framework` (ADR 0024).

`java/services/build.py` takes d8 and the boot jars from `out/s1`, or
from `ANDRUNA_S1_OUT` (another checkout's `out/s1`).

The test writes sysd's log (`sysd.log`, the hosts' output among it) into
its root under `%TEMP%`, kept when the test fails.

## First run on the framework build

2026-11-29, framework outputs of `p2-framework` (framework.jar of
2026-11-28 23:59), `p2-app-process-application` built with
`build_guest.py framework`, `java/services/build.py --stage`.

Fixed on this branch by the run:

- The system server's AppContainer profile: `android` has no dot, which
  the package name check refused.
- The services' unsupported bases follow the framework build's repaired
  copy of an interface (methods whose types are not built are removed
  there); javac with `-XDstringConcat=inline` as the framework (ART has no
  StringConcatFactory); the dex files stored 4-byte aligned in
  `andruna-services.jar`.
- The system server creates the application shared memory
  (`ApplicationSharedMemory.create()`), as Android's system server does.
- An uncaught exception ends the system server (System.exit(10)), as
  Android's KillApplicationHandler would; the Binder threads kept it alive
  before, and sysd waited for `ready` until its timeout.
- A launch whose app process ends before its activity resumed fails
  `wait_resumed` at once with the crash summary.

Blockers, in the order the run meets them:

1. **lx: memfd / ashmem and shared mappings.** `ApplicationSharedMemory`
   (`ashmem_create_region`, then `mmap(MAP_SHARED)`) fails: lx has neither
   memfd_create nor `/dev/ashmem`, and anonymous `MAP_SHARED` returns
   ENOSYS. The read-only duplicate goes to the app in `bindApplication`, so
   the broker must pass it too (ADR 0025 passes regular files). This
   belongs to the lx and Binder tracks.
2. **framework build:** `ActivityThread.main` throws
   `UnsupportedOperationException: Andruna: not built: cannot find symbol
   (variable TrustedCertificateStore, class ActivityThread)`: the
   framework compiles against a Conscrypt API without
   `com.android.org.conscrypt.TrustedCertificateStore`, so the repair
   removed the call. Framework track.
3. **The app's uncaught exception handler.** Without
   `RuntimeInit.commonInit` (not run yet, docs/plan/phase2/framework-build.md)
   no KillApplicationHandler is installed: after the main thread throws,
   the Binder pool threads keep the app process alive, and the launch
   waits until the test's timeout. It needs RuntimeInit or the
   `android.os.Process` natives (`android_util_Process.cpp`, which needs
   libprocessgroup and libmeminfo), which `ActivityThread.main` needs
   anyway (`Process.setArgV0`).

With blocker 1 bypassed locally (not committed: the system server went on
without the shared memory), the services registered, sysd saw `ready`, and
the app process started and ran `ActivityThread.main` up to blocker 2.

## What the framework build still has to provide

From a static trace of `ActivityThread.main` to `onResume` at
android-17.0.0_r1 (for the framework and binder tracks):

- framework.jar with the classes the services use (IActivityManager and the
  other AIDL stubs, servertransaction, PackageParser, ContentProvider,
  ApplicationSharedMemory, DisplayInfo, InputChannel).
- JNI natives beyond the registered subset: Binder, BinderProxy,
  BinderInternal, ServiceManagerProxy.getNativeServiceManager, Parcel,
  `Process.setArgV0Native`, ApplicationSharedMemory (`nativeCreate`,
  `nativeMap`, `nativeReadSystemFeaturesCache`, the nonce block),
  PropertyInvalidatedCache's NonceStore, GraphicsEnvironment
  (`setGpuStats`, `hintActivityLaunch`), HardwareRenderer's preload and
  debugging switches, Canvas.setCompatibilityVersion, the Typeface/Font
  natives of the system font map, and InputChannel (the window session
  opens a channel pair).
- `bindApplication` needs the application shared memory file descriptor;
  the broker passes only regular files (ADR 0025), so the memfd behind it
  must be one lx can pass, or the broker learns to pass memfd.

## Not done

- onResume and its timing (blockers above).
- After onResume, `handleResumeActivity` adds the decor view: ViewRootImpl
  needs Choreographer (DisplayEventReceiver), SurfaceControl, the input
  natives and HWUI. The window session answers honestly (a window with no
  surface), but those natives are phase 3 (HWUI, compositor).
- Starting activities from apps (`startActivity`), services, broadcasts,
  content providers other than settings, process death handling.
- The window session's input channel: `addToDisplay` still answers with a
  channel pair the system server opens itself. With the input services
  (ADR 0053, ADR 0054) the app's end must be the one sysd's
  `WindowManager::input_channel` creates for the package's task window,
  so the system server has to ask sysd for it on its control channel and
  receive the pipe as a file descriptor. A headless launch has no task
  window, and `addToDisplay` runs only after onResume, so this is not on
  the phase 2 path; it comes with the decor view (phase 3).
- The whole package database is not announced to the system server, only
  launched packages.
- The app's odex is compiled against the ART jars only; with framework.jar
  on the boot class path ART may reject it and run the APK's dex with the
  JIT until dex2oat compiles against the framework's boot class path.
- sysd measures the monitor's DPI with `GetDpiForMonitor`; without a DPI
  aware manifest sysd gets 96 (seen on the test machine: 2880x1800, 96).
- arm64: not run.
