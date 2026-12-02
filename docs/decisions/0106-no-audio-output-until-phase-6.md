# 0106 - No audio output until phase 6: the device behaves as one without an audio HAL

**Status:** proposed, 2026-12-01; the output part superseded by
[ADR 0114](0114-audio-on-wasapi-in-the-app-process.md) and
[ADR 0115](0115-stream-volume-and-audio-focus.md) (2026-12-02), the input
part still in force

## Context
Audio output (WASAPI) is phase 6 work. Until then the framework's audio
classes had no natives at all, so the first app that touched them ended
with `UnsatisfiedLinkError`: Giant Stopwatch builds `AudioTrack`s for its
beeps in `onResume`, and `AudioTrack`'s constructor reaches
`AudioProductStrategy.native_get_audio_attributes_for_legacy_stream`. Any
app using `AudioTrack`, `SoundPool`, `MediaPlayer`, `ToneGenerator` or
`AudioManager` was in the same position, and `AudioManager` had no `audio`
service behind it.

Android has a defined behavior for a device whose audio output cannot be
opened, and apps are written for it: an `AudioTrack` stays
`STATE_UNINITIALIZED`, `MediaPlayer.create` returns null, `SoundPool`
reports a failed load, `ToneGenerator` throws `RuntimeException`.

## Decision
Until phase 6 the device honestly has no audio output and no audio input.

- The audio natives of libandroid_runtime (`aosp/guest/jni/audio_none.cpp`)
  answer what Android's JNI answers when audioserver is not there:
  `AudioTrack` and `AudioRecord` setup fails (`NATIVEINITFAILED`), instance
  natives throw `IllegalStateException`, buffer size queries fail;
  `ToneGenerator` setup throws `RuntimeException("Init failed")`; the audio
  policy answers nothing, so `AudioAttributes` uses AOSP's own stream and
  usage table; `AudioSystem` lists no ports, patches, devices or
  microphones, reports nothing active and fails commands with Android's
  "no audio server" statuses.
- `libsoundpool.so` (`soundpool_none.cpp`): pools are created, every load
  completes with a failure status, `play` returns 0.
- `libmedia_jni.so` (`media_player_none.cpp`) registers `MediaPlayer` only:
  `setDataSource` throws `IOException`, playback calls throw
  `IllegalStateException`. Other `media_jni` classes stay unregistered.
- The system server's `audio` service (`AudioService.java`) answers
  `AudioManager`'s common queries: AOSP's default volume ranges and
  indexes (kept as settings, applied to nothing), ringer and audio mode
  normal, no devices or routes, nothing active, the audio server not
  running, audio focus never granted, sound effects not loaded.
  It is a plain Binder that reads and writes IAudioService's parcels
  itself: framework.jar's IAudioService names `BluetoothDevice`, which the
  boot class path lacks, and ART does not link a class of another class
  loader that implements such an interface.
- No system feature for audio output is reported (PackageManager reports
  none yet).

Nothing reports a sound as played or recorded.

## Consequences
- Apps that use audio start and run without sound, through the failure
  paths they already have; apps that do not check (for example calling
  `start()` on the null `MediaPlayer.create` returns) fail as they would
  on such a device.
- Refusing audio focus can make media apps refuse to play; this is honest
  while nothing can play.
- `AudioEffect` (`libaudioeffect_jni`) and the other `media_jni` classes
  are still unregistered.
- Phase 6 replaces all of it with WASAPI output and input, recorded in
  `docs/plan/quality-debt.md`.
