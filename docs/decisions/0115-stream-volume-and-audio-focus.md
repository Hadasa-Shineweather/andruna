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
- **The other streams keep their indexes** (ring, alarm, notification,
  system, voice call, ...), as settings, not applied to the output. Applying
  them as a gain to the tracks of each usage is quality debt.
- **Each app's own volume is the Windows volume mixer's entry**, named with
  the app's label (ADR 0114). Android does not see it, as Android has no
  such control.
- **Audio focus is one stack across all apps.** A request is granted at
  once (no delayed focus); the holder below is told of its loss through
  its `IAudioFocusDispatcher`: `AUDIOFOCUS_LOSS` for `GAIN` (and it leaves
  the stack), `LOSS_TRANSIENT` for the transient requests,
  `LOSS_TRANSIENT_CAN_DUCK` for `MAY_DUCK`. When the top holder abandons
  focus, or its process ends, the holder below regains it
  (`AUDIOFOCUS_GAIN`). There is no automatic ducking, and no external
  focus policy.
- `isMusicActive` follows the players' reports (PlayerBase's started,
  paused, stopped and released events) of every app; the audio server
  "runs" while the default output answers.

## Consequences
- An app that sets the media volume changes the PC's volume, as it changes
  the phone's. Apps that only read it see the PC's volume.
- Media apps get focus and play; two media apps pause each other as on a
  phone. Windows apps outside Andruna are not part of the stack.
- Volume change broadcasts (`VOLUME_CHANGED_ACTION`) are not sent when the
  user changes the volume in Windows: quality debt.
