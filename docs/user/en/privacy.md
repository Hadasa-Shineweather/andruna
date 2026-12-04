# Privacy

[עברית](../he/privacy.md) | [User guide](README.md)

- **No telemetry.** Andruna collects no usage data, no crash data and no
  identifiers, and has no setting for it because there is nothing to turn
  on.
- **No connections of its own**, with two exceptions you start yourself.
  The Andruna app and the Andruna service do not connect to the internet:
  no update checks, no accounts, no advertising. (This version has no
  automatic updates and no Google services.) The exceptions:
  - When you choose a location by hand and open the map, the Andruna app
    loads the map's pictures from OpenStreetMap while you look at it, so
    OpenStreetMap sees your internet address and the area you look at.
    The list of cities works without the internet.
  - When you choose **Send report** and then **Send**, the Andruna app
    sends that one report to Andruna's report service, which publishes it
    as a **public** issue on GitHub. Before that, Andruna shows you
    exactly what will be sent, and you can leave the log out. The report
    service sees your internet address (it uses it only to limit how many
    reports one network sends, for an hour). See
    [Reporting a problem](reporting-problems.md).
- **Apps you install** may use the network if they declare Android's
  Internet permission. What they send is up to them and their developer's
  privacy policy. Andruna's isolation keeps them away from your files and
  from other apps ([Permissions and isolation](permissions-and-isolation.md)).
- **Problem reports** are sent only when you choose to: either a file you
  save and attach yourself, or a report you review and send from the app
  ([Reporting a problem](reporting-problems.md)). Nothing is sent
  automatically, not even after a crash.
- **Your data stays on your PC**, in your user profile
  ([Where your data lives](data.md)).

If a later version adds anything that sends data (for example update
checks or optional crash reports), it will be off until you turn it on,
and this page will say exactly what is sent.

## What network access apps get

Andruna gives each app the network access its Android permissions give
on a phone, and Windows enforces it:

- **Apps with Android's Internet permission** can reach the internet and
  devices on your local network (a printer, a TV, a home server), as on a
  phone. What counts as your local network is up to Windows: on a network
  you marked as **Private** in Windows, the devices on it are your local
  network; on a **Public** network (a café, an airport) apps can still
  connect out, but other devices there cannot connect to an app.
- **Apps without the Internet permission** have no network at all: they
  cannot connect anywhere or look up any address, exactly as on a phone.
- **Apps cannot reach programs on your PC through the network**, such as
  a local web server or another program's local interface, and those
  programs cannot reach the apps. Apps cannot reach each other this way
  either; an app's own parts can talk to each other.
- **No firewall pop-ups.** An app that runs a small server of its own
  does not make Windows Defender Firewall ask you anything; Windows
  decides from the app's permissions.

## App keys and app data on your disk

Andruna protects the keys apps keep on your PC by itself; there is
nothing to set up.

- **App keys.** Many apps keep keys in Android's keystore, for sign-ins
  and to encrypt their own data. Andruna keeps those keys in your PC's
  security chip (TPM) when it has one, so they cannot be copied off the
  PC. Without a TPM, Windows protects them with your Windows sign-in
  (DPAPI). The Diagnostics page shows which one your PC uses.
- **App files are not encrypted.** Each app's data folder is protected
  from other apps, but not from programs that run under your own Windows
  account: they can read app files as you can, and can ask Windows to use
  your keys. Programs with administrator rights can read everything, and
  a copy of your disk or user profile contains the app files. Andruna
  does not encrypt app files, so that you never lose them; secrets an app
  keeps with its keystore keys stay protected. Only install programs you
  trust.
- **If the security chip is reset**, or you move your user profile to
  another PC, the apps' keys are gone: apps ask you to sign in again,
  and data an app encrypted with such a key cannot be read any more. App
  files themselves are not affected.

<!-- Sources: no HTTP or socket client in crates/andruna-sysd/src (the
only network code is crates/andruna-lx/src/inet, the sockets of guest
apps); the manager's only HTTP client is
ui/src/Andruna.Manager.Core/Diagnostics/ReportSender.cs ReportClient, used
only by the Send button of the review dialog (ADR 0161; the worker:
services/report-worker, rate limit keys in src/report.js rateLimits); docs/spec/01-product.md M-5 (telemetry off by default); self-update:
roadmap phase 8; Google services: roadmap phase 7; INTERNET capability:
crates/andruna-sysd/src/appcontainer/mod.rs capabilities_for. The promise
in the last paragraph follows 01-product.md M-5 (off by default); the
maintainer should confirm it (preview checklist, open questions).
App keys and app files: ADR 0091 (crates/andruna-keystore, keys in the
TPM or the software key storage provider), ADR 0092 (no directory
encryption; what the user's own processes can read:
crates/andruna-sysd/tests/appcontainer.rs
data_at_rest_and_what_the_user_can_still_read); Diagnostics:
crates/andruna-sysd/src/protection.rs.
Network access: docs/spec/04-security.md "Network access", ADR 0100
(INTERNET gives internetClient and privateNetworkClientServer; without it
EACCES / UnknownHostException), ADR 0101 (loopback within the package, no
exemption, no firewall prompt); verified by
crates/andruna-sysd/tests/appcontainer_network.rs. -->
