# Privacy

[עברית](../he/privacy.md) | [User guide](README.md)

- **No telemetry.** Andruna collects no usage data, no crash data and no
  identifiers, and has no setting for it because there is nothing to turn
  on.
- **No connections of its own.** The Andruna app and the Andruna service do
  not connect to the internet: no update checks, no accounts, no
  advertising. (This preview has no automatic updates and no Google
  services.)
- **Apps you install** may use the network if they declare Android's
  Internet permission. What they send is up to them and their developer's
  privacy policy. Andruna's isolation keeps them away from your files and
  from other apps ([Permissions and isolation](permissions-and-isolation.md)).
- **Problem reports** are files you save and send yourself
  ([Reporting a problem](reporting-problems.md)). Nothing is sent
  automatically.
- **Your data stays on your PC**, in your user profile
  ([Where your data lives](data.md)).

If a later version adds anything that sends data (for example update
checks or optional crash reports), it will be off until you turn it on,
and this page will say exactly what is sent.

## App keys and app data on your disk

Andruna protects what apps keep on your PC by itself; there is nothing
to set up.

- **App keys.** Many apps keep keys in Android's keystore, for sign-ins
  and to encrypt their own data. Andruna keeps those keys in your PC's
  security chip (TPM) when it has one, so they cannot be copied off the
  PC. Without a TPM, Windows protects them with your Windows sign-in
  (DPAPI). The Diagnostics page shows which one your PC uses.
- **App data.** Each app's data folder is encrypted with Windows' file
  encryption (EFS) on the editions of Windows that offer it. A copy of
  the disk or of your user profile cannot be read without your Windows
  password. On Windows Home, or where a policy turns EFS off, app data is
  not encrypted, and the Diagnostics page says so.
- **What this does not protect against.** Programs that run under your
  own Windows account can read app data as you can, and can ask Windows
  to use your keys. Programs with administrator rights can read
  everything. Andruna cannot stop either; only install programs you
  trust.
- **If your Windows password is reset** (by someone else, rather than
  changed by you), Windows can no longer decrypt the app data and the
  keys protected by your sign-in. The first time EFS is used, Windows
  offers to back up your file encryption key; that backup lets you
  recover the data.
- **If the security chip is reset**, or you move your user profile to
  another PC, the apps' keys are gone: apps ask you to sign in again,
  and data an app encrypted with such a key cannot be read any more.

<!-- Sources: no HTTP or socket client in ui/src or crates/andruna-sysd/src
(the only network code is crates/andruna-lx/src/inet, the sockets of guest
apps); docs/spec/01-product.md M-5 (telemetry off by default); self-update:
roadmap phase 8; Google services: roadmap phase 7; INTERNET capability:
crates/andruna-sysd/src/appcontainer/mod.rs capabilities_for. The promise
in the last paragraph follows 01-product.md M-5 (off by default); the
maintainer should confirm it (preview checklist, open questions).
App keys and app data: ADR 0091 (crates/andruna-keystore, keys in the TPM
or the software key storage provider), ADR 0092 (EFS on data\<package>,
crates/andruna-sysd/src/appcontainer/mod.rs encrypt_data_dir; what the
user's own processes can still read: tests/appcontainer.rs
data_at_rest_and_what_the_user_can_still_read); Diagnostics:
crates/andruna-sysd/src/protection.rs. -->
