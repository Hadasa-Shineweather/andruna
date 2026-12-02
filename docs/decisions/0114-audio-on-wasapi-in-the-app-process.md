# 0114 - Audio on WASAPI in the app process

**Status:** proposed, 2026-12-02

## Context
Until now the device had no audio output (ADR 0106). Phase 6 brings
Android's audio APIs to Windows: `AudioTrack` (Java and native), AAudio,
OpenSL ES, SoundPool, `ToneGenerator`, and the device queries of
`AudioManager`, with an output latency under 20 ms (05-performance.md).

On Android these are clients of audioserver (AudioFlinger and the audio
policy), reached through libaudioclient. Building audioserver would mean a
mixer, a policy engine and an audio HAL above Windows' own engine, which
already mixes, resamples, routes per endpoint and gives each app a volume.

Each app runs in its own AppContainer. Whether WASAPI works there had to
be measured: `crates/andruna-sysd/tests/audio_appcontainer.rs` plays a tone
from a contained process with only the runtime capability, and a loopback
capture outside the container hears it at the right frequency. Shared mode
output needs no capability and no broker.

## Decision
- **One WASAPI stream per Android stream, in the app process.** The crate
  `andruna-media` opens shared-mode streams on the default endpoint
  (`IAudioClient3`; the engine's smallest period when the client asks for
  low latency, Windows' own sample rate conversion otherwise), converts
  Android's PCM encodings and channel layouts to the engine's float
  format, and keeps a ring buffer between the guest's writer and an
  event-driven render thread in MMCSS's "Pro Audio" class. Guest threads
  never call COM.
- **A small host interface.** Guest code reaches the streams through the
  host functions of `aosp/guest/media/andruna_audio.h` (open, start,
  pause, stop, flush, write, read, wait, status, volume, buffer size,
  devices, master and session volume, decode), declared weak so the
  libraries load without the host. andruna-app registers them with
  andruna-linker's host table.
- **Android's APIs on top, as guest code:**
  `aosp/guest/jni/audio_wasapi.cpp` (AudioTrack, AudioSystem's output
  facts and device ports, AudioPortEventHandler, ToneGenerator; registered
  over audio_none.cpp's natives when the host has audio),
  `aosp/guest/media/aaudio.cpp` (the NDK's `libaaudio.so`),
  `aosp/guest/media/opensles.cpp` (the NDK's `libOpenSLES.so`: engine,
  output mix, buffer queue and file players), `aosp/guest/jni/soundpool.cpp`
  (`libsoundpool.so`, a mixer of its own on one low-latency stream) and
  `aosp/guest/jni/media_player.cpp` (`libmedia_jni.so`'s MediaPlayer, for
  audio files). The NDK libraries are built by the framework stage and
  installed in the ART root's `lib64`.
- **Low latency by demand.** On a low-latency stream the render thread
  keeps one period in the endpoint buffer and, when it needs data, wakes
  the writer and gives it a moment to deliver; a callback client (AAudio's
  data callback, SoundPool's mixer) computes each period just before the
  endpoint takes it. AAudio's buffer size beyond one period is extra
  queue.
- **Endpoints.** Streams follow the default output when it changes
  (`IMMNotificationClient`); an AAudio stream reports
  `AAUDIO_ERROR_DISCONNECTED` instead, as on Android. With no endpoint at
  all an output consumes its frames in real time so writers never hang.
  Device ids are a hash of the Windows endpoint id, the same in every
  process; kinds come from the endpoint's form factor and bus.
- **Decoding.** SoundPool's sounds, MediaPlayer's and OpenSL ES file
  players' audio files are decoded whole on the host with Media Foundation
  (WAV, MP3, AAC, FLAC; Ogg where Windows has the decoder). The component
  spec routes MediaPlayer through MediaCodec; until MediaCodec exists this
  is the audio-only path, recorded in the quality debt.
- **The volume mixer.** All streams of a process share Windows' default
  session; sysd passes the app's label and icon, so the mixer shows one
  entry per app under its name.
- **Not covered here:** capture (AudioRecord, AAudio and OpenSL ES input,
  RECORD_AUDIO and Windows' microphone consent: the host side exists, the
  Android side still reports no input), video and streaming in
  MediaPlayer, effects, offload, direct and encoded formats, playback rate
  changes on AudioTrack. They are listed in `docs/plan/quality-debt.md`.
- **Microphone and the container.** Measured: a process in a package's
  AppContainer without the `microphone` capability opens a WASAPI capture
  stream and receives frames (on the test machine the microphone gives
  digital silence even outside the container, so whether sound would
  reach it was not verified). The container alone may not keep an app
  from the microphone; capture must not be enabled before that is
  settled (04-security.md says RECORD_AUDIO is brokered by sysd).

## Measurements
x64 laptop, Cirrus Logic speakers through Intel Smart Sound, 48 kHz,
engine period 10 ms (the driver's smallest is also 10 ms):

| Path | Write to presented (stream clock) | Write to loopback capture |
| --- | --- | --- |
| Low latency, buffer 1 period (AAudio default) | 19.8 ms | 46 to 48 ms |
| Low latency, buffer 2 periods | 29.7 ms | 53 ms |
| Normal stream | 29.7 ms | 61 ms |

`andruna-audio latency` measures both: the stream's own clock
(`IAudioClock`), and the time a click takes to appear in a loopback
capture of the endpoint. The loopback figure includes the capture path's
own delay on this machine (about 27 ms more than the clock, constant);
neither includes the speaker's hardware latency. In the test app, AAudio's
timestamps give 23 ms, a streaming AudioTrack with a 4x minimum buffer
119 ms.

## Consequences
- Apps play sound; AudioTrack (streaming and static), AAudio, ToneGenerator,
  SoundPool, OpenSL ES and MediaPlayer are checked on the production path
  by `crates/andruna-sysd/tests/audio_app.rs` (tone frequencies and
  lengths in a loopback capture).
- The 20 ms target is met by the stream clock on low-latency streams with
  a 10 ms engine period; drivers with smaller periods give less.
- Audio sessions are per process: Windows' volume mixer is the per-app
  control. Android's stream volumes are ADR 0115's.
