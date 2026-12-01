# System requirements

[עברית](../he/requirements.md) | [User guide](README.md)

| | Requirement |
| --- | --- |
| Windows | Windows 11 (build 22000 or later). Windows 10 is not supported; the installer stops with a message on older Windows. |
| Processor | 64-bit: x64 (Intel or AMD) or ARM64. One installer contains both; it installs the build for your processor. |
| Account | A normal user account. No administrator rights are needed; Andruna is installed for your user only. |
| Disk space | About 185 MB for the installer download, and about 360 MB once installed (x64: 358 MB, ARM64: 371 MB). Each app needs room for its package and its compiled code, often two to three times the size of the APK. We suggest at least 1 GB free. |
| Memory | At least 8 GB of RAM; 16 GB recommended if you want to run several apps next to other programs. Andruna's service uses about 45 MB while it runs. Measured on an x64 PC with one test app: Android's system services and the app together used about 390 MB of private memory, and each further app is expected to add about 175 MB. These apps had no window; apps with windows will need more and are not measured yet. |
| Graphics | Android apps will draw through Direct3D 11. This preview does not open app windows yet. |
| Internet | Andruna itself does not need a connection. Apps you install may. |
| Languages | English and Hebrew. Andruna follows the Windows display language, or the language you choose in Settings. |

Nothing of Andruna runs when no app and no Andruna window is open: its
service stops itself 30 seconds after the last app or window closes.

<!-- Windows 11 check: installer/andruna.nsi (${AtLeastBuild} 22000,
NeedsWindows11). Processor: installer/README.md ("Refuses to run ... when it
has no build for the PC's processor"), docs/spec/00-overview.md non-goals (no
32-bit). Per user: installer/README.md (RequestExecutionLevel user).
Sizes: docs/plan/phase4/e2e.md "In CI on x64 and ARM64" (installer 184.9 MiB,
installed 358.0 MiB x64 and 371.2 MiB ARM64); app example: Binary Eye 7.2 MiB
APK, 12.6 MiB odex (e2e.md "Times"). 1 GB is a suggestion, not a
measurement.
Memory: docs/plan/phase4/memory.md (2026-12-01, x64, headless test with
one app and no window: idle 43 MiB private working set; with the system
server and the app 387 MiB private working set, about 1 GB commit; app
process 173 MiB). 8 GB minimum and 16 GB recommended are proposals from
that measurement, not tested minimums (preview checklist R16 and open
question 3).
Graphics: ADR 0029 (ANGLE on Direct3D 11).
Internet: no network client in ui/src or crates/andruna-sysd; see privacy.md.
Idle stop: crates/andruna-sysd/src/lib.rs DEFAULT_IDLE_TIMEOUT (30 s),
crates/andruna-sysd/src/activity.rs. -->
