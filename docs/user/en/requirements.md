# System requirements

[עברית](../he/requirements.md) | [User guide](README.md)

| | Requirement |
| --- | --- |
| Windows | Windows 11 (build 22000 or later). Windows 10 is not supported; the installer stops with a message on older Windows. |
| Processor | 64-bit: x64 (Intel or AMD) or ARM64. One installer contains both; it installs the build for your processor. |
| Account | A normal user account. No administrator rights are needed; Andruna is installed for your user only. |
| Disk space | About 245 MB for the installer download, and about 615 MB once installed (x64: 614 MB, ARM64: about 600 MB), most of it Android's runtime and framework prepared for your PC during the install (measured on the first release candidate; this version adds web pages and native code and is somewhat larger). Each app needs room for its package and its compiled code, often two to three times the size of the APK. We suggest at least 1 GB free. |
| Memory | At least 8 GB of RAM; 16 GB recommended if you want to run several apps next to other programs. Measured on an x64 PC with apps in their windows: Andruna's service with Android's system services used about 180 MB of private memory, and each app with its window about 170 to 200 MB more (Notally, 2048), so one open app came to about 350 to 375 MB. Apps with large pictures or games use more; graphics memory is not included. |
| Graphics | A graphics processor with Direct3D 11. Android apps draw through Direct3D 11 into their windows. |
| Web pages in apps | Microsoft Edge WebView2 Runtime, which is part of Windows 11. |
| Microphone | Optional. Apps record only after you allow it, in Andruna and in Windows' privacy settings. |
| Internet | Andruna itself does not need a connection. Apps you install may. |
| Languages | English and Hebrew. Andruna follows the Windows display language, or the language you choose in Settings. |

Nothing of Andruna runs until you open Andruna or an app. After you close
the last Android app and the Andruna app, Andruna's service and Android's
system services keep running for 45 seconds, so an app you open again
starts fast, and then stop by themselves. While they are stopped, alarms
that apps set do not go off.

<!-- Windows 11 check: installer/andruna.nsi (${AtLeastBuild} 22000,
NeedsWindows11). Processor: installer/README.md ("Refuses to run ... when it
has no build for the PC's processor"), docs/spec/00-overview.md non-goals (no
32-bit). Per user: installer/README.md (RequestExecutionLevel user).
Sizes: the signed release-candidate build of 2498431 (installer 243.4
MiB; x64 installed with both images 613.7 MiB, measured from the staged
payload after andruna-sysd --prepare-runtime); ARM64: docs/plan/phase4/e2e.md
"The framework in the installer" (602 MiB in CI); app example: Binary Eye 7.2 MiB
APK, 12.6 MiB odex (e2e.md "Times"). 1 GB is a suggestion, not a
measurement.
Memory: docs/plan/phase4/memory.md "Apps with a window" (2026-12-02,
x64, the release-candidate payload of 2498431 with a private root,
app-sweep --stage window: sysd 30 MiB private working set with the
compositor, servicemanager 8.6, andruna_inputd 10.0, system server 127.4,
Notally 169.6, 2048 200.6; one app 345 to 377 MiB in all, commit about
0.86 to 0.9 GB). 8 GB minimum and 16 GB recommended are proposals from
that measurement, not tested minimums (preview checklist R16 and open
question 3, now decided).
Graphics: ADR 0029 (ANGLE on Direct3D 11), ADR 0085.
Internet: no network client in ui/src or crates/andruna-sysd; see privacy.md.
Background: ADR 0132 (sysd stops 45 s after the last app process and
client connection end; the system server does not count as activity and
stops with sysd), crates/andruna-sysd/src/activity.rs, supervisor.rs;
alarms: ADR 0105 "No wakeups". -->
