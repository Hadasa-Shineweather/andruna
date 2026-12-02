# 0115 - Stream volume is the output's volume; audio focus across apps

**Status:** proposed, 2026-12-02

## Context
With real output (ADR 0114) the `audio` service of the system server can
no longer answer with settings that are applied to nothing, and it can no
longer refuse audio focus (ADR 0106), which made media apps refuse to
play.

On a phone the volume keys change the stream volumes of the device: one
media volume shared by every app. On Windows the device volume is the
default endpoint's master volume, and each app has its own entry in the
volume mixer, which only the user sets. Android has no per-app volume API.

Audio focus has no Windows counterpart; Windows mixes every app at once.
Between Android apps it is still the contract media apps rely on: a
player pauses when another app takes focus and resumes when it gets it
back.

## Decision
- **The media stream (`STREAM_MUSIC`) is the output's volume.** Its index
  is the default output's master volume (`IAudioEndpointVolume`) scaled to
  AOSP's 0..15; `setStreamVolume` and the adjust calls set it; mute,
  unmute and toggle mute the output. The audio service reaches the volume
  through AudioSystem's master volume natives (`getMasterVolume`,
  `setMasterVolume`, `getMasterMute`, `setMasterMute`), which
  `audio_wasapi.cpp` implements on the host. This is what an app sees on a
  phone: one device volume.
- **The other streams' indexes are gains of their players** (ring,
  alarm, notification, system, voice call, ...; amendment of 2026-12-02).
  Each Java player (PlayerBase: AudioTrack, MediaPlayer, SoundPool)
  registers with the audio service with its attributes and its `IPlayer`;
  the service sets the player's volume multiplier (`IPlayer.setVolume`, on
  top of the app's own volume, as Android's service does) to the gain of
  its stream's index: 40 dB over the index range, 0 at index 0. Media
  players get 1 (the media stream is the output's volume). Native players
  (AAudio and OpenSL ES output streams) register the same way, as
  Android's do through audioserver: `aosp/guest/media/native_player.cpp`
  sends trackPlayer with the stream's usage (AAudio's builder usage,
  OpenSL ES's Android stream type) and an IPlayer binder of its own, and
  reports starts, pauses and stops (second amendment, 2026-12-02).
- **Each app's own volume is the Windows volume mixer's entry**, named with
  the app's label (ADR 0114). Android does not see it, as Android has no
  such control.
- **Audio focus is one stack across all apps.** A request is granted at
  once (no delayed focus); the holder below is told of its loss through
  its `IAudioFocusDispatcher`: `AUDIOFOCUS_LOSS` for `GAIN` (and it leaves
  the stack), `LOSS_TRANSIENT` for the transient requests,
  `LOSS_TRANSIENT_CAN_DUCK` for `MAY_DUCK`. When the top holder abandons
  focus, or its process ends, the holder below regains it
  (`AUDIOFOCUS_GAIN`). No delayed focus and no external focus policy.
- **Ducking** (amendment of 2026-12-02): a holder told of
  `LOSS_TRANSIENT_CAN_DUCK` by another app is ducked by the service, as
  Android does: its players' multiplier goes to 0.2 (the end of Android's
  ducking volume shaper) in a 250 ms ramp of 25 ms steps, and back the
  same way when it regains focus; not when it asked to pause instead
  (`AUDIOFOCUS_FLAG_PAUSES_ON_DUCKABLE_LOSS`) or plays speech.
- **Volume change broadcasts** (amendment of 2026-12-02): a change of a
  stream's index by an app, and a change of the media volume or mute in
  Windows, is broadcast to registered receivers as
  `VOLUME_CHANGED_ACTION` (stream, value, previous value) or
  `STREAM_MUTE_CHANGED_ACTION`.
- **Windows' volume changes** reach the service through
  `IAudioEndpointVolumeCallback` on the default output (moved to the new
  default when it changes): a thread of the service waits in
  `AudioSystem.getParameters("andruna.volume_wait=<generation>")`, which
  `audio_wasapi.cpp` answers when the callback fires (second amendment,
  2026-12-02; it replaced a 500 ms poll).
- **Volume changes ramp.** Every gain change of a stream (the app's own,
  the stream gain, the duck steps) moves linearly over 20 ms in
  andruna-media's mixer path instead of stepping, so it does not click.
- `isMusicActive` follows the players' reports (PlayerBase's started,
  paused, stopped and released events) of every app; the audio server
  "runs" while the default output answers.

## Consequences
- An app that sets the media volume changes the PC's volume, as it changes
  the phone's. Apps that only read it see the PC's volume.
- Media apps get focus and play; two media apps pause each other as on a
  phone. Windows apps outside Andruna are not part of the stack.
- Apps that follow the volume (a volume slider, a media session) see
  changes made in Windows within half a second.
- Measured by `crates/andruna-sysd/tests/audio_app.rs`: an alarm tone at
  amplitude 0.2 with the alarm stream at 4 of 7 reaches Windows' mix at
  RMS 0.0205 (expected 0.0197); a media tone of another app drops from
  0.040 to 0.008 RMS while `tests/audio-duck-app` holds a
  `GAIN_TRANSIENT_MAY_DUCK` focus, and returns to 0.040 when it abandons;
  an AAudio tone of the same app drops with it (0.032 to 0.006); both pass
  through intermediate levels in 100 ms windows (the ramp); an AAudio
  alarm tone plays at the alarm stream's gain (RMS 0.0192, expected
  0.0197); a one-step change of Windows' volume reaches the app as a
  `VOLUME_CHANGED_ACTION` for the media stream.
