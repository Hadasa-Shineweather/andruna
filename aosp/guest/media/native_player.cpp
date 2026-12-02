// Andruna: native players registered with the audio service (ADR 0115);
// see native_player.h. The parcels are IAudioService's and IPlayer's
// (framework.jar's generated code) written by hand: only the methods used.

#include "native_player.h"

#include <vector>

#include <android/log.h>
#include <binder/Binder.h>
#include <binder/IServiceManager.h>
#include <binder/Parcel.h>
#include <utils/String16.h>

#include <atomic>
#include <mutex>

#include "andruna_audio.h"

namespace andruna {

namespace {

constexpr const char* kTag = "AndrunaAudioPlayer";
// IAudioService transactions (framework.jar's IAudioService.Stub).
constexpr uint32_t kTrackPlayer = 2;
constexpr uint32_t kPlayerEvent = 4;
constexpr uint32_t kReleasePlayer = 5;
// IPlayer transactions.
constexpr uint32_t kSetVolume = 4;
// AudioPlaybackConfiguration player states.
constexpr int32_t kStarted = 2;
constexpr int32_t kPaused = 3;
constexpr int32_t kStopped = 4;
// AudioAttributes' parcel: FLATTEN_TAGS, ATTR_PARCEL_IS_NULL_BUNDLE.
constexpr int32_t kFlattenTags = 1;
constexpr int32_t kNullBundle = -1977;
constexpr int32_t kSourceInvalid = -1;
constexpr int32_t kPiidInvalid = -1;

const android::String16& audioDescriptor() {
    static const android::String16 d("android.media.IAudioService");
    return d;
}

}  // namespace

class NativePlayerImpl : public android::BBinder {
  public:
    NativePlayerImpl(int32_t type, int32_t usage, int32_t contentType, uint64_t stream)
        : mType(type), mUsage(usage), mContentType(contentType), mStream(stream) {}

    const android::String16& getInterfaceDescriptor() const override {
        static const android::String16 d("android.media.IPlayer");
        return d;
    }

    android::status_t onTransact(uint32_t code, const android::Parcel& data,
                                 android::Parcel* reply, uint32_t flags) override {
        if (code != kSetVolume) {
            // start, pause, stop, pan, delay, volume shapers: not offered
            // to the service (it calls only setVolume).
            return code >= android::IBinder::FIRST_CALL_TRANSACTION &&
                                   code <= android::IBinder::LAST_CALL_TRANSACTION
                           ? android::NO_ERROR
                           : BBinder::onTransact(code, data, reply, flags);
        }
        if (!data.enforceInterface(getInterfaceDescriptor())) return android::BAD_TYPE;
        float v = data.readFloat();
        {
            std::lock_guard<std::mutex> g(mMu);
            mMultiplier = v < 0.0f ? 0.0f : (v > 1.0f ? 1.0f : v);
        }
        apply();
        return android::NO_ERROR;
    }

    void apply() {
        float l, r;
        {
            std::lock_guard<std::mutex> g(mMu);
            l = mLeft * mMultiplier;
            r = mRight * mMultiplier;
        }
        andruna_audio_set_volume(mStream, l, r);
    }

    void setAppVolume(float l, float r) {
        {
            std::lock_guard<std::mutex> g(mMu);
            mLeft = l;
            mRight = r;
        }
        apply();
    }

    void track() {
        if (mPiid != kPiidInvalid || mTried.exchange(true)) return;
        mService = android::defaultServiceManager()->checkService(android::String16("audio"));
        if (mService == nullptr) return;
        android::Parcel d, r;
        d.writeInterfaceToken(audioDescriptor());
        d.writeInt32(1);  // a PlayerIdCard follows
        d.writeInt32(mType);
        // AudioAttributes.writeToParcel with FLATTEN_TAGS.
        d.writeInt32(mUsage);
        d.writeInt32(mContentType);
        d.writeInt32(kSourceInvalid);
        d.writeInt32(0);  // flags
        d.writeInt32(kFlattenTags);
        d.writeString16(android::String16(""));
        d.writeInt32(kNullBundle);
        d.writeStrongBinder(android::sp<android::IBinder>::fromExisting(this));
        d.writeInt32(0);  // AUDIO_SESSION_ALLOCATE
        if (mService->transact(kTrackPlayer, d, &r) != android::NO_ERROR ||
            r.readExceptionCode() != 0) {
            __android_log_print(ANDROID_LOG_WARN, kTag, "the audio service did not track a player");
            return;
        }
        mPiid = r.readInt32();
    }

    void event(int32_t e) {
        if (mPiid == kPiidInvalid || mService == nullptr) return;
        android::Parcel d;
        d.writeInterfaceToken(audioDescriptor());
        d.writeInt32(mPiid);
        d.writeInt32(e);
        d.writeInt32(-1);  // eventId: null
        mService->transact(kPlayerEvent, d, nullptr, android::IBinder::FLAG_ONEWAY);
    }

    void release() {
        if (mPiid == kPiidInvalid || mService == nullptr) return;
        android::Parcel d;
        d.writeInterfaceToken(audioDescriptor());
        d.writeInt32(mPiid);
        mService->transact(kReleasePlayer, d, nullptr, android::IBinder::FLAG_ONEWAY);
        mPiid = kPiidInvalid;
    }

  private:
    const int32_t mType, mUsage, mContentType;
    const uint64_t mStream;
    std::mutex mMu;
    float mLeft = 1.0f, mRight = 1.0f, mMultiplier = 1.0f;
    int32_t mPiid = kPiidInvalid;
    std::atomic<bool> mTried{false};
    android::sp<android::IBinder> mService;
};

NativePlayer::NativePlayer(int32_t type, int32_t usage, int32_t contentType, uint64_t stream)
    : mImpl(new NativePlayerImpl(type, usage, contentType, stream)) {
    mImpl->incStrong(this);
}

NativePlayer::~NativePlayer() {
    mImpl->release();
    mImpl->decStrong(this);
}

void NativePlayer::track() {
    mImpl->track();
}

void NativePlayer::setAppVolume(float left, float right) {
    mImpl->setAppVolume(left, right);
}

void NativePlayer::started() {
    mImpl->event(kStarted);
}

void NativePlayer::paused() {
    mImpl->event(kPaused);
}

void NativePlayer::stopped() {
    mImpl->event(kStopped);
}

}  // namespace andruna
