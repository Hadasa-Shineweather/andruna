# Andruna 0.1.0 preview: release notes (draft)

**Draft.** Not released. Contents are from main at `f06f524`
(2026-12-02); the installer numbers are from the first signed release
candidate, built from `2498431` without sound, and will be measured again
for the next candidate (see the [checklist](preview-checklist.md)).

The first public preview of Andruna, which runs Android apps on Windows 11
as ordinary Windows programs: each app in its own window and in its own
isolated container.

**What to expect.** Many simple Android apps without native code open and
work, and apps can play sound. In our tests, 13 of 14 open-source apps
from F-Droid open their window, run and take mouse, touch and keyboard
input. Apps that need Google services, a camera, a microphone, web pages
inside the app or native code do not work yet. This is a preview: expect problems, and please report
them.

## Download

| File | For |
| --- | --- |
| `Andruna-0.1.0-setup-arm64-x64.exe` (about 245 MB) | Windows 11, x64 and ARM64, one installer |

SHA-256: `<to be filled in at release>`

The installer is signed with the project's own certificate, which Windows
does not recognize, so SmartScreen may warn. Compare the SHA-256 before you
run it.

## What is in this preview

- **Android apps in windows.** Apps open from the Start menu or Andruna's
  library in their own window. Windows can be resized, snapped and
  maximized; apps that support it adapt, others keep their layout. New
  windows open in a phone portrait size by default; you can pick phone,
  tablet or large sizes for all apps or per app, and Andruna remembers
  where you left each app's window. Dialogs, menus, `SurfaceView` and
  `TextureView` content work inside the window.
- **Input.** Mouse, touch, keyboard and text, including Hebrew with the
  Windows keyboard layout.
- **Sound.** Android's audio APIs (AudioTrack, AAudio, OpenSL ES,
  SoundPool, ToneGenerator, and MediaPlayer for audio files) play through
  Windows. Each app has its own entry in the Windows volume mixer; an
  app's media volume is the PC's volume, and media apps pause each other
  as on a phone.
- **Android services apps use.** Notifications (as Windows notifications)
  and toasts, alarms and scheduled work while Andruna runs, internet
  access (including HTTPS) for apps with the Internet permission, the
  Windows clipboard, the Windows file dialog for picking files, and
  Android's key store protected by your PC's TPM.
- **Installer.** Per user, no administrator rights, Windows 11 x64 and
  ARM64 in one file. It prepares Android's runtime and framework for your
  PC at install time and registers `.apk`, `.apks`, `.xapk` and `.apkm`
  files. The uninstaller asks whether to keep your apps and their data.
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
- **The Andruna app.** Library, app page (with window size, clear cache
  and clear data, which also removes the app's notifications, alarms,
  scheduled work and shortcuts), Diagnostics (crashes, missing functions, logs, problem
  report, how app keys are protected) and Settings, in English and Hebrew
  (right to left), light and dark.
- **Problem reports.** A `.zip` with a summary and the logs, no app data.
  Crash lines are resolved against symbol archives kept for each release.
- **Privacy.** No telemetry, no network connections of Andruna's own.

## Apps we tested

Editor, Notally, ArityCalc, Flowit, 2048 (Privacy Friendly), AnDraw,
Pocket Paint, Activity Launcher, Coffee, FOSDEM Companion, Currency, Giant
Stopwatch and Teyin open, run and survive a tap, a stroke and typed text
(x64). Diary does not start: it needs a WebView. Our tests do not go
through every screen of these apps.

## What does not work yet

- No Google services.
- Apps with native code install but their native code does not run.
  Translation of 64-bit ARM code on x64 PCs is in place (several times
  slower than native code); apps will use it once their native code runs.
- No microphone; Android's media player plays audio files only, no video.
- No web views inside apps, no camera, location, sensors or Bluetooth.
- Alarms do not wake a sleeping PC and are lost when Andruna's service
  stops.
- No automatic updates. Install a newer version over this one.

The full list: [What works and what does not yet](../user/en/status.md).

## Tested on

- x64: a development PC (Intel Core Ultra 7 258V, Windows 11 Pro build
  26300) with the signed installer, and CI (`windows-latest`).
- ARM64: CI only (`windows-11-arm`). Not tested on a physical ARM64 PC.
  The app tests above ran on x64 only.

First release-candidate build (`2498431`, x64, this PC): installer 243.4 MiB; preparing
Android's runtime and framework at install 19.4 s (boot image 4.6 s,
framework extension 14.9 s, on a loaded machine); installed size 614 MB
(x64), about 600 MB (ARM64, CI). Installing a small app with compilation:
about 1 to 3 s; the first app to open after Android's services start took
about 7 s to its first frame, a second app about 4 s (the machine was
busy with builds; on an idle machine later apps took 1 to 2 s).

Memory (x64, apps in their windows): Andruna's service with Android's
system services about 180 MB of private memory, each app with its window
about 170 to 200 MB more (Notally, 2048). We suggest 8 GB of RAM at least
and 16 GB for several apps. See
[System requirements](../user/en/requirements.md).

## Known issues

- The first app after Android's services start takes several seconds to
  open (about 7 s in our tests); later apps open in one to two seconds.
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

<!-- Sources: docs/user/en/status.md (each line's source);
docs/plan/phase3/app-sweep.md "Interaction smoke run 2" and "Merge check
on farm outputs"; ADR 0085, 0086, 0095, 0096, 0100, 0101, 0105, 0106,
0108, 0109, 0110, 0111, 0120; docs/plan/phase4/e2e.md "The framework in
the installer"; installer numbers: preview-checklist.md R1 and R5
footnotes (release-candidate build of 2498431); memory:
docs/plan/phase4/memory.md "Apps with a window". Sound: ADR 0114, 0115
(merge 57b4f03); translation: ADR 0118, 0119 (merge d5c83a6); clear data:
merge 4bfa0b8; GLSurfaceView: merge f06f524. WebView: p6-webview2 not
merged (at the time of writing). -->
