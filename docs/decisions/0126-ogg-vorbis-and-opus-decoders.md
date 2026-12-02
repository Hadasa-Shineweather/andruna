# 0126 - Ogg Vorbis and Opus decoded in the process

**Status:** proposed, 2026-12-02

## Context
SoundPool, MediaPlayer and OpenSL ES file players decode sounds on the
host with Media Foundation (ADR 0114). Media Foundation has no Ogg
handler for Andruna's processes: Windows' Web Media Extensions register
theirs for packaged apps only, and app processes have no package
identity. Ogg Vorbis is the most common sound format of Android games,
and Ogg Opus is common for voice and newer apps; both failed to load.

Android decodes both with permissively licensed code (libvorbis/Tremor
and libopus, BSD). A C build of libopus needs CMake and a C toolchain
for every target, including the MSVC host target of development builds,
which the crate's other dependencies do not need.

## Decision
- andruna-media decodes Ogg itself (`src/oggdec.rs`) before Media
  Foundation is asked: data that starts with an Ogg page goes there.
- Three crates, all permissive (recorded in THIRD_PARTY_NOTICES, checked
  by `cargo deny`):
  - `ogg` 0.8 (BSD-3-Clause): Ogg framing;
  - `lewton` 0.10 (MIT or Apache-2.0): Vorbis, a decoder in Rust;
  - `unsafe-libopus` 0.2 (BSD-3-Clause): libopus 1.3.1 transpiled to Rust,
    the same decoder as the C library, built by cargo on every target with
    no C toolchain. Its unsafe functions are called from one small wrapper
    with `// SAFETY:` comments.
- Opus follows RFC 7845 for channel mapping family 0 (mono, stereo): the
  pre-skip is dropped, the end is trimmed to the last page's granule
  position, the header's output gain is applied, output at 48 kHz. Other
  mapping families (more than two channels; the multistream decoder is
  not exported by the crate) fail with `EOPNOTSUPP`, which the players
  report as an unsupported format.

## Consequences
- Ogg Vorbis and Opus sounds load and play in SoundPool, MediaPlayer and
  OpenSL ES file players on every Windows, with or without the Web Media
  Extensions (`crates/andruna-media/tests/decode.rs`; the test app plays an
  Ogg asset).
- Three crates and their small dependencies (arrayref, byteorder,
  num-complex, num-traits, tinyvec) in andruna-app. A libopus security fix
  needs a new crate release or a move to the C library.
- Surround Opus (mapping family 1) stays unsupported.
