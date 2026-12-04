# Phase 2/4: the package manager backend (andruna-pkg)

Owner module: `crates/andruna-pkg`. Used by andruna-sysd (`src/pkg.rs`).
Decisions: [ADR 0027](../../decisions/0027-installed-apps-entries.md)
(Installed apps entries, launcher-driven uninstall),
[ADR 0028](../../decisions/0028-package-manager-in-rust.md) (Rust parsers,
dependencies, ABI and split policy), and the shortcut convention of
[ADR 0034](../../decisions/0034-file-association-and-shortcuts.md).

## Goals and status

| Goal | Status |
| --- | --- |
| Zip with Android's checks, alignment rules | Done. `resources.arsc` stored and 4-byte aligned from target API 30; uncompressed page-aligned `.so` with `extractNativeLibs="false"` |
| Binary XML manifest | Done: package, versionCode (+major), versionName, min/target/max SDK, label, icon, activities and aliases, intent filters (MAIN/LAUNCHER), permissions, `hasCode`, `extractNativeLibs`; native ABIs from `lib/` |
| `resources.arsc` for label and icon | Done: locales (Hebrew as `iw` or `he`), densities, SDK qualifiers, references; labels stored per locale |
| Icon to `.ico` | Done: PNG, WebP, vector drawables, adaptive icons, insets, layer lists; `.ico` at 16, 20, 24, 32, 40, 48, 64, 256 px |
| Signatures v2/v3 (and v1) with apksig semantics | Done: v1, v2, v3, v3.1, rotation lineage, stripping protection, update rule. DSA keys (ADR 0141). Not done: v4, verity variants (always paired with a supported one), source stamps |
| Install over IPC | Done: InspectPackage, InstallPackage, UninstallPackage, ListPackageInfo, ListPackages from the database |
| Per-user store, splits, bundles | Done: `app\<package>\`, `data\<package>\`; config splits for ABI (one), language and density (all); `.apks` with variant and split selection from `toc.pb`, `.xapk` with OBB files, `.apkm` and `.zip` (unencrypted; encrypted ones refused), several files as one session (ADR 0149) |
| dex2oat at install | Done through `andruna-app --compile`; reports `unavailable` when andruna-app or the ART root is missing; a failure does not fail the install (as on Android) |
| Package database | Done: `system\packages.json`, atomic, versioned, stable uids from 10000, per-install salt, signer certificates and lineage |
| Uninstall | Done: shortcuts, Installed apps entry, AppContainer profile, files, data unless kept; refused while the app runs |
| Start menu shortcuts, AppUserModelID, icon | Done, per launcher activity, as ADR 0034 (`<package>[/<activity>]`) |
| Uninstall entry | Done (ADR 0027): `andruna-launch --uninstall <package>` asks and sends the request |
| AppContainer hook | Done: `hooks::InstallHooks`; sysd's `AppContainerHooks` creates and deletes the profile and secures the directories ([appcontainer](../../../crates/andruna-sysd/src/appcontainer/mod.rs)) |
| Tests with real APKs | Done: aapt2/d8/apksigner fixture (committed), an F-Droid app (downloaded, pinned) |

## Verification (2026-11-27, x64, Windows 11)

- `cargo test -p andruna-pkg`: 28 unit tests, 9 signature tests, 8 install
  tests, 3 real-APK tests; `-p andruna-sysd` (2 package request tests over
  the pipe), `-p andruna-launch` (uninstall through the launcher),
  `-p andruna-ipc` (golden payloads `v1-pkg.txt`). Clippy with
  `-D warnings` and rustfmt clean.
- apksigner (build-tools 36.1.0) accepts APKs signed by the testkit (v1, v2,
  v3, with and without rotation) and andruna-pkg verifies APKs apksigner
  signed (RSA 2048 and P-256; minSdk 16/18 and 24; v1 only). These tests
  skip where the SDK is not installed (CI).
- dex2oat for real: the fixture APK compiled by andruna-app with the x64 ART
  root and boot image (`ANDRUNA_APP_EXE`, `ANDRUNA_ART_ROOT`), 17,856 bytes
  of odex plus vdex in `app\<package>\oat\x86_64\`. Not run in CI (no ART
  root there).
- F-Droid: Binary Eye 1.76.1 (7.5 MB, MIT) verifies with scheme v3, label
  "Binary Eye", ABIs arm64-v8a, armeabi-v7a, x86, x86_64 (x86_64 selected),
  its adaptive icon renders, it installs and uninstalls. f-droid.org itself
  answers automated clients with HTTP 418; the test falls back to an
  official mirror.
- Shortcuts are read back through `IShellLinkW`/`IPropertyStore` (target,
  arguments, icon, AppUserModelID); the Installed apps entry is read back
  from the registry (tests use a key under `Software\Andruna\Tests`).

## Install time: no directory renames (2026-11-29, branch `p4-pkg-perf`)

**Symptom.** On the development machine (Core Ultra 7 258V, Windows 11 Pro
10.0.26300, ESET real-time protection `ekrn.exe`, Defender off, Windows
Search on) installs of the app sweep took 60.8 to 84.3 s at times, and the
install tests minutes; CI took about 2.5 s per app.

**Measurement.** The store now times each install step (`Timings` in
`InstallReport`; sysd logs `total_ms` and `steps_ms` in its `installed`
event, `profile_ms` in `appcontainer_profile`, `dirs_ms` in the new
`appcontainer_dirs`, and `ms` in `uninstalled`). The first sweep
(`cargo xtask app-sweep --stage install`, APKs downloaded in that run):

| App | Total | Swap (directory rename) | dex2oat | Hook (profile + ACLs) | Rest |
| --- | --- | --- | --- | --- | --- |
| Editor | 61,968 ms | 60,010 ms | 1,764 ms | 91 ms | 103 ms |
| Notally | 60,836 ms | 60,010 ms | 751 ms | 32 ms | 43 ms |
| ArityCalc | 9,466 ms | 8,662 ms | 654 ms | 31 ms | 119 ms |
| 2048 | 5,048 ms | 3,238 ms | 1,731 ms | 22 ms | 57 ms |
| AnDraw | 5,412 ms | 4,682 ms | 661 ms | 29 ms | 40 ms |

All the time went into one call: `MoveFileExW` renaming
`app\.staging-<random>\` to `app\<package>\`, held for exactly 60.0 s
twice (a time limit, not work). The uninstall right after, which renamed
the same directory aside, ended 20.3 s after Editor's install (0.1 s for
the next apps). Everything else was
small: staging copy 1 to 5 ms, parse and verify 3 to 12 ms,
`CreateAppContainerProfile` 80 ms (first) then about 20 ms,
`SetNamedSecurityInfoW` on both directories 8 ms, shortcuts 20 to 80 ms,
database 3 to 8 ms (one file rename).

A PowerShell reproduction in the repository's scratch directory, a
directory holding one file written a moment before:

| Operation | Times (ms) |
| --- | --- |
| rename of the directory (8 MB file) | 46,569, 8,465, 210, 156, 15 |
| in the next loop, same conditions: rename of a fresh file, move of a fresh file to another directory | 1 to 3, 0 to 1 |
| in the same loop: rename of a directory holding a fresh 5-byte text file | 6,852, 60, 60, 16 |
| rename of an empty directory, populate a new directory by file moves | 0 to 8, 2 to 10 |

**Cause** (inferred from the measurements; the filter's internals were not
inspected, `fltmc` needs elevation). A directory cannot be renamed while
files below it are open, and the scanner's file system filter opens every
new file to scan it. The filter holds the directory rename until its scans
of the files below finish (up to a 60 s limit) instead of letting it fail.
Renaming a file is not held. How long the hold
lasts depends on the scanner's queue and cache: files it has seen before
(the same APKs again, re-signed copies) wait 0.1 to 6 s, files it has not
seen up to 60 s. The rename of the staging directory, and at uninstall the
rename of the fresh package directory, hit it. Whether the search indexer
contributes was not separated (it was running); CI runners have no
third-party scanner, which fits CI's 2.5 s per app.

**Fix** (`src/tree.rs`, `store.rs`): the store never renames a directory.
An install still builds the package in `app\.staging-<random>\`; the swap
then moves the previous version's files one by one to
`app\.old-<random>\` and the new files one by one into `app\<package>\`
(which keeps its name and its AppContainer DACL), creating subdirectories
as needed. Every move is recorded (`tree::Moves`); a failure before the
database record is written (the data directory, the AppContainer hook, the
database) puts every file back: the new ones into staging, the old ones
into the package directory. Uninstall and the data directory removal move
files to `.trash-<random>` the same way. File renames retry with backoff
(10 ms doubling, about 2.5 s in all) only on `ERROR_SHARING_VIOLATION`.
Leftover `.staging-`, `.old-` and `.trash-` directories under `app\` and
`data\` are removed at the next start. A running app is no longer detected
by a failing directory rename: sysd passes its supervisor's view to
`Store::install_unless_running`, and replacing a running app is refused as
before (`Busy`). ACLs are unchanged: one `SetNamedSecurityInfoW` per
directory (8 ms) is not worth changing. Test: an update whose hook fails,
and an update of a running app, leave every file of the previous version
in place and no leftover directories.

**Numbers after** (same machine, `--stage install`, three sweeps of the 14
apps; a sweep with the old code on the same, now known, APKs for
comparison):

| | Install median | Install worst | Swap median | Swap worst |
| --- | --- | --- | --- | --- |
| before, first sweep (fresh downloads) | 735 ms | 61,968 ms | 137 ms | 60,010 ms |
| before, two more sweeps | 611 to 786 ms | 1,744 to 2,780 ms | 75 to 96 ms | 553 to 1,595 ms |
| after, three sweeps | 653 to 740 ms | 1,668 to 1,789 ms | 13 to 14 ms | 17 to 19 ms |

Alternating A/B through the store sysd opens (`andruna_sysd::open_store`,
AppContainer hook and dex2oat included), each run on the 14 APKs re-signed
with a new key just before, three runs each (42 installs):

| | Install median | Install worst | Swap median | Swap worst | Uninstall median | Uninstall worst |
| --- | --- | --- | --- | --- | --- | --- |
| before | 694 ms | 7,390 ms | 87 ms | 6,421 ms | 40 ms | 379 ms |
| after | 522 ms | 1,414 ms | 14 ms | 27 ms | 110 ms | 508 ms |

The worst install after is dex2oat (2048, 1.5 to 1.6 s). Uninstall is
70 ms slower in the median (each file is moved before the delete) and no
longer waits on the scanner. The 60 s case itself could not be produced on
demand after the first sweep (the scanner knows the files now); the rename
that took it is gone. `cargo test -p andruna-pkg --test install`: 15.2,
1.2 and 5.5 s before (8 tests), 0.6 to 2.1 s after (9 tests).

Crash safety is as before: a crash in the middle of the swap can leave a
package directory with files of both versions or none (before, a crash
between the two renames left none); the database still names the old
version, and reinstalling repairs it.

## Not done / next

- Inspect progress: InspectPackage answers once at the end. Install
  reports its steps and can be cancelled (`andruna_pkg::progress`,
  BeginInstall/WaitInstall/CancelInstall in andruna-ipc); dex2oat reports
  no per-dex completion, so its step has no fraction.
- Labels from language splits (only the base APK's resources are read).
- Baseline profiles (`assets/dexopt/baseline.prof`) are not passed to
  dex2oat; feature splits with code are not compiled.
- v4 signatures, the Google package rule of the security spec (Play
  services must be signed by Google), encrypted `.apkm`.
- Shortcut name collisions follow a simple rule (` (Android)` is appended
  when another file has the name); ADR 0034 leaves the rule open.
- The installer's uninstaller should remove the Installed apps entries of
  Android apps (ADR 0027).
- Fuzzing in CI (the security spec asks for it): the parsers have
  deterministic random-input tests, not a fuzzer job yet.
