# Phase 4: the runtime in the installer, end to end

Owner: `installer/`, `tests/e2e/`. Decision: [ADR 0043](../../decisions/0043-runtime-in-the-installer-and-boot-image-at-install.md)
(proposed). Uses ADR 0017 (installer), 0027 (Installed apps entries), 0029
(ANGLE), 0034 (shortcuts), 0036 (`andrunaRuntime`).

## Goals and status

| Goal | Status |
| --- | --- |
| Installer carries `andruna-app.exe` (signed) and the guest ART root per architecture | Done: `art\` with `lib64`, `bin`, `javalib` (core-oj, core-libart, core-icu4j, Bouncy Castle, Conscrypt), `icu`, `tzdata`; DWARF stripped, `.symtab` kept |
| ANGLE in the installer | Done: `angle\libEGL.dll`, `angle\libGLESv2.dll`, signed with the rest |
| Boot image at install or first run (decided, measured) | At install, on the user's PC, by `andruna-sysd --prepare-runtime`; sysd repeats a missing one in the background at start (ADR 0043) |
| `andrunaRuntime` ACE on the runtime files | Set by the same step on the install folder (inheritable); checked on the boot image |
| Build pipeline collects or builds the ART root, honest failure | `installer/build.ps1`: given folders, `ANDRUNA_ART_ROOT_<ARCH>` / `ANDRUNA_ANGLE_DIR_<ARCH>`, or `out\...`; `-BuildRuntime` builds a missing one; checks completeness and ELF/PE machine; fails with the command to run |
| Installer size recorded | Below |
| E2E test, scripted and repeatable | `tests/e2e/run.ps1`: every step passes on x64 (below) |
| CI builds the installer with the runtime for both architectures | `.github/workflows/installer.yml`: ART roots (arm64 cross-built), ANGLE, unsigned installer as an artifact |

## Inputs of the local build

- x64 ART root: collected from the Conscrypt and tzdata track's build
  (`out\guest\x64\art-root` of that worktree), whose `aosp/`, `patches/`,
  `spikes/s1/java/` and `aosp/aosp.lock` are identical to main at the time
  of the build; a fresh build here was stopped by memory pressure on this
  PC. Before that merge, the boot class path jars built here from main
  were bit-identical to the collected ones.
- ANGLE x64 and arm64: the GLES track's build (`out\angle\<arch>\bin`),
  same glue as main.
- arm64 ART root: the `art-root-arm64` artifact of the Installer CI
  workflow (cross-built on x64 from this branch).

## Sizes (x64 installer, 2026-11-28)

| | Size |
| --- | ---: |
| ART root as built (x64, Conscrypt and tzdata, no boot image) | 344.7 MiB |
| ART root staged (debug sections stripped) | 72.8 MiB |
| Staged x64 folder (manager self-contained, sysd, launcher, andruna-app, art, angle) | 275.7 MiB |
| Installer, x64 only | 98.8 MiB |
| Installed (x64, with the boot image) | 321.2 MiB |
| Boot image written at install (x64, 15 files) | 45.4 MiB |
| Installer before this work (x64 and arm64, no runtime) | 113.0 MiB |

The two-architecture installer is recorded under "Final installer".

## Times (x64, Intel Core Ultra 7 258V, Windows 11 Pro 10.0.26300)

| | Time |
| --- | ---: |
| dex2oat of the boot image at install (sysd log, 3 runs) | 1.5 s, 2.3 s, 2.7 s |
| Silent install, whole (3 runs) | 8.4 s, 65.0 s, 14.3 s |
| `andrunaRuntime` grant on the install folder | 4 ms |
| Install of e2e.apk (dex2oat included) | 0.4 to 0.6 s |
| Install of the fixture APK | 0.8 to 1.7 s |
| Install of Binary Eye 1.76.1 (7.2 MiB, 12.6 MiB odex) | 1.2 to 1.3 s |
| `org.andruna.e2e.Main` from the installed package, process start to exit | 0.25 to 0.3 s |
| Silent uninstall of Andruna | 4.1 to 13.6 s |

The 65 s install and a 55 s package install in the same run are the
slow directory operations seen before in `docs/plan/phase2/pkg.md`
(newly written files and renames, most likely scanned by the antivirus);
the other runs took seconds.

## What works end to end (x64, this PC)

`tests/e2e/run.ps1`, last run 2026-11-28, all 41 steps pass:

1. The signed installer installs silently into a separate folder; the
   runtime files are there; the boot image is written at install; the
   install folder has the inheritable `andrunaRuntime` read-and-execute
   ACE and the boot image inherits it; every `.exe` and `.dll` is signed
   (ours with the project certificate and a timestamp); Andruna's
   Installed apps entry and Start menu shortcut point at the test folder.
2. The installed sysd starts and answers over its pipe.
3. Three real packages install through sysd with dex2oat (`compiled`): the
   test's own `e2e.apk`, the package manager's aapt2/d8/apksigner fixture,
   and Binary Eye from F-Droid (pinned SHA-256). Each gets its Start menu
   shortcut (Hebrew label where the package has one) and Installed apps
   entry; `oat\x86_64\base.odex` and `.vdex` exist.
4. Java code from an installed package runs: the installed `andruna-app`
   runs `org.andruna.e2e.Main` from `%LOCALAPPDATA%\Andruna\app\org.andruna.e2e\base.apk`
   with the JIT and as AOT code (`fib(27)=196418`, exit 0).
5. `andruna-launch org.andruna.e2e` succeeds (StartPackage): on main the
   host is still the placeholder (`andruna-sysd --host`), so no app code
   runs in it; real app processes come with the app lifecycle work.
6. The manager shows the installed apps: screenshots of the library and
   the app page in English and Hebrew (rendered by a Debug build of the
   manager against the installed sysd and the real data, since the
   session was locked and `PrintWindow` gives a blank WinUI window there).
7. Uninstalling each package through sysd removes its files, data,
   shortcut and entry. A package left installed is cleaned up by the
   Andruna uninstaller: its shortcut and entry go with Andruna (the files
   stay, as a silent uninstall keeps app data).
8. Andruna's silent uninstall removes the install folder, its entry, its
   shortcut, the file types and the notification registration; no process
   is left.
9. The user's profile (Installed apps entries, file types, notification
   registrations, Start menu, `%LOCALAPPDATA%\Andruna`, AppContainer
   profiles) matches the snapshot taken before the test.

## Found and fixed on the way

- The uninstaller left the manager's notification registration:
  `Andruna.Manager.exe --unregister` (Windows App SDK `UnregisterAll`)
  leaves the `AppUserModelId` keys and the COM activator class. The
  uninstaller now removes them (`installer/uninstall-cleanup.ps1`).
- The uninstaller left the Start menu shortcuts and Installed apps entries
  of Android apps, which pointed at the removed `andruna-launch.exe`
  (the ADR 0027 follow-up). Now removed with Andruna.
- sysd started `andruna-app --compile` as a console program from a process
  without a console, so a console window flashed at every install; it now
  passes `CREATE_NO_WINDOW` (andruna-pkg `compile.rs`, and the boot image
  step).
- The installer's process stop list now includes `andruna-app`.

## Not done / not verified

- arm64: the installer carries the arm64 runtime (built in CI), but the
  end-to-end test ran only on this x64 PC; the arm64 boot image at install
  is not measured.
- A real app process: StartPackage reaches the placeholder host; the
  framework, `app_process` and the window come with the app lifecycle and
  framework tracks. The e2e step will check `andruna-app` once sysd starts
  it.
- AppContainer: the packages' profiles and directory security are created
  at install and the runtime grant is checked, but no app code ran inside
  a container in this test (S7 and `crates/andruna-sysd/tests/appcontainer.rs`
  cover that path).
- Debug symbols are not shipped; a symbol archive per release is a
  follow-up (ADR 0043).
- The installer UI (non-silent) was not driven by the test; the
  "Preparing the Android runtime" text is shown in its status line.
- The manager's own window could not be captured from the installed
  Release build on the locked session; the screenshots come from the
  Debug build's renderer against the same sysd and data.
- Reinstalling Andruna over kept app data does not recreate the apps'
  shortcuts and entries (sysd could do so at start).

## Reproduce

```powershell
$env:ANDRUNA_SIGN_THUMBPRINT = '<thumbprint>'
powershell -ExecutionPolicy Bypass -File installer\build.ps1 -Arch x64
dotnet build ui\src\Andruna.Manager -r win-x64      # only for screenshots on a locked session
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 `
    -ManagerSnapshotExe ui\src\Andruna.Manager\bin\x64\Debug\net10.0-windows10.0.26100.0\win-x64\Andruna.Manager.exe
```

Results: `out\e2e\results.md` and `results.json`; screenshots in
`out\e2e\screenshots` unless `-ScreenshotDir` is given.
