# 0101 - Loopback stays within the package; no loopback exemption

**Status:** accepted by the maintainer, 2026-12-01 (proposed 2026-12-01)

## Context
On Android every app with `INTERNET` can connect to any listening socket
on `127.0.0.1` or `::1`: its own, another app's, or a system daemon's.
Windows isolates AppContainers on loopback: a process in a container
cannot connect to a loopback server of another container or of an
ordinary program, and they cannot connect to its servers, unless the
container is exempted (`NetworkIsolationSetAppContainerConfig`, the
setting `CheckNetIsolation LoopbackExempt` changes). An exemption admits
loopback in both directions with every program on the PC.

Measured with `crates/andruna-sysd/tests/appcontainer_network.rs`
(Windows 11 Pro 10.0.26300, containers with `INTERNET`'s capabilities):

| From | To a listener on loopback in | Result |
| --- | --- | --- |
| An app process | the same process (`127.0.0.1`, `::1`, the wildcard addresses) | works |
| An app process | another process of the same package | works |
| An app process | another package's process | fails: `ETIMEDOUT` after about 1 s |
| An app process | a program outside any container | fails: `ETIMEDOUT` after about 1 s |
| A program outside any container | an app process | fails (time-out) |

Windows drops the blocked connection; there is no refusal, so the guest
sees Windows' loopback retry give up after about a second.

Listening sockets: an app listening on `0.0.0.0` or `::` in its container
brought up no Windows Defender Firewall prompt and created no firewall
rule (no window appeared during the probe, `Get-NetFirewallRule` showed
nothing for the program, notifications on listen were enabled for every
profile). Inbound connections to an AppContainer are decided by its
capabilities, not by the per-program prompt.

## Decision
- Andruna does not exempt any package from loopback isolation. Many
  desktop programs run unauthenticated local servers (development
  servers, local administration interfaces of other applications); an
  exemption would open them to every Android app, which a phone never
  allows, and would let any program on the PC reach an app's local
  servers.
- Within a package, loopback works as on Android, across all of the
  package's processes (they share one container).
- No firewall rule is created for apps, and no prompt is expected.

## Consequences
- Deviation from Android: apps cannot talk to each other over loopback.
  Apps that pair over loopback (rare; most use Binder, intents or content
  providers, which Andruna routes through sysd) see `ETIMEDOUT`.
- A user cannot open an app's local web interface from a Windows
  browser at `http://127.0.0.1:<port>`; from another device on a private
  network it is reachable as on a phone (ADR 0100).
- Revisit if app compatibility testing finds loopback pairs that matter:
  a broker in sysd that forwards loopback connections between Andruna
  packages only would keep the PC's own servers closed.

Amended by ADR 0148 (2026-12-03): one exemption, the proxy Windows is
configured to use when it runs on this PC, reached through a socket sysd
connects outside the container; with no local proxy configured nothing
changes.
