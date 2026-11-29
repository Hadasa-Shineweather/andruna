# Phase 4: the runtime in the installer, end to end

Owner: `installer/`, `tests/e2e/`. Decision: [ADR 0043](../../decisions/0043-runtime-in-the-installer-and-boot-image-at-install.md)
(proposed). Uses ADR 0017 (installer), 0027 (Installed apps entries), 0029
(ANGLE), 0034 (shortcuts), 0036 (`andrunaRuntime`).

## Goals and status

| Goal | Status |
| --- | --- |
| Installer carries `andruna-app.exe` (signed) and the guest ART root per architecture | Done: `art\` with `lib64`, `bin`, `javalib` (core-oj, core-libart, core-icu4j, Bouncy Castle, Conscrypt), `icu`, `tzdata`; DWARF stripped, `.symtab` kept |
| ANGLE and the guest GLES stubs in the installer | Done: `angle\libEGL.dll`, `angle\libGLESv2.dll` (signed with the rest) and `gles\` (`libEGL.so`, `libGLESv1_CM.so`, `libGLESv2.so`, `libGLESv3.so`, `libandruna_window.so`; ELF, not Authenticode-signed) as ADR 0048 lays out |
| Boot image at install or first run (decided, measured) | At install, on the user's PC, by `andruna-sysd --prepare-runtime`; sysd repeats a missing one in the background at start (ADR 0043) |
| `andrunaRuntime` ACE on the runtime files | Set by the same step on the install folder (inheritable); checked on the boot image |
| Build pipeline collects or builds the ART root, honest failure | `installer/build.ps1`: given folders, `ANDRUNA_ART_ROOT_<ARCH>` / `ANDRUNA_ANGLE_DIR_<ARCH>` / `ANDRUNA_GLES_DIR_<ARCH>`, or `out\...`; `-BuildRuntime` builds a missing one; checks completeness and ELF/PE machine; fails with the command to run |
| Installer size recorded | Below |
| E2E test, scripted and repeatable | `tests/e2e/run.ps1`: every step passes on x64 (below) |
| CI builds the installer with the runtime for both architectures | `.github/workflows/installer.yml`: ART roots (arm64 cross-built), ANGLE, GLES stubs, unsigned installer as an artifact; green on run 46090425548 (168.5 MiB, before the GLES stubs) and run 46190395413 (with them); since 2026-11-29 every guest input comes from the guest farm (art, angle, gles, input stages) |
| The system root sysd needs (servicemanager, libbinder, andruna_inputd) in the installer | Done ([ADR 0067](../../decisions/0067-system-root-in-the-installer.md)): `andruna-elf.exe` and `system\` (`bin\servicemanager`, `bin\andruna_inputd`, the `DT_NEEDED` closure of their libraries in `lib64`, the key maps in `usr`), stripped, DWARF in the symbol archive; the e2e test checks that the installed sysd runs both |

## Inputs of the local build

- x64 ART root: collected from the Conscrypt and tzdata track's build
  (`out\guest\x64\art-root` of that worktree), whose `aosp/`, `patches/`,
  `spikes/s1/java/` and `aosp/aosp.lock` are identical to main at the time
  of the build; a fresh build here was stopped by memory pressure on this
  PC. Before that merge, the boot class path jars built here from main
  were bit-identical to the collected ones.
- ANGLE x64 and arm64: the GLES track's build (`out\angle\<arch>\bin`),
  same glue as main.
- GLES guest stubs x64 and arm64: built here with
  `crates/andruna-gles/tools/build_guest.py` (Khronos headers from the
  GLES track's ANGLE checkout).
- arm64 ART root: the `art-root-arm64` artifact of the Installer CI
  workflow (cross-built on x64 from this branch). The x64 ART root CI
  built from scratch in the same run is 344.5 MiB as built and 72.8 MiB
  staged, the same as the collected one.

## Sizes (2026-11-28)

| | Size |
| --- | ---: |
| ART root as built (x64, Conscrypt and tzdata, no boot image) | 344.7 MiB |
| ART root staged (debug sections stripped) | 72.8 MiB |
| ART root as built / staged (arm64) | 367.5 MiB / 74.8 MiB |
| Staged folder (manager self-contained, sysd, launcher, andruna-app, art, angle, gles) | x64 294.4 MiB, arm64 307.9 MiB |
| **Final installer, x64 and arm64, signed** (2026-11-28) | **176.4 MiB** |
| Installer, x64 only | 98.8 MiB |
| Installed (x64, with the boot image) | 328.2 MiB |
| Boot image written at install (x64, 15 files) | 45.4 MiB |
| Installer before this work (x64 and arm64, no runtime) | 113.0 MiB |

With the system root and andruna-elf (ADR 0067; 2026-11-29, ANGLE with
line tables, built from the guest farm's stages):

| | Size |
| --- | ---: |
| System root staged (`system\`, 19 files) | x64 6.0 MiB, arm64 6.3 MiB |
| Staged folder | x64 311.1 MiB, arm64 329.0 MiB |
| **Final installer, x64 and arm64, signed** | **184.4 MiB** |
| Installed (x64, with the boot image) | 356.5 MiB |

The final installer is `C:\dev\andruna\out\installer\Andruna-0.1.0-setup-arm64-x64.exe`,
its symbol archives are in `C:\dev\andruna\out\symbols`.

## Times (x64, Intel Core Ultra 7 258V, Windows 11 Pro 10.0.26300)

| | Time |
| --- | ---: |
| dex2oat of the boot image at install (sysd log, 7 runs) | 1.5 s, 2.3 s, 2.7 s, 2.5 s, 8.1 s, 3.0 s, 2.5 s |
| Silent install, whole (7 runs; the last four with the two-architecture installer) | 8.4 s, 65.0 s, 14.3 s, 15.6 s, 51.9 s, 38.2 s, 25.9 s |
| `andrunaRuntime` grant on the install folder | 4 ms |
| Install of e2e.apk (dex2oat included) | 0.4 to 0.6 s |
| Install of the fixture APK | 0.8 to 1.7 s |
| Install of Binary Eye 1.76.1 (7.2 MiB, 12.6 MiB odex) | 1.2 to 1.3 s |
| `org.andruna.e2e.Main` from the installed package, process start to exit | 0.25 to 0.4 s |
| The same program started by sysd in its AppContainer, StartPackage to the host's exit in the log | 0.7 s |
| Silent uninstall of Andruna | 4.1 to 13.6 s |

The 65 s, 52 s and 38 s installs (the last with an 8.1 s boot image, the PC busy
with other builds) and a 55 s package install are the
slow directory operations seen before in `docs/plan/phase2/pkg.md`
(newly written files and renames, most likely scanned by the antivirus);
the other runs took seconds.

## What works end to end (x64, this PC)

`tests/e2e/run.ps1`, last run 2026-11-29 with the final two-architecture
installer (branch head 167b7f4, install folder under `scratch\`), all 38
steps pass:

1. The signed installer installs silently into a separate folder; the
   runtime files are there, with `andruna-elf.exe` and `system\` (only
   servicemanager and andruna_inputd in `bin`); the boot image is written
   at install (dex2oat 3.4 s); the install folder has the inheritable
   `andrunaRuntime` read-and-execute ACE and the boot image, andruna-elf
   and the system root's files inherit it; every `.exe` and `.dll` is
   signed (ours, 10, with the project certificate and a timestamp);
   Andruna's Installed apps entry and Start menu shortcut point at the
   test folder.
2. The installed sysd starts and answers over its pipe, and starts
   servicemanager and andruna_inputd from the installed system root: both
   run as `andruna-elf.exe` children of that sysd, andruna_inputd ready in
   423 ms (`servicemanager_started`, `inputd_started` in its log).
3. Three real packages install through sysd with dex2oat (`compiled`): the
   test's own `e2e.apk`, the package manager's aapt2/d8/apksigner fixture,
   and Binary Eye from F-Droid (pinned SHA-256). Each gets its Start menu
   shortcut (Hebrew label where the package has one) and Installed apps
   entry; `oat\x86_64\base.odex` and `.vdex` exist.
4. Java code from an installed package runs: the installed `andruna-app`
   runs `org.andruna.e2e.Main` from `%LOCALAPPDATA%\Andruna\app\org.andruna.e2e\base.apk`
   with the JIT and as AOT code (`fib(27)=196418`, exit 0).
5. StartPackage reaches sysd's real app host: a main-class program
   (sysd's record store, `org.andruna.e2e.Main` from `e2e.apk`) starts as
   `andruna-app` in its own AppContainer, prints through sysd's log
   (`andruna-e2e: fib(27)=196418 ... args: from sysd`) and exits 0. The
   installed APK itself is refused with sysd's honest reason ("the
   framework entry is not available: framework.jar is not part of this
   runtime"); `andruna-launch` exits 3. That changes when the framework
   is in the runtime.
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
- An APK's activity: refused until the framework is in the runtime (step
  5); no window, no GL in this test (ANGLE and the stubs are installed but
  not exercised).
- Debug symbols are not shipped; every build writes a symbol archive
  instead (ADR 0063, docs/plan/phase4/symbols.md).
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
foreach ($a in 'x64', 'arm64') { cargo xtask fetch-guest --stage art --stage angle --stage gles --stage input --arch $a }
powershell -ExecutionPolicy Bypass -File installer\build.ps1   # x64 and arm64; -Arch x64 for one
dotnet build ui\src\Andruna.Manager -r win-x64      # only for screenshots on a locked session
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Thumbprint $env:ANDRUNA_SIGN_THUMBPRINT `
    -ManagerSnapshotExe ui\src\Andruna.Manager\bin\x64\Debug\net10.0-windows10.0.26100.0\win-x64\Andruna.Manager.exe
```

Results: `out\e2e\results.md` and `results.json`; screenshots in
`out\e2e\screenshots` unless `-ScreenshotDir` is given.
