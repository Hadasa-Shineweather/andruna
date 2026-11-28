# 0056 - Host protocol 2: the window channel and native programs

**Status:** proposed, 2026-11-28 (phase 3, compositor in sysd; the
maintainer delegated the decision and reviews it)

## Context
The host channel (ADR 0037) assigns an app process its package and entry
in `Attach`. A task window (ADR 0055) needs the app to open its window
channel, whose handles it inherits beside the two host pipes. Testing the
window path end to end in the AppContainer needs an app that draws
without the framework: the native GLES programs that `andruna-app --exec`
runs (ADR 0048) do, but the host could only run a class's `main`.

## Decision
- `HOST_PROTOCOL_VERSION` becomes 2. `Attach` ends with an optional
  `window`: the channel's handle values in the host process in the
  command line form of `ChannelHandles::to_arg`. The host opens it as
  `--compositor` does.
- `ANDRUNA_HOST_CHANNEL` lists every inherited handle value; the host
  reads the first two (its pipes) and ignores the rest, whose meaning
  `Attach` gives.
- A new entry `Entry::Exec { program, args }` (tag 3) runs a native guest
  program as `--exec` does, without an ART root if none is present.
- Hand-installed records (`system\packages\<package>.txt`, development
  and tests) gain `exec=`, `label=`, `icon=` and `window=` keys.

## Consequences
- A sysd and an andruna-app of different builds refuse each other's
  frames (`UnsupportedVersion`); both ship together.
- Native programs are a development entry, not an install path for APKs:
  the package manager does not write `exec` records.
