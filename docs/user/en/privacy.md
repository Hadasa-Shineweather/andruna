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

<!-- Sources: no HTTP or socket client in ui/src or crates/andruna-sysd/src
(the only network code is crates/andruna-lx/src/inet, the sockets of guest
apps); docs/spec/01-product.md M-5 (telemetry off by default); self-update:
roadmap phase 8; Google services: roadmap phase 7; INTERNET capability:
crates/andruna-sysd/src/appcontainer/mod.rs capabilities_for. The promise
in the last paragraph follows 01-product.md M-5 (off by default); the
maintainer should confirm it (preview checklist, open questions). -->
