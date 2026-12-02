# Reporting a problem

[עברית](../he/reporting-problems.md) | [User guide](README.md)

Before you report, check [What works and what does not yet](status.md):
apps that need Google services, web pages inside the app, a microphone
or native code are expected not to work in this preview.

## 1. Save a problem report

1. Open Andruna and go to **Diagnostics**. (From a crash dialog,
   **Report a problem** takes you there with the app selected.)
2. Choose **Save problem report** and save the `.zip` file.

The file contains:

- `summary.txt`: the date, the versions of Andruna and Windows, the
  processor architecture, the state of the service, the recent app crashes
  and, for each app, the missing functions it called most;
- the `logs` folder: Andruna's logs (`sysd.log`, `host.log` and their older
  copies).

It contains **no app data**: no files, settings or sign-ins of your apps.
The logs do contain the names of your installed apps and the text apps
write to their log, which can include anything an app chose to print. Open
the `.zip` and look before you send it if you are unsure.

Nothing is sent automatically. The file stays on your PC until you attach
it yourself.

## 2. Report it

Open an issue on the project's GitHub page,
<https://github.com/abaye123/andruna/issues>, and include:

- what you did, what you expected and what happened;
- the app's name and where the APK came from (a link if it is public);
- the problem report `.zip`.

You can write in English or Hebrew.

## What the maintainer does with it

When an app or Andruna crashes, the log records, for each step of the
crash, which file it was in and where. Release builds ship without their
debugging information to keep the download small. For every release that
information is kept separately, in a **symbol archive** per processor
architecture that is not part of the installer. The maintainer runs the
problem report through it and gets the exact place in the source code. You
do not need to download or install anything for this.

<!-- Sources: ui/README.md "Diagnostics" and "Crash dialog";
ui/src/Andruna.Manager.Core/ViewModels/DiagnosticsViewModel.cs SaveReportAsync
(summary.txt with versions, OS architecture, service, crashes, top 100 missing
functions per app; logs/*.log*); strings DiagReportSavedMessage.
App output in the log: docs/plan/phase2/app-lifecycle.md (output through
sysd's pipes into its log), docs/plan/phase4/symbols.md "Crash report
frames". No upload: no network client in ui/src. Symbol archive:
installer/README.md "Symbol archive", docs/plan/phase4/symbols.md (cargo xtask
symbolize accepts a problem-report.zip; ADR 0063). Issue tracker URL: the
repository's origin; whether issues are enabled is an open question in
docs/release/preview-checklist.md. -->
