# What works and what does not yet

[עברית](../he/status.md) | [User guide](README.md)

State of version 0.1.0 preview, 2 December 2026 (main at `f06f524`). This page is derived from
the project's plan documents; each line names its source in a hidden
comment. When a plan document changes, this page is updated with it.

## In one sentence

You can install Andruna, install Android apps into it and open them: each
app runs in its own window on your desktop, isolated from your files and
from other apps, and can play sound. Many simple open-source apps work;
apps that need Google services, a camera, a microphone, web pages inside
the app or native code do not yet.

<!-- Installed product: docs/plan/phase4/e2e.md "The framework in the
installer" (installer workflow run 46730768625: an installed Andruna starts
framework apps through the system server, x64 and ARM64); the release
build of this preview checked with a real F-Droid app reaching its first
frame (docs/release/preview-checklist.md, R5 footnote). Windows: ADR 0085,
0086 (merge 2b48840). -->

## Apps we tested

We test Andruna with 14 open-source apps from F-Droid that have no native
code. In the latest run, 13 of them open their window, run, and keep
running when they get a tap, a stroke and typed text:

| App | What it is |
| --- | --- |
| Editor | Text editor |
| Notally | Notes and lists |
| ArityCalc | Calculator with graphs |
| Flowit | Puzzle game |
| 2048 (Privacy Friendly) | Puzzle game |
| AnDraw | Drawing |
| Pocket Paint | Drawing |
| Activity Launcher | Lists the activities of installed apps |
| Coffee | Keeps the screen awake |
| FOSDEM Companion | Conference schedule |
| Currency | Exchange rates (downloads them from the internet) |
| Giant Stopwatch | Stopwatch |
| Teyin | File manager |

Diary does not start: it needs a web view inside the app, which this
preview does not have. "Runs and survives input" does not mean every
feature of these apps was tried; see the known issues below.

<!-- docs/plan/phase3/app-sweep.md, "Interaction smoke run 2" (13 of 14
reach onResume, draw their window, run 8 s and survive a tap, a stroke and
typing; 6 visibly respond) and "Merge check on farm outputs" (8abcccc:
every guest stage from the farm, same start results). The app list and
licenses: tests/app-sweep/apps.toml. -->

## What works

| Area | What you can do |
| --- | --- |
| Installing Andruna | One installer for x64 and ARM64 PCs, per user, without administrator rights. It picks the build for your processor and prepares Android's runtime and framework for your PC while it installs. |
| Installing apps | `.apk` files and the bundle formats `.apks`, `.xapk`, `.apkm` and `.zip` (not encrypted). Andruna checks the developer's signature, shows the app's name, icon, version, certificate and requested permissions before installing, and compiles the app for your PC. |
| Opening apps | From the Start menu or the Andruna library. Each app opens in its own window with a title bar. |
| App windows | Every app window can be resized, snapped and maximized. Apps that support it adapt to the new size; apps that do not keep their layout, centered or scaled down. A new window opens in a phone portrait size by default; you can choose another size (phone or tablet, portrait or landscape, or large) for all apps or per app in Andruna's settings and app page, and Andruna remembers where you last left each app's window. |
| Dialogs and menus | An app's dialogs, pop-up menus and drop-down lists open in its window and take input. |
| Video and drawing surfaces | Apps that draw through Android's `SurfaceView`, `GLSurfaceView` or `TextureView` (games, drawing apps, previews) show their content in the window. |
| Input | Mouse, touch, keyboard and text typing, including Hebrew with the Windows keyboard layout. |
| Sound | Apps play sound through Windows: music and media players, game sounds and tones, and audio files (WAV, MP3, AAC and FLAC; Ogg where Windows has the decoder). Each app has its own entry, under its name, in the Windows volume mixer. When an app changes its media volume it changes your PC's volume, as on a phone; two media apps pause each other as on a phone. |
| Sound | Apps play sound through Windows: music and media players, game sounds and tones, and audio files (WAV, MP3, AAC and FLAC; Ogg where Windows has the decoder). Each app has its own entry, under its name, in the Windows volume mixer. When an app changes its media volume it changes your PC's volume, as on a phone; two media apps pause each other as on a phone. |
| Notifications | An app's notifications appear as Windows notifications; clicking one opens the app. Short messages ("toasts") appear as a bubble at the bottom of the app's window. |
| Alarms and scheduled work | Apps can set alarms and schedule work while Andruna runs. |
| Internet | Apps with Android's Internet permission can reach the network, including HTTPS. |
| App keys | Apps can keep keys with Android's key store; Andruna protects them with your PC's TPM when it has one. |
| Clipboard and files | Apps use the Windows clipboard, and can ask you to pick a file with the Windows file dialog. |
| Start menu | Each installed app gets its own Start menu entry with its icon, and an entry in Windows "Installed apps". |
| Removing apps | From the app's page in Andruna, or from Windows "Installed apps". You can keep the app's data. Clearing an app's cache or data is on its page too. Clearing an app's data or removing it also removes its notifications, alarms, scheduled work and shortcuts. |
| The Andruna app | Library with search, app page, Diagnostics (including how app keys are protected on this PC) and Settings, in English and Hebrew, light and dark. |
| Isolation | Every app process runs in its own Windows AppContainer, separate from your files and from other apps. Network access follows the app's Android Internet permission ([Privacy](privacy.md)). |
| Problems | A crash dialog that explains what happened, and a problem report file you can save and attach. |
| Removing Andruna | A clean uninstall that asks whether to keep your apps and their data. |

<!-- Installer and runtime: installer/README.md; e2e.md "The framework in
the installer". Formats and checks: docs/plan/phase2/pkg.md; ui/README.md
"Install dialog".
Opening apps and windows: ADR 0085, 0086 (merge 2b48840); app-sweep.md
"Windowed sweep 1".
Resize: ADR 0110 (every window resizable; non-resizable apps centered or
scaled down, never stretched; orientation-locked apps letterboxed), merge
9f0040d; configuration changes on resize: merge 213432d.
Window sizes: ADR 0109 (presets, phone portrait default, per app, saved
placement), merge 9f0040d.
Dialogs and popups: ADR 0108, merge 213432d.
SurfaceView and TextureView: ADR 0120, merges e561532 and ad32351.
Sound: ADR 0114, 0115, merge 57b4f03; checked on the production path by
crates/andruna-sysd/tests/audio_app.rs (AudioTrack, AAudio, OpenSL ES,
SoundPool, ToneGenerator and MediaPlayer, tone frequencies in a loopback
capture); not yet with an app from the sweep.
GLSurfaceView: ADR 0120; GLUtils natives, merge f06f524.
Sound: ADR 0114, 0115, merge 57b4f03; checked on the production path by
crates/andruna-sysd/tests/audio_app.rs (AudioTrack, AAudio, OpenSL ES,
SoundPool, ToneGenerator and MediaPlayer, tone frequencies in a loopback
capture); not yet with an app from the sweep.
GLSurfaceView: ADR 0120; GLUtils natives, merge f06f524.
Input: merge fe077da (keyboard, Hebrew layout and committed text reach an
EditText in a real window); app-sweep.md "Interaction smoke run" (tap and
stroke through a synthetic touch screen).
Notifications and toasts: ADR 0096, crates/andruna-sysd/tests/notification.rs.
Alarms: ADR 0104, 0105, crates/andruna-sysd/tests/alarm.rs; jobscheduler
service: app-sweep.md "Windowed sweep 2".
Internet: ADR 0095, 0100, 0101; HTTPS through okhttp on the boot class path,
ADR 0111 (Currency in app-sweep.md "Interaction smoke run").
Keys: ADR 0091, merge a578efd.
Clipboard and file picker: ADR 0073, 0074, 0090,
docs/plan/phase4/clipboard-and-files.md.
Clear cache and data: merge 7a60ac4; notifications, alarms, jobs,
shortcuts and pending intents dropped with the data: merge 4bfa0b8.
Isolation: crates/andruna-sysd/src/appcontainer/mod.rs; ADR 0100, 0101.
Crash dialog and report: ui/README.md "Crash dialog", "Diagnostics". -->

## What does not work yet

| Area | State in this preview | Planned |
| --- | --- | --- |
| **Google services** | None. Apps that need Google Play services, Google sign-in or Google push messages will not work. | Phase 7 |
| **Apps with native code** | Apps that carry native libraries can be installed, but their native code is not run yet, so most of them will not open. Andruna can already run 64-bit ARM code on x64 PCs by translating it, which is several times slower than code built for the PC (about 2 to 10 times in our measurements); apps will use it once their native code runs. An app whose native code is only for other processors (for example only 32-bit ARM) is refused at install. | Phase 5 |
| **Microphone** | Apps cannot record sound yet: Andruna tells them there is no input device. | Phase 6 |
| Video in media players | Android's media player plays audio files, not video or streams from the internet. | Phase 6 |
| **Web views** | Apps that show web pages inside the app (Android's WebView) stop when they try. | Phase 6 |
| Camera, location, sensors, Bluetooth | Not available. | Phase 6 |
| Alarms while the PC sleeps or Andruna is closed | An alarm does not wake a sleeping PC; one that came due while the PC slept goes off when it wakes. Alarms set by apps are kept only while Andruna's service runs: they are lost when it stops, which it does by itself 45 seconds after the last app and the Andruna app were closed, and when you sign out or restart the PC. | Later |
| Graphics processor choice | The app page shows "Not available yet in this preview". | Later |
| Install progress | The install dialog shows no progress bar; it says the install can take a minute. | Later |
| Updating Andruna | No automatic updates. Install a newer version over the current one; your apps and data stay. | Phase 8 |
| Reinstalling over kept data | If you uninstall Andruna, keep your apps, and install Andruna again, the apps' Start menu entries are not recreated. | Later |
| Developer tools (`adb`) | Not available. | Later |

<!-- Google services: docs/spec/07-google-services.md; roadmap phase 7.
Native code: roadmap phase 5; crates/andruna-pkg/src/apk.rs (ABI policy).
Apps' native libraries are not loaded from their install folder yet
(java/services Packages.java sets nativeLibraryDir to the PC's primary
ABI; extractNativeLibs=false is not handled). Translation: ADR 0118, 0119,
merge d5c83a6; speed: ADR 0118 "Consequences" (compute benchmark 5.7x
native, parts 2.0x to 9.9x) and docs/plan/quality-debt.md "arm64
translation speed".
Microphone and video: ADR 0114 "Not covered here".
WebView: app-sweep.md (Diary: "no WebView"); p6-webview2 not merged at the
time of writing.
Devices: roadmap phase 6.
Alarms: ADR 0105 ("No wakeups"); ADR 0132 (idle stop after 45 s);
docs/plan/quality-debt.md.
GPU choice: ui/README.md "App page".
Install progress: pkg.md "Not done / next".
Updates: roadmap phase 8. Reinstall: e2e.md "Not done / not verified".
adb: docs/spec/01-product.md P-40 (L). -->

## Known issues

- **Some apps start slowly the first time.** Opening the first app after
  Android's services started takes several seconds (about 7 s in our
  tests); later apps open in one to two seconds.
- **Not every feature of the tested apps was tried.** Our tests open each
  app, tap, draw and type; they do not go through every screen. Report
  what you find ([Reporting problems](reporting-problems.md)).
- **Installing Andruna can be slow with an antivirus.** The installer may
  take up to a minute while the antivirus scans the new files. Installing
  an app usually takes about a second.
- **"Unknown publisher" warning.** The preview is signed with the project's
  own certificate, which Windows does not know. Windows SmartScreen may
  warn before the installer runs. See [Installing Andruna](install.md).
- **Signatures.** APK signature schemes v1, v2, v3 and v3.1 are checked.
  Scheme v4 and DSA keys are not supported yet.
- **Tested machines.** x64 was tested on a development PC and on CI
  machines; ARM64 only on CI machines, not on a physical ARM64 PC. The
  app tests above ran on x64.
- This guide has no screenshots yet.

<!-- Start times: app-sweep.md "Windowed sweep 1" (first app 7.1 to 7.6 s
including the system server's start; others 1.1 to 2.3 s to the first
frame). Feature coverage: app-sweep.md "Not done / next" (input scripts
not written). Slow installs: e2e.md "Times". Certificate: installer/README.md
"Signing". Signatures: pkg.md. Tested machines: e2e.md "In CI on x64 and
ARM64"; app-sweep.md "Not done / next" (arm64 not run). -->
