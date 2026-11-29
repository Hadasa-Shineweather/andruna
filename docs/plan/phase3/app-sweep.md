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
| Stopwatch | `com.github.muellerma.stopwatch` | 1.7 | Apache-2.0 | 24/33 | timer, frame pacing, notifications |
| Teyin | `com.rama.teyin` | 2026.8 | GPL-3.0-or-later | 21/37 | file manager, lists, all-files access |

Notes: Currency carries F-Droid's NonFreeNet anti-feature (the rates come
from the European Central Bank); the app itself is GPL. F-Droid's index
lists READ_EXTERNAL_STORAGE for ArityCalc, implied by WRITE_EXTERNAL_STORAGE;
the APK does not declare it, and the list follows the APK (the harness
found the difference on its first run). Every other entry matches what sysd
reads from the APK.

## The harness

```
cargo xtask app-sweep [--app <package>]... [--stage install|start|resume|window|interact]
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
   | interacted | not implemented: reported "not reached, the harness has no input scripts yet" |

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

## Not done / next

- arm64: the harness takes `--arch arm64` and the list has no native code,
  but neither a local nor a CI arm64 run was made (the workflow runs x64).
- Stages resume, window and interact are implemented as observation only;
  they report "not reached" today. Input scripts (the `interacted` step,
  the spec's "input reaches the app") are not written.
- The spec asks for 60 s without a crash in the nightly sweep; the
  workflow uses the default 10 s until apps run that long.
- Hebrew text input, file pickers and networking are covered by the
  choice of apps, not yet exercised: that needs the interact stage.
- Results are not published anywhere but the CI artifact and job summary.
