# Permissions and isolation

[עברית](../he/permissions-and-isolation.md) | [User guide](README.md)

## Each app in its own box

Every Android app you install gets its own Windows **AppContainer**: a
sandbox that Windows itself enforces, the same kind Windows uses for apps
from the Microsoft Store. The app's process runs inside it with low rights.
In plain terms:

- The app can read and write **only its own data folder**. It can read its
  own installed files and Andruna's runtime files, and nothing else on
  your disk.
- It **cannot see your documents, pictures or other folders**, and it
  cannot see the data of other Android apps.
- It cannot change Andruna or Windows.
- If something goes wrong when Andruna sets up the sandbox, the app does
  not start. Andruna never falls back to running an app without it.

When an app should open one of your files, Windows' own file dialog
opens, outside the app's box, and the app gets only the file you chose.

## Permissions

Android apps declare the permissions they want. Andruna shows them in the
install dialog and on the app's page.

- **Internet.** An app that declares the Internet permission may use the
  internet and your local network, as on a phone. An app without it has
  no network access at all. Details: [Privacy](privacy.md#what-network-access-apps-get).
- **Microphone.** Andruna asks you in a dialog the first time an app
  wants it, and Windows' own privacy settings for Andruna apply as well:
  both must allow it. Andruna's service opens the microphone for the app;
  the app itself gets no access to the device.
- **Location.** Asked for the same way; you can allow only an approximate
  location (within about 2 km). Andruna's service asks Windows for the
  position, so Windows' location setting applies too. When Windows has
  no position, you can choose one by hand; apps can see that a chosen
  location was set by hand. Apps never get your location in the
  background ("Allow all the time" is not offered).
- **Nearby devices (Bluetooth).** Asked for the same way. Andruna's
  service uses the PC's Bluetooth for the app; apps cannot switch it on
  or off.
- **Camera.** Not available yet.
- **Other permissions** are granted when the app is installed.

## What isolation does not cover

- Andruna protects your PC from apps; it does not make a malicious app
  safe to use. Its own data inside its box, and what you type into it, is
  still the app's.
- Install apps only from sources you trust. Andruna checks that a package
  was not changed since the developer signed it, and that updates come from
  the same developer, but it cannot tell whether the developer is honest.

<!-- Sources: docs/spec/04-security.md "Isolation: one AppContainer per
package", "Honest limits, stated to users" (the first preview ships with
isolation on); crates/andruna-sysd/src/appcontainer/mod.rs (data directory
DACL, APK directory read-only, andrunaRuntime capability, "nothing falls back
to running outside the container", capabilities_for: INTERNET to
internetClient and privateNetworkClientServer, ADR 0100);
docs/plan/phase2/app-lifecycle.md (token SID checked); docs/plan/phase4/e2e.md
step 5; spike S7 docs/plan/spike-results/S7.md. File dialog:
docs/plan/phase4/clipboard-and-files.md. Permission dialog: ui/README.md
"System dialogs". Camera, microphone, location: roadmap phase 6. Package
trust: docs/plan/phase2/pkg.md "Signatures". -->
