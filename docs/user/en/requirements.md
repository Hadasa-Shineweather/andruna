# System requirements

[עברית](../he/requirements.md) | [User guide](README.md)

| | Requirement |
| --- | --- |
| Windows | Windows 11 (build 22000 or later). Windows 10 is not supported; the installer stops with a message on older Windows. |
| Processor | 64-bit: x64 (Intel or AMD) or ARM64. One installer contains both; it installs the build for your processor. |
| Account | A normal user account. No administrator rights are needed; Andruna is installed for your user only. |
| Disk space | About 185 MB for the installer download, and about 360 MB once installed (x64: 358 MB, ARM64: 371 MB). Each app needs room for its package and its compiled code, often two to three times the size of the APK. We suggest at least 1 GB free. |
| Memory | No minimum has been measured yet. A small test program running in Andruna used about 80 MB of private memory. We suggest 8 GB of RAM. |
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
Memory: docs/plan/phase2/app-lifecycle.md "Numbers" (idle app: private
working set 79.0 MiB with the boot image view). 8 GB is a suggestion, not a
measurement (open question for the maintainer, see
docs/release/preview-checklist.md).
Graphics: ADR 0029 (ANGLE on Direct3D 11).
Internet: no network client in ui/src or crates/andruna-sysd; see privacy.md.
Idle stop: crates/andruna-sysd/src/lib.rs DEFAULT_IDLE_TIMEOUT (30 s),
crates/andruna-sysd/src/activity.rs. -->
