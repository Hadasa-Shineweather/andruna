# Andruna

Andruna runs Android applications on Windows 11 as ordinary Windows programs:
no emulator, no virtual machine, no Android image to boot.

Each app runs in its own Windows process, with its own window, Start menu
entry, taskbar icon and Windows notifications. Inside that process run
Android's own runtime (ART) and framework, built from the Android Open Source
Project. Everything between them and Windows is Andruna's own code, written in
Rust.

> **Status: first public alpha (0.1.0-alpha.1, released 2026-12-03).** Android
> apps install and open in their own windows on Windows 11 x64 and ARM64,
> each in its own AppContainer, with sound, the microphone (after you
> allow it), web pages through WebView2 and native code (64-bit ARM code
> translated on x64 PCs). Apps can use the PC's location, Bluetooth and,
> through Android's older camera interface, its camera, after you allow
> it. There are no Google services and no sensors yet. See
> [what works and what does not yet](docs/user/en/status.md) and the
> [release checklist](docs/release/preview-checklist.md).

## Using Andruna

The user guide is in [English](docs/user/en/README.md) and
[Hebrew](docs/user/he/README.md) (עברית): system requirements, installing
and uninstalling, installing apps, the Andruna app, permissions and
isolation, where data lives, reporting a problem, privacy.

## Goals

- **Native speed and low overhead.** A shared boot image, a pool of pre-warmed
  processes, Binder over shared memory, zero-copy graphics and video.
- **Feels like Windows.** Real resizable windows, Mica, Snap Layouts, dark mode
  and accent color from Windows, Windows notifications, share and drag and drop.
- **Safe by default.** Every app runs in its own AppContainer.
- **x64 and ARM64 from day one.** On Windows on ARM, arm64 apps run natively.
- **Honest.** Applications get the operation they asked for, and never a
  result that did not happen.

## Documentation

| Document | Contents |
| --- | --- |
| [Overview](docs/spec/00-overview.md) | Vision, goals, non-goals, decisions |
| [Product](docs/spec/01-product.md) | Users, requirements, user flows |
| [Architecture](docs/spec/02-architecture.md) | Process model, layers, data on disk |
| [Components](docs/spec/03-components.md) | Every component and its interfaces |
| [Security](docs/spec/04-security.md) | Isolation, permissions, trust |
| [Performance](docs/spec/05-performance.md) | Targets and how they are measured |
| [Compatibility policy](docs/spec/06-compatibility-policy.md) | What "behave like Android" means here |
| [Google services](docs/spec/07-google-services.md) | The three tiers |
| [Build, test and CI](docs/spec/08-build-test-ci.md) | Toolchain, test layers, CI |
| [Roadmap](docs/plan/roadmap.md) | Phases and exit criteria |
| [Release checklist](docs/release/preview-checklist.md) | What must be true before the first public release, with evidence |
| [Spikes](docs/plan/spikes.md) | Prototypes that settle the hard questions first |
| [Decisions](docs/decisions/) | Architecture decision records |
| [Open questions](docs/open-questions.md) | What is still undecided |

## License

Andruna is licensed under the GNU Affero General Public License, version 3
only (AGPL-3.0-only), with an additional permission for the Windows App SDK.
See [LICENSING.md](LICENSING.md) and
[ADR 0018](docs/decisions/0018-project-license-agpl.md). Contributions are
accepted under the [Contributor License Agreement](CLA.md). Third-party
dependencies stay permissively licensed
([ADR 0006](docs/decisions/0006-open-source-permissive-dependencies.md)).

Android is a trademark of Google LLC. Andruna is not affiliated with Google or
Microsoft.
