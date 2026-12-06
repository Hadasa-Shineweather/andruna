# 0174 - Installer of record set by the user

**Status:** accepted by the maintainer, 2026-12-05 (approved for
implementation 2026-12-06)

## Context
Andruna installs apps from files the user chose, so the platform answers
an app that asks who installed it as Android answers for an app installed
by adb: no installer. Some apps check their own install source and refuse
to start, or show a dialog that sends the user to Google Play, when the
answer is not Google Play. Rule 2 of the
[compatibility policy](../spec/06-compatibility-policy.md) (honest
results) forbids reporting an installer that did not install the app.
The maintainer decided one exception, and that the project learns which
apps need it from automatic reports.

## Decision
1. **A per-app setting, for every app.** "Set as installed from Google
   Play" is in the settings of every app in the management app. Andruna
   excludes no category; the user decides.
2. **A curated global list.** `installer-allowlist.json` in the repository
   lists apps set this way for every user: package, signing certificate
   SHA-256, date and issue number. The maintainer adds entries by hand from
   the reports; nothing is added automatically. An entry applies only when
   the installed app's signing certificate matches the one it names. The
   user can turn the setting off for any app, including one on the list.
   The list ships inside each signed release; there is no background
   download.
3. **Automatic reports.** Changing the setting, by hand or by trying it
   from the suggestion dialog, sends a report with no opt-out and no
   per-send prompt, as disclosed in the install terms. The reports are
   published as public issues in `abaye123/andruna`; an issue opens from
   the first report.
4. **No global switch** that reports Google Play as the installer of
   every app.

### What the framework returns when the setting applies

| Query | Value |
| --- | --- |
| `getInstallerPackageName`, `InstallSourceInfo.getInstallingPackageName` | `com.android.vending` |
| `getInitiatingPackageName` | `com.android.vending` |
| `getInitiatingPackageSigningInfo` | `null` |
| `getOriginatingPackageName` | unchanged |
| `getPackageSource` | `PACKAGE_SOURCE_STORE` |
| `getUpdateOwnerPackageName` | `null` |

When it does not apply, the answers stay those of a package installed from
a file (no installer, `PACKAGE_SOURCE_UNSPECIFIED`). Install and update
still go through Andruna's installer. The system server
(`PackageManagerService`) keeps the setting per package in its data; it
survives restarts and is cleared when the package is uninstalled. sysd and
the management app exchange it over their IPC.

### What it does not change
The value stays on the PC. Andruna never sends it to Google and never
presents it as a licence, a purchase or a Play Integrity verdict. Licence
checks and Play Integrity keep their honest results; the setting's text
says that apps relying on them, such as most banking and payment apps,
will still refuse.

### Detection and the suggestion dialog
The primary signal is the app asking for its own install source while the
setting is off. Within about 10 seconds (a parameter) one of these follows:
`store_intent` (the app opened its own Google Play details page),
`text` (a new dialog, activity or toast whose view tree has text such as
"install from Google Play"; the check runs in Andruna's framework code in
the app process and no text leaves the PC) or `exit` (the process exited,
or the launcher activity finished before another activity showed). The
management app then offers, at most once per version code, to try the
setting: Try (turn it on and restart the app), Not now, Don't ask again
for this app. If the app used Play Integrity before, the dialog says the
setting may not help. After the restart, or after a manual change at the
next launch, `helped` is `yes` if no signal returned and a non-launcher
activity showed, `no` if a signal returned, otherwise `unknown`.

### The report
`POST /installer` on the report worker of
[ADR 0161](0161-reports-sent-from-the-app.md), with the same
`X-Report-Key`. The JSON body has exactly these fields; any other field is
rejected with 400:

| Field | Value |
| --- | --- |
| `package` | Android package name |
| `version_code` | positive integer |
| `cert_sha256` | 64 lowercase hex digits |
| `andruna_version` | Andruna's version |
| `trigger` | `dialog` or `setting` |
| `signals` | subset of `store_intent`, `text`, `exit` (dialog only) |
| `helped` | `yes`, `no` or `unknown` |

One issue per package and version code, found by the marker
`<!-- andruna-installer:<package>:<version_code> -->` on its first line
(Workers KV maps the marker to the issue number, falling back to a scan),
labels `installer-source` and `from-app`. A repeat updates the issue's
counters (yes, no, unknown, dialog, setting, and the 12-digit certificate
prefixes seen, with a certificate that differs from the majority flagged);
no comment per report. Rate limits per IP: one report per package, version
code and `helped` per day, and at most 20 installer reports per day. The IP
is used only for these limits and never stored with the report. The issue
shows the package, version code, certificate digest, Andruna versions and
counters, and no user, device or IP identifier. The management app sends
through its `ReportClient` with no review screen; a report that cannot be
sent waits in a small file queue and is retried at the next start, at most
3 attempts, then dropped.

## Consequences
- Apps that only check their install source can start; apps that rely on
  server-side checks still refuse, and the setting says so.
- Developers who use the install source as a signal may see it set for
  installs that did not come from Google Play; this is the user's decision,
  and reports show which apps are affected.
- The privacy promise changes: Andruna now sends one kind of report
  without a per-send choice. The privacy pages, the terms (shown by the
  installer and linked from About) and the release notes say so.
- The issue for a rarely used app is public and names it with its version
  and certificate digest, with no user identifier.
- The maintainer curates `installer-allowlist.json` by hand and reviews the
  reports; a list entry stops applying when the developer changes the
  signing certificate.
