# Phase 2: a test APK's Activity reaches onResume headless

**Status:** 2026-12-01, x64: **the test APK's activity reaches onResume**
(`test_apk_activity_reaches_on_resume` passes; numbers below). The system
server starts through sysd and reports `ready` in about 1 s; the app's
host process runs `ActivityThread.main`, attaches, `bindApplication`
creates the Application, and the activity goes through onCreate, onStart
and onResume; sysd logs `activity_resumed`. Framework natives from the
guest farm (framework stage, run 46624409555, and the hwui stage),
framework-java built locally from this branch (the same build the farm's
framework-java stage runs). Decisions: [ADR
0051](../../decisions/0051-system-server-process.md) (the system server,
its control channel, what headless means), [ADR
0052](../../decisions/0052-framework-services-coverage.md) (what each
service implements), [ADR
0075](../../decisions/0075-framework-without-absent-modules.md) (calls into
mainline modules that are not built), [ADR
0076](../../decisions/0076-graphics-jni-in-libhwui.md) (the graphics JNI),
all proposed.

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
3. The host runs `andruna_app_process --application --runtime-init ...
   android.app.ActivityThread seq=<n>`: the VM with the framework's boot
   class path and its boot image extension, the framework's natives (the
   graphics ones from libhwui.so, ADR 0076), RuntimeInit.commonInit, the
   Binder thread pool, then `ActivityThread.main`, which calls
   `IActivityManager.attachApplication(thread, seq)`.
4. The system server matches the call to the launch (sequence number and
   calling uid), parses the APK with the framework's PackageParser, calls
   `bindApplication` (ApplicationInfo with Andruna's paths, the display's
   Configuration, the application shared memory, an empty provider list),
   then sends one ClientTransaction with LaunchActivityItem and
   ResumeActivityItem.
5. The app creates the Application and the Activity; onCreate, onStart and
   onResume run. The test activity's theme is `Theme.NoDisplay` (no window,
   ADR 0051), so it finishes in onResume, as Android requires; the system
   server answers `finishActivity` with a DestroyActivityItem (onPause,
   onStop, onDestroy follow). ResumeActivityItem's post-execute calls
   `IActivityClientController.activityResumed`; the system server writes
   `@andruna resumed <package> <component> <pid>`, which sysd logs as
   `activity_resumed` and `Supervisor::wait_resumed` returns.

## Services

All in `java/services/src/org/andruna/server`; every other method of each
interface is Android's unsupported path and is counted (ADR 0052).

| Service (name) | Interface | Implemented |
| --- | --- | --- |
| `activity` | IActivityManager | attachApplication, finishAttachApplication, getContentProvider (settings), refContentProvider, removeContentProvider, checkPermission, handleApplicationCrash (logged), handleApplicationWtf, getCurrentUserId, setRenderThread |
| `activity_task` | IActivityTaskManager | getActivityClientController |
| (from `activity_task`) | IActivityClientController | activityIdle, activityResumed, activityTopResumedStateLost, activityPaused, activityStopped, activityDestroyed, finishActivity (a DestroyActivityItem), reportSizeConfigurations, getDisplayId |
| `package` | IPackageManager | getPackageInfo, getApplicationInfo, getActivityInfo, getPackagesForUid, getNameForUid, resolveIntent, hasSystemFeature (false: no features declared yet) |
| `window` | IWindowManager | openSession, getCurrentAnimatorScale (1), hasNavigationBar (false) |
| (from `window`) | IWindowSession | addToDisplay, addToDisplayAsUser (ADD_OKAY, an input channel with no input yet), relayout (display frame, no surface), finishDrawing, remove, setOnBackInvokedCallbackInfo |
| `display` | IDisplayManager | getDisplayInfo (display 0: the primary monitor's size, DPI and refresh rate from sysd), getDisplayIds, registerCallback, registerCallbackWithEventMask, getPreferredWideGamutColorSpaceId (sRGB), getOverlaySupport (none) |
| `input_method` | IInputMethodManager | andruna_inputd's (ADR 0054) when sysd runs it; otherwise the system server's: addClient, getInputMethodList and getEnabledInputMethodList (empty), getCurrentInputMethodInfoAsUser (none), startInputOrWindowGainedFocus (nothing to bind): no IME installed |
| `permissionmgr` | IPermissionManager | checkPermission, checkUidPermission, getSplitPermissions (platform.xml's) |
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
| Install of headless.apk without dex2oat (parse, verify, records, AppContainer) | 59 / 93 / 139 / 285 / 70 ms (5 runs, 2026-11-28); 67 / 53 / 53 ms (2026-12-01) |
| dex2oat of headless.apk (boot image of the 5 ART jars) | 883 ms (first), 305 / 318 / 565 ms; 271 / 169 / 178 ms (2026-12-01) |
| System server: AppContainer launch to `ready` (ART with the framework and its boot image extension, 8 services registered, input_method from andruna_inputd) | 675 ms (2026-11-29) |
| App host process created to `attached` (ActivityThread.main, attachApplication, the APK parsed by the system server) | 624 ms (2026-11-29) |
| andruna_inputd start | 176 ms |
| System server: launch to `ready` (2026-12-01, with DeviceConfig, the apex AIDL and the uid) | 1568 / 1079 / 1161 ms (3 runs) |
| `StartPackage` to `activity_resumed`, the system server started by the same call (cold) | 2534 / 2923 / 1801 / 1852 ms (4 runs, 2026-12-01) |
| `StartPackage` to `activity_resumed` with the system server running (second start, a new app process) | 1081 / 588 / 636 / 583 ms |
| App host process `running` (AppContainer launch to the guest running) | 88 / 79 / 83 ms |
| The same test with the startup audit's natives (framework stage of run 46640044570: Perfetto disabled, Debug, SQLite, unavailable features): cold / second start to `activity_resumed` | 1399 / 516 ms |

The app's odex is not used yet (the test machine's run had no debug
andruna-app for dex2oat, and the odex is compiled against the ART jars
only, see "Not done"), so the APK's code runs in the interpreter and JIT.

## Running the end-to-end test

```
cargo xtask fetch                    # the AOSP projects of aosp.lock (for a local framework-java)
python aosp/framework/build.py --skip-res   # framework-java locally (about 10 min; the farm's stage runs the same)
cargo xtask fetch-guest --stage framework --stage input --stage hwui --stage gles --arch x64
        # ART root with the framework (framework-java, framework stages),
        # system root with libbinder, servicemanager and andruna_inputd,
        # libhwui.so with the graphics JNI (hwui/out), the guest GLES libraries
cargo build -p andruna-app -p andruna-linker --release   # andruna-app.exe, andruna-elf.exe
target\release\andruna-app.exe --art-root out\guest\x64\art-root --compile-boot
target\release\andruna-app.exe --art-root out\guest\x64\art-root --framework --compile-boot
python java/services/build.py --stage out/guest/x64/art-root
        # andruna-services.jar; its bases from out/framework/framework-classes.jar
set ANDRUNA_APP_EXE=%CD%\target\release\andruna-app.exe
set ANDRUNA_REQUIRE_GUEST=1
set ANDRUNA_REQUIRE_FRAMEWORK=1
cargo test -p andruna-sysd --test headless -- --nocapture
```

The test stages the graphics libraries (libhwui.so, libgui, libui,
libnativewindow, libnativedisplay) from `out/guest/x64/hwui/out` into the
system root's `lib64` and the guest GLES libraries into `gles` beside its
copy of andruna-app, where the installed runtime has them (ADR 0076).

The test prints install time, start time and start to onResume (with the
system server's start, then a second start with it running).
servicemanager comes from `ANDRUNA_SERVICEMANAGER` (with
`ANDRUNA_LIB_PATH`) or the system root (`ANDRUNA_SYSTEM_ROOT`, default
`out/guest/x64/system-root`); its `lib64` is also searched for libbinder
by the framework processes.

Framework processes run `andruna_app_process --application
--runtime-init` (main's framework stage): RuntimeInit.commonInit installs
the uncaught exception handlers that end the process, then the Binder
thread pool starts and `main` runs. With andruna_inputd in the system root
the test starts it as sysd does, and the system server leaves
`input_method` to it (ADR 0052).

`java/services/build.py` takes d8 and the boot jars from `out/s1`, or
from `ANDRUNA_S1_OUT` (another checkout's `out/s1`); without d8 in the
default `out/s1` it downloads the pinned build-tools as the framework
build does.

The test writes sysd's log (`sysd.log`, the hosts' output among it) into
its root under `target\tmp`, kept when the test fails.

## Runs on main's framework build

2026-11-29, framework-java and framework stages of the guest farm (runs on
this branch), the hwui stage with the graphics JNI, the binder and input
stages of main. Fixed by the runs, in the order they were met:

1. **System server replies lost.** With `--runtime-init`,
   `RuntimeInit.main` sends `System.out` to the log in an application
   process, so `@andruna ready` never reached sysd and the start timed out
   after 120 s. Replies are written to file descriptor 1 (ADR 0051).
2. **Mainline modules that are not built.** `ActivityThread.main` threw in
   `initializeMainlineModules` (NFC, Profiling and others), and
   SystemServiceRegistry's static initializer, which registers every
   system service an app can get, had been repaired into a "not built"
   exception (IDropBoxManagerService was missing and module initializers
   did not compile). ADR 0075: the registrations of modules that are not
   built are left out, `isSdkSandboxActivityIntent` is false without the
   SDK sandbox, the framework's unstable AIDL static libraries
   (dropboxmanager, dynamic instrumentation, process info) are compiled
   in, RoSystemFeatures is generated without build-time features, and
   telecom's dependency sources (a filegroup whose sources come from a
   Soong config default) are part of the framework.
3. **attachApplication.** The system server's PackageParser asked
   `permissionmgr` for the split permissions: implemented with
   platform.xml's list.
4. **bindApplication: graphics natives.** `Canvas.setCompatibilityVersion`
   (then HardwareRenderer, Typeface, Bitmap) had no natives. ADR 0076: the
   android.graphics JNI is built into libhwui.so and libandroid_runtime
   registers it from there.
5. **Fonts.** Typeface loads the system font map in bindApplication:
   framework processes get `/system/fonts` and a generated fonts.xml
   (ADR 0046, point 3).

2026-12-01, framework-java built locally from this branch, the framework
stage from the farm (run 46624409555):

6. **SystemServiceRegistry, again.** modules-utils' `SdkLevel` had lost
   every method (androidx `ChecksSdkIntAtLeast` was not on the compile
   path), so the connectivity module's registrations threw: a compile-only
   stub.
7. **The application's class loader.** `ClassLoaderFactory` had no
   natives: registered, with no linker namespace (patch 0006 of
   frameworks/base, as libnativeloader's variant without namespaces).
8. **makeApplication.** The system server's `getPackageInfo` used
   `PackageParser.generatePackageInfo`, not built without
   `android.apex.ApexInfo`: apex_aidl_interface is compiled in.
9. **The settings provider refused the activity's window.**
   `Settings.Global.getInt` in PhoneWindow's constructor sent the app's
   AttributionSource with uid 0: the host process now sets lx's ids to the
   package's uid, so `getuid()` matches the Binder calling uid.
10. **The APK as writable code.** With the app's uid, ART refused
    `/data/app/<package>/base.apk` as a writable dex file: lx gives an app
    process the other permission bits under `/data/app` and `/system`,
    which the system owns on Android.
11. **A class not on the boot class path.** After onPostCreate the app
    ended with the boot class loader's NoClassDefFoundError: DeviceConfig
    (framework-configinfrastructure) is compiled into framework.jar when
    referenced, as are android.security.NetworkSecurityPolicy
    (framework-network-security-config) and the generated UserManagerCache
    (the framework's CachedPropertyProcessor). With them onResume is
    reached.

Earlier, on the `p2-framework` outputs: the system server's AppContainer
profile name (`android` has no dot), the services' bases following the
framework's repaired interfaces (now read from the compiled classes),
inline string concatenation and aligned dex in `andruna-services.jar`,
the application shared memory created by the system server, an uncaught
exception ending the system server, and a launch failing at once when the
app process ends.

## Next

1. The startup audit (`aosp/tools/framework_audit.py`,
   [startup-blockers.md](startup-blockers.md)) lists what the path can
   still meet; the natives merged from it (Perfetto disabled, Debug,
   SQLite, unavailable features) and the five JNI files of this branch
   (SharedMemory, MemoryIntArray, StrictJarFile, PropertyValuesHolder,
   VirtualRefBasePtr) are in the farm run after run 46624409555.
2. The decor view after onResume and the window natives (Surface,
   SurfaceControl, DisplayEventReceiver, InputChannel): phase 3 (window
   surfaces, input).
3. The app's odex against the framework's boot class path.

## Not done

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
