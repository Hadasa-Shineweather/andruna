// Andruna: a native player registered with the audio service (ADR 0115),
// for libaaudio.so's and libOpenSLES.so's output streams. As Android's
// native players do through audioserver, it registers with
// IAudioService.trackPlayer (its type, attributes and an IPlayer binder)
// and reports its starts, pauses and stops; the service sets its volume
// multiplier through IPlayer.setVolume (the gain of its stream's index and
// ducking), which is applied to the host stream with the app's own volume.

#pragma once

#include <stdint.h>

namespace andruna {

class NativePlayerImpl;

class NativePlayer {
  public:
    // AudioPlaybackConfiguration's player types.
    static constexpr int32_t kTypeOpenSlBufferQueue = 11;
    static constexpr int32_t kTypeOpenSlUriFd = 12;
    static constexpr int32_t kTypeAAudio = 13;

    // `stream` is the host stream (andruna_audio_*); `usage` and
    // `contentType` Android's AudioAttributes values.
    NativePlayer(int32_t type, int32_t usage, int32_t contentType, uint64_t stream);
    ~NativePlayer();
    NativePlayer(const NativePlayer&) = delete;
    NativePlayer& operator=(const NativePlayer&) = delete;

    // Registers with the audio service (once; without one nothing happens).
    void track();
    // The app's own volume (left, right); applied times the multiplier.
    void setAppVolume(float left, float right);
    // playerEvent: started, paused, stopped.
    void started();
    void paused();
    void stopped();

  private:
    NativePlayerImpl* mImpl;
};

}  // namespace andruna
