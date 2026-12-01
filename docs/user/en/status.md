# What works and what does not yet

[עברית](../he/status.md) | [User guide](README.md)

State of version 0.1.0 preview, 1 December 2026. This page is derived from
the project's plan documents; each line names its source in a hidden
comment. When a plan document changes, this page is updated with it.

## In one sentence

You can install Andruna, install Android apps into it (they are checked,
compiled for your PC and get a Start menu entry) and remove them again, but
**Android apps do not reach the screen yet**: starting one ends with a
message that it could not be started.

<!-- docs/plan/phase4/e2e.md, "What works end to end", steps 3 and 5;
docs/plan/phase3/app-sweep.md, "First results": 14 of 14 apps installed and
compiled, 0 of 14 reached onCreate, onResume or a first frame (before the
headless activity was merged). The installer's runtime does not include
the framework: .github/workflows/installer.yml stages art, angle, gles,
input. -->

In development builds, a test app's activity now starts inside Andruna
without a window (Android's `onResume`), with the Android system services
running in their own isolated process. That is a step toward opening
apps; it is not part of this preview, which does not include the Android
framework.

<!-- docs/plan/phase2/headless-activity.md "Verified" and "Numbers" (x64,
local runs, merge f43d40d). -->

## What works

| Area | What you can do |
| --- | --- |
| Installing Andruna | One installer for x64 and ARM64 PCs, per user, without administrator rights. It picks the build for your processor. |
| Installing apps | `.apk` files and the bundle formats `.apks`, `.xapk`, `.apkm` and `.zip` (not encrypted). Andruna checks the developer's signature, shows the app's name, icon, version, certificate and requested permissions before installing, and compiles the app for your PC. |
| Start menu | Each installed app gets its own Start menu entry with its icon, and an entry in Windows "Installed apps". |
| Removing apps | From the app's page in Andruna, or from Windows "Installed apps". You can keep the app's data. |
| The Andruna app | Library with search, app page, Diagnostics (including how app keys are protected on this PC) and Settings, in English and Hebrew, light and dark. |
| Isolation | Every app process runs in its own Windows AppContainer, separate from your files and from other apps. Network access follows the app's Android Internet permission ([Privacy](privacy.md)). |
| Problems | A crash dialog that explains what happened, and a problem report file you can save and attach. |
| Removing Andruna | A clean uninstall that asks whether to keep your apps and their data. |

<!-- Installer: installer/README.md "What the installer does"; e2e.md steps 1
and 8, CI run 46259222311 on x64 and ARM64.
Formats and checks: docs/plan/phase2/pkg.md "Goals and status"; ui/README.md
"Install dialog".
Compilation: pkg.md "dex2oat at install"; e2e.md step 3.
Start menu and Installed apps: pkg.md; e2e.md step 3.
Removing apps: pkg.md "Uninstall", "Uninstall entry"; e2e.md step 7.
Manager pages: ui/README.md "Pages".
Isolation: docs/plan/phase2/app-lifecycle.md "What runs"; e2e.md step 5;
crates/andruna-sysd/src/appcontainer/mod.rs. Network: ADR 0100 and 0101,
crates/andruna-sysd/tests/appcontainer_network.rs. Key protection in
Diagnostics: docs/plan/phase4/keystore.md "Done".
Crash dialog and report: ui/README.md "Crash dialog", "Diagnostics".
Uninstall: installer/README.md; e2e.md steps 8 and 9. -->

## What does not work yet

| Area | State in this preview | Planned |
| --- | --- | --- |
| **Opening Android apps** | Starting an app shows "The app ... could not be started", with the reason that the Android framework is not part of this version yet. No app window opens. | App windows (roadmap phase 3) |
| Touch, mouse, keyboard and Hebrew typing in apps | The Windows side exists and is tested, but no app runs to receive it. | With app windows |
| Notifications, clipboard, file pickers in apps | The Windows side exists and is tested (Windows notifications, the Windows clipboard, the Windows file dialog), and so do Android's notification, clipboard and file picker services in development builds, but no app runs to use them. | With app windows |
| **Google services** | None. Apps that need Google Play services, Google sign-in or Google push messages will not work. | Phase 7 |
| **Apps with native code** | Apps that carry native libraries for your processor can be installed, but their native code is not run yet. An app whose native code is only for other processors (for example only 32-bit ARM) is refused at install. | Phase 5 |
| Sound, camera, location, sensors, Bluetooth, web views | Not available. | Phase 6 |
| Install progress | The install dialog shows no progress bar; it says the install can take a minute. | Later |
| App page: Clear data, Window size, Graphics processor | Shown as "Not available yet in this preview". | Later |
| Updating Andruna | No automatic updates. Install a newer version over the current one; your apps and data stay. | Phase 8 |
| Reinstalling over kept data | If you uninstall Andruna, keep your apps, and install Andruna again, the apps' Start menu entries are not recreated. | Later |
| Developer tools (`adb`) | Not available. | Later |

<!-- Opening apps: e2e.md step 5 ("the framework entry is not available:
framework.jar is not part of this runtime", andruna-launch exits 3);
crates/andruna-launch/res/strings.en.txt "host_failed"; app-sweep.md
"First results"; roadmap phases 2 and 3 exit criteria.
Input: docs/plan/phase3/compositor.md, input-framework.md "Not done".
Notifications: ui/README.md "Notifications"; ADR 0096 (merge 2a85b1e,
crates/andruna-sysd/tests/notification.rs). Clipboard and pickers:
docs/plan/phase4/clipboard-and-files.md "The Java side" (merge a55b96d)
and "Not done".
Google services: docs/spec/07-google-services.md; roadmap phase 7.
Native code: roadmap phase 5; crates/andruna-pkg/src/apk.rs (ABI policy:
x86_64 preferred and arm64-v8a accepted on x64, arm64-v8a on ARM64;
IncompatibleAbi otherwise).
Media and devices: roadmap phase 6.
Install progress: pkg.md "Not done / next".
App page: ui/README.md "App page"; ui/src/Andruna.Manager/Pages/AppPage.xaml.
Updates: roadmap phase 8 (self-update); installer keeps %LOCALAPPDATA%\Andruna.
Reinstall: e2e.md "Not done / not verified".
adb: docs/spec/01-product.md P-40 (L). -->

## Known issues

- **Installing Andruna can be slow with an antivirus.** The Andruna
  installer sometimes takes up to a minute instead of 10 to 30 seconds,
  most likely because the antivirus scans the new files. It finishes; wait
  for it. Installing an app usually takes about a second.
- **"Unknown publisher" warning.** The preview is signed with the project's
  own certificate, which Windows does not know. Windows SmartScreen may
  warn before the installer runs. See [Installing Andruna](install.md).
- **Signatures.** APK signature schemes v1, v2, v3 and v3.1 are checked.
  Scheme v4 and DSA keys are not supported yet.
- **Tested machines.** x64 was tested on a development PC and on CI
  machines; ARM64 only on CI machines, not on a physical ARM64 PC.
- This guide has no screenshots yet.

<!-- Slow installs: e2e.md "Times" (silent install 8.4 to 65.0 s; CI
15.2 to 30.5 s). App installs: pkg.md "Install time: no directory renames"
(0.5 to 1.8 s after the fix on main 6dc56d1).
Certificate: installer/README.md "Signing" (self-signed development
certificate). Signatures: pkg.md "Signatures v2/v3 (and v1)".
Tested machines: e2e.md "In CI on x64 and ARM64" and "Not done / not
verified". -->
