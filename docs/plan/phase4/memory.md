# Phase 4: memory of the running product (minimum RAM)

Answers the preview checklist's open question 3 (system requirements:
minimum RAM) with a measurement on the real product path, as far as it
runs on main. Date: 2026-12-01, main at `7327c0c`.

## What was measured

The headless activity test (`cargo test -p andruna-sysd --test headless
test_apk_activity_reaches_on_resume`, [headless-activity.md](../phase2/headless-activity.md)):
sysd's Binder, servicemanager and andruna_inputd as sysd starts them, the
package store, the supervisor, the system server started by
`StartPackage` in its AppContainer, and the test APK's host process in its
own AppContainer. The activity reaches `onResume` and finishes (it has no
window, `Theme.NoDisplay`); its process stays.

With `ANDRUNA_MEMORY_HOLD_SECS=30` the test stays 30 s at each point and
writes the point's name to the file in `ANDRUNA_MEMORY_MARK`:

- `idle`: sysd, servicemanager and andruna_inputd running, the APK
  installed, nothing started;
- `app`: right after `activity_resumed`; the system server and the app
  process running;
- `server`: the app process stopped, the system server still running.

A PowerShell sampler outside the test read, for every process whose
executable lies in the checkout, the private working set
(`Win32_PerfRawData_PerfProc_Process.WorkingSetPrivate`), the working set
and the private bytes, which are the process's commit charge
(`PrivateBytes`), about every 4 to 5 s (one tick of the sampler).

Setup: Core Ultra 7 258V, 32 GB, Windows 11 Pro build 26300, loaded (other
agents building, 3 to 4 GB of RAM available during the runs). Guest stages
from the farm for main (`cargo xtask fetch-guest --stage art --stage
binder --stage input --stage hwui --stage gles --stage framework-java
--stage framework --arch x64`, runs 46710120955 and 46710121175), boot
images compiled with `andruna-app --compile-boot` (with and without
`--framework`), `andruna-services.jar` from `java/services/build.py`,
release andruna-app and andruna-elf, debug sysd test binary. x64 only.

sysd here is the test binary (debug, with the test harness), not
`andruna-sysd.exe`; it runs the same library code. The compositor has no
window to drive, so its memory is not in it.

## Numbers

Two runs; values in MiB. "Start" is the first sample after the process
appeared, "settled" the last sample of the 30 s hold.

| Process | Private working set | Working set | Commit (private bytes) |
| --- | ---: | ---: | ---: |
| sysd (test binary), idle | 24.0 / 24.6 | 64 | 42.0 / 42.7 |
| servicemanager | 8.8 / 8.9 | 15 | 23.1 / 23.2 |
| andruna_inputd | 9.7 / 9.8 | 16 | 27.3 / 27.6 |
| System server, start | 164.9 / 165.1 | 206 | 445.5 / 445.7 |
| System server, settled (with the app, and after the app stopped) | 170.3 / 170.6 | 216 | 450.5 / 451.8 |
| App process, start | 135.2 / 157.0 | 160 / 183 | 402.6 / 432.0 |
| App process, settled 30 s after `onResume` | 173.0 / 173.1 | 225 | 451.5 / 451.6 |
| sysd (test binary) with the system server and the app | 24.9 / 25.0 | 65 | 42.8 / 43.2 |

Totals:

| State | Private working set | Commit |
| --- | ---: | ---: |
| Idle (sysd, servicemanager, andruna_inputd) | about 43 MiB | about 93 MiB |
| One app running (adds the system server and the app) | about 387 MiB | about 997 MiB |
| Each further app (its own process; the system server is shared) | about 173 MiB, estimated (two apps at once were not run) | about 452 MiB, estimated |

The shared part of the working sets (boot image views, the framework's
files, libraries) is 40 to 55 MiB per framework process and is charged
once to the file cache when several processes map it.

The values were flat over the 30 s holds (the settled value is within
0.1 MiB of every sample after the first). Start times in these runs were
slower than without the sampler (start to `onResume` 4.5 and 6.0 s cold,
1.9 and 3.4 s warm, against 1.7 s and 0.73 s in a run without it), since
the sampler's WMI queries load the machine.

Compared with phase 2's Hello World app process ([app-lifecycle.md](../phase2/app-lifecycle.md)
"Numbers": 79.0 MiB private working set, 1076.8 MiB commit), an app with
the framework has about twice the private working set but less than half
the commit.

## What this does not cover

- **Apps with a window.** The test activity draws nothing. An app with a
  window adds HWUI, its render thread, ANGLE and its Direct3D 11 device,
  graphics buffers shared with the compositor, the compositor's own
  window in sysd and a larger Java heap. Activities with a window are not
  on main (branch `p3-window-surfaces-rebuilt`); measure again when they
  are, with the app sweep's apps.
- `andruna-sysd.exe` itself (release), the manager app (.NET and Windows
  App SDK) and `andruna-launch`.
- ARM64.
- Memory pressure: no run with little free RAM; how ART's heap and the
  system server behave when Windows trims working sets is not measured.

## Proposal for the user docs

- **Minimum 8 GB of RAM.** Windows 11 itself asks for 4 GB and uses
  several GB on a typical PC. Andruna with one app that draws nothing
  needs about 0.4 GB of private memory and 1 GB of commit; an app with a
  window will need more (not measured). 8 GB leaves room for a few apps
  next to a browser.
- **Recommended 16 GB** for several apps at once next to other programs.

Both are proposals from a measurement with one app and no window, not
tested minimums; the requirements page says so.

## Reproducing

```
set ANDRUNA_APP_EXE=%CD%\target\release\andruna-app.exe
set ANDRUNA_REQUIRE_GUEST=1
set ANDRUNA_REQUIRE_FRAMEWORK=1
set ANDRUNA_MEMORY_HOLD_SECS=30
set ANDRUNA_MEMORY_MARK=%CD%\scratch\memory\mark
cargo test -p andruna-sysd --test headless test_apk_activity_reaches_on_resume -- --nocapture
```

with the setup of [headless-activity.md](../phase2/headless-activity.md)
"Running the end-to-end test", and, at the same time, a sampler that reads
the mark file and the processes whose executable is in the checkout
(`Win32_Process`, `Win32_PerfRawData_PerfProc_Process`). The sampler is
not checked in; the mark file is its only interface with the test. The
sampler's tick is a few seconds, so the first tick after a point can still
show the previous point's processes or the next ones; the table uses the
samples that belong to each point.
