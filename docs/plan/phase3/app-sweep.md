# Phase 3 preparation: the app sweep

**Status:** 2026-11-29, branch `p3-app-sweep`. Decision:
[ADR 0077](../../decisions/0077-app-sweep-pinned-fdroid-builds.md)
(proposed). Serves the phase 3 exit criterion "several pure-Java
open-source apps usable end to end" and the app sweep results of phase 8;
the test layer is described in
[08-build-test-ci.md](../../spec/08-build-test-ci.md#test-layers).

## The apps

`tests/app-sweep/apps.toml` pins 49 builds from F-Droid (14 until 2026-12-02; the
35 added since are listed after Teyin and described in the wide sweep below). All have an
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
| Markor | `net.gsantner.markor` | 2026.10.0 | Apache-2.0 | 21/35 | text input, file manager, tabs, open document, settings, sharing |
| Olauncher | `app.olauncher` | v6.10.27 | GPL-3.0-only | 24/36 | launcher, lists, gestures, settings, package manager |
| Suntimes | `com.forrestguice.suntimeswidget` | 0.17.6 | GPL-3.0-or-later | 14/30 | lists, dialogs, date time, settings, widgets |
| Notes (Privacy Friendly) | `org.secuso.privacyfriendlynotes` | 2.2.2 | GPL-3.0-or-later | 21/34 | notes, lists, navigation drawer, dialogs, text input |
| Todo List (Privacy Friendly) | `org.secuso.privacyfriendlytodolist` | 3.4.0 | GPL-3.0-or-later | 21/36 | lists, navigation drawer, dialogs, date time, notifications |
| Loop Habit Tracker | `org.isoron.uhabits` | 2.3.2 | GPL-3.0-only | 28/36 | lists, charts, dialogs, settings, widgets |
| Clock | `com.best.deskclock` | 2.35 | GPL-3.0-only | 23/37 | tabs, view pager, timer, notifications, settings |
| WiFiAnalyzer | `com.vrem.wifianalyzer` | 3.3.1 | GPL-3.0-only | 24/36 | navigation drawer, charts, lists, networking, settings |
| Gotify | `com.github.gotify` | 2.10.1 | MIT | 26/36 | networking, lists, notifications, dialogs, text input |
| OpenTracks | `de.dennisguse.opentracks` | v4.29.0irreproducible | Apache-2.0 | 26/37 | location, lists, tabs, settings, sharing |
| GPS Cockpit | `org.woheller69.gpscockpit` | 3.0 | AGPL-3.0-or-later | 24/35 | location, canvas, settings |
| Noice | `com.github.ashutoshgngwr.noice` | 2.5.7 | GPL-3.0-only | 21/34 | audio, lists, tabs, settings, networking |
| LibreTube | `com.github.libretube` | 32.1 | GPL-3.0-or-later | 26/36 | networking, lists, tabs, media, settings |
| AnyMemo | `org.liberty.android.fantastischmemo` | 10.12.2 | GPL-2.0-only | 23/36 | lists, navigation drawer, open document, dialogs, settings |
| PassAndroid | `org.ligi.passandroid` | 3.7.3 | GPL-3.0-only | 14/33 | lists, open document, sharing, dialogs |
| Transistor | `org.y20k.transistor` | 4.3.11 | MIT | 25/37 | audio, lists, dialogs, networking |
| Tabletop Tools | `com.github.muellerma.tabletoptools` | 1.29 | Apache-2.0 | 21/34 | tabs, touch, canvas, timer |
| Sudoku (Privacy Friendly) | `org.secuso.privacyfriendlysudoku` | 3.2.6 | GPL-3.0-only | 17/34 | game, touch, navigation drawer, dialogs, settings |
| Memo Game (Privacy Friendly) | `org.secuso.privacyfriendlymemory` | 1.1.3-google | GPL-3.0-only | 17/34 | game, touch, view pager, dialogs |
| Pedometer (Privacy Friendly) | `org.secuso.privacyfriendlyactivitytracker` | 3.1.2 | GPL-3.0-or-later | 17/34 | sensors, charts, tabs, notifications, settings |
| Password Generator (Privacy Friendly) | `org.secuso.privacyfriendlypasswordgenerator` | 1.3.3 | GPL-3.0-only | 21/34 | lists, dialogs, text input, clipboard |
| Cirrus | `org.woheller69.omweather` | 5.0 | GPL-3.0-only | 21/35 | networking, view pager, lists, location, settings |
| Bubble | `org.woheller69.level` | 3.5 | GPL-3.0-or-later | 15/35 | sensors, canvas |
| Smart EggTimer | `org.woheller69.eggtimer` | 3.2 | GPL-3.0-only | 21/35 | timer, notifications, dialogs |
| Crossword | `org.billthefarmer.crossword` | 1.26 | GPL-3.0-only | 21/35 | game, text input, dialogs |
| Track Work Time | `org.zephyrsoft.trackworktime` | 1.1.27 | GPL-3.0-only | 23/36 | lists, date time, dialogs, settings, notifications |
| AlwaysOn | `io.github.domi04151309.alwayson` | 3.10.0 | GPL-3.0-only | 24/34 | settings, services, canvas |
| Simple Counter | `org.quicksc0p3r.simplecounter` | 1.3 | Apache-2.0 | 21/35 | compose, lists, dialogs |
| Pile | `es.pile` | 1.2.11 | Apache-2.0 | 28/37 | compose, lists, text input |
| Lexica | `com.serwylo.lexica` | 3.13.1 | GPL-3.0-only | 18/34 | game, touch, dialogs, settings |
| Activity Diary | `de.rampro.activitydiary` | 1.4.2 | GPL-3.0-or-later | 21/30 | lists, navigation drawer, dialogs, settings, date time |
| openHAB | `org.openhab.habdroid` | 3.21.1 | EPL-2.0 | 21/35 | networking, lists, navigation drawer, webview, settings |
| Metro | `io.github.muntashirakon.Music` | 6.1.0 | GPL-3.0-only | 21/33 | audio, media, tabs, lists, settings |
| Open Camera | `net.sourceforge.opencamera` | 1.56.2 | GPL-3.0-or-later | 23/36 | camera, settings, dialogs |
| Dicer (Privacy Friendly) | `org.secuso.privacyfriendlydicer` | 2.0.0 | GPL-3.0-only | 17/34 | game, sensors, navigation drawer, dialogs |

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

## The static scan

`cargo xtask compat-scan` (crates/andruna-compat) reads an APK without
running it: every framework class, method and field its dex code references,
resolved against the staged boot class path and judged against the SDK's
public API (`platforms/android-36/android.jar`); its native libraries for
the ABI Andruna loads against the guest's libraries; its `uses-feature` and
`uses-library`; the system services its code asks for by name. It writes
`out/compat-scan/compat-scan.md` with the gaps ranked by how many apps hit
each. `--sweep` scans the pinned apps of both lists; with `--baseline` it
fails when an app gains a gap that `tests/app-sweep/compat-baseline.json`
does not list (CI: `.github/workflows/compat-scan.yml`). A change that
closes gaps rewrites the baseline with `--write-baseline`. The scan cannot
see reflection, names registered from JNI or behavior at run time.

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
| DisplayEventReceiver natives (Choreographer in androidx profileinstaller's initializer) | Activity Launcher, Coffee, FOSDEM, Teyin | display track, `p3-display-config` (ADR 0087). Fixed: the natives came with ADR 0087 and the four apps pass this point from round 5 on (below). A process started without a window (background work) still failed here with `status=-19` until ADR 0087's amendment of 2026-12-06 |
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

Final run: `--stage use --survive 6 --timeout 120`, x64, main at 18fa831
(WebView2, GLUtils) plus this branch at e5f8128. Every guest stage comes
from the farm (run 46797825160 and the runs it reused; `stage-dev
--drop-local --boot-ext`); only andruna-services.jar was built locally.
The pictures and view logs are in the run's `logs/`.

| App | Task | Usable | Checked by | What stops it |
| --- | --- | --- | --- | --- |
| Notally | create a note: "Take note", type, back | **yes** | the note's text in the list | - |
| Pocket Paint | draw a stroke | **yes** | pixels changed on the canvas (the stroke is visible in the after picture) | - |
| Giant Stopwatch | start, stop | **yes** | the buttons read Stop, then Continue and Reset | - |
| 2048 | start a game, swipe | **yes** | the game replaces the menu; tiles move and merge (the points go from 0 to 4 in the pictures) | - |
| Activity Launcher | open its own activities | **yes** | after its disclaimer's OK: its row in the package list, then the activity list (`.MainActivity`) | - |
| Currency | convert 2 euros | **yes** | the amount reads 2 and the dollar 2.380 | - |
| ArityCalc | 2+3 = 5 | yes before the last main merge | 5 and "2+3" in the history (runs on e561532) | since main 18fa831: a native crash (SIGSEGV) right after its SurfaceView's surface is created |
| Editor | type and save | yes in an earlier run | the typed text, then Save replaced by New file | depends on the desktop's keyboard layout: with Hebrew active, letter keys insert nothing (Shift+letter and space do: "A  ") |
| Flowit | start a level | no | - | since main 18fa831: the same native crash after its GL surface is created |
| Coffee | toggle on | no | the status text | its service starts, then throws: there is no `power` service (wake locks) |
| FOSDEM | load the schedule, open an item | no | "No data available." gone | the update does not start (with another agent) |
| Editor | type and save | no | the text field | only the first, shifted letter and the spaces arrive ("A  "); not diagnosed |
| ArityCalc | 2+3 = 5 | no | the result list | its first-run dialog takes no touch (see dialogs below) |
| Activity Launcher | open a package's activities | no | an app's label in the list | its disclaimer dialog takes no touch |
| Currency | convert 2 euros | **yes** (branch `p3-usable-currency-fosdem`) | the amount field | - (its rates update too, "Updated: Dec 1, 2026") |
| 2048 | swipe the tiles | no | the menu is replaced by the game | "Start New Game" calls `startActivities`, which is not implemented |
| Coffee | toggle on | no | the status text | its service now starts, then throws: there is no `power` service (wake locks) |
| FOSDEM | load the schedule, open an item | no | "No data available." gone | the download works now; fosdem.org answers 404 for the 2027 schedule, which is not published yet |
| Teyin | open a folder | no | the Download folder | no shared storage (`/storage/emulated/0`, spec D-19) |
| AnDraw | - | no script | - | it draws only over an image picked through the document picker, which the harness does not drive |
| Diary | - | no script | - | starts and draws with the WebView now; a script is not written yet |

Six apps are usable in the final run, eight across the branch's runs.

Notes on the harness:
- **Currency's amount field** lies under the action bar: the app
  targets API 35 (edge to edge) and does not apply the insets, as
  ActionBarOverlayLayout leaves them to it at the pinned tag. The
  script reaches the field with Tab, as a keyboard user would.
- **Typing goes through the active keyboard layout.** The harness turns
  each character into the key that types it on the layout of its own
  thread. The compositor reads the user's current layout, so a desktop
  in use with another layout changes what arrives.
- **WebView2 loader.** A GNU-ABI build links the WebView2 loader
  dynamically, so the harness copies `WebView2Loader.dll` beside
  andruna-app. Without it every host ended with STATUS_DLL_NOT_FOUND
  (0xC0000135).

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
  - It is one service with the wide sweep's (ADR 0125).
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
- **Dialog input.** A window the task window's caption bar does not
  cover gets no caption inset. A floating DecorView took that inset as
  its top margin: it drew 48 px below where it took touches, so taps on
  a dialog's buttons missed. Escape still closed dialogs.
  - The window test taps window_dialog's OK where the view dump places
    it, and fails without this fix.
- **Activity stacks.** `startActivities` for the caller's own activities:
  the top one is launched, and the ones below are created on the way back.
  `FLAG_ACTIVITY_CLEAR_TASK` finishes the caller's others. 2048 needs it.
- **Window states of dead processes.** These are removed now: the states
  are shared by all sessions.

**Left, by owner:**
- **Native crash after a SurfaceView or GL surface is created** (since
  main 18fa831; graphics): ArityCalc, Flowit.
- **Letter keys with the Hebrew layout insert nothing** (input; the key
  character map overlay or the compositor's layout): Editor.
- **A `power` service** (p5-native-libs): Coffee.
- **FOSDEM's update** (p3-usable-currency-fosdem).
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

### Wide sweep: 49 apps (2026-12-02, branch `p3-app-sweep-wide`)

The list grew from 14 to 49 apps. The 35 new ones were pinned from
F-Droid's `index-v1.jar`, because the local network filter blocks
index-v2. Before reading the index, the jar's signature was checked:
- the signing certificate is the repository key, SHA-256 fingerprint
  `43238D51...A9C9CCAB`;
- it signs the digest of `index-v1.json`.

Each entry is the app's suggested build. Rules for picking them:
- no native code and an OSI license;
- a varied set of UI patterns: navigation drawers, tabs and ViewPager,
  RecyclerView lists, preference screens, dialogs and date pickers;
- Compose apps (Simple Counter, Pile) and Material 3 apps;
- launchers, sensors, location, media sessions, widgets, file pickers and
  sharing.

Many popular apps (Fossify, AntennaPod, Tusky, Material Files, K-9 Mail,
NewPipe, Catima) ship native code, if only androidx's own `.so`
files. They are left out under the list's rule.

The run:
- **Settings:** `cargo xtask app-sweep --stage interact --survive 8
  --timeout 90` on x64, on the same PC as the earlier runs.
- **Guest stages:** all from the farm run of this branch after merging
  main 18fa831 (WebView2, audio on WASAPI, arm64 translation): framework
  run 46797216997, art run 46801220934. Only andruna-services.jar was built
  locally (`guest-dev services`).
- **Input:** Windows did not let the harness bring the task windows to
  the front (the desktop was in use), so the interact stage only typed.

| App | Installs | onResume | First frame | Survives input | First failure | Owner |
| --- | --- | --- | --- | --- | --- | --- |
| Editor | yes | yes | yes | yes | | |
| Notally | yes | yes | yes | yes | | |
| ArityCalc | yes | yes | yes | yes | | |
| Flowit | yes | yes | yes | no | SIGSEGV in the host about 1.7 s after start, right after the GLSurfaceView's first redraw (new since main 18fa831; it passed on 2498431) | SurfaceView and child surfaces (ADR 0120) |
| 2048 | yes | yes | yes | yes | | |
| AnDraw | yes | yes | yes | yes | | |
| Pocket Paint | yes | yes | yes | yes | | |
| Activity Launcher | yes | yes | yes | yes | | |
| Coffee | yes | yes | yes | yes | | |
| Diary | yes | yes | yes | yes | | |
| FOSDEM Companion | yes | yes | yes | yes | | |
| Currency | yes | yes | yes | yes | | |
| Giant Stopwatch | yes | yes | yes | yes | | |
| Teyin | yes | yes | yes | yes | | |
| Markor | yes | yes | yes | yes | | |
| Olauncher | yes | no | no | no | `getSystemService("role")` is null (RoleManager) | system server: a `role` service |
| Suntimes | yes | yes | yes | yes | | |
| Notes (PFA) | yes | yes | yes | yes | | |
| Todo List (PFA) | yes | yes | yes | yes | | |
| Loop Habit Tracker | yes | yes | yes | yes | | |
| Clock | yes | yes | yes | yes | | |
| WiFiAnalyzer | yes | no | no | no | `getSystemService("wifi")` is null | connectivity: framework-wifi is not built |
| Gotify | yes | yes | yes | yes | | |
| OpenTracks | yes | yes | yes | yes | | |
| GPS Cockpit | yes | yes | yes | yes | | |
| Noice | yes | yes | yes | yes | | |
| LibreTube | yes | yes | yes | yes | interacts (branch `p3-media-store-libretube`) | - |
| AnyMemo | yes | yes | yes | yes | | |
| PassAndroid | yes | yes | yes | yes | | |
| Transistor | yes | yes | yes | yes | | |
| Tabletop Tools | yes | yes | yes | yes | | |
| Sudoku (PFA) | yes | yes | yes | yes | | |
| Memo Game (PFA) | yes | yes | yes | yes | | |
| Pedometer (PFA) | yes | yes | yes | yes | | |
| Password Generator (PFA) | yes | yes | yes | yes | | |
| Cirrus | yes | yes | yes | yes | | |
| Bubble | yes | yes | yes | yes | | |
| Smart EggTimer | yes | no | no | no | requests updates from the `gps` provider without checking: "provider does not exist" | location (Windows location service) |
| Crossword | yes | yes | yes | yes | | |
| Track Work Time | yes | yes | yes | yes | | |
| AlwaysOn | yes | yes | yes | yes | | |
| Simple Counter (Compose) | yes | yes | yes | yes | | |
| Pile (Compose) | yes | yes | yes | yes | | |
| Lexica | yes | yes | yes | yes | | |
| Activity Diary | yes | yes | yes | yes | | |
| openHAB | yes | no | no | no | `getSystemService("wifi")` is null | connectivity: framework-wifi |
| Metro | yes | yes | yes | yes | interacts (branch `p3-media-store-libretube`) | - |
| Open Camera | yes | no | no | no | `Camera._getNumberOfCameras` native | camera (later phase) |
| Dicer (PFA) | yes | yes | yes | yes | | |

**Result: all 49 apps install. 42 reach onResume and draw a first frame;
41 run 8 s and survive the typed input.**
- New apps: 28 of the 35.
- Earlier apps: 13 of the 14. Diary now runs with WebView2; Flowit
  crashes after its first frame (above).
- Start to first frame (from StartPackage): median 1.7 s, from 1.0 to
  5.1 s. The first app's figure includes the system server's start.
- FOSDEM Companion visibly changed after the typing.
- The harness copied WebView2Loader.dll beside andruna-app for this run (the
  gnullvm andruna-app imports it since the WebView2 merge; without it
  the system server ended with STATUS_DLL_NOT_FOUND at every start);
  main's WebView2 loader fix (c3123db) now loads the DLL on first use and
  stages it, and replaces this branch's copy step.
- The run before the merge of main 18fa831 (branch at c29dd41) had the
  same results except Diary (no WebView) and Flowit (survived).
- Metro's crash is reported as "ended by signal 9". The app's own crash
  handler kills its process after the MediaStore error, so this is not a
  native fault.

#### Fixed on this branch

The first wide run reached 36 first frames and 34 apps surviving input.
Its blockers that took less than a day were fixed (ADR 0125):

| Fix | Apps it unblocked |
| --- | --- |
| `appwidget`: no widget host, `getAppWidgetIds` empty, updates to unbound ids do nothing | Loop Habit Tracker, Todo List, Track Work Time |
| `location`: location off, no providers (Windows location is not connected) | GPS Cockpit (Smart EggTimer now ends with Android's own "provider does not exist") |
| `search`: no searchables | Activity Diary (its search menu) |
| `wallpaper`: not supported for apps, no wallpaper colors | Metro got past Application.onCreate |
| `launcherapps`: the launcher activities from the manifests | Olauncher got past its app list |
| `device_policy`: an unmanaged device | Olauncher got past its lock-screen check |
| `power`, `thermalservice`, `deviceidle`: in use, no battery saver or doze, every app exempt from battery optimizations | openHAB got past Application.onCreate; Suntimes, whose battery optimization check needs `deviceidle` once `power` exists |
| package manager `queryIntentServices`, `resolveService`, `queryIntentActivities` | Transistor (Media3 finds its session service) |
| AndroidKeyStore in every app process (main's keystore merge; seen once the farm framework of this branch was used) | Pile, openHAB |

#### Blockers left, and their owners

| Blocker | Apps | Owner |
| --- | --- | --- |
| SIGSEGV after a GLSurfaceView's first redraw | Flowit | SurfaceView and child surfaces (ADR 0120), regression since main 18fa831 |
| `wifi` service and framework-wifi | WiFiAnalyzer, openHAB | `p5-wifi` (WifiService) |
| `role` service (RoleManager) | Olauncher | system server; the default-app roles need a decision |
| MediaProvider classes (`MediaStore.Audio`) | Metro | fixed: framework.jar, an empty media store, then `media_session` and the platform package (ADR 0128, 0129) |
| Location from Windows | Smart EggTimer | location (Windows location API with its consent prompt) |
| Camera natives | Open Camera | camera (later phase) |
| coil disk cache size 0 at start | LibreTube | fixed: `getCacheQuotaBytes` (64 MiB), then network callbacks (ADR 0129) |

Not exercised in this run:
- The power and thermal services of `p5-power` (ADR 0123), which replace
  this branch's interim ones when it merges.
- Taps and strokes: Windows kept the task windows behind the desktop
  in use. Interaction runs 1 and 2 show that these paths work.
- arm64.
- Survival beyond 8 s.
### Hebrew layout keys and Diary (2026-12-02, branch `p3-hebrew-layout-keys`)

**Editor's "A  "** came from the harness, not from the key path.
- **The key path works.** With the desktop's layout Hebrew, letter keys
  type Hebrew in the app, as on Android with a Hebrew hardware layout.
  The compositor's key character map overlay follows the layout, and
  Editor gets the letters of "שלום" as key presses. `window_interaction`
  already checks this path.
- **How the "A  " happened.** The harness types each character with the
  key that types it on its own layout, which is the desktop's.
  - The Hebrew layout has no keys for lowercase Latin letters, so the
    harness sent those characters as committed text (`WM_CHAR` alone),
    which goes to the app's input connection.
  - Shift+A and space have keys, so they arrived.
- **Editor accepts no committed text.** It has no input connection:
  `andruna_inputd` logs `startInput connection=none`.
  - Its code sets a raw input type through `setRawInputType`, in the
    branch it takes for its "view" mode. The app's dex shows this; the
    value was not read, but the null connection fits `TYPE_NULL`.
  - With that input type, Android gives an IME no connection either,
    and hardware keys still type through its key listener.
- **Other apps.** Notally accepts committed text: its editor's
  `startInput` carries a connection, and committed "xyz" arrived.
- **What changed.** Editor's script now types digits and spaces, which
  have the same keys on every layout ("2026 12 02"). Its save check is
  unchanged.

**Diary** has a script now that runs with the WebView (ADR 0116):
1. Edit opens the entry's text.
2. The script replaces the text with "# 2026" and accepts.
3. The WebView then shows the entry as a heading in place of the help
   page. The before and after pictures show it; 55163 pixels changed.

Diary is usable.

Run: `--stage use`, x64, main at f40e628 plus this branch, farm outputs
(`stage-dev --drop-local`). Editor: usable (7 steps). Diary: usable (11
steps).
### LibreTube and Metro (2026-12-02, branch `p3-media-store-libretube`)

Each blocker of the wide sweep was the first of several; all are fixed
(ADR 0128, ADR 0129):
- **LibreTube.** The disk cache size was not StatFs: the app passes
  `StorageManager.getCacheQuotaBytes` to coil, and the `mount` service
  answered 0 (the unsupported path). It now answers Android's default,
  64 MiB.
  - Then coil's `unregisterNetworkCallback` threw "NetworkCallback was not
    registered", because `requestNetwork` took the unsupported path. Network
    callbacks are now registered, and `onAvailable` comes for the default
    network.
- **Metro.**
  - The wallpaper NullPointerException did not occur on main: it needs
    the `wallpaper` service to be missing, which the wide sweep added.
  - `MediaStore$Audio$Media` was missing: the MediaProvider module's
    classes are now in framework.jar, and the `media` authority is an
    empty media store in the system server.
  - Its music service then needed `media_session`. Sessions now work
    within the app.
  - Its media browser service then asked for the platform package
    `android` with its signature. That lookup failed for every app (the
    legacy parser cannot read framework-res.apk); the package is now
    described with Andruna's platform certificate.

Both reach `interacted`. Transistor (Media3, which creates a session in
its service) still does. `crates/andruna-sysd/tests/platform_services.rs`
checks each answer from an app.

### Usable apps of the wide sweep (2026-12-02, branch `p3-usable-wide`)

Scripts for apps of the wide sweep, and AnDraw through the document
picker. Each one does one task and is checked by the view dump. I also
looked at the before and after pictures myself.

| App | Kind | Task | Usable | Checked by |
| --- | --- | --- | --- | --- |
| AnDraw | image tracing | pick an image and see it | **yes** | the picked picture (a black square and bar) fills the trace view |
| Simple Counter | Compose | create a counter | **yes** | the picture shows the new counter "2026" at 0 (Compose has no views in the dump) |
| Todo List (PFA) | list | add a task | **yes** | "No tasks available" gone, the task in the list |
| Clock | timer | start the stopwatch | **yes** | the button reads Pause; the time runs in the pictures |
| Notes (PFA) | notes | write a text note | **yes** | the note's title and text in the list |
| Markor | notes / files | - | no script yet | its main view runs since the `FileObserver` fix (farm outputs); a changelog dialog and the file list come first, so a script needs more rounds |
| Loop Habit Tracker | habits | add a habit | no | the Add habit action does nothing (no dialog, no error); not diagnosed |
| Track Work Time | time tracking | start tracking | no | the activity relaunches twice at start. The second relaunch does not remove the second storage dialog, which stays on screen until the process ends: the app never calls `remove` for it. Taps then reach the new activity, and the view dump no longer lists the dialog. A first script passed on the dump only; the pictures showed the dialog, so the script was dropped. The leak is not diagnosed (activity relaunch). |
| Password Generator (PFA) | preferences | - | no script | a card opens a second tutorial and a master password setup, which is longer than one task |
| Pile | Compose | - | no script yet | the GC abort ("tried to mark invalid reference") is fixed on `fix-art-gc-invalid-ref`: apps were compiled at install against ART's boot class path alone, so Pile's own copies of framework classes (compatibility stubs) resolved differently in its compiled code than at run time; apps are now compiled against the framework's boot class path. A stress of 96 view dumps while the app works passes |

**Harness changes:**
- **DPI awareness.** The harness is now DPI aware. On a scaled display it
  had the logical client size, so PrintWindow cut every picture to the
  top-left two thirds of the window. Earlier "changed" checks looked only
  at that part.
- **`PickImage`.** Answers the app's document picker as the manager
  does: `WaitDialog`, `DialogShown`, then `FinishPicker` with a picture
  the harness writes.
- **Compose apps.** These have no views in ViewDebug's dump, so their
  scripts tap places taken from their pictures, and the pictures are the
  check.

**Fixed in the product:**
- **`android.os.FileObserver` natives are registered** (inotify). Markor
  ended when its main view started watching its folder.
- **A `statusbar` service without a quick settings panel** (ADR 0130).
  Clock ended when its stopwatch started: its tile service asked for
  listening, and `StatusBarManager` calls the service without a null
  check.

**Run.** `--stage use`, x64, main at 63476dc plus this branch.
- Guest stages: the farm's, run 46818684423 with the FileObserver change
  (`stage-dev --drop-local`).
- andruna-services.jar was built locally.

### Activities over activities, hidden dialogs, Loop and Markor (2026-12-02, branch `p3-relaunch-and-loop`)

**Loop Habit Tracker: Add habit did nothing.** The cause was the task
window's input, not the app.
- Its intro activity opened over the main activity and took the task
  window's main InputChannel. The compositor kept one main channel and
  replaced the previous one.
- When the intro finished, input still went to the intro's closed
  channel, so the main activity got no touches or keys.
- **Fix in the compositor.** It keeps the earlier main channels. When the
  current one's app end closes (the activity's window is gone), the latest
  earlier channel that is still open takes input again, with the window's
  focus.
- **Fix in the window service.** It releases its copy of each channel
  after handing it to the app, so the close is seen.
- Two other shapes were tried and dropped:
  - giving later activities channels of their own as further windows
    broke typing in dialogs over them;
  - keeping only one main surface owner broke Todo List and Notes.

**Markor: taps went nowhere after its changelog.** The changelog dialog was
hidden (its relayout made it invisible), but its channel stayed placed and
touch-modal, so it took every touch.
- **Fix.** A hidden further window's channel is unplaced
  (`child-input-hide`, compositor `unplace_child_input`), as Android's
  dispatcher skips windows that are not visible. It is placed again when
  shown.
- **The view dump.** It now lists only shown further windows, in z order,
  so "topmost" matches the screen.

**Markor: its new-file dialog ended the app.** `KeyguardManager` was null
because there was no `trust` service.
- **Fix: a `trust` service without an Android lock screen (ADR 0137).**
  `isDeviceSecure` and `isDeviceLocked` are false, and listeners are
  accepted.

**Track Work Time: not usable, partly diagnosed.** The window service
removes windows correctly: the trace of window adds and removes showed
each removal arriving.
- The app recreates its activity at start (a local relaunch) and shows its
  storage dialog again.
- The second dialog draws, but its view dump holds only an empty
  decoration (the dump completes), and taps on its buttons do nothing.
  Twice in five runs the tap did dismiss it.
- A script passed on the dump while the pictures showed the dialog, so it
  was dropped.
- Next step: look at the second dialog's view tree after the relaunch,
  whose content view may be the first dialog's.

**Harness:**
- `ExpectGone` trusts only a complete dump, one that has the activity's
  window and no window still writing. The window service now waits for
  ViewDebug's `DONE.` and marks a window it did not get as
  `#incomplete`.
- Currency's check no longer uses a fixed rate: the app now downloads the
  day's rates. The check is the amount, and the list changing in the
  pictures.

**Run.** `--stage use`, x64, main at caeff8a plus this branch, farm
outputs, andruna-services.jar built locally. Usable:
- Editor, Notally, 2048, AnDraw, Pocket Paint, Activity Launcher, Diary;
- Currency, Giant Stopwatch, Simple Counter, Todo List, Clock, Notes;
- **Markor** (a file created, typed and saved, then listed);
- **Loop Habit Tracker** (a habit created and listed).

Clock and Loop were also checked in their pictures. `window_activity`
passes.

### Alpha use run (2026-12-02, main at 87da1e8, branch `p3-alpha-sweep`)

The use stage on every app with a script (20), x64, with the farm's
guest stages (`stage-dev --drop-local`) and andruna-services.jar built
locally. 17 are usable:

| App | Usable | Notes |
| --- | --- | --- |
| Editor, Notally, ArityCalc, 2048, AnDraw, Pocket Paint, Activity Launcher, Diary, Currency, Giant Stopwatch, Markor, Notes, Todo List, Loop Habit Tracker, Clock, Simple Counter | yes | as in the sections above |
| Coffee | yes | the `power` service from main: the toggle turns it on, and the app keeps running |
| Flowit | no (takes input) | it draws with GL since the ANGLE context fix and responds to taps. The tap opens its "How to play" page; the first level was not reached |
| FOSDEM | no | the schedule update does not start |
| Teyin | no | no shared storage |

**Script changes in this run.**
- **Notally** types digits and spaces. With the desktop's Hebrew layout,
  the harness sends Latin letters as committed text, and these arrived
  out of order with the keys before them ("A ndrunanote"): key events go
  through the window's channel, committed text through the input
  connection.
- **Loop** waits up to 15 s for the new habit in the list. Its "Habit
  created" message came at once, and the list took longer than 5 s once.

**Track Work Time.** The hypothesis was that the second dialog's content
belonged to the first, with a stale DecorView kept by the relaunch. It is
not supported.
- The app's own log shows ViewDebug's dump of the second dialog timing
  out (`TimeoutException` in `dumpViewHierarchy`): the dump runs on the
  view's UI thread, and that thread does not answer.
- The app's main thread is busy or blocked after the local relaunch. This
  explains the partial dump and the taps that do nothing. The windows are
  removed correctly.
- Next step: a stack of the app's main thread after the relaunch. That
  needs an ART thread dump, which the sweep cannot take yet.

The 49-app interact sweep was not rerun for the alpha (not blocking). Its
numbers above are from the wide sweep.

### Processes

servicemanager and andruna_inputd (andruna-elf processes) were plain
children of sysd and outlived it: after a kill (the sweep ends its sysd
that way), after an exit and after an idle shutdown. Nine were left from
these runs. sysd now puts them in a kill-on-close job (`Binder::contain`,
test `contained_children_end_with_the_broker`), as it already did for app
hosts and the system server; the sweep itself also runs in a kill-on-close
job, so nothing it starts outlives it.
### Fixed locale for the scripts (2026-12-06, branch `qa/after-alpha2`)

Since ADR 0139's amendment the apps open in the PC's languages. On a PC
whose first language is Hebrew, seven scripts failed (ArityCalc, Activity
Launcher, Markor, Notes, Loop, Clock, Simple Counter): they look for the
apps' English text, and Simple Counter's places are fractions of a
left-to-right window.

- sysd takes `ANDRUNA_TEST_LOCALES` (comma-separated tags) in place of
  Windows' languages, only with a `--root` data root (development and
  tests; the product ignores it), and logs `locales_fixed`. The list goes
  through the same path as Windows' (`ro.andruna.locales`,
  `persist.sys.locale`, the system server's default locale list), so the
  apps run as on a phone set to that language.
- `cargo xtask app-sweep --locale <tags>|system` sets it. Without
  `--locale`, `--stage use` runs in `en-US`; the other stages follow the
  PC's languages. The sweep stops when sysd did not log `locales_fixed`,
  and results.md names the locales.

Run: `--stage use --survive 6 --timeout 120`, x64, the seven apps, farm
outputs (stage-dev), PC languages Hebrew then English. With the default
(`en-US`): 7 of 7 used. With `--locale system` (control, run stopped
after four apps): ArityCalc, Activity Launcher and Markor failed at the
first check of English text or of its result ("5", "Activity Launcher",
"Storage permission"); Notes failed on a system
server that did not answer, which says nothing about the locale.

## Not done / next

- arm64: the harness takes `--arch arm64` and the list has no native code,
  but neither a local nor a CI arm64 run was made (the workflow runs x64).
- Six apps are usable end to end in the final run (stage `use`), eight
  across the branch's runs; the others are listed with what stops them
  above.
- The spec asks for 60 s without a crash in the nightly sweep; the
  workflow uses the default 10 s until apps run that long.
- Hebrew text input, file pickers and networking are covered by the
  choice of apps, not yet exercised: that needs the interact stage.
- Results are not published anywhere but the CI artifact and job summary.
