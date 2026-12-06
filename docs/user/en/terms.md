# Terms

[עברית](../he/terms.md) | [User guide](README.md)

The installer shows these terms before Andruna is installed. Andruna is
free software under the GNU Affero General Public License, version 3; the
terms below describe what Andruna sends, not your rights to the software.

**Automatic reports about the "installed from Google Play" setting.**
When you turn the "Set as installed from Google Play" setting on or off
for an app, or Andruna suggests it and you try it, Andruna automatically
sends a short report to Andruna's report service. The report contains
only: the app's package name, its version code, the fingerprint
(SHA-256) of the app's signing certificate, the Andruna version, how the
setting was changed (from the suggestion or by hand), which signs of an
install-source check Andruna saw, and whether the app then got past the
check. It contains no name, account, device identifier, log or content
from the app. The report service publishes the reports, grouped per app
and version, as a public issue on GitHub. The service sees your internet
address and uses it only to limit how many reports one network sends;
it does not store it with the report. These reports are part of using
Andruna and cannot be turned off; if you do not want them, do not use
this setting.

See also [Privacy](privacy.md).

<!-- Sources: the clause is the maintainer's text of 2026-12-05
(docs/decisions/0174-installer-of-record-set-by-the-user.md); the same
text is in installer/lang/en-US.nsh. -->
