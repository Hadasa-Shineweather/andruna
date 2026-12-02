# Andruna 0.1.0-alpha.1: release notes (draft)

**Draft.** Not released. Contents are from main at `f9d6be7`
(2026-12-02); the installer numbers are from the signed release candidate
built from that commit (see the [checklist](preview-checklist.md)).

The first public alpha of Andruna, which runs Android apps on Windows 11
as ordinary Windows programs: each app in its own window and in its own
isolated container, with no emulator and no virtual machine.

**What to expect.** Many Android apps open and work, with sound, web pages
inside the app and native code. In our tests, 41 of 49 open-source apps
from F-Droid without native code, and all 11 with native code that we
tried, open and keep running. Apps can use your PC's location and
Bluetooth after you allow it. Apps that need Google services, a camera or
sensors do not work yet. This is an alpha: expect problems,
and please report them (Diagnostics, **Report a problem**).

## Download

| File | For |
| --- | --- |
| `Andruna-0.1.0-alpha.1-setup-arm64-x64.exe` (about 271 MB) | Windows 11, x64 and ARM64, one installer |

SHA-256: `<to be filled in at release>`

The installer is signed with the project's own certificate, which Windows
does not recognize, so SmartScreen may warn. Compare the SHA-256 before you
run it.

## What is in this version

- **Android apps in windows.** Apps open from the Start menu or Andruna's
  library in their own window. Windows can be resized, snapped and
  maximized; apps that support it adapt, others keep their layout. New
  windows open in a phone portrait size by default; you can pick phone,
  tablet or large sizes for all apps or per app, and Andruna remembers
  where you left each app's window. Dialogs, menus, `SurfaceView`,
  `GLSurfaceView` and `TextureView` content work inside the window.
- **Input.** Mouse, touch, keyboard and text, including Hebrew with the
  Windows keyboard layout.
- **Sound and media.** Android's audio APIs (AudioTrack, AAudio, OpenSL ES,
  SoundPool, ToneGenerator, and MediaPlayer for audio files: WAV, MP3, AAC,
  FLAC, Ogg Vorbis, Opus) play through Windows, each app with its own entry
  in the volume mixer. Media apps pause or lower their sound for each other
  as on a phone, and a playing app shows in Windows' media controls,
  which the media keys control.
- **Microphone, with your permission.** The first time an app asks to
  record, Andruna asks you with an Android-style dialog ("While using the
  app", "Only this time", "Don't allow"). Andruna's service opens the microphone for
  the app; recording what other programs play is never offered.
- **Location and Bluetooth, with your permission.** Apps get your PC's
  position from Windows' location service, precise or approximate as you
  allow; when Windows has none, you can choose a location by hand from an
  offline list of cities or on a map. Apps see your paired Bluetooth
  devices, scan for Bluetooth Low Energy devices and talk to them after
  you allow "nearby devices".
- **Web pages inside apps.** Android's WebView renders through Microsoft
  Edge WebView2: scripts and their bridges to the app, navigation,
  cookies, typing (also Hebrew), file choosing, downloads.
- **Native code.** Apps' native libraries load and run, with JNI and
  NativeActivity. On x64 PCs, apps with native code only for 64-bit ARM
  run through Andruna's translation (several times slower than native
  code in compute-heavy work, no noticeable difference at start); on
  ARM64 PCs that code runs directly.
- **Android services apps use.** Notifications (as Windows notifications)
  and toasts, alarms and scheduled work while Andruna runs, internet access
  (including HTTPS with Windows' trusted certificates) for apps with the
  Internet permission, the Wi-Fi state of your PC (not the network's
  name), wake locks that keep Windows awake, the Windows clipboard, the
  Windows file dialog for picking files, and Android's key store
  protected by your PC's TPM.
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
- **The Andruna app.** Library, app page (window size, clear cache and
  clear data, which also removes the app's notifications, alarms,
  scheduled work and shortcuts), Diagnostics (crashes, missing functions,
  logs, how app keys are protected) and Settings, in English and Hebrew
  (right to left), light and dark.
- **Reporting problems.** **Report a problem** and **Suggest a feature**
  (Diagnostics, and the crash dialog) show you what will be shared, save a
  problem report with your user name, PC name, e-mail addresses and
  profile folders replaced, and open a prefilled GitHub issue in your
  browser. Nothing is sent by Andruna itself.
- **Background use.** Andruna's service starts with the first app and
  stops by itself 45 seconds after the last app and the Andruna app were
  closed.
- **Privacy.** No telemetry, and no network connections of Andruna's own,
  except the map you may open to choose a location by hand (its pictures
  come from OpenStreetMap).

## Apps we tested

On x64:

- **Without native code, 49 apps:** all install, 42 open their window, 41
  keep running while text is typed. Used end to end: Editor, Notally,
  Notes, Simple Counter, Todo List, Clock, AnDraw, Currency, FOSDEM
  Companion and Diary (in its web view), among others.
- **With native code for x64, 5 apps:** all five open and keep running
  (RetroArch and GLXY run their native code).
- **With native code only for 64-bit ARM, 6 apps:** all six open and keep
  running through the translation (Compose, Flutter and Python apps among
  them, and TIC-80 with OpenGL ES 1).

Our tests do not go through every screen of these apps.

## What does not work yet

- No Google services.
- No camera or sensors: apps see a device without them.
- Bluetooth: no classic connections (sockets), pairing from an app or
  advertising. Location: no "Allow all the time", no address lookup or
  geofences.
- Permissions other than the microphone, location and nearby devices are
  granted at install; revoking permissions in the Andruna app is not
  there yet.
- Native code that needs Vulkan, or the NDK's media, camera or neural
  network libraries, does not load.
- Android's media player plays audio files only, no video or streams.
- Alarms do not wake a sleeping PC and are lost when Andruna's service
  stops (45 seconds after the last app, or at sign-out).
- No automatic updates. Install a newer version over this one.

The full list: [What works and what does not yet](../user/en/status.md).

## Tested on

- x64: a development PC (Intel Core Ultra 7 258V, Windows 11 Pro build
  26300) and CI (`windows-latest`).
- ARM64: CI only (`windows-11-arm`). Not tested on a physical ARM64 PC.
  The app tests above ran on x64 only.

Release candidate (signed, built from `f9d6be7`; x64 numbers from this
PC, a loaded laptop): installer 258.2 MiB (271 MB); preparing Android's
runtime and framework at install 9.4 s (boot image 2.0 s, framework
extension 7.4 s); installed size 668.3 MiB (701 MB) on x64, ARM64 not
measured. Installing an F-Droid app with compilation took 0.4 to 2.2 s.
From the candidate's files with a private data folder, the first app
after Android's services start reached its first frame in 2.2 s, four
more in 1.2 to 1.4 s. On the build just before it (the same files except
a time limit in sysd's location code), five apps were used end to end and
four apps with native code (two of them translated from 64-bit ARM) and
TIC-80 opened.

Memory (x64, the first release candidate, apps in their windows):
Andruna's service with Android's system services about 180 MB of private
memory, each app with its window about 170 to 200 MB more (Notally,
2048). We suggest 8 GB of RAM at least and 16 GB for several apps. See
[System requirements](../user/en/requirements.md).

## Known issues

- The first app after Android's services start takes several seconds to
  open; later apps open in one to two seconds. After the service stopped
  (45 seconds after the last app), the next app is a first app again.
- A few of the tested apps end at start or do nothing on some actions.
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
docs/plan/phase3/app-sweep.md "Wide sweep: 49 apps" and the usable-app
sections; docs/plan/phase5/native-libraries.md; ADR 0085, 0086, 0095,
0096, 0100, 0101, 0105, 0108, 0109, 0110, 0111, 0112, 0113, 0114, 0115,
0116, 0117, 0118, 0120, 0121, 0123, 0124, 0126, 0127, 0131, 0132, 0133,
0134, 0135, 0136; problem reports: merge ca1182a; TIC-80: merge 8b008c6
and the release candidate's run; installer numbers: preview-checklist.md
R1 and R5; memory: docs/plan/phase4/memory.md
"Apps with a window" (first release candidate of 2498431). -->
