# Reporting a problem

[עברית](../he/reporting-problems.md) | [User guide](README.md)

Before you report, check [What works and what does not yet](status.md):
some things are expected not to work in this version.

## The quick way

1. Open Andruna and go to **Diagnostics**, then choose **Report a
   problem**. From a crash dialog, **Report a problem** does the same for
   the app that stopped.
2. Andruna shows you exactly what will be shared: the text of the new
   issue (Andruna and Windows versions, processor, the app and the crash
   when there is one, and a short excerpt of the log) and the summary of
   the problem report. Your user name, your PC's name, e-mail addresses
   and the folders of your user profile are replaced in both.
3. Choose **Save report and open GitHub**. Andruna saves the problem report
   (`.zip`) and shows it in File Explorer, then opens a new issue on
   GitHub in your browser with that text filled in.
4. Andruna does not attach the `.zip` by itself, and the browser cannot
   do it for you. Drag the `.zip` from File Explorer into the issue's text
   box (the issue starts with a "Problem report" section that asks for
   it): it has the full logs the maintainer needs. Then describe what you
   did and what happened, and submit. You need a GitHub account to
   submit; Andruna never signs in or sends anything itself.

To suggest a feature, choose **Suggest a feature** on the Diagnostics
page: it opens a new feature request with your versions filled in.

## The problem report

**Save problem report** on the Diagnostics page saves the same `.zip`
wherever you choose. It contains:

- `summary.txt`: the date, the versions of Andruna and Windows, the
  processor architecture, the state of the service, the recent app crashes
  and, for each app, the missing functions it called most;
- the `logs` folder: Andruna's logs (`sysd.log`, `host.log` and their older
  copies).

Personal data is replaced in both, as above. It contains **no app data**:
no files, settings or sign-ins of your apps. The logs do contain the names
of your installed apps and the text apps write to their log, which can
include anything an app chose to print. Open the `.zip` and look before
you send it if you are unsure. Issues on GitHub are public.

Nothing is sent automatically. The file stays on your PC until you attach
it yourself.

## Without the Andruna app

Open an issue at <https://github.com/abaye123/andruna/issues/new/choose>
and include what you did, what you expected and what happened, the app's
name and where the APK came from (a link if it is public), and the
problem report if you have one. You can write in English or Hebrew.

## What the maintainer does with it

When an app or Andruna crashes, the log records, for each step of the
crash, which file it was in and where. Release builds ship without their
debugging information to keep the download small. For every release that
information is kept separately, in a **symbol archive** per processor
architecture that is not part of the installer. The maintainer runs the
problem report through it and gets the exact place in the source code. You
do not need to download or install anything for this.

<!-- Sources: ui/README.md "Diagnostics" and "Crash dialog";
ui/src/Andruna.Manager.Core/Diagnostics/IssueReport.cs (Redactor: profile
paths, e-mail addresses, SIDs, user and machine names; IssueLink: title,
body, labels bug or enhancement, at most 8000 characters; LogExcerpt: the
last 30 warnings, errors and lines naming the app);
ui/src/Andruna.Manager.Core/ViewModels/DiagnosticsViewModel.cs
PrepareReportAsync, SaveReportAsync (logs redacted line by line);
ui/src/Andruna.Manager/Pages/DiagnosticsPage.xaml.cs ReportAsync (preview
dialog, report saved under %LOCALAPPDATA%\Andruna\diagnostics\reports and
shown in Explorer, browser opened at the issue link). Issue forms:
.github/ISSUE_TEMPLATE. Symbol archive: installer/README.md "Symbol
archive", docs/plan/phase4/symbols.md (ADR 0063). -->
