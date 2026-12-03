# Andruna 0.1.0-alpha.1: release notes

Released on 2026-12-03. Contents are from main at `9909fbd`; the installer numbers are from the signed release
candidate built from that commit (see the [checklist](preview-checklist.md)).

The first public alpha of Andruna, which runs Android apps on Windows 11
as ordinary Windows programs: each app in its own window and in its own
isolated container, with no emulator and no virtual machine.

**What to expect.** Many Android apps open and work, with sound, web pages
inside the app and native code. In our tests, all 49 open-source apps
from F-Droid without native code that we tried, and all 11 with native
code, open and keep running. Apps can use your PC's location and
Bluetooth, and apps that use Android's older camera interface the PC's
camera, after you allow it. Apps that need Google services or sensors do
not work yet. This is an alpha: expect problems,
and please report them (Diagnostics, **Report a problem**).

## Download

| File | For |
| --- | --- |
| `Andruna-0.1.0-alpha.1-setup-arm64-x64.exe` (about 277 MB) | Windows 11, x64 and ARM64, one installer |

SHA-256: `427F2B8F1CE2E6BC172F5C59DBF1AEDB3415CFDD66E609D460B2BB477EA1D7DF`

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
  SoundPool, ToneGenerator) play through Windows, each app with its own
  entry in the volume mixer. `MediaPlayer`, `MediaCodec` and
  `MediaExtractor` decode audio and video with the decoders Windows has
  (H.264 and the common sound formats; others, such as HEVC, when their
  Windows extension is installed), from files and from the internet;
  video plays in the app's window. Media apps pause or lower their sound for each other
  as on a phone, and a playing app shows in Windows' media controls,
  which the media keys control.
- **Microphone, with your permission.** The first time an app asks to
  record, Andruna asks you with an Android-style dialog ("While using the
  app", "Only this time", "Don't allow"). Andruna's service opens the microphone for
  the app; recording what other programs play is never offered.
- **Camera, with your permission.** Apps that use Android's older camera
  interface (`android.hardware.Camera`) see the PC's cameras, front and
  back, after you allow the camera, and take pictures and previews.
  Pictures an app saves to the shared Pictures or DCIM folders through
  Android's media store are kept in that app's shared storage. The newer
  interface (Camera2) shows no camera yet.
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
  for apps with the Internet permission (HTTPS with the certificates
  Windows trusts, including ones you or your organization added, and the
  proxy set in Windows, also a local proxy or automatic configuration),
  the PC's network traffic totals (`TrafficStats`), the Wi-Fi state of
  your PC (not the network's name), wake locks that keep Windows awake, the Windows clipboard, the
  Windows file dialog for picking files, shared storage of each app's
  own (all files access only after you allow it), and Android's key store
  protected by your PC's TPM.
- **Installer.** Per user, no administrator rights, Windows 11 x64 and
  ARM64 in one file. It prepares Android's runtime and framework for your
  PC at install time and registers `.apk`, `.apks`, `.xapk` and `.apkm`
  files (also zips of splits; encrypted bundles are refused). The uninstaller asks whether to keep your apps and their data.
- **Installing Android apps.** From the library, by drag and drop or from
  File Explorer. Signature check (schemes v1, v2, v3, v3.1, key rotation;
  RSA, EC and DSA keys),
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
- **Apps with their own crash reporter.** Apps that install a crash
  handler (Crashlytics and the like) no longer crash where Android's
  runtime handles a fault itself.
- **Android's public API.** Every public class of the Android SDK is on
  the device, except 197 left out on purpose and documented: the ad
  services, SDK sandbox and on-device personalization modules and the
  `android.net.http` network engine. Apps that use the old Apache HTTP
  client get `org.apache.http.legacy`. PDF rendering (`PdfRenderer`) and
  RTP audio streams fail honestly, with the error an app gets on a device
  without them.
- **System services apps ask for.** 17 of the 18 system services apps
  commonly look up answer as a PC would: the night mode follows Windows'
  app theme, the languages are Windows', the battery is the PC's, and
  there is no vibrator, telephony, print service or remote media route. `media_metrics` is not there yet.
- **App memory.** Apps get a 192 MB managed heap (256 MB with
  `largeHeap`), the values of a current phone's configuration.
- **Background use.** Andruna's service starts with the first app and
  stops by itself 45 seconds after the last app and the Andruna app were
  closed.
- **Privacy.** No telemetry, and no network connections of Andruna's own,
  except the map you may open to choose a location by hand (its pictures
  come from OpenStreetMap).

## Apps we tested

On x64:

- **Without native code, 49 apps:** all install, open their window and
  keep running while text is typed. Used end to end: Editor, Notally,
  Notes, Simple Counter, Todo List, Clock, AnDraw, Currency, FOSDEM
  Companion and Diary (in its web view), among others.
- **With native code for x64, 5 apps:** all five open and keep running
  (RetroArch and GLXY run their native code).
- **With native code only for 64-bit ARM, 6 apps:** all six open and keep
  running through the translation (Compose, Flutter and Python apps among
  them, and TIC-80 with OpenGL ES 1).
- **Two more apps:** DirGo (a map app) and Mailtice open their window
  and keep running.

Our tests do not go through every screen of these apps.

## What does not work yet

- No Google services.
- No sensors: apps see a device without them. The camera works only
  through Android's older camera interface; Camera2 shows no camera.
- Bluetooth: no classic connections (sockets), pairing from an app or
  advertising. Location: no "Allow all the time", no address lookup or
  geofences.
- Permissions other than the microphone, the camera, location, nearby
  devices and all files access are granted at install; revoking permissions in the Andruna app is not
  there yet.
- Native code that needs Vulkan, or the NDK's media, camera or neural
  network libraries, does not load.
- No PDF rendering inside apps (`PdfRenderer`), no RTP audio streams, no
  `media_metrics` service.
- Alarms do not wake a sleeping PC and are lost when Andruna's service
  stops (45 seconds after the last app, or at sign-out).
- No automatic updates. Install a newer version over this one.

The full list: [What works and what does not yet](../user/en/status.md).

## Tested on

- x64: a development PC (Intel Core Ultra 7 258V, Windows 11 Pro build
  26300) and CI (`windows-latest`).
- ARM64: smoke-tested only, in CI (`windows-11-arm`): the installer
  installs, test apps are compiled and an activity starts. Not tested on
  a physical ARM64 PC; the app tests above ran on x64 only.

Release candidate (signed, built from main `9909fbd`; x64 numbers from
this PC, a loaded laptop): installer 263.8 MiB (277 MB); preparing
Android's runtime and framework at install 12.1 s (boot image 2.5 s,
framework extension 7.8 s); installed size 691.4 MiB (725 MB) on x64,
ARM64 not measured. Installing an F-Droid app with compilation took 0.4
to 2.6 s. From the candidate's files with a private data folder: all 49
apps without native code reached their first frame and kept running for
10 s (the first app, with Android's services starting, in 4.3 s; the
others in 0.9 s at the median), 17 of the 20 apps with a test script
were used end to end, all 11 apps with native code opened, and a test
app took pictures with the PC's back and front cameras and saved one
through the media store. Installed over the previous candidate, the apps
installed with it opened again.

Memory (x64, apps in their windows): Andruna's service with Android's
system services about 180 MB of private memory, each app with its window
about 250 MB more (Notally, 2048, Editor); each app process commits
about 310 to 320 MB. We suggest 8 GB of RAM at least and 16 GB for
several apps. See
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
- APK signature scheme v4 is not supported.
- The install dialog shows no progress bar.
- No PDF rendering inside apps: `PdfRenderer` reports "PDF rendering is
  not available yet".
- No `media_metrics` service: media libraries that ask for it see none
  and carry on without metrics.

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
0134, 0135, 0136, 0138, 0139, 0140, 0141, 0143, 0144, 0145, 0146 and
its amendment, 0148, 0149, 0150, 0151, 0128 amendment (media store),
0155; crash handlers: merge b7425f4; public API and its absences:
aosp/framework/api-absent.txt, docs/plan/quality-debt.md "Public API
classes not built"; commit charge: quality-debt.md "Commit charge of the
managed heap", ADR 0140 "Consequences"; problem reports: merge ca1182a; TIC-80: merge 8b008c6
and the release candidate's run; installer numbers: preview-checklist.md
R1 and R5; memory: docs/plan/phase4/memory.md
"Apps with a window" (first release candidate of 2498431). -->
