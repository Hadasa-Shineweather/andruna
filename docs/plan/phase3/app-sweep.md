# Phase 3 preparation: the app sweep

**Status:** 2026-11-29, branch `p3-app-sweep`. Decision:
[ADR 0077](../../decisions/0077-app-sweep-pinned-fdroid-builds.md)
(proposed). Serves the phase 3 exit criterion "several pure-Java
open-source apps usable end to end" and the app sweep results of phase 8;
the test layer is described in
[08-build-test-ci.md](../../spec/08-build-test-ci.md#test-layers).

## The apps

`tests/app-sweep/apps.toml` pins 14 builds from F-Droid. All have an
OSI-approved license and no native libraries (they run on x64 and arm64
without native code). The file records for each: package, version name and
code, license, source repository, F-Droid file name, size and SHA-256 (from
F-Droid's signed index), min and target SDK, ABIs, permissions, the UI
patterns it covers and why it is in the set. No APK is committed; the
harness downloads them.

| App | Package | Version | License | SDK min/target | Patterns |
| --- | --- | --- | --- | --- | --- |
| Editor | `org.billthefarmer.editor` | 1.98 | GPL-3.0-only | 21/35 | text input (Hebrew), open document, dialogs, settings |
| Notally | `com.omgodse.notally` | 6.2 | GPL-3.0-only | 21/35 | notes, lists, text input, dialogs, settings |
| ArityCalc | `org.woheller69.arity` | 1.59 | Apache-2.0 | 21/35 | calculator, canvas (graphs), keyboard |
| Flowit | `com.bytehamster.flowitgame` | 4.4 | GPL-3.0-only | 14/37 | game, canvas, touch |
| 2048 (Privacy Friendly) | `org.secuso.privacyfriendly2048` | 1.4.2 | GPL-3.0-or-later | 21/34 | game, canvas, touch, settings, dialogs |
| AnDraw | `se.constructions.andraw` | 1.0.0 | GPL-3.0-only | 24/36 | drawing, canvas, touch |
| Pocket Paint | `org.catrobat.paintroid` | 2.14.0 | AGPL-3.0-or-later | 21/35 | drawing, canvas, open document, dialogs |
| Activity Launcher | `de.szalkowski.activitylauncher` | 2.5.1 | ISC | 16/37 | lists, search, package manager |
| Coffee | `com.github.muellerma.coffee` | 2.27 | Apache-2.0 | 23/34 | settings screen, notifications, services |
| Diary | `org.billthefarmer.diary` | 1.105 | GPL-3.0-only | 21/28 | dialogs (date picker), text input, WebView, settings |
| FOSDEM Companion | `be.digitalia.fosdem` | 2.3.0 | Apache-2.0 | 23/36 | networking, lists, tabs, search |
| Currency | `org.billthefarmer.currency` | 1.58 | GPL-3.0-only | 21/35 | networking, lists, numeric input, dialogs |
| Giant Stopwatch | `omegacentauri.mobi.simplestopwatch` | 1.31 | MIT | 4/29 | timer, frame pacing, settings |
| Teyin | `com.rama.teyin` | 2026.8 | GPL-3.0-or-later | 21/37 | file manager, lists, all-files access |

Notes: Currency carries F-Droid's NonFreeNet anti-feature (the rates come
from the European Central Bank); the app itself is GPL. F-Droid's index
lists READ_EXTERNAL_STORAGE for ArityCalc, implied by WRITE_EXTERNAL_STORAGE;
the APK does not declare it, and the list follows the APK (the harness
found the difference on its first run). Every other entry matches what sysd
reads from the APK.

## The harness

```
cargo xtask app-sweep [--app <package>]... [--stage install|start|resume|window|interact|use]
                      [--survive <s>] [--timeout <s>] [--require <stage>] [--keep-installed]
                      [--out <dir>] [--cache <dir>] [--runtime <dir> | --bin-dir <dir> --art-root <dir>]
```

`xtask/src/app_sweep.rs`. What it does:

1. **Runtime.** Copies `andruna-sysd.exe` and `andruna-app.exe` (from
   `target/<triple>/release`) and the ART root (from
   `out/guest/<arch>/art-root`, e.g. `cargo xtask fetch-guest --stage art
   --stage boot-image`) into `<out>/runtime`, the layout of an install,
   and runs `andruna-sysd --prepare-runtime` there (the `andrunaRuntime`
   ACE, the boot image when missing). `--runtime` uses an installed
   Andruna folder instead.
2. **sysd.** Starts a sysd of its own: instance `app-sweep`, data root
   `<out>/root` (recreated each run; shortcuts go to `<root>\start-menu`,
   no Installed apps entries). It refuses to start when another sysd
   already serves that instance (a stale process).
3. **Per app**, through the pipe protocol (`andruna-ipc`):
   fetch (cache `.cache/app-sweep`, the pinned SHA-256 is checked; mirrors
   in the file's order: f-droid.org, three official mirrors, then the
   archives) -> `InspectPackage` (compared with apps.toml) ->
   `InstallPackage` (dex2oat result) -> `StartPackage` -> sysd's log is
   watched -> `GetMissingFunctions` -> the host is ended if still running
   -> `UninstallPackage` (unless `--keep-installed`).
4. **Steps** and how each is decided (only what was seen counts):

   | Step | Reached when |
   | --- | --- |
   | fetched | the file has the pinned SHA-256 |
   | inspected | sysd parsed and verified it |
   | installed, compiled | `Installed`, with `compile = compiled` |
   | process_started | `host_created` and `host_hello`: andruna-app runs in the package's AppContainer and talks to sysd |
   | application_created | an `application_created` event, or implied by `activity_resumed` (an `app_attached` alone is not enough) |
   | activity_resumed | `activity_resumed` for the package |
   | first_frame | `first_frame` from the app's surface (sysd's own splash in the task window does not count) |
   | survived | no `host_exited`, `app_crashed` or refusal within `--survive` seconds (default 10; the spec's nightly target is 60) |
   | interacted | the input reached the app and it is alive after it (stage interact: a generic tap, stroke and typing; stage use: the app's script) |
   | used | the app's script (xtask/src/app_scripts.rs) did its task and the app is alive (stage use, see [Usable](#usable-end-to-end-2026-12-02-branch-p3-app-scripts)) |

   A step after a failure is "not reached" with the reason (the refusal,
   the crash summary, the exit); a step beyond `--stage` is "not
   attempted". The first failure is recorded with its kind (`refused`,
   `crash:<kind>`, `exit`, `error`); for a native crash the app's log
   lines are run through `cargo xtask symbolize` (the symbol archives in
   `out/symbols`) and the output is kept in the report.
5. **Output:** `<out>/results.json`, `<out>/results.md` (the table and
   per-app details), `<out>/logs/<package>.log` (the app's lines of
   sysd's log). `--require <stage>` makes the command fail when an app
   misses a step of that stage (CI uses `--require install`).

Tests (`cargo test -p xtask app_sweep`, 9): the apps file's rules
(licenses on the OSI list, file name, hash format, no native code, no en
or em dash), the logfmt parser, timestamps, and the step logic for a
refused framework start, a resumed app that stays up, and a native crash.

CI: `.github/workflows/app-sweep.yml`, nightly (04:00 UTC), on manual
dispatch (inputs `stage` and `apps`) and on pushes to `p3-app-sweep`.
The guest farm provides the ART root and boot image (stages `art`,
`boot-image`); the job builds sysd and andruna-app, caches the verified
APKs by the hash of apps.toml, runs the install and start stages, writes
the table to the job summary and uploads results, logs and sysd's log.

## First results (2026-11-29, x64)

Both runs on main's runtime at commit a665153 (main 3be0136 plus this
branch), `--stage start`, survival time 10 s.

**This PC** (Core Ultra 7 258V, Windows 11 Pro 10.0.26300; ART root from
`cargo xtask fetch-guest` of main, sysd and andruna-app release builds of
this branch), 12 min 18 s for the 14 apps:

| Step | Apps |
| --- | --- |
| fetched (f-droid.org answered this time; 1.3 to 20.5 s) | 14 of 14 |
| inspected (signature v3 for 13, v2 for Teyin) | 14 of 14 |
| installed and compiled (dex2oat) | 14 of 14 |
| process started (andruna-app in its AppContainer, hello after 95 to 253 ms) | 14 of 14 |
| Application.onCreate, onResume, first frame | 0 of 14: not reached |
| survived 10 s | 0 of 14: the host ends at the refusal |
| missing functions recorded | 0 (the framework never ran) |

Every app stops at the same point, as expected on main: the host refuses
the framework entry ("the framework entry is not available: framework.jar
is not part of this runtime"), sysd answers `HostStartFailed`, the host
exits with code 1 after about 250 to 530 ms. No crash. The headless
activity work (system server, framework entry in andruna-app) is not on
main yet; when it lands, the same command reports onCreate and onResume
from its `app_attached` and `activity_resumed` events without changes to
the harness.

Install times here: 60.8 to 84.3 s for the first nine apps and for a
repeated ArityCalc run (61.4 s), 0.9 to 1.7 s for the last five; dex2oat of
Editor run directly takes 0.8 s, and the time is spent before
`appcontainer_profile` in sysd's log. This is the slow directory operation
already seen in docs/plan/phase2/pkg.md (newly written files and renames,
most likely scanned by the antivirus; the data root was inside the
repository checkout). Diagnosed and fixed on branch `p4-pkg-perf`: the
rename of the staging directory was held for 60 s; installs now move
files instead and take 0.3 to 1.8 s here
([pkg.md](../phase2/pkg.md#install-time-no-directory-renames-2026-11-29-branch-p4-pkg-perf)).

**CI** ([run 46241853260](https://github.com/abaye123/andruna/actions/runs/46241853260),
windows-latest): the same result for all 14 apps (fetched, inspected,
installed, compiled, process started; onCreate not reached for the same
refusal), about 2.5 s per app including the install; the job took
6 min 53 s with the farm stages reused.

## Headless run through the framework (2026-12-01, branch `p3-app-sweep-headless`)

Decision: [ADR 0094](../../decisions/0094-app-sweep-lifecycle-evidence.md)
(proposed). The harness now stages the whole runtime an install has: the
ART root with the framework and `andruna-services.jar`, `andruna-elf.exe`,
the system root (servicemanager, libbinder, andruna_inputd) in `system`,
the hwui stage's graphics libraries in its `lib64`, the guest GLES
libraries in `gles`, and the framework's boot image extension
(`andruna-app --framework --compile-boot`) when it is missing. Its sysd
starts servicemanager, andruna_inputd and the system server, and every
app goes through `InstallPackage` and `StartPackage` as on a user's PC.

What the harness records, and from where (ADR 0094):

| Step | Seen as |
| --- | --- |
| onCreate (Application) | `application_created`: the system server's `@andruna created`, sent from `finishAttachApplication`, which ActivityThread calls after `Application.onCreate` returned |
| onResume | `activity_resumed` from the system server, or `wm_on_resume_called` (30022) in the app's event log, written by Activity.performResume after onResume returned; the detail says which |
| first failure | the app's uncaught exception report (`E/AndroidRuntime: FATAL EXCEPTION`): the exception, its causes and their top 8 frames, and a cause key (`native <method>`, `not built: <method>`, `class <name>`, `service <name>`, else `<exception> at <frame>`); the report groups apps by key |

The event log reaches sysd's log through andruna-linker's logd stand-in
when `ANDRUNA_LOG_EVENTS=1`; sysd passes `ANDRUNA_APP_ENV` entries to the
apps of a `--root` (test) instance only, and the harness sets it (more
entries, such as `RUST_BACKTRACE=1` or `ANDRUNA_LOG_PRIORITY=I`, from the
harness's own `ANDRUNA_APP_ENV`). Times are measured from the harness's
`StartPackage` request. The system server's lines during each start are
written to `<out>/logs/<package>.system-server.log`.

The harness waits for sysd's `ready` event before its first request:
sysd answers on its pipe before Binder, servicemanager and the framework
are set up, and a start in that window runs without the framework (the
first run hit it: the app aborted on a missing `/dev/binder`). That is a
startup race in sysd itself, left to its owner.

### Runs

All on this PC (Core Ultra 7 258V, Windows 11 26300, other agents
building), x64, `--stage resume --survive 5 --timeout 90`, the guest
farm's outputs of main at f43d40d (run 46649483065: framework-java,
framework, hwui, input, gles, boot-image), sysd, andruna-app and
`andruna-services.jar` built from this branch.

| App | Run 1 (main's services) | Run 3 (this branch's services) | Start to onResume (run 3) |
| --- | --- | --- | ---: |
| Editor | onCreate; activity onCreate: NPE in `Environment.getExternalDirs` (no `mount` service) | **onResume**; then SurfaceControl natives (window) | 6804 ms (first app: includes the system server's cold start; process at 4122 ms) |
| Notally | Application.onCreate: WorkManager not initialized (the app's providers were not installed) | Application.onCreate (androidx.startup): `getSystemService("connectivity")` is null (ConnectivityManager not built) | - |
| ArityCalc | onCreate; `KeyEvent.nativeNextId` | the same | - |
| Flowit | onCreate; `SurfaceControl.nativeGetNativeSurfaceControlFinalizer` | the same | - |
| 2048 | onCreate; Rust panic in lx (`fault_kind` at address usize::MAX) | onCreate; SIGSEGV right after `getDefaultSharedPreferences` (no native frames: libunwindstack is not built) | - |
| AnDraw | **onResume**; then SurfaceControl natives | **onResume**; the same | 1328 ms (983 and 822 ms in runs 1 and 2) |
| Pocket Paint | onCreate; SurfaceControl natives | onCreate; the same | - |
| Activity Launcher | onCreate; the same lx panic as 2048 | provider init: `DisplayEventReceiver.nativeGetDisplayEventReceiverFinalizer` (androidx profileinstaller's Choreographer) | - |
| Coffee | onCreate; `android.os.ext.SdkExtensions` not on the boot class path | provider init: DisplayEventReceiver | - |
| Diary | onCreate; WebView not available | onCreate; `WebViewFactory.getProvider`: no WebView (honest; later phase) | - |
| FOSDEM Companion | Application.onCreate: ProcessLifecycleOwner not initialized (providers) | provider init: DisplayEventReceiver | - |
| Currency | onCreate; NPE in `registerContentObserver` (no `content` service) | onCreate; `android.net.ConnectivityManager` not on the boot class path | - |
| Stopwatch | "it has no launcher activity" | the same: the APK has no activity at all (a Quick Settings tile and a service); apps.toml's description is wrong | - |
| Teyin | onCreate; NPE in `registerContentObserver` | provider init: DisplayEventReceiver | - |

Run 3: 14 of 14 installed, compiled and started; Application.onCreate in 8;
onResume in 2 (Editor, AnDraw). Process start (host hello) 177
to 605 ms after StartPackage with the system server running.

### Fixed on this branch

- **System server services** (java/services): `content` (content
  observers with ContentService's matching rules: Currency, Teyin),
  `mount` (Android's own answer when no primary storage is defined: one
  emulated primary volume, state `removed`, since apps have no shared
  storage yet: Editor, Diary), the app's own content providers installed
  in `bindApplication` and published (`publishContentProviders`,
  `getContentProvider` for published authorities: androidx.startup,
  FileProvider, WorkManager), `getProviderInfo`,
  `resolveContentProvider`, `checkPermissionForDevice`.
- **lx:** a fault Windows reports at address usize::MAX (a general
  protection fault, non-canonical address) panicked in `fault_kind`
  (`addr + 1` overflowed); it is SEGV_MAPERR now (2048, Activity
  Launcher).

### Blockers left, by apps blocked (run 3), and who has them

| Blocker | Apps | Owner |
| --- | --- | --- |
| DisplayEventReceiver natives (Choreographer in androidx profileinstaller's initializer) | Activity Launcher, Coffee, FOSDEM, Teyin | display track, `p3-display-config` (ADR 0087) |
| SurfaceControl natives (after onResume, or in the activity's onCreate) | Editor, AnDraw (after onResume), Flowit, Pocket Paint | window surfaces, `p3-window-surfaces` (ADR 0085) |
| `android.net.ConnectivityManager` not on the boot class path, no `connectivity` service | Currency, Notally | framework build, missing classes (`p2-startup-audit`); then a `connectivity` service |
| KeyEvent natives | ArityCalc | input track, `p3-input-java` |
| SIGSEGV after `getSharedPreferences` without frames | 2048 | runtime (lx / ART); needs libunwindstack or a fault report from lx |
| WebView | Diary | later phase (WebView2) |
| `android.os.ext.SdkExtensions` (run 1) | Coffee | framework build (`p2-startup-audit`) |
| No launcher activity | Stopwatch | the list: replace the entry |

Also seen in every app, not fatal so far: `chmod` of a directory the app
just created under `/data/user/0/<package>` fails with EACCES (lx opens
it with FILE_WRITE_EA, which the AppContainer's data directory refuses;
ContextImpl logs it and goes on), and `ConnectivityService is null in
handleBindApplication`.

Not run: the merge of `p2-startup-audit` (c901e32, the startup path's
not-built methods) is on this branch and its farm run (46665477879)
succeeded, but both attempts to fetch its outputs were stopped by the
machine's memory pressure (the second after the sysroot and java stages
were installed, before the framework), so the sweep has not been run on
it: whether Editor and AnDraw still reach onResume with it is not known.
The local `out/guest` now mixes those two stages of run 46665477879 with
main's run 46649483065. arm64 was not run.

### Rounds 4 and 5: the merged base with connectivity

Round 4 used farm run 46692178838 (main with the display and input tracks,
the startup audit's batches 1 and 2, framework-media,
framework-connectivity, SdkExtensions and framework-statsd), plus this
branch's `connectivity` service (ADR 0095). No app got past its start:
- framework.jar held the entry `.commit` twice: the deps' download stamp
  was taken as a Java resource of libphonenumber's two resource
  directories. ART refused the jar and the system server aborted. Fixed in
  the framework build.
- Then every app ended in `handleBindApplication`: `getDefaultProxy()`
  reaches `NetworkUtils`, whose library `libframework-connectivity-jni.so`
  was not built. It is now part of the framework stage
  (`aosp/guest/connectivity_jni_no_netd.cpp`, ADR 0095).

Round 5 (2026-12-02) ran on main at 1bc5b17, which has the runtime fixes
(syscall stack alignment, lx chmod, sysd startup wait), merged into this
branch at 745e11d. The ART root, input, hwui, gles and framework-java
stages come from the farm. The framework natives (with the new library)
and andruna-services.jar were built locally with the inner loop
(`guest-dev framework`, `stage-dev --boot-ext`, ADR 0103), with the
framework boot image extension compiled. Same machine and settings as
before (`--stage resume --survive 5 --timeout 90`).

| App | onCreate | onResume | Start to onResume | First failure | Owner |
| --- | --- | --- | ---: | --- | --- |
| Editor | yes | **yes** | 4898 ms (first app: includes the system server's start) | after onResume: SurfaceControl natives | window surfaces |
| Notally | yes | no | - | NPE in WorkManager: `getSystemService("jobscheduler")` is null | jobscheduler service (not started) |
| ArityCalc | yes | no | - | SurfaceControl natives in the activity's onCreate | window surfaces |
| Flowit | yes | no | - | SurfaceControl natives | window surfaces |
| 2048 | yes | no | - | `ActivityNotFoundException`: the app starts another activity; apps' startActivity is not served yet | activity manager |
| AnDraw | yes | **yes** | 1385 ms | after onResume: SurfaceControl natives | window surfaces |
| Pocket Paint | yes | no | - | SurfaceControl natives | window surfaces |
| Activity Launcher | yes | no | - | SurfaceControl natives | window surfaces |
| Coffee | yes | no | - | NPE in ShortcutManagerCompat: no `shortcut` service | shortcut service (not started) |
| Diary | yes | no | - | no WebView | later phase |
| FOSDEM Companion | no | no | - | androidx "Required value was null" in Application.onCreate; `alarm` is not registered | alarm and broadcasts (assigned) |
| Currency | yes | **yes** | 1310 ms | after onResume: SurfaceControl natives | window surfaces |
| Giant Stopwatch | yes | no | - | audio policy natives behind AudioTrack | audio (assigned) |
| Teyin | yes | no | - | `getImeTrackerService` unsupported in andruna_inputd | input (assigned) |

Summary of round 5:
- 14 of 14 apps installed, compiled and started.
- 13 reached Application.onCreate.
- 3 reached onResume: Editor, AnDraw and Currency. Currency is new: it is
  the connectivity service's first app.
- The four native crashes of the exploratory run before the runtime fixes
  (ArityCalc, 2048, Activity Launcher, Coffee) are gone.

Problems seen in every app but not fatal:
- `libperfetto_hprof.so` is not built.
- `netstats` is not registered.
- SurfaceControl's static initializer fails in bindApplication. It is
  logged; the app crashes only when it uses SurfaceControl later.

Services apps looked up and did not find: `alarm` (Notally, FOSDEM),
`jobscheduler` (Notally), `shortcut` (Coffee), `locale` (Activity Launcher,
not fatal).

The window surfaces natives would take seven apps further: Editor, AnDraw
and Currency past onResume, and ArityCalc, Flowit, Pocket Paint and
Activity Launcher to it. The next step is the sweep with windows.
### Windowed sweep 1 (2026-12-02)

This run uses main 2b48840, which brings the window surfaces: Activities
draw into real Windows windows through HWUI, ANGLE and the compositor
(ADR 0085, ADR 0086). It was merged into this branch at e4738c2.

New on this branch for the run:
- the `shortcut` service: an app's dynamic shortcuts, no pinning;
- `startActivity` for activities of the caller's own package: the source
  activity pauses, the new one launches, and the source gets its result and
  resumes when the new one finishes;
- ANGLE staged beside andruna-app.

Local build: framework natives built with `guest-dev framework`;
services jar and framework boot image extension built locally.
Settings: `--stage window --survive 5 --timeout 90`, on the same PC
(hardware GPU, 250 % scaling).

| App | onResume | First frame | Alive 5 s | StartPackage to onResume / first frame | First failure | Owner |
| --- | --- | --- | --- | ---: | --- | --- |
| Editor | yes | yes (2160x1296) | yes | 7059 / 7817 ms (first app, system server start included) | - | |
| Notally | no | no | no | - | NPE in WorkManager: `jobscheduler` missing | this branch (added after this run) |
| ArityCalc | yes | yes | yes | 1479 / 1697 ms | - | |
| Flowit | yes | yes (710x1260) | yes | 1182 / 1282 ms | - | |
| 2048 | yes | yes | yes | 1332 / 1652 ms | - (its second activity starts now) | |
| AnDraw | yes | yes | yes | 1138 / 1273 ms | - | |
| Pocket Paint | yes | yes | yes | 1512 / 1752 ms | - | |
| Activity Launcher | yes | yes | no | 2153 / 2311 ms | after the first frame: `SQLiteDiskIOException` in `nativePrepareStatement` | runtime (lx file I/O under SQLite) |
| Coffee | yes | yes | yes | 1104 / 1239 ms | - (shortcut service) | |
| Diary | no | no | no | - | no WebView | later phase |
| FOSDEM Companion | no | no | no | - | `alarm` missing | broadcasts and alarm agent |
| Currency | yes | no | no | 2263 ms / - | `ClassNotFoundException: com.android.okhttp.HttpsHandler` (its HTTPS fetch) | framework build (okhttp on the boot class path) |
| Giant Stopwatch | no | no | no | - | audio policy natives | audio agent |
| Teyin | no | no | no | - | `getImeTrackerService` in andruna_inputd | input agent |

Result: 9 of 14 apps reach onResume, 8 draw a first frame and 7 run for
5 s with their window open. Start to first frame is 1.2 to 2.3 s with the
system server already running.

### Windowed sweep 2: farm outputs only (2026-12-02)

This run checks that the branch is ready to merge. Every guest stage
comes from the farm; the framework stage is run 46750452148 on 9994d58,
this branch with window surfaces merged, which includes
`libframework-connectivity-jni.so`. Only andruna-services.jar is built
locally, as always. Since the first windowed run it also has the
`jobscheduler` service.

The same apps get as far as in the first run:
- First frame: Editor 7573 ms (first app), ArityCalc 2201, Flowit 2030,
  2048 2069, AnDraw 1074, Pocket Paint 1233, Activity Launcher 1783,
  Coffee 1549.
- Alive after 5 s: the same apps except Activity Launcher (its SQLite I/O
  error).
- Currency reaches onResume (1206 ms), then hits the okhttp class.

Notally now gets past `Application.onCreate` with the job scheduler. Its
main activity's view model then fails on `getSystemService("alarm")`,
which is null; `alarm` is the broadcasts and alarm agent's.
### Interaction smoke run (2026-12-02, branch `p3-app-sweep-windows`)

This run uses main e749c17 (broadcasts and alarm, the false-crash fix),
merged into the branch, plus three changes of this branch:
- advisory record locks in lx, which fixed Activity Launcher's
  `SQLiteDiskIOException`;
- `okhttp.jar` on the boot class path (ADR 0111), which fixed Currency's
  HTTPS fetch;
- the interact stage of the harness.

What the interact stage does, 1.5 s after the app's first frame:
- **Tap and stroke.** A synthetic touch screen taps the middle of the task
  window, then draws a stroke across its lower middle. This goes through
  Windows' input stack, the compositor and the app's InputChannel. The
  harness first makes the task window the foreground window, and taps only
  when that window is under the point.
- **Typing.** It types "andruna" as WM_CHAR messages, which reach the
  focused text field through the input method service.
- **Check.** It compares the window's pixels before and after
  (PrintWindow) and checks that the app is still running.

Settings: `--stage interact --survive 8`.

| App | First frame | After the input | Window changed | Notes |
| --- | --- | --- | --- | --- |
| Editor | yes | alive | no | the tap lands in an empty area of the text view |
| Notally | no | - | - | `getImeTrackerService` (IME agent) |
| ArityCalc | yes | **crashed** | - | the click's sound effect: `AudioManager.areNavigationRepeatSoundEffectsEnabled` NPE, no `audio` service (audio agent) |
| Flowit | yes | alive | no | the tap is on the level list's background |
| 2048 | yes | alive | yes (69051 px) | |
| AnDraw | yes | alive | yes (76048 px) | the stroke is drawn |
| Pocket Paint | yes | **crashed** | yes, then ended | the same AudioManager NPE |
| Activity Launcher | yes | alive | no | |
| Coffee | yes | alive | yes (whole window) | the tap toggled the preference screen |
| Diary | no | - | - | no WebView |
| FOSDEM Companion | yes | alive | yes (2690 px) | new: reaches its window with `alarm` |
| Currency | yes | alive | yes (136170 px) | new: draws with okhttp |
| Giant Stopwatch | no | - | - | audio policy natives (audio agent) |
| Teyin | no | - | - | `getImeTrackerService` (IME agent) |

Result:
- 10 of 14 apps draw their window.
- 8 survive the tap, the stroke and typing.
- 5 of those visibly respond to the input: 2048, AnDraw, Coffee, FOSDEM
  and Currency.

A click with sound effects enabled ends ArityCalc and Pocket Paint: there
is no `audio` service. This is the next common blocker; it belongs to the
audio agent.
### Interaction smoke run 2: with the audio and IME branch (2026-12-02)

This run adds `p3-audio-none-imetracker` (2d0675b), merged into this
branch: an `audio` service with no output (ADR 0106), the media natives,
and `getImeTrackerService` answered. Its framework natives and
andruna_inputd were built locally with `guest-dev framework` and
`guest-dev input`. Same settings as run 1.

| App | First frame | After the input | Window changed |
| --- | --- | --- | --- |
| Editor | yes | alive | no |
| Notally | **yes** (new) | alive | yes (2896 px) |
| ArityCalc | yes | alive (no longer crashes on the click sound) | no |
| Flowit | yes | alive | no |
| 2048 | yes | alive | yes (whole board) |
| AnDraw | yes | alive | yes (the stroke) |
| Pocket Paint | yes | alive (no longer crashes) | no |
| Activity Launcher | yes | alive | no |
| Coffee | yes | alive | yes |
| Diary | no | - | - (no WebView) |
| FOSDEM Companion | yes | alive | yes |
| Currency | yes | alive | yes |
| Giant Stopwatch | **yes** (new) | alive | no |
| Teyin | **yes** (new) | alive | no |

Result:
- 13 of 14 apps reach onResume, draw their window, run for 8 s and survive
  a tap, a stroke and typing. 6 of them visibly respond to the input.
- Diary is the only app that does not start: it needs a WebView.
- "Window changed: no" means the generic gesture hit nothing that reacts.
  It is not a failure: Editor's text has no focus, Flowit and Activity
  Launcher show lists, and Giant Stopwatch's tap area is elsewhere.
  App-specific input scripts would tell these apart.
### Merge check on farm outputs (2026-12-02, 8abcccc)

Every guest stage was taken from the farm (`stage-dev --drop-local`):
- java and boot-image (with `okhttp.jar`): run 46762960988;
- input: run 46768344834;
- framework and framework-java: run 46770184946;
- hwui and gles: run 46762960988.

Only andruna-services.jar was built locally. The interact sweep gives the
same start results as interaction run 2: 13 of 14 apps reach onResume,
draw, run for 8 s and are alive after the input. Diary needs a WebView.

Windows did not let the harness bring the task windows to the front in
this run (the maintainer's desktop was in use), so the harness did not
tap. Every app got only the typed text, and 2048 visibly responded to it.
The taps and strokes of interaction runs 1 and 2 are not repeated here.
### Usable end to end (2026-12-02, branch `p3-app-scripts`)

Stage `use` runs one short script per app (`xtask/src/app_scripts.rs`)
that does one real task and checks it by the views shown or by the
window's pixels.

**How the harness drives an app without the foreground.** The scripts
work while the maintainer uses the desktop. They never need the task
window in front:
- **Views.** A new pipe request, `DumpViews` (0x0031), asks the system
  server for the package's windows. It runs `IWindow.executeCommand("DUMP")`
  on each window, as the window manager's dump does, and returns
  ViewDebug's dump, with one `#window <left> <top> <main|child> <title>`
  line per window.
  - The harness parses it with `xtask/src/app_views.rs`: positions follow
    the parents, their scrolling and the translation, and are relative to
    the activity's window.
  - Steps find views by text, content description or resource id.
- **Touch.** `InjectTouch` (0x0030) runs a synthetic touch through the
  compositor's touch tracking to the window's InputChannel, as a touch
  screen's frames go. A tap gives the app window focus, as a click does.
- **Keys.** Key downs and ups, and text typed as key presses, are posted
  to the task window. The app gets them as key events through its key
  character map.
- **Pictures.** PrintWindow captures the window. "Changed" checks keep
  the before and after pictures in `logs/<package>.step<N>.*.bmp` and
  log how many pixels changed, and where.
- **Gating.** Both requests are answered only by a sysd started with
  `--root` (test instances); any other sysd answers NotPermitted.

Run: `--stage use --survive 6 --timeout 120`, x64, main at e561532 plus
this branch. Guest stages come from the farm (`stage-dev --drop-local
--boot-ext`); only andruna-services.jar was built locally. The full
sweep is run 4; 2048 and FOSDEM were rerun after their last changes.

| App | Task | Usable | Checked by | What stops it |
| --- | --- | --- | --- | --- |
| Notally | create a note: "Take note", type, back | **yes** | the note's text in the list | - |
| Pocket Paint | draw a stroke | **yes** | 8029 pixels changed on the canvas (the stroke is visible in the after picture) | - |
| Giant Stopwatch | start, stop | **yes** | the buttons read Stop, then Continue and Reset | - |
| Editor | type and save | no | the text field | only the first, shifted letter and the spaces arrive ("A  "); not diagnosed |
| ArityCalc | 2+3 = 5 | no | the result list | its first-run dialog takes no touch (see dialogs below) |
| Activity Launcher | open a package's activities | no | an app's label in the list | its disclaimer dialog takes no touch |
| Currency | convert 2 euros | **yes** (branch `p3-usable-currency-fosdem`) | the amount field | - (its rates update too, "Updated: Dec 1, 2026") |
| 2048 | swipe the tiles | no | the menu is replaced by the game | "Start New Game" calls `startActivities`, which is not implemented |
| Coffee | toggle on | no | the status text | its service now starts, then throws: there is no `power` service (wake locks) |
| FOSDEM | load the schedule, open an item | no | "No data available." gone | the download works now; fosdem.org answers 404 for the 2027 schedule, which is not published yet |
| Teyin | open a folder | no | the Download folder | no shared storage (`/storage/emulated/0`, spec D-19) |
| Flowit | start a level | no | - | `GLUtils.native_texImage2D` is not registered: the GL thread throws before the first frame |
| AnDraw | - | no script | - | it draws only over an image picked through the document picker, which the harness does not drive |
| Diary | - | - | - | no WebView |

**Fixed on this branch** (each was found by a script; the app-visible
defaults are ADR 0122):
- **Started services.** `startService`, `stopService`, `stopSelf`
  (`stopServiceToken`) and the foreground notification
  (`setServiceForeground`) work for the app's own services: the service
  is created once and each start delivers its intent with a new start id.
  - Before, Coffee's toggle did nothing.
- **App widgets.** An `appwidget` service of a desktop that hosts no
  widgets: no widget ids, updates accepted and changing nothing, no
  providers listed, no pinning.
  - Before, Currency crashed in `onPause` on a null AppWidgetManager.
- **Package queries.**
  - sysd now announces every installed package when the system server
    starts, not only the package being started.
  - `getInstalledPackages`, `getInstalledApplications`,
    `queryIntentActivities`, `getServiceInfo` and
    `getComponentEnabledSetting` answer from those packages.
  - Activity Launcher's list needs these; WorkManager asks for its
    services.
- **Window focus.**
  - The window's focus is sent when the app's InputChannel attaches.
    Before, a task window focused before the activity attached never told
    the app, so the app dropped every key.
  - A synthetic tap focuses the window it lands on.
  - Notally typing works since this fix.
- **Dialog surfaces.** Only the activity's window
  (`TYPE_BASE_APPLICATION`) takes the task window's main surface. A
  dialog shown in `onCreate` was laid out first and took it; its input
  then went nowhere, and the activity drew into a child surface.
- **Log size.** sysd no longer logs the view dump replies: they rotated
  sysd's log within one app.

**Left, by owner:**
- **Dialog input (window work, ADR 0108).** A dialog's channel is placed
  (`child-input-bind`), and a tap inside its frame is routed to it. Yet
  the dialog never logs taking the focus and ignores the tap. Escape,
  which goes to the focused window, does close Giant Stopwatch's dialog.
  - This blocks ArityCalc and Activity Launcher.
- **`startActivities`** (activity task service): 2048.
- **A `power` service with wake locks** mapped to Windows' display and
  system requests (it needs an ADR): Coffee.
- **GLUtils natives** (GL bindings, ADR 0120): Flowit.
- **Shared storage** (D-19): Teyin.
- **Not diagnosed:**
  - Editor's typing.

### Currency and FOSDEM (2026-12-02, branch `p3-usable-currency-fosdem`)

Both were three Andruna bugs, none in the harness (ADR 0127):
- **Currency's tap target.** The view dump was right: the app's content
  was laid out under the action bar (`id/content` at y=0), so the amount
  field's center was the action bar's "Add" (it opens the currency
  choice).
  - The cause: the system server sent no disabled compatibility changes
    in `bindApplication`, so every app got every change. Among them was
    `DISABLE_OPT_OUT_EDGE_TO_EDGE`, which Android enables only from SDK
    36; it overrode Currency's opt-out of edge-to-edge (its theme sets
    `windowOptOutEdgeToEdgeEnforcement`, and it targets 35).
  - The system server now computes each app's disabled changes from its
    target SDK, with a table read from the framework's classes at build
    time (`java/services/tools/gen_compat.py`).
  - After the fix the content starts at y=132, and the script converts 2
    euros.
- **FOSDEM's update.** It started (the tap reached the button); the
  download failed, and the app logged only "Error while attempting to
  download the new schedule". A probe app (`tests/net-app`,
  `crates/andruna-sysd/tests/java_network.rs`) showed why, in two layers:
  - **Name lookups.** No app could look a name up (`android_getaddrinfo`
    timed out, `EAI_NODATA`). bionic reaches lx's DNS proxy only through
    `libnetd_client.so`, which Andruna did not have; the framework stage
    now builds one.
  - **HTTPS.** Every chain failed ("Trust anchor for certification path
    not found"): there was no system CA store. sysd now writes Windows'
    trusted roots as Android's store and mounts it into every app.

  FOSDEM now downloads; fosdem.org answers 404 for
  `https://fosdem.org/2027/schedule/xml` (the app logs "Server returned
  response code: 404"), as a phone gets today. Its script can pass once
  the schedule is published, or with a script that checks the error.
  Currency's rates also update now; before, it showed "Updating" forever.

### Processes

servicemanager and andruna_inputd (andruna-elf processes) were plain
children of sysd and outlived it: after a kill (the sweep ends its sysd
that way), after an exit and after an idle shutdown. Nine were left from
these runs. sysd now puts them in a kill-on-close job (`Binder::contain`,
test `contained_children_end_with_the_broker`), as it already did for app
hosts and the system server; the sweep itself also runs in a kill-on-close
job, so nothing it starts outlives it.
## Not done / next

- arm64: the harness takes `--arch arm64` and the list has no native code,
  but neither a local nor a CI arm64 run was made (the workflow runs x64).
- Three of the thirteen apps that start are usable end to end (stage
  `use`); the others are listed with what stops them above.
- The spec asks for 60 s without a crash in the nightly sweep; the
  workflow uses the default 10 s until apps run that long.
- Hebrew text input, file pickers and networking are covered by the
  choice of apps, not yet exercised: that needs the interact stage.
- Results are not published anywhere but the CI artifact and job summary.
