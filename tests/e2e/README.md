# tests/e2e

The end-to-end test of the product path on a real PC: the signed installer
with the runtime, sysd, the package manager, Java code from an installed
package, the manager, uninstall. Results are recorded in
[docs/plan/phase4/e2e.md](../../docs/plan/phase4/e2e.md).

| File | Contents |
| --- | --- |
| `run.ps1` | The test (Windows PowerShell 5.1, as the user, no administrator rights) |
| `SysdPipe.psm1` | A minimal client of sysd's pipe protocol (crates/andruna-ipc/README.md) |
| `fixture/` | `e2e.apk`, the test's own package (launcher activity, English and Hebrew label, adaptive icon, `org.andruna.e2e.Main` with a `main` method), its sources and `build.py` (Android SDK) |

## Run

```powershell
powershell -ExecutionPolicy Bypass -File installer\build.ps1 -Arch x64
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Thumbprint <signing thumbprint>
```

Options: `-Installer <exe>` (default: the newest in `out\installer`),
`-InstallDir <dir>` (default `scratch\e2e\Programs\Andruna` in the repository;
nothing is created outside the repository except what the product itself
writes into the user's profile, which is restored),
`-OutDir` (default `out\e2e`), `-ScreenshotDir`, `-ManagerSnapshotExe`
(a Debug build of the manager, for screenshots on a locked session),
`-SkipNetwork` (no Binary Eye download), `-StopRunning`,
`-Unsigned` (the unsigned CI build: the signature step is recorded as
skipped, with the count of unsigned and vendor-signed binaries),
`-ScreenshotsOptional` (a screenshot that cannot be taken, for example a
blank capture without a composed desktop, is recorded as skipped with the
reason instead of failing).

## CI

`.github/workflows/installer.yml` runs the test after it builds the
unsigned two-architecture installer, on every push to main, in the job
`end-to-end` on `windows-latest` (x64) and `windows-11-arm` (arm64):

```powershell
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Unsigned -ScreenshotsOptional `
    -InstallDir $env:RUNNER_TEMP\andruna-e2e\Programs\Andruna -OutDir out\e2e
```

The install folder is in the runner's temp folder, outside the checkout.
Skipped steps are marked `skipped` in `results.md`; the artifact
`e2e-<arch>` holds the results, sysd's log of the run and the screenshots
that were taken.

## What it touches

The installer and sysd in product mode write into the user's profile: the
"Installed apps" entry of Andruna (one fixed key), the Start menu, the
package file types, the notification registration and
`%LOCALAPPDATA%\Andruna` (the product has no separate data root). The test
installs into its own folder, never over the user's install, and:

1. snapshots and backs up all of these first (`out\e2e\backup`);
2. refuses to start while a product sysd or manager of this user runs
   (`-StopRunning` ends them);
3. in a `finally` block, uninstalls, removes what points into the test
   folder, restores the backup and compares the profile with the snapshot
   (the last steps of the results).

Installed packages get AppContainer profiles; the test uninstalls the
packages through sysd, which deletes them, and deletes the profile of the
one it leaves for the Andruna uninstaller (a silent uninstall keeps app
data) before it restores the data root. The snapshot includes the
profiles.

## Steps and checks

Install (silent, timed); the runtime files, including `andruna-elf.exe`
and the system root (`system\bin` holds only servicemanager and
andruna_inputd); the boot image written at
install and dex2oat's time from sysd's log; the `andrunaRuntime` ACE on the
install folder and its inheritance by the boot image, andruna-elf and the
system root's files; Authenticode
signatures (signer thumbprint and timestamp of our binaries, every binary
signed); Andruna's own Installed apps entry and shortcut; sysd start and
ping over the pipe; servicemanager and andruna_inputd started by the
installed sysd (`servicemanager_started` and `inputd_started` in its log,
both running as `andruna-elf.exe` children of that sysd); inspect and install of `e2e.apk`, the package
manager's fixture APK, the headless test APK
(`tests/headless-activity/headless.apk`) and Binary Eye 1.76.1 from F-Droid (pinned SHA-256,
cached in `.cache\e2e`); dex2oat output, Start menu shortcut and
Installed apps entry per package; ListPackageInfo in Hebrew;
`org.andruna.e2e.Main` from the installed `base.apk` with the installed
`andruna-app` (JIT and AOT); StartPackage of the APK through
`andruna-launch` (a start, or sysd's refusal while the framework is not in
the runtime, with its reason); StartPackage of the headless test APK,
whose activity reaches onResume through the installed framework
(`activity_resumed` in `sysd.log` within 180 s, the system server
started by the call); StartPackage of a main-class program
(sysd's record store) that sysd runs as `andruna-app` in its AppContainer,
checked through its output in `sysd.log`;
manager screenshots (library and app page, English and Hebrew); uninstall
of each package (files, data, shortcut, entry gone); one package installed
again and left for the Andruna uninstaller; Andruna's silent uninstall and
the cleanup (entry, shortcut, file types, notification registration, the
Android app's shortcut and entry, processes); restore.

`results.json` and `results.md` in the output folder hold every step with
its time and detail.
