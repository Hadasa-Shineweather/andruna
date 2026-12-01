# Andruna 0.1.0 preview: release notes (draft)

**Draft.** Not released. Numbers and links are from main at `7327c0c`
(2026-12-01); the installer numbers are from the CI run of 2026-11-29.
All must be checked again on the release build
([checklist](preview-checklist.md)).

The first public preview of Andruna, which is being built to run Android
apps on Windows 11 as ordinary Windows programs.

**Please read this first: Android apps do not open in this preview.** You
can install Andruna, install Android apps into it, see them in Start and
in Andruna's library, and remove them. Starting an app ends with a message
that it could not be started, because the Android framework is not part
of this version yet. This preview is for people who want to follow the
project and test installing, isolation and the Windows side.

## Download

| File | For |
| --- | --- |
| `Andruna-0.1.0-setup-arm64-x64.exe` (about 185 MB) | Windows 11, x64 and ARM64, one installer |

SHA-256: `<to be filled in at release>`

The installer is signed with the project's own certificate, which Windows
does not recognize, so SmartScreen may warn. Compare the SHA-256 before you
run it.

## What is in this preview

- **Installer.** Per user, no administrator rights, Windows 11 x64 and
  ARM64 in one file. It prepares Android's runtime (ART) for your PC at
  install time and registers `.apk`, `.apks`, `.xapk` and `.apkm` files.
  The uninstaller asks whether to keep your apps and their data.
- **Installing Android apps.** From the library, by drag and drop or from
  File Explorer. Signature check (schemes v1, v2, v3, v3.1, key rotation),
  split selection for processor, language and screen density, an install
  dialog with icon, name, version, developer certificate and permissions,
  and compilation for your PC at install.
- **Windows integration.** Each app gets a Start menu entry with its own
  icon and an entry in Windows "Installed apps".
- **Isolation.** Every app process runs in its own Windows AppContainer,
  with access only to its own data folder. An app reaches the network
  only if it has Android's Internet permission, and never reaches other
  programs on your PC through it.
- **The Andruna app.** Library, app page, Diagnostics (crashes, missing
  functions, logs, problem report, how app keys are protected) and Settings, in English and Hebrew
  (right to left), light and dark.
- **Problem reports.** A `.zip` with a summary and the logs, no app data.
  Crash lines are resolved against symbol archives kept for each release.
- **Privacy.** No telemetry, no network connections of Andruna's own.

## What does not work yet

- Android apps do not reach the screen: no app window, no input, no
  notifications, clipboard or file pickers inside apps (the Windows side of
  each is built and tested).
- No Google services.
- Apps with native code install but their native code does not run.
- No sound, camera, location, sensors, Bluetooth or web views.
- No automatic updates. Install a newer version over this one.

In development builds, a test app's activity already starts without a
window, with Android's system services in their own isolated process, and
Android's notification, clipboard and file picker services run on Andruna's Windows
side. None of that is in this preview, which does not include the Android
framework.

The full list: [What works and what does not yet](../user/en/status.md).

## Tested on

- x64: a development PC (Intel Core Ultra 7 258V, Windows 11 Pro build
  26300) with the signed installer, and CI (`windows-latest`) with the
  unsigned one.
- ARM64: CI only (`windows-11-arm`, Microsoft Cobalt 100, Windows 11
  Enterprise build 26200). Not tested on a physical ARM64 PC.

Install of the whole product: 15 to 30 s in CI; installed size 358 MB (x64)
and 371 MB (ARM64). Installing a 7 MB app with compilation: about 1 s.

Memory: Andruna's service uses about 45 MB of private memory while it
runs. In a development build with the Android framework, Android's system
services and one test app without a window used about 390 MB. We suggest
8 GB of RAM at least and 16 GB for several apps (x64, one app; apps with
windows are not measured yet). See [System requirements](../user/en/requirements.md).

## Known issues

- Installing Andruna can take up to a minute when an antivirus scans the
  new files.
- After uninstalling Andruna with "keep apps" and installing it again, the
  apps' Start menu entries are not recreated.
- APK signature scheme v4 and DSA keys are not supported.
- The install dialog shows no progress bar.

## Documentation

User guide in [English](../user/en/README.md) and
[Hebrew](../user/he/README.md).

## License

GNU Affero General Public License, version 3 only, with an additional
permission for the Windows App SDK ([LICENSING.md](../../LICENSING.md)).
Third-party components are listed in the app under Settings, About,
Third-party notices.

<!-- Sources: docs/plan/phase4/e2e.md (all numbers, CI run 46259222311, steps
1 to 9, "Not done / not verified"); docs/plan/phase2/pkg.md; installer/README.md;
ui/README.md; docs/plan/phase3/app-sweep.md; roadmap phases 5 to 8;
docs/user/en/status.md. Network: ADR 0100, 0101. Key protection:
docs/plan/phase4/keystore.md. Development builds:
docs/plan/phase2/headless-activity.md, docs/plan/phase4/clipboard-and-files.md
"The Java side". Memory: docs/plan/phase4/memory.md. -->
