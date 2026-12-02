// Andruna: libOpenSLES.so, the NDK's OpenSL ES 1.0.1 (with Android's
// extensions) on the host's WASAPI streams (ADR 0114;
// aosp/guest/media/andruna_audio.h).
//
// The types, constants and interface tables are the NDK's ABI, written out
// here; the interface ids are this library's own (apps take them from the
// exported SL_IID_* symbols, which compare by content).
//
// Implemented:
//   engine object       Engine (audio players, output mixes), Object
//   output mix object   Object, OutputMix (no effects: an effect interface
//                       asked for as required fails with
//                       FEATURE_UNSUPPORTED, as on a device without it)
//   audio player        PCM from an Android simple buffer queue or a
//                       buffer queue (8, 16, 24 and 32-bit integer and float
//                       samples, 1 to 8 channels) to an output mix: Play,
//                       BufferQueue / AndroidSimpleBufferQueue, Volume
//                       (level, mute, stereo position), AndroidConfiguration
//                       (accepted, the stream follows the default output);
//                       compressed audio from an Android file descriptor or
//                       a file URI (decoded on the host with Media
//                       Foundation): Play (head-at-end events), Seek (loop
//                       and position), PrefetchStatus, Volume
//   audio recorder      the default microphone (an IO device source) to an
//                       Android simple buffer queue (8, 16, 24 and 32-bit
//                       integer and float samples, 1 to 8 channels),
//                       captured by sysd after the RECORD_AUDIO check
//                       (ADR 0134; without it creation answers
//                       PERMISSION_DENIED): Record (state, duration
//                       limit, position), AndroidSimpleBufferQueue,
//                       AndroidConfiguration (accepted)
// Not implemented: MIDI, 3D, LED, vibra, metadata, effects, recorder and
// player markers and position updates; creating them fails with
// FEATURE_UNSUPPORTED or CONTENT_UNSUPPORTED.
//
// Each player has one host output stream (low latency) and a thread that
// writes its buffers in order; a buffer's callback runs when the stream has
// taken all of it, on that thread, as Android's runs on its callback
// thread.

#include <errno.h>
#include <fcntl.h>
#include <math.h>
#include <pthread.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#include <algorithm>
#include <atomic>
#include <chrono>
#include <condition_variable>
#include <deque>
#include <mutex>
#include <new>
#include <vector>

#include "andruna_audio.h"
#include "native_player.h"

extern "C" {

typedef int8_t SLint8;
typedef uint8_t SLuint8;
typedef int16_t SLint16;
typedef uint16_t SLuint16;
typedef int32_t SLint32;
typedef uint32_t SLuint32;
typedef SLuint32 SLboolean;
typedef SLuint8 SLchar;
typedef SLint16 SLmillibel;
typedef SLuint32 SLmillisecond;
typedef SLuint32 SLmilliHertz;
typedef SLint32 SLmillimeter;
typedef SLint32 SLmillidegree;
typedef SLint16 SLpermille;
typedef SLuint32 SLmicrosecond;
typedef SLuint32 SLresult;
typedef int64_t SLAint64;
typedef uint32_t SLAuint32;

struct SLInterfaceID_ {
    SLuint32 time_low;
    SLuint16 time_mid;
    SLuint16 time_hi_and_version;
    SLuint16 clock_seq;
    SLuint8 node[6];
};
typedef const struct SLInterfaceID_* SLInterfaceID;

struct SLObjectItf_;
typedef const struct SLObjectItf_* const* SLObjectItf;
typedef void (*slObjectCallback)(SLObjectItf caller, const void* pContext, SLuint32 event,
                                 SLresult result, SLuint32 param, void* pInterface);

struct SLObjectItf_ {
    SLresult (*Realize)(SLObjectItf self, SLboolean async);
    SLresult (*Resume)(SLObjectItf self, SLboolean async);
    SLresult (*GetState)(SLObjectItf self, SLuint32* pState);
    SLresult (*GetInterface)(SLObjectItf self, const SLInterfaceID iid, void* pInterface);
    SLresult (*RegisterCallback)(SLObjectItf self, slObjectCallback callback, void* pContext);
    void (*AbortAsyncOperation)(SLObjectItf self);
    void (*Destroy)(SLObjectItf self);
    SLresult (*SetPriority)(SLObjectItf self, SLint32 priority, SLboolean preemptable);
    SLresult (*GetPriority)(SLObjectItf self, SLint32* pPriority, SLboolean* pPreemptable);
    SLresult (*SetLossOfControlInterfaces)(SLObjectItf self, SLint16 numInterfaces,
                                           SLInterfaceID* pInterfaceIDs, SLboolean enabled);
};

typedef struct SLEngineOption_ {
    SLuint32 feature;
    SLuint32 data;
} SLEngineOption;

typedef struct SLDataSource_ {
    void* pLocator;
    void* pFormat;
} SLDataSource;

typedef struct SLDataSink_ {
    void* pLocator;
    void* pFormat;
} SLDataSink;

struct SLEngineItf_;
typedef const struct SLEngineItf_* const* SLEngineItf;
struct SLEngineItf_ {
    SLresult (*CreateLEDDevice)(SLEngineItf, SLObjectItf*, SLuint32, SLuint32,
                                const SLInterfaceID*, const SLboolean*);
    SLresult (*CreateVibraDevice)(SLEngineItf, SLObjectItf*, SLuint32, SLuint32,
                                  const SLInterfaceID*, const SLboolean*);
    SLresult (*CreateAudioPlayer)(SLEngineItf, SLObjectItf*, SLDataSource*, SLDataSink*,
                                  SLuint32, const SLInterfaceID*, const SLboolean*);
    SLresult (*CreateAudioRecorder)(SLEngineItf, SLObjectItf*, SLDataSource*, SLDataSink*,
                                    SLuint32, const SLInterfaceID*, const SLboolean*);
    SLresult (*CreateMidiPlayer)(SLEngineItf, SLObjectItf*, SLDataSource*, SLDataSource*,
                                 SLDataSink*, SLDataSink*, SLDataSink*, SLuint32,
                                 const SLInterfaceID*, const SLboolean*);
    SLresult (*CreateListener)(SLEngineItf, SLObjectItf*, SLuint32, const SLInterfaceID*,
                               const SLboolean*);
    SLresult (*Create3DGroup)(SLEngineItf, SLObjectItf*, SLuint32, const SLInterfaceID*,
                              const SLboolean*);
    SLresult (*CreateOutputMix)(SLEngineItf, SLObjectItf*, SLuint32, const SLInterfaceID*,
                                const SLboolean*);
    SLresult (*CreateMetadataExtractor)(SLEngineItf, SLObjectItf*, SLDataSource*, SLuint32,
                                        const SLInterfaceID*, const SLboolean*);
    SLresult (*CreateExtensionObject)(SLEngineItf, SLObjectItf*, void*, SLuint32, SLuint32,
                                      const SLInterfaceID*, const SLboolean*);
    SLresult (*QueryNumSupportedInterfaces)(SLEngineItf, SLuint32, SLuint32*);
    SLresult (*QuerySupportedInterfaces)(SLEngineItf, SLuint32, SLuint32, SLInterfaceID*);
    SLresult (*QueryNumSupportedExtensions)(SLEngineItf, SLuint32*);
    SLresult (*QuerySupportedExtension)(SLEngineItf, SLuint32, SLchar*, SLint16*);
    SLresult (*IsExtensionSupported)(SLEngineItf, const SLchar*, SLboolean*);
};

struct SLPlayItf_;
typedef const struct SLPlayItf_* const* SLPlayItf;
typedef void (*slPlayCallback)(SLPlayItf caller, void* pContext, SLuint32 event);
struct SLPlayItf_ {
    SLresult (*SetPlayState)(SLPlayItf, SLuint32);
    SLresult (*GetPlayState)(SLPlayItf, SLuint32*);
    SLresult (*GetDuration)(SLPlayItf, SLmillisecond*);
    SLresult (*GetPosition)(SLPlayItf, SLmillisecond*);
    SLresult (*RegisterCallback)(SLPlayItf, slPlayCallback, void*);
    SLresult (*SetCallbackEventsMask)(SLPlayItf, SLuint32);
    SLresult (*GetCallbackEventsMask)(SLPlayItf, SLuint32*);
    SLresult (*SetMarkerPosition)(SLPlayItf, SLmillisecond);
    SLresult (*ClearMarkerPosition)(SLPlayItf);
    SLresult (*GetMarkerPosition)(SLPlayItf, SLmillisecond*);
    SLresult (*SetPositionUpdatePeriod)(SLPlayItf, SLmillisecond);
    SLresult (*GetPositionUpdatePeriod)(SLPlayItf, SLmillisecond*);
};

typedef struct SLBufferQueueState_ {
    SLuint32 count;
    SLuint32 playIndex;
} SLBufferQueueState;

struct SLBufferQueueItf_;
typedef const struct SLBufferQueueItf_* const* SLBufferQueueItf;
typedef void (*slBufferQueueCallback)(SLBufferQueueItf caller, void* pContext);
struct SLBufferQueueItf_ {
    SLresult (*Enqueue)(SLBufferQueueItf, const void*, SLuint32);
    SLresult (*Clear)(SLBufferQueueItf);
    SLresult (*GetState)(SLBufferQueueItf, SLBufferQueueState*);
    SLresult (*RegisterCallback)(SLBufferQueueItf, slBufferQueueCallback, void*);
};

struct SLVolumeItf_;
typedef const struct SLVolumeItf_* const* SLVolumeItf;
struct SLVolumeItf_ {
    SLresult (*SetVolumeLevel)(SLVolumeItf, SLmillibel);
    SLresult (*GetVolumeLevel)(SLVolumeItf, SLmillibel*);
    SLresult (*GetMaxVolumeLevel)(SLVolumeItf, SLmillibel*);
    SLresult (*SetMute)(SLVolumeItf, SLboolean);
    SLresult (*GetMute)(SLVolumeItf, SLboolean*);
    SLresult (*EnableStereoPosition)(SLVolumeItf, SLboolean);
    SLresult (*IsEnabledStereoPosition)(SLVolumeItf, SLboolean*);
    SLresult (*SetStereoPosition)(SLVolumeItf, SLpermille);
    SLresult (*GetStereoPosition)(SLVolumeItf, SLpermille*);
};

struct SLSeekItf_;
typedef const struct SLSeekItf_* const* SLSeekItf;
struct SLSeekItf_ {
    SLresult (*SetPosition)(SLSeekItf, SLmillisecond, SLuint32);
    SLresult (*SetLoop)(SLSeekItf, SLboolean, SLmillisecond, SLmillisecond);
    SLresult (*GetLoop)(SLSeekItf, SLboolean*, SLmillisecond*, SLmillisecond*);
};

struct SLPrefetchStatusItf_;
typedef const struct SLPrefetchStatusItf_* const* SLPrefetchStatusItf;
typedef void (*slPrefetchCallback)(SLPrefetchStatusItf caller, void* pContext, SLuint32 event);
struct SLPrefetchStatusItf_ {
    SLresult (*GetPrefetchStatus)(SLPrefetchStatusItf, SLuint32*);
    SLresult (*GetFillLevel)(SLPrefetchStatusItf, SLpermille*);
    SLresult (*RegisterCallback)(SLPrefetchStatusItf, slPrefetchCallback, void*);
    SLresult (*SetCallbackEventsMask)(SLPrefetchStatusItf, SLuint32);
    SLresult (*GetCallbackEventsMask)(SLPrefetchStatusItf, SLuint32*);
    SLresult (*SetFillUpdatePeriod)(SLPrefetchStatusItf, SLpermille);
    SLresult (*GetFillUpdatePeriod)(SLPrefetchStatusItf, SLpermille*);
};

struct SLOutputMixItf_;
typedef const struct SLOutputMixItf_* const* SLOutputMixItf;
typedef void (*slMixDeviceChangeCallback)(SLOutputMixItf caller, void* pContext);
struct SLOutputMixItf_ {
    SLresult (*GetDestinationOutputDeviceIDs)(SLOutputMixItf, SLint32*, SLuint32*);
    SLresult (*RegisterDeviceChangeCallback)(SLOutputMixItf, slMixDeviceChangeCallback, void*);
    SLresult (*ReRoute)(SLOutputMixItf, SLint32, SLuint32*);
};

struct SLRecordItf_;
typedef const struct SLRecordItf_* const* SLRecordItf;
typedef void (*slRecordCallback)(SLRecordItf caller, void* pContext, SLuint32 event);
struct SLRecordItf_ {
    SLresult (*SetRecordState)(SLRecordItf, SLuint32);
    SLresult (*GetRecordState)(SLRecordItf, SLuint32*);
    SLresult (*SetDurationLimit)(SLRecordItf, SLmillisecond);
    SLresult (*GetPosition)(SLRecordItf, SLmillisecond*);
    SLresult (*RegisterCallback)(SLRecordItf, slRecordCallback, void*);
    SLresult (*SetCallbackEventsMask)(SLRecordItf, SLuint32);
    SLresult (*GetCallbackEventsMask)(SLRecordItf, SLuint32*);
    SLresult (*SetMarkerPosition)(SLRecordItf, SLmillisecond);
    SLresult (*ClearMarkerPosition)(SLRecordItf);
    SLresult (*GetMarkerPosition)(SLRecordItf, SLmillisecond*);
    SLresult (*SetPositionUpdatePeriod)(SLRecordItf, SLmillisecond);
    SLresult (*GetPositionUpdatePeriod)(SLRecordItf, SLmillisecond*);
};

struct SLAndroidConfigurationItf_;
typedef const struct SLAndroidConfigurationItf_* const* SLAndroidConfigurationItf;
struct SLAndroidConfigurationItf_ {
    SLresult (*SetConfiguration)(SLAndroidConfigurationItf, const SLchar*, const void*, SLuint32);
    SLresult (*GetConfiguration)(SLAndroidConfigurationItf, const SLchar*, SLuint32*, void*);
    SLresult (*AcquireJavaProxy)(SLAndroidConfigurationItf, SLuint32, void**);
    SLresult (*ReleaseJavaProxy)(SLAndroidConfigurationItf, SLuint32);
};

struct SLEngineCapabilitiesItf_;
typedef const struct SLEngineCapabilitiesItf_* const* SLEngineCapabilitiesItf;
struct SLEngineCapabilitiesItf_ {
    SLresult (*QuerySupportedProfiles)(SLEngineCapabilitiesItf, SLuint16*);
    SLresult (*QueryAvailableVoices)(SLEngineCapabilitiesItf, SLuint16, SLint16*, SLboolean*,
                                     SLint16*);
    SLresult (*QueryNumberOfMIDISynthesizers)(SLEngineCapabilitiesItf, SLint16*);
    SLresult (*QueryAPIVersion)(SLEngineCapabilitiesItf, SLint16*, SLint16*, SLint16*);
    SLresult (*QueryLEDCapabilities)(SLEngineCapabilitiesItf, SLuint32*, SLuint32*, void*);
    SLresult (*QueryVibraCapabilities)(SLEngineCapabilitiesItf, SLuint32*, SLuint32*, void*);
    SLresult (*IsThreadSafe)(SLEngineCapabilitiesItf, SLboolean*);
};

}  // extern "C"

namespace {

constexpr SLresult SL_RESULT_SUCCESS = 0;
constexpr SLresult SL_RESULT_PRECONDITIONS_VIOLATED = 1;
constexpr SLresult SL_RESULT_PARAMETER_INVALID = 2;
constexpr SLresult SL_RESULT_MEMORY_FAILURE = 3;
constexpr SLresult SL_RESULT_RESOURCE_ERROR = 4;
constexpr SLresult SL_RESULT_BUFFER_INSUFFICIENT = 7;
constexpr SLresult SL_RESULT_CONTENT_UNSUPPORTED = 9;
constexpr SLresult SL_RESULT_FEATURE_UNSUPPORTED = 12;

constexpr SLuint32 SL_OBJECT_STATE_UNREALIZED = 1;
constexpr SLuint32 SL_OBJECT_STATE_REALIZED = 2;
constexpr SLuint32 SL_PLAYSTATE_STOPPED = 1;
constexpr SLuint32 SL_PLAYSTATE_PAUSED = 2;
constexpr SLuint32 SL_PLAYSTATE_PLAYING = 3;
constexpr SLuint32 SL_PLAYEVENT_HEADATEND = 0x1;
constexpr SLuint32 SL_TIME_UNKNOWN = 0xFFFFFFFF;
constexpr SLmillibel SL_MILLIBEL_MIN = INT16_MIN;
constexpr SLuint32 SL_PREFETCHSTATUS_SUFFICIENTDATA = 3;
constexpr SLuint32 SL_PREFETCHEVENT_STATUSCHANGE = 1;
constexpr SLuint32 SL_PREFETCHEVENT_FILLLEVELCHANGE = 2;

constexpr SLuint32 SL_DATALOCATOR_URI = 1;
constexpr SLuint32 SL_DATALOCATOR_OUTPUTMIX = 4;
constexpr SLuint32 SL_DATALOCATOR_BUFFERQUEUE = 6;
constexpr SLuint32 SL_DATALOCATOR_ANDROIDFD = 0x800007BC;
constexpr SLuint32 SL_DATALOCATOR_ANDROIDSIMPLEBUFFERQUEUE = 0x800007BD;
constexpr SLuint32 SL_DATAFORMAT_MIME = 1;
constexpr SLuint32 SL_DATAFORMAT_PCM = 2;
constexpr SLuint32 SL_ANDROID_DATAFORMAT_PCM_EX = 4;
constexpr SLuint32 SL_ANDROID_PCM_REPRESENTATION_FLOAT = 3;
constexpr SLuint32 SL_BYTEORDER_BIGENDIAN = 1;

struct LocatorType {
    SLuint32 type;
};
struct LocatorBufferQueue {
    SLuint32 type;
    SLuint32 numBuffers;
};
struct LocatorUri {
    SLuint32 type;
    SLchar* uri;
};
struct LocatorAndroidFd {
    SLuint32 type;
    SLint32 fd;
    SLAint64 offset;
    SLAint64 length;
};
struct FormatPcm {
    SLuint32 formatType;
    SLuint32 numChannels;
    SLuint32 samplesPerSec;  // milliHertz
    SLuint32 bitsPerSample;
    SLuint32 containerSize;
    SLuint32 channelMask;
    SLuint32 endianness;
    SLuint32 representation;  // PCM_EX only
};

}  // namespace

// The interface ids: distinct values, compared by content.
#define IID(name, n)                                                                      \
    static const struct SLInterfaceID_ k_##name = {0x414e4400u + n, 0x5253, 0x4c45,      \
                                                   0x5341, {'A', 'n', 'd', 'r', 'u', 'n'}}; \
    extern "C" __attribute__((visibility("default"))) const SLInterfaceID SL_IID_##name =  \
            &k_##name;

IID(NULL, 0)
IID(OBJECT, 1)
IID(AUDIOIODEVICECAPABILITIES, 2)
IID(LED, 3)
IID(VIBRA, 4)
IID(METADATAEXTRACTION, 5)
IID(METADATATRAVERSAL, 6)
IID(DYNAMICSOURCE, 7)
IID(OUTPUTMIX, 8)
IID(PLAY, 9)
IID(PREFETCHSTATUS, 10)
IID(PLAYBACKRATE, 11)
IID(SEEK, 12)
IID(RECORD, 13)
IID(EQUALIZER, 14)
IID(VOLUME, 15)
IID(DEVICEVOLUME, 16)
IID(BUFFERQUEUE, 17)
IID(PRESETREVERB, 18)
IID(ENVIRONMENTALREVERB, 19)
IID(EFFECTSEND, 20)
IID(3DGROUPING, 21)
IID(3DCOMMIT, 22)
IID(3DLOCATION, 23)
IID(3DDOPPLER, 24)
IID(3DSOURCE, 25)
IID(3DMACROSCOPIC, 26)
IID(MUTESOLO, 27)
IID(DYNAMICINTERFACEMANAGEMENT, 28)
IID(MIDIMESSAGE, 29)
IID(MIDIMUTESOLO, 30)
IID(MIDITEMPO, 31)
IID(MIDITIME, 32)
IID(AUDIODECODERCAPABILITIES, 33)
IID(AUDIOENCODERCAPABILITIES, 34)
IID(AUDIOENCODER, 35)
IID(BASSBOOST, 36)
IID(PITCH, 37)
IID(RATEPITCH, 38)
IID(VIRTUALIZER, 39)
IID(VISUALIZATION, 40)
IID(ENGINE, 41)
IID(ENGINECAPABILITIES, 42)
IID(THREADSYNC, 43)
IID(ANDROIDEFFECT, 44)
IID(ANDROIDEFFECTSEND, 45)
IID(ANDROIDEFFECTCAPABILITIES, 46)
IID(ANDROIDCONFIGURATION, 47)
IID(ANDROIDSIMPLEBUFFERQUEUE, 48)
IID(ANDROIDBUFFERQUEUESOURCE, 49)
IID(ANDROIDACOUSTICECHOCANCELLATION, 50)
IID(ANDROIDAUTOMATICGAINCONTROL, 51)
IID(ANDROIDNOISESUPPRESSION, 52)
#undef IID

namespace {

bool same(SLInterfaceID a, SLInterfaceID b) {
    return a && b && memcmp(a, b, sizeof(*a)) == 0;
}

// Every object: its Object interface first, then the kind's interfaces.
// An interface pointer is the address of a pointer to its table, inside
// the object; `self` finds the object back from it.
struct Obj;

struct Itf {
    const void* table;
    Obj* owner;
};

enum class Kind { Engine, OutputMix, Player, Recorder };

struct Obj {
    Itf object;
    Kind kind;
    SLuint32 state = SL_OBJECT_STATE_UNREALIZED;
    slObjectCallback cb = nullptr;
    void* cbCtx = nullptr;
    SLint32 priority = 0;
    SLboolean preemptable = 0;
    explicit Obj(Kind k);
    virtual ~Obj() = default;
    // The interface for `iid`, or null.
    virtual void* itf(SLInterfaceID iid) = 0;
};

template <typename I>
Obj* ownerOf(I self) {
    return reinterpret_cast<const Itf*>(self)->owner;
}

// ---- Object

void realizePlayer(Obj* o);

SLresult objRealize(SLObjectItf self, SLboolean async) {
    Obj* o = ownerOf(self);
    if (o->state == SL_OBJECT_STATE_REALIZED) return SL_RESULT_PRECONDITIONS_VIOLATED;
    o->state = SL_OBJECT_STATE_REALIZED;
    if (o->kind == Kind::Player) realizePlayer(o);
    if (async && o->cb) {
        o->cb(self, o->cbCtx, 1 /* SL_OBJECT_EVENT_ASYNC_TERMINATION */, SL_RESULT_SUCCESS,
              SL_OBJECT_STATE_REALIZED, nullptr);
    }
    return SL_RESULT_SUCCESS;
}

SLresult objResume(SLObjectItf, SLboolean) {
    return SL_RESULT_PRECONDITIONS_VIOLATED;  // never suspended
}

SLresult objGetState(SLObjectItf self, SLuint32* s) {
    if (!s) return SL_RESULT_PARAMETER_INVALID;
    *s = ownerOf(self)->state;
    return SL_RESULT_SUCCESS;
}

SLresult objGetInterface(SLObjectItf self, const SLInterfaceID iid, void* out) {
    if (!out || !iid) return SL_RESULT_PARAMETER_INVALID;
    Obj* o = ownerOf(self);
    if (o->state != SL_OBJECT_STATE_REALIZED) return SL_RESULT_PRECONDITIONS_VIOLATED;
    void* i = same(iid, SL_IID_OBJECT) ? static_cast<void*>(&o->object) : o->itf(iid);
    if (!i) return SL_RESULT_FEATURE_UNSUPPORTED;
    *static_cast<void**>(out) = i;
    return SL_RESULT_SUCCESS;
}

SLresult objRegisterCallback(SLObjectItf self, slObjectCallback cb, void* ctx) {
    Obj* o = ownerOf(self);
    o->cb = cb;
    o->cbCtx = ctx;
    return SL_RESULT_SUCCESS;
}

void objAbort(SLObjectItf) {}

void objDestroy(SLObjectItf self) {
    delete ownerOf(self);
}

SLresult objSetPriority(SLObjectItf self, SLint32 p, SLboolean pre) {
    Obj* o = ownerOf(self);
    o->priority = p;
    o->preemptable = pre;
    return SL_RESULT_SUCCESS;
}

SLresult objGetPriority(SLObjectItf self, SLint32* p, SLboolean* pre) {
    if (!p || !pre) return SL_RESULT_PARAMETER_INVALID;
    *p = ownerOf(self)->priority;
    *pre = ownerOf(self)->preemptable;
    return SL_RESULT_SUCCESS;
}

SLresult objSetLoss(SLObjectItf, SLint16, SLInterfaceID*, SLboolean) {
    return SL_RESULT_FEATURE_UNSUPPORTED;
}

const SLObjectItf_ kObject = {objRealize,    objResume,      objGetState,    objGetInterface,
                              objRegisterCallback, objAbort, objDestroy,     objSetPriority,
                              objGetPriority, objSetLoss};

Obj::Obj(Kind k) : object{&kObject, this}, kind(k) {}

// Which interfaces each kind can give; a required one it cannot fails the
// creation.
bool supported(Kind k, SLInterfaceID iid, bool fromFile) {
    if (same(iid, SL_IID_OBJECT)) return true;
    switch (k) {
        case Kind::Engine:
            return same(iid, SL_IID_ENGINE) || same(iid, SL_IID_ENGINECAPABILITIES);
        case Kind::OutputMix:
            return same(iid, SL_IID_OUTPUTMIX);
        case Kind::Player:
            if (same(iid, SL_IID_PLAY) || same(iid, SL_IID_VOLUME) ||
                same(iid, SL_IID_ANDROIDCONFIGURATION)) {
                return true;
            }
            if (fromFile) return same(iid, SL_IID_SEEK) || same(iid, SL_IID_PREFETCHSTATUS);
            return same(iid, SL_IID_BUFFERQUEUE) || same(iid, SL_IID_ANDROIDSIMPLEBUFFERQUEUE);
        case Kind::Recorder:
            return same(iid, SL_IID_RECORD) || same(iid, SL_IID_ANDROIDSIMPLEBUFFERQUEUE) ||
                   same(iid, SL_IID_ANDROIDCONFIGURATION);
    }
    return false;
}

SLresult checkRequired(Kind k, bool fromFile, SLuint32 n, const SLInterfaceID* ids,
                       const SLboolean* req) {
    if (n > 0 && (!ids || !req)) return SL_RESULT_PARAMETER_INVALID;
    for (SLuint32 i = 0; i < n; i++) {
        if (req[i] && !supported(k, ids[i], fromFile)) return SL_RESULT_FEATURE_UNSUPPORTED;
    }
    return SL_RESULT_SUCCESS;
}

// ---- Output mix

SLresult mixGetDevices(SLOutputMixItf, SLint32* n, SLuint32* ids) {
    if (!n) return SL_RESULT_PARAMETER_INVALID;
    andruna_audio_device d[16];
    int c = std::min(andruna_audio_devices(d, 16), 16);
    for (int i = 0; i < c; i++) {
        if (!d[i].input && d[i].is_default) {
            if (ids && *n >= 1) ids[0] = d[i].id;
            *n = 1;
            return SL_RESULT_SUCCESS;
        }
    }
    *n = 0;
    return SL_RESULT_SUCCESS;
}

SLresult mixRegisterChange(SLOutputMixItf, slMixDeviceChangeCallback, void*) {
    return SL_RESULT_FEATURE_UNSUPPORTED;
}

SLresult mixReRoute(SLOutputMixItf, SLint32, SLuint32*) {
    return SL_RESULT_FEATURE_UNSUPPORTED;
}

const SLOutputMixItf_ kOutputMix = {mixGetDevices, mixRegisterChange, mixReRoute};

struct OutputMix : Obj {
    Itf mix{&kOutputMix, this};
    OutputMix() : Obj(Kind::OutputMix) {}
    void* itf(SLInterfaceID iid) override {
        return same(iid, SL_IID_OUTPUTMIX) ? &mix : nullptr;
    }
};

// ---- Player

struct Buffer {
    const uint8_t* data;
    SLuint32 size;
};

struct Player : Obj {
    Itf play;
    Itf queue;
    Itf volume;
    Itf config;
    Itf seek;
    Itf prefetch;

    bool fromFile = false;
    // Format.
    uint32_t rate = 0;
    uint32_t channels = 0;
    uint32_t encoding = 0;
    int frameBytes = 0;
    bool convert24 = false;  // 24 bits in a 32-bit container
    bool unsigned8 = false;
    SLuint32 numBuffers = 0;

    uint64_t h = 0;
    andruna_audio_info info{};
    // Registered with the audio service at Realize (ADR 0115), with the
    // usage of the Android stream type set before (AndroidConfiguration).
    andruna::NativePlayer* np = nullptr;
    int32_t usage = 1;  // AUDIO_USAGE_MEDIA (STREAM_MUSIC)
    int32_t contentType = 2;  // AUDIO_CONTENT_TYPE_MUSIC

    std::mutex mu;
    std::condition_variable cv;
    SLuint32 playState = SL_PLAYSTATE_STOPPED;
    std::deque<Buffer> buffers;
    // Frames of the front buffer the stream has taken.
    SLuint32 frontDone = 0;
    SLuint32 playIndex = 0;
    slBufferQueueCallback qcb = nullptr;
    void* qctx = nullptr;
    slPlayCallback pcb = nullptr;
    void* pctx = nullptr;
    SLuint32 eventMask = 0;
    bool quit = false;
    pthread_t thread{};
    bool threadRunning = false;
    uint64_t posBase = 0;

    // Volume.
    SLmillibel level = 0;
    bool muted = false;
    bool stereoEnabled = false;
    SLpermille stereo = 0;

    // From a file: the decoded sound.
    std::vector<int16_t> pcm;
    uint64_t pcmFrames = 0;
    uint64_t cursor = 0;  // next frame to write
    bool loop = false;
    bool atEnd = false;

    Player();
    ~Player() override;
    void* itf(SLInterfaceID iid) override {
        if (same(iid, SL_IID_PLAY)) return &play;
        if (same(iid, SL_IID_VOLUME)) return &volume;
        if (same(iid, SL_IID_ANDROIDCONFIGURATION)) return &config;
        if (fromFile) {
            if (same(iid, SL_IID_SEEK)) return &seek;
            if (same(iid, SL_IID_PREFETCHSTATUS)) return &prefetch;
            return nullptr;
        }
        if (same(iid, SL_IID_BUFFERQUEUE) || same(iid, SL_IID_ANDROIDSIMPLEBUFFERQUEUE)) {
            return &queue;
        }
        return nullptr;
    }
    void applyVolume() {
        float g = muted || level <= SL_MILLIBEL_MIN ? 0.0f : powf(10.0f, float(level) / 2000.0f);
        float l = g, r = g;
        if (stereoEnabled) {
            // Constant power panning, -1000 (left) to 1000 (right).
            float pan = (float(stereo) / 1000.0f + 1.0f) * float(M_PI) / 4.0f;
            l = g * cosf(pan) * float(M_SQRT2);
            r = g * sinf(pan) * float(M_SQRT2);
        }
        if (np) {
            np->setAppVolume(std::min(l, 1.0f), std::min(r, 1.0f));
        } else {
            andruna_audio_set_volume(h, std::min(l, 1.0f), std::min(r, 1.0f));
        }
    }
};

Player* playerOf(const void* self) {
    return static_cast<Player*>(reinterpret_cast<const Itf*>(self)->owner);
}

// Converts samples the host does not take as they are (24 bits in 32,
// unsigned 8 bits are taken; big endian is refused at creation).
void* threadMain(void* arg) {
    Player* p = static_cast<Player*>(arg);
    std::unique_lock<std::mutex> g(p->mu);
    while (!p->quit) {
        if (p->playState != SL_PLAYSTATE_PLAYING) {
            p->cv.wait(g);
            continue;
        }
        if (p->fromFile) {
            if (p->cursor >= p->pcmFrames) {
                if (p->loop && p->pcmFrames > 0) {
                    p->cursor = 0;
                } else {
                    if (!p->atEnd) {
                        p->atEnd = true;
                        // The rest plays out; then the head is at the end.
                        g.unlock();
                        andruna_audio_stop(p->h);
                        struct andruna_audio_status st{};
                        st.size = sizeof(st);
                        while (andruna_audio_status(p->h, &st) == 0 &&
                               st.state == ANDRUNA_AUDIO_STATE_STOPPING) {
                            usleep(5000);
                        }
                        g.lock();
                        if (p->pcb && (p->eventMask & SL_PLAYEVENT_HEADATEND)) {
                            slPlayCallback cb = p->pcb;
                            void* ctx = p->pctx;
                            g.unlock();
                            cb(reinterpret_cast<SLPlayItf>(&p->play), ctx, SL_PLAYEVENT_HEADATEND);
                            g.lock();
                        }
                        // Android leaves the player paused at the end.
                        if (p->playState == SL_PLAYSTATE_PLAYING) p->playState = SL_PLAYSTATE_PAUSED;
                    }
                    continue;
                }
            }
            uint64_t from = p->cursor;
            uint32_t n = uint32_t(std::min<uint64_t>(p->pcmFrames - from, 4096));
            const int16_t* src = p->pcm.data() + from * p->channels;
            g.unlock();
            int64_t w = andruna_audio_write(p->h, src, n, 100000000);
            g.lock();
            if (w > 0 && p->cursor == from) p->cursor = from + uint64_t(w);
            continue;
        }
        if (p->buffers.empty()) {
            p->cv.wait(g);
            continue;
        }
        Buffer b = p->buffers.front();
        // The whole buffer, in order; it is consumed when the stream has
        // taken all of it.
        const SLuint32 frames = b.size / SLuint32(p->frameBytes);
        SLuint32 done = p->frontDone;
        g.unlock();
        int64_t w = andruna_audio_write(p->h, b.data + size_t(done) * p->frameBytes,
                                        frames - done, 20000000);
        if (w < 0) usleep(10000);
        g.lock();
        if (p->buffers.empty() || p->buffers.front().data != b.data || p->frontDone != done) {
            continue;  // cleared or stopped meanwhile
        }
        if (w > 0) p->frontDone = done + SLuint32(w);
        if (p->frontDone < frames) {
            if (w <= 0 && p->playState == SL_PLAYSTATE_PLAYING) {
                // A full stream that is not playing yet takes nothing: wait.
                p->cv.wait_for(g, std::chrono::milliseconds(5));
            }
            continue;
        }
        p->frontDone = 0;
        p->buffers.pop_front();
        p->playIndex++;
        slBufferQueueCallback cb = p->qcb;
        void* ctx = p->qctx;
        if (cb) {
            g.unlock();
            cb(reinterpret_cast<SLBufferQueueItf>(&p->queue), ctx);
            g.lock();
        }
    }
    return nullptr;
}

SLresult playSetState(SLPlayItf self, SLuint32 state) {
    Player* p = playerOf(self);
    if (state < SL_PLAYSTATE_STOPPED || state > SL_PLAYSTATE_PLAYING) {
        return SL_RESULT_PARAMETER_INVALID;
    }
    std::lock_guard<std::mutex> g(p->mu);
    if (state == p->playState) return SL_RESULT_SUCCESS;
    switch (state) {
        case SL_PLAYSTATE_PLAYING: {
            struct andruna_audio_status st{};
            st.size = sizeof(st);
            if (p->playState == SL_PLAYSTATE_STOPPED && andruna_audio_status(p->h, &st) == 0) {
                p->posBase = st.position;
            }
            if (p->fromFile && p->atEnd) {
                p->atEnd = false;
                p->cursor = 0;
            }
            andruna_audio_start(p->h);
            if (p->np) p->np->started();
            break;
        }
        case SL_PLAYSTATE_PAUSED:
            andruna_audio_pause(p->h);
            if (p->np) p->np->paused();
            break;
        default:
            // Stopped: the queue is kept (Android keeps it), what was taken
            // by the stream is dropped, the position starts again.
            andruna_audio_stop_now(p->h);
            andruna_audio_flush(p->h);
            p->frontDone = 0;
            if (p->fromFile) {
                p->cursor = 0;
                p->atEnd = false;
            }
            if (p->np) p->np->stopped();
            break;
    }
    p->playState = state;
    p->cv.notify_all();
    return SL_RESULT_SUCCESS;
}

SLresult playGetState(SLPlayItf self, SLuint32* s) {
    if (!s) return SL_RESULT_PARAMETER_INVALID;
    Player* p = playerOf(self);
    std::lock_guard<std::mutex> g(p->mu);
    *s = p->playState;
    return SL_RESULT_SUCCESS;
}

SLresult playGetDuration(SLPlayItf self, SLmillisecond* d) {
    if (!d) return SL_RESULT_PARAMETER_INVALID;
    Player* p = playerOf(self);
    *d = p->fromFile ? SLmillisecond(p->pcmFrames * 1000 / std::max<uint32_t>(1, p->rate))
                     : SL_TIME_UNKNOWN;
    return SL_RESULT_SUCCESS;
}

SLresult playGetPosition(SLPlayItf self, SLmillisecond* ms) {
    if (!ms) return SL_RESULT_PARAMETER_INVALID;
    Player* p = playerOf(self);
    struct andruna_audio_status st{};
    st.size = sizeof(st);
    uint64_t pos = 0;
    if (andruna_audio_status(p->h, &st) == 0 && st.position >= p->posBase) {
        pos = st.position - p->posBase;
    }
    if (p->fromFile && p->pcmFrames > 0) {
        pos = p->loop ? pos % p->pcmFrames : std::min(pos, p->pcmFrames);
    }
    *ms = SLmillisecond(pos * 1000 / std::max<uint32_t>(1, p->rate));
    return SL_RESULT_SUCCESS;
}

SLresult playRegisterCallback(SLPlayItf self, slPlayCallback cb, void* ctx) {
    Player* p = playerOf(self);
    std::lock_guard<std::mutex> g(p->mu);
    p->pcb = cb;
    p->pctx = ctx;
    return SL_RESULT_SUCCESS;
}

SLresult playSetMask(SLPlayItf self, SLuint32 mask) {
    Player* p = playerOf(self);
    std::lock_guard<std::mutex> g(p->mu);
    p->eventMask = mask;
    return SL_RESULT_SUCCESS;
}

SLresult playGetMask(SLPlayItf self, SLuint32* mask) {
    if (!mask) return SL_RESULT_PARAMETER_INVALID;
    *mask = playerOf(self)->eventMask;
    return SL_RESULT_SUCCESS;
}

// Markers and position updates: accepted, not delivered (quality debt).
SLresult playSetMarker(SLPlayItf, SLmillisecond) { return SL_RESULT_SUCCESS; }
SLresult playClearMarker(SLPlayItf) { return SL_RESULT_SUCCESS; }
SLresult playGetMarker(SLPlayItf, SLmillisecond* m) {
    if (!m) return SL_RESULT_PARAMETER_INVALID;
    *m = SL_TIME_UNKNOWN;
    return SL_RESULT_PRECONDITIONS_VIOLATED;
}
SLresult playSetPeriod(SLPlayItf, SLmillisecond) { return SL_RESULT_SUCCESS; }
SLresult playGetPeriod(SLPlayItf, SLmillisecond* m) {
    if (!m) return SL_RESULT_PARAMETER_INVALID;
    *m = 1000;
    return SL_RESULT_SUCCESS;
}

const SLPlayItf_ kPlay = {playSetState,  playGetState,  playGetDuration, playGetPosition,
                          playRegisterCallback, playSetMask, playGetMask, playSetMarker,
                          playClearMarker, playGetMarker, playSetPeriod, playGetPeriod};

SLresult bqEnqueue(SLBufferQueueItf self, const void* data, SLuint32 size) {
    Player* p = playerOf(self);
    if (!data || size == 0 || size % SLuint32(p->frameBytes) != 0) {
        return SL_RESULT_PARAMETER_INVALID;
    }
    std::lock_guard<std::mutex> g(p->mu);
    if (p->buffers.size() >= p->numBuffers) return SL_RESULT_BUFFER_INSUFFICIENT;
    p->buffers.push_back(Buffer{static_cast<const uint8_t*>(data), size});
    p->cv.notify_all();
    return SL_RESULT_SUCCESS;
}

SLresult bqClear(SLBufferQueueItf self) {
    Player* p = playerOf(self);
    std::lock_guard<std::mutex> g(p->mu);
    p->buffers.clear();
    p->frontDone = 0;
    p->playIndex = 0;
    return SL_RESULT_SUCCESS;
}

SLresult bqGetState(SLBufferQueueItf self, SLBufferQueueState* s) {
    if (!s) return SL_RESULT_PARAMETER_INVALID;
    Player* p = playerOf(self);
    std::lock_guard<std::mutex> g(p->mu);
    s->count = SLuint32(p->buffers.size());
    s->playIndex = p->playIndex;
    return SL_RESULT_SUCCESS;
}

SLresult bqRegisterCallback(SLBufferQueueItf self, slBufferQueueCallback cb, void* ctx) {
    Player* p = playerOf(self);
    std::lock_guard<std::mutex> g(p->mu);
    if (p->playState != SL_PLAYSTATE_STOPPED) return SL_RESULT_PRECONDITIONS_VIOLATED;
    p->qcb = cb;
    p->qctx = ctx;
    return SL_RESULT_SUCCESS;
}

const SLBufferQueueItf_ kQueue = {bqEnqueue, bqClear, bqGetState, bqRegisterCallback};

SLresult volSetLevel(SLVolumeItf self, SLmillibel l) {
    Player* p = playerOf(self);
    if (l > 0) return SL_RESULT_PARAMETER_INVALID;
    p->level = l;
    p->applyVolume();
    return SL_RESULT_SUCCESS;
}
SLresult volGetLevel(SLVolumeItf self, SLmillibel* l) {
    if (!l) return SL_RESULT_PARAMETER_INVALID;
    *l = playerOf(self)->level;
    return SL_RESULT_SUCCESS;
}
SLresult volGetMax(SLVolumeItf, SLmillibel* l) {
    if (!l) return SL_RESULT_PARAMETER_INVALID;
    *l = 0;
    return SL_RESULT_SUCCESS;
}
SLresult volSetMute(SLVolumeItf self, SLboolean m) {
    Player* p = playerOf(self);
    p->muted = m != 0;
    p->applyVolume();
    return SL_RESULT_SUCCESS;
}
SLresult volGetMute(SLVolumeItf self, SLboolean* m) {
    if (!m) return SL_RESULT_PARAMETER_INVALID;
    *m = playerOf(self)->muted;
    return SL_RESULT_SUCCESS;
}
SLresult volEnableStereo(SLVolumeItf self, SLboolean e) {
    Player* p = playerOf(self);
    p->stereoEnabled = e != 0;
    p->applyVolume();
    return SL_RESULT_SUCCESS;
}
SLresult volIsStereo(SLVolumeItf self, SLboolean* e) {
    if (!e) return SL_RESULT_PARAMETER_INVALID;
    *e = playerOf(self)->stereoEnabled;
    return SL_RESULT_SUCCESS;
}
SLresult volSetStereo(SLVolumeItf self, SLpermille s) {
    if (s < -1000 || s > 1000) return SL_RESULT_PARAMETER_INVALID;
    Player* p = playerOf(self);
    p->stereo = s;
    p->applyVolume();
    return SL_RESULT_SUCCESS;
}
SLresult volGetStereo(SLVolumeItf self, SLpermille* s) {
    if (!s) return SL_RESULT_PARAMETER_INVALID;
    *s = playerOf(self)->stereo;
    return SL_RESULT_SUCCESS;
}

const SLVolumeItf_ kVolume = {volSetLevel, volGetLevel,     volGetMax,   volSetMute,  volGetMute,
                              volEnableStereo, volIsStereo, volSetStereo, volGetStereo};

SLresult cfgSet(SLAndroidConfigurationItf self, const SLchar* key, const void* value,
                SLuint32 size) {
    // The stream type (SL_ANDROID_KEY_STREAM_TYPE) gives the player's usage
    // for the audio service's volumes and ducking; performance mode and the
    // like leave the stream as it is.
    if (key && value && size >= sizeof(SLint32) &&
        strcmp(reinterpret_cast<const char*>(key), "androidPlaybackStreamType") == 0) {
        Player* p = playerOf(self);
        switch (*static_cast<const SLint32*>(value)) {
            case 0: p->usage = 2; p->contentType = 1; break;   // VOICE: VOICE_COMMUNICATION
            case 1: p->usage = 13; p->contentType = 4; break;  // SYSTEM: ASSISTANCE_SONIFICATION
            case 2: p->usage = 6; p->contentType = 4; break;   // RING: NOTIFICATION_RINGTONE
            case 4: p->usage = 4; p->contentType = 4; break;   // ALARM
            case 5: p->usage = 5; p->contentType = 4; break;   // NOTIFICATION
            default: p->usage = 1; p->contentType = 2; break;  // MEDIA
        }
    }
    return SL_RESULT_SUCCESS;
}
SLresult cfgGet(SLAndroidConfigurationItf, const SLchar*, SLuint32*, void*) {
    return SL_RESULT_PARAMETER_INVALID;
}
SLresult cfgAcquire(SLAndroidConfigurationItf, SLuint32, void**) {
    return SL_RESULT_FEATURE_UNSUPPORTED;
}
SLresult cfgRelease(SLAndroidConfigurationItf, SLuint32) {
    return SL_RESULT_FEATURE_UNSUPPORTED;
}

const SLAndroidConfigurationItf_ kConfig = {cfgSet, cfgGet, cfgAcquire, cfgRelease};

SLresult seekSetPosition(SLSeekItf self, SLmillisecond ms, SLuint32) {
    Player* p = playerOf(self);
    std::lock_guard<std::mutex> g(p->mu);
    uint64_t f = uint64_t(ms) * p->rate / 1000;
    andruna_audio_stop_now(p->h);
    andruna_audio_flush(p->h);
    p->cursor = std::min(f, p->pcmFrames);
    p->atEnd = false;
    struct andruna_audio_status st{};
    st.size = sizeof(st);
    if (andruna_audio_status(p->h, &st) == 0) p->posBase = st.position - p->cursor;
    if (p->playState == SL_PLAYSTATE_PLAYING) andruna_audio_start(p->h);
    p->cv.notify_all();
    return SL_RESULT_SUCCESS;
}
SLresult seekSetLoop(SLSeekItf self, SLboolean loop, SLmillisecond start, SLmillisecond end) {
    Player* p = playerOf(self);
    // Whole-file loops only, as Android supports.
    if (loop && (start != 0 || end != SL_TIME_UNKNOWN)) return SL_RESULT_FEATURE_UNSUPPORTED;
    std::lock_guard<std::mutex> g(p->mu);
    p->loop = loop != 0;
    return SL_RESULT_SUCCESS;
}
SLresult seekGetLoop(SLSeekItf self, SLboolean* loop, SLmillisecond* start, SLmillisecond* end) {
    if (!loop || !start || !end) return SL_RESULT_PARAMETER_INVALID;
    *loop = playerOf(self)->loop;
    *start = 0;
    *end = SL_TIME_UNKNOWN;
    return SL_RESULT_SUCCESS;
}

const SLSeekItf_ kSeek = {seekSetPosition, seekSetLoop, seekGetLoop};

// The sound is decoded when the player is created: the data is always all
// there.
SLresult pfGetStatus(SLPrefetchStatusItf, SLuint32* s) {
    if (!s) return SL_RESULT_PARAMETER_INVALID;
    *s = SL_PREFETCHSTATUS_SUFFICIENTDATA;
    return SL_RESULT_SUCCESS;
}
SLresult pfGetFill(SLPrefetchStatusItf, SLpermille* f) {
    if (!f) return SL_RESULT_PARAMETER_INVALID;
    *f = 1000;
    return SL_RESULT_SUCCESS;
}
SLresult pfRegister(SLPrefetchStatusItf, slPrefetchCallback, void*) { return SL_RESULT_SUCCESS; }
SLresult pfSetMask(SLPrefetchStatusItf, SLuint32) { return SL_RESULT_SUCCESS; }
SLresult pfGetMask(SLPrefetchStatusItf, SLuint32* m) {
    if (!m) return SL_RESULT_PARAMETER_INVALID;
    *m = SL_PREFETCHEVENT_STATUSCHANGE | SL_PREFETCHEVENT_FILLLEVELCHANGE;
    return SL_RESULT_SUCCESS;
}
SLresult pfSetPeriod(SLPrefetchStatusItf, SLpermille) { return SL_RESULT_SUCCESS; }
SLresult pfGetPeriod(SLPrefetchStatusItf, SLpermille* p) {
    if (!p) return SL_RESULT_PARAMETER_INVALID;
    *p = 100;
    return SL_RESULT_SUCCESS;
}

const SLPrefetchStatusItf_ kPrefetch = {pfGetStatus, pfGetFill, pfRegister, pfSetMask,
                                        pfGetMask,   pfSetPeriod, pfGetPeriod};

Player::Player()
    : Obj(Kind::Player),
      play{&kPlay, this},
      queue{&kQueue, this},
      volume{&kVolume, this},
      config{&kConfig, this},
      seek{&kSeek, this},
      prefetch{&kPrefetch, this} {}

Player::~Player() {
    {
        std::lock_guard<std::mutex> g(mu);
        quit = true;
        cv.notify_all();
    }
    if (h) andruna_audio_stop_now(h);
    if (threadRunning) pthread_join(thread, nullptr);
    delete np;
    if (h) andruna_audio_close(h);
}

// Reads a file range (an Android file descriptor or a file URI).
bool readSource(void* loc, std::vector<uint8_t>& out) {
    SLuint32 type = static_cast<LocatorType*>(loc)->type;
    int fd = -1;
    int64_t off = 0, len = -1;
    bool own = false;
    if (type == SL_DATALOCATOR_ANDROIDFD) {
        auto* l = static_cast<LocatorAndroidFd*>(loc);
        fd = l->fd;
        off = l->offset;
        len = l->length;  // SL_DATALOCATOR_ANDROIDFD_USE_FILE_SIZE is -1
    } else if (type == SL_DATALOCATOR_URI) {
        const char* u = reinterpret_cast<const char*>(static_cast<LocatorUri*>(loc)->uri);
        if (!u) return false;
        if (strncmp(u, "file://", 7) == 0) u += 7;
        if (u[0] != '/') return false;  // network URIs: not supported
        fd = open(u, O_RDONLY | O_CLOEXEC);
        own = true;
    }
    if (fd < 0) return false;
    if (len < 0) {
        struct stat st;
        len = fstat(fd, &st) == 0 ? int64_t(st.st_size) - off : 0;
    }
    bool ok = len > 0 && len < (int64_t(512) << 20);
    if (ok) {
        out.resize(size_t(len));
        size_t done = 0;
        while (done < out.size()) {
            ssize_t n = pread(fd, out.data() + done, out.size() - done, off + off_t(done));
            if (n <= 0) break;
            done += size_t(n);
        }
        ok = done == out.size();
    }
    if (own) close(fd);
    return ok;
}

SLresult createPlayer(SLObjectItf* out, SLDataSource* src, SLDataSink* sink, SLuint32 n,
                      const SLInterfaceID* ids, const SLboolean* req) {
    if (!out || !src || !src->pLocator || !sink || !sink->pLocator) {
        return SL_RESULT_PARAMETER_INVALID;
    }
    if (static_cast<LocatorType*>(sink->pLocator)->type != SL_DATALOCATOR_OUTPUTMIX) {
        return SL_RESULT_FEATURE_UNSUPPORTED;
    }
    SLuint32 locType = static_cast<LocatorType*>(src->pLocator)->type;
    bool fromFile = locType == SL_DATALOCATOR_ANDROIDFD || locType == SL_DATALOCATOR_URI;
    bool fromQueue = locType == SL_DATALOCATOR_ANDROIDSIMPLEBUFFERQUEUE ||
                     locType == SL_DATALOCATOR_BUFFERQUEUE;
    if (!fromFile && !fromQueue) return SL_RESULT_FEATURE_UNSUPPORTED;
    SLresult r = checkRequired(Kind::Player, fromFile, n, ids, req);
    if (r != SL_RESULT_SUCCESS) return r;
    if (!andruna_audio_available()) return SL_RESULT_RESOURCE_ERROR;

    auto* p = new (std::nothrow) Player();
    if (!p) return SL_RESULT_MEMORY_FAILURE;
    p->fromFile = fromFile;
    if (fromQueue) {
        auto* f = static_cast<FormatPcm*>(src->pFormat);
        if (!f || (f->formatType != SL_DATAFORMAT_PCM &&
                   f->formatType != SL_ANDROID_DATAFORMAT_PCM_EX)) {
            delete p;
            return SL_RESULT_CONTENT_UNSUPPORTED;
        }
        bool isFloat = f->formatType == SL_ANDROID_DATAFORMAT_PCM_EX &&
                       f->representation == SL_ANDROID_PCM_REPRESENTATION_FLOAT;
        if (f->numChannels < 1 || f->numChannels > 8 || f->endianness == SL_BYTEORDER_BIGENDIAN ||
            f->containerSize < f->bitsPerSample) {
            delete p;
            return SL_RESULT_CONTENT_UNSUPPORTED;
        }
        switch (f->containerSize) {
            case 8:
                p->encoding = ANDRUNA_AUDIO_PCM_8;
                break;
            case 16:
                p->encoding = ANDRUNA_AUDIO_PCM_16;
                break;
            case 24:
                p->encoding = ANDRUNA_AUDIO_PCM_24_PACKED;
                break;
            case 32:
                // 24 in 32 is left-justified as a 32-bit sample.
                p->encoding = isFloat ? ANDRUNA_AUDIO_PCM_FLOAT : ANDRUNA_AUDIO_PCM_32;
                break;
            default:
                delete p;
                return SL_RESULT_CONTENT_UNSUPPORTED;
        }
        p->rate = f->samplesPerSec / 1000;
        p->channels = f->numChannels;
        p->frameBytes = int(f->numChannels * (f->containerSize / 8));
        p->numBuffers = static_cast<LocatorBufferQueue*>(src->pLocator)->numBuffers;
        if (p->numBuffers == 0) {
            delete p;
            return SL_RESULT_PARAMETER_INVALID;
        }
    } else {
        auto* f = static_cast<LocatorType*>(src->pFormat);
        if (!f || f->type != SL_DATAFORMAT_MIME || !andruna_audio_decode) {
            delete p;
            return SL_RESULT_CONTENT_UNSUPPORTED;
        }
        std::vector<uint8_t> bytes;
        if (!readSource(src->pLocator, bytes)) {
            delete p;
            return SL_RESULT_PARAMETER_INVALID;
        }
        andruna_audio_pcm pcm{};
        pcm.size = sizeof(pcm);
        if (andruna_audio_decode(bytes.data(), bytes.size(), 0, &pcm) != 0) {
            delete p;
            return SL_RESULT_CONTENT_UNSUPPORTED;
        }
        p->pcm.assign(pcm.data, pcm.data + pcm.frames * pcm.channels);
        p->pcmFrames = pcm.frames;
        p->rate = pcm.sample_rate;
        p->channels = pcm.channels;
        andruna_audio_pcm_free(pcm.token);
        p->encoding = ANDRUNA_AUDIO_PCM_16;
        p->frameBytes = int(2 * p->channels);
    }
    andruna_audio_config c{};
    c.size = sizeof(c);
    c.direction = ANDRUNA_AUDIO_OUTPUT;
    c.sample_rate = p->rate;
    c.channels = p->channels;
    c.encoding = p->encoding;
    c.flags = fromQueue ? ANDRUNA_AUDIO_LOW_LATENCY : 0;
    p->info.size = sizeof(p->info);
    if (andruna_audio_open(&c, &p->info, &p->h) != 0) {
        p->h = 0;
        delete p;
        return SL_RESULT_RESOURCE_ERROR;
    }
    if (fromQueue) andruna_audio_set_buffer(p->h, p->info.burst_frames);
    if (pthread_create(&p->thread, nullptr, threadMain, p) != 0) {
        delete p;
        return SL_RESULT_RESOURCE_ERROR;
    }
    p->threadRunning = true;
    *out = reinterpret_cast<SLObjectItf>(&p->object);
    return SL_RESULT_SUCCESS;
}


// ---- Audio recorder
//
// The default microphone (an IO device source) to an Android simple
// buffer queue: the host captures through sysd after the package's
// RECORD_AUDIO check (ADR 0134). A thread fills the queued buffers in
// order and runs the queue's callback when one is full.

constexpr SLresult SL_RESULT_PERMISSION_DENIED = 11;
constexpr SLuint32 SL_RECORDSTATE_STOPPED = 1;
constexpr SLuint32 SL_RECORDSTATE_PAUSED = 2;
constexpr SLuint32 SL_RECORDSTATE_RECORDING = 3;
constexpr SLuint32 SL_RECORDEVENT_HEADATLIMIT = 0x1;
constexpr SLuint32 SL_DATALOCATOR_IODEVICE = 3;
constexpr SLuint32 SL_IODEVICE_AUDIOINPUT = 1;

struct LocatorIODevice {
    SLuint32 type;
    SLuint32 deviceType;
    SLuint32 deviceID;
    SLObjectItf device;
};

struct RecBuffer {
    uint8_t* data;
    SLuint32 size;
};

struct Recorder : Obj {
    Itf record;
    Itf queue;
    Itf config;
    uint32_t rate = 0;
    uint32_t channels = 0;
    int frameBytes = 0;
    SLuint32 numBuffers = 0;
    uint64_t h = 0;
    andruna_audio_info info{};

    std::mutex mu;
    std::condition_variable cv;
    SLuint32 state = SL_RECORDSTATE_STOPPED;
    std::deque<RecBuffer> buffers;
    SLuint32 frontDone = 0;
    SLuint32 index = 0;
    slBufferQueueCallback qcb = nullptr;
    void* qctx = nullptr;
    slRecordCallback rcb = nullptr;
    void* rctx = nullptr;
    SLuint32 mask = 0;
    SLmillisecond limit = 0;  // 0: none
    bool limitReached = false;
    uint64_t recorded = 0;    // frames since the last start from stopped
    bool quit = false;
    pthread_t thread{};
    bool threadRunning = false;

    Recorder();
    ~Recorder() override;
    void* itf(SLInterfaceID iid) override {
        if (same(iid, SL_IID_RECORD)) return &record;
        if (same(iid, SL_IID_ANDROIDSIMPLEBUFFERQUEUE)) return &queue;
        if (same(iid, SL_IID_ANDROIDCONFIGURATION)) return &config;
        return nullptr;
    }
};

Recorder* recorderOf(const void* self) {
    return static_cast<Recorder*>(reinterpret_cast<const Itf*>(self)->owner);
}

void* recordMain(void* arg) {
    Recorder* r = static_cast<Recorder*>(arg);
    std::unique_lock<std::mutex> g(r->mu);
    while (!r->quit) {
        if (r->state != SL_RECORDSTATE_RECORDING || r->buffers.empty()) {
            r->cv.wait(g);
            continue;
        }
        RecBuffer b = r->buffers.front();
        const SLuint32 frames = b.size / SLuint32(r->frameBytes);
        SLuint32 done = r->frontDone;
        g.unlock();
        int64_t n = andruna_audio_read(r->h, b.data + size_t(done) * r->frameBytes, frames - done,
                                       20000000);
        if (n < 0) usleep(10000);
        g.lock();
        if (r->buffers.empty() || r->buffers.front().data != b.data || r->frontDone != done) {
            continue;  // cleared or stopped meanwhile
        }
        if (n > 0) {
            r->frontDone = done + SLuint32(n);
            r->recorded += uint64_t(n);
        }
        if (r->frontDone < frames) continue;
        r->frontDone = 0;
        r->buffers.pop_front();
        r->index++;
        slBufferQueueCallback cb = r->qcb;
        void* ctx = r->qctx;
        if (cb) {
            g.unlock();
            cb(reinterpret_cast<SLBufferQueueItf>(&r->queue), ctx);
            g.lock();
        }
        if (r->limit > 0 && !r->limitReached &&
            r->recorded * 1000 / std::max<uint32_t>(1, r->rate) >= r->limit) {
            // The duration limit: recording stops, as the specification says.
            r->limitReached = true;
            r->state = SL_RECORDSTATE_STOPPED;
            andruna_audio_stop(r->h);
            if (r->rcb && (r->mask & SL_RECORDEVENT_HEADATLIMIT)) {
                slRecordCallback rcb = r->rcb;
                void* rctx = r->rctx;
                g.unlock();
                rcb(reinterpret_cast<SLRecordItf>(&r->record), rctx, SL_RECORDEVENT_HEADATLIMIT);
                g.lock();
            }
        }
    }
    return nullptr;
}

SLresult recSetState(SLRecordItf self, SLuint32 state) {
    Recorder* r = recorderOf(self);
    if (state < SL_RECORDSTATE_STOPPED || state > SL_RECORDSTATE_RECORDING) {
        return SL_RESULT_PARAMETER_INVALID;
    }
    std::lock_guard<std::mutex> g(r->mu);
    if (state == r->state) return SL_RESULT_SUCCESS;
    if (state == SL_RECORDSTATE_RECORDING) {
        if (r->state == SL_RECORDSTATE_STOPPED) {
            r->recorded = 0;
            r->limitReached = false;
        }
        if (andruna_audio_start(r->h) != 0) return SL_RESULT_RESOURCE_ERROR;
    } else {
        // Capture has no pause: paused and stopped both stop the stream;
        // the queue is kept, the buffer being filled starts again.
        andruna_audio_stop(r->h);
        r->frontDone = 0;
    }
    r->state = state;
    r->cv.notify_all();
    return SL_RESULT_SUCCESS;
}

SLresult recGetState(SLRecordItf self, SLuint32* s) {
    if (!s) return SL_RESULT_PARAMETER_INVALID;
    Recorder* r = recorderOf(self);
    std::lock_guard<std::mutex> g(r->mu);
    *s = r->state;
    return SL_RESULT_SUCCESS;
}

SLresult recSetLimit(SLRecordItf self, SLmillisecond ms) {
    Recorder* r = recorderOf(self);
    std::lock_guard<std::mutex> g(r->mu);
    r->limit = ms == SL_TIME_UNKNOWN ? 0 : ms;
    return SL_RESULT_SUCCESS;
}

SLresult recGetPosition(SLRecordItf self, SLmillisecond* ms) {
    if (!ms) return SL_RESULT_PARAMETER_INVALID;
    Recorder* r = recorderOf(self);
    std::lock_guard<std::mutex> g(r->mu);
    *ms = SLmillisecond(r->recorded * 1000 / std::max<uint32_t>(1, r->rate));
    return SL_RESULT_SUCCESS;
}

SLresult recRegister(SLRecordItf self, slRecordCallback cb, void* ctx) {
    Recorder* r = recorderOf(self);
    std::lock_guard<std::mutex> g(r->mu);
    r->rcb = cb;
    r->rctx = ctx;
    return SL_RESULT_SUCCESS;
}

SLresult recSetMask(SLRecordItf self, SLuint32 mask) {
    Recorder* r = recorderOf(self);
    std::lock_guard<std::mutex> g(r->mu);
    r->mask = mask;
    return SL_RESULT_SUCCESS;
}

SLresult recGetMask(SLRecordItf self, SLuint32* mask) {
    if (!mask) return SL_RESULT_PARAMETER_INVALID;
    *mask = recorderOf(self)->mask;
    return SL_RESULT_SUCCESS;
}

// Markers and position updates: accepted, not delivered (quality debt).
SLresult recSetMarker(SLRecordItf, SLmillisecond) { return SL_RESULT_SUCCESS; }
SLresult recClearMarker(SLRecordItf) { return SL_RESULT_SUCCESS; }
SLresult recGetMarker(SLRecordItf, SLmillisecond* m) {
    if (!m) return SL_RESULT_PARAMETER_INVALID;
    *m = SL_TIME_UNKNOWN;
    return SL_RESULT_PRECONDITIONS_VIOLATED;
}
SLresult recSetPeriod(SLRecordItf, SLmillisecond) { return SL_RESULT_SUCCESS; }
SLresult recGetPeriod(SLRecordItf, SLmillisecond* m) {
    if (!m) return SL_RESULT_PARAMETER_INVALID;
    *m = 1000;
    return SL_RESULT_SUCCESS;
}

const SLRecordItf_ kRecord = {recSetState, recGetState, recSetLimit,   recGetPosition,
                              recRegister, recSetMask,  recGetMask,    recSetMarker,
                              recClearMarker, recGetMarker, recSetPeriod, recGetPeriod};

SLresult rqEnqueue(SLBufferQueueItf self, const void* data, SLuint32 size) {
    Recorder* r = recorderOf(self);
    if (!data || size == 0 || size % SLuint32(r->frameBytes) != 0) {
        return SL_RESULT_PARAMETER_INVALID;
    }
    std::lock_guard<std::mutex> g(r->mu);
    if (r->buffers.size() >= r->numBuffers) return SL_RESULT_BUFFER_INSUFFICIENT;
    // The app's buffer is filled: the queue holds it writable.
    r->buffers.push_back(RecBuffer{static_cast<uint8_t*>(const_cast<void*>(data)), size});
    r->cv.notify_all();
    return SL_RESULT_SUCCESS;
}

SLresult rqClear(SLBufferQueueItf self) {
    Recorder* r = recorderOf(self);
    std::lock_guard<std::mutex> g(r->mu);
    r->buffers.clear();
    r->frontDone = 0;
    r->index = 0;
    return SL_RESULT_SUCCESS;
}

SLresult rqGetState(SLBufferQueueItf self, SLBufferQueueState* st) {
    if (!st) return SL_RESULT_PARAMETER_INVALID;
    Recorder* r = recorderOf(self);
    std::lock_guard<std::mutex> g(r->mu);
    st->count = SLuint32(r->buffers.size());
    st->playIndex = r->index;
    return SL_RESULT_SUCCESS;
}

SLresult rqRegister(SLBufferQueueItf self, slBufferQueueCallback cb, void* ctx) {
    Recorder* r = recorderOf(self);
    std::lock_guard<std::mutex> g(r->mu);
    if (r->state != SL_RECORDSTATE_STOPPED) return SL_RESULT_PRECONDITIONS_VIOLATED;
    r->qcb = cb;
    r->qctx = ctx;
    return SL_RESULT_SUCCESS;
}

const SLBufferQueueItf_ kRecQueue = {rqEnqueue, rqClear, rqGetState, rqRegister};

// The recording preset (SL_ANDROID_KEY_RECORDING_PRESET) and the like are
// accepted: the default microphone is captured as Windows processes it.
SLresult rcfgSet(SLAndroidConfigurationItf, const SLchar*, const void*, SLuint32) {
    return SL_RESULT_SUCCESS;
}

const SLAndroidConfigurationItf_ kRecConfig = {rcfgSet, cfgGet, cfgAcquire, cfgRelease};

Recorder::Recorder()
    : Obj(Kind::Recorder),
      record{&kRecord, this},
      queue{&kRecQueue, this},
      config{&kRecConfig, this} {}

Recorder::~Recorder() {
    {
        std::lock_guard<std::mutex> g(mu);
        quit = true;
        cv.notify_all();
    }
    if (h) andruna_audio_stop(h);
    if (threadRunning) pthread_join(thread, nullptr);
    if (h) andruna_audio_close(h);
}

SLresult createRecorder(SLObjectItf* out, SLDataSource* src, SLDataSink* sink, SLuint32 n,
                        const SLInterfaceID* ids, const SLboolean* req) {
    if (!out || !src || !src->pLocator || !sink || !sink->pLocator) {
        return SL_RESULT_PARAMETER_INVALID;
    }
    auto* dev = static_cast<LocatorIODevice*>(src->pLocator);
    if (dev->type != SL_DATALOCATOR_IODEVICE || dev->deviceType != SL_IODEVICE_AUDIOINPUT) {
        return SL_RESULT_FEATURE_UNSUPPORTED;
    }
    if (static_cast<LocatorType*>(sink->pLocator)->type != SL_DATALOCATOR_ANDROIDSIMPLEBUFFERQUEUE) {
        return SL_RESULT_FEATURE_UNSUPPORTED;
    }
    SLresult res = checkRequired(Kind::Recorder, false, n, ids, req);
    if (res != SL_RESULT_SUCCESS) return res;
    if (!andruna_audio_available()) return SL_RESULT_RESOURCE_ERROR;
    auto* f = static_cast<FormatPcm*>(sink->pFormat);
    if (!f || (f->formatType != SL_DATAFORMAT_PCM && f->formatType != SL_ANDROID_DATAFORMAT_PCM_EX)) {
        return SL_RESULT_CONTENT_UNSUPPORTED;
    }
    bool isFloat = f->formatType == SL_ANDROID_DATAFORMAT_PCM_EX &&
                   f->representation == SL_ANDROID_PCM_REPRESENTATION_FLOAT;
    if (f->numChannels < 1 || f->numChannels > 8 || f->endianness == SL_BYTEORDER_BIGENDIAN ||
        f->containerSize != f->bitsPerSample) {
        return SL_RESULT_CONTENT_UNSUPPORTED;
    }
    uint32_t enc = 0;
    switch (f->containerSize) {
        case 8: enc = ANDRUNA_AUDIO_PCM_8; break;
        case 16: enc = ANDRUNA_AUDIO_PCM_16; break;
        case 24: enc = ANDRUNA_AUDIO_PCM_24_PACKED; break;
        case 32: enc = isFloat ? ANDRUNA_AUDIO_PCM_FLOAT : ANDRUNA_AUDIO_PCM_32; break;
        default: return SL_RESULT_CONTENT_UNSUPPORTED;
    }
    SLuint32 numBuffers = static_cast<LocatorBufferQueue*>(sink->pLocator)->numBuffers;
    if (numBuffers == 0) return SL_RESULT_PARAMETER_INVALID;
    auto* r = new (std::nothrow) Recorder();
    if (!r) return SL_RESULT_MEMORY_FAILURE;
    r->rate = f->samplesPerSec / 1000;
    r->channels = f->numChannels;
    r->frameBytes = int(f->numChannels * (f->containerSize / 8));
    r->numBuffers = numBuffers;
    andruna_audio_config c{};
    c.size = sizeof(c);
    c.direction = ANDRUNA_AUDIO_INPUT;
    c.sample_rate = r->rate;
    c.channels = r->channels;
    c.encoding = enc;
    r->info.size = sizeof(r->info);
    int32_t e = andruna_audio_open(&c, &r->info, &r->h);
    if (e != 0) {
        r->h = 0;
        delete r;
        // Without RECORD_AUDIO, as Android's engine answers.
        return e == -EACCES ? SL_RESULT_PERMISSION_DENIED : SL_RESULT_RESOURCE_ERROR;
    }
    if (pthread_create(&r->thread, nullptr, recordMain, r) != 0) {
        delete r;
        return SL_RESULT_RESOURCE_ERROR;
    }
    r->threadRunning = true;
    *out = reinterpret_cast<SLObjectItf>(&r->object);
    return SL_RESULT_SUCCESS;
}

// Registers a realized player with the audio service.
void realizePlayer(Obj* o) {
    Player* p = static_cast<Player*>(o);
    p->np = new andruna::NativePlayer(p->fromFile ? andruna::NativePlayer::kTypeOpenSlUriFd
                                                  : andruna::NativePlayer::kTypeOpenSlBufferQueue,
                                      p->usage, p->contentType, p->h);
    p->np->track();
    p->applyVolume();
}

// ---- Engine

SLresult engUnsupported6(SLEngineItf, SLObjectItf*, SLuint32, SLuint32, const SLInterfaceID*,
                         const SLboolean*) {
    return SL_RESULT_FEATURE_UNSUPPORTED;
}

SLresult engCreatePlayer(SLEngineItf, SLObjectItf* out, SLDataSource* src, SLDataSink* sink,
                         SLuint32 n, const SLInterfaceID* ids, const SLboolean* req) {
    return createPlayer(out, src, sink, n, ids, req);
}

SLresult engCreateRecorder(SLEngineItf, SLObjectItf* out, SLDataSource* src, SLDataSink* sink,
                           SLuint32 n, const SLInterfaceID* ids, const SLboolean* req) {
    return createRecorder(out, src, sink, n, ids, req);
}

SLresult engCreateMidi(SLEngineItf, SLObjectItf*, SLDataSource*, SLDataSource*, SLDataSink*,
                       SLDataSink*, SLDataSink*, SLuint32, const SLInterfaceID*,
                       const SLboolean*) {
    return SL_RESULT_FEATURE_UNSUPPORTED;
}

SLresult engUnsupported4(SLEngineItf, SLObjectItf*, SLuint32, const SLInterfaceID*,
                         const SLboolean*) {
    return SL_RESULT_FEATURE_UNSUPPORTED;
}

SLresult engCreateOutputMix(SLEngineItf, SLObjectItf* out, SLuint32 n, const SLInterfaceID* ids,
                            const SLboolean* req) {
    if (!out) return SL_RESULT_PARAMETER_INVALID;
    SLresult r = checkRequired(Kind::OutputMix, false, n, ids, req);
    if (r != SL_RESULT_SUCCESS) return r;
    auto* m = new (std::nothrow) OutputMix();
    if (!m) return SL_RESULT_MEMORY_FAILURE;
    *out = reinterpret_cast<SLObjectItf>(&m->object);
    return SL_RESULT_SUCCESS;
}

SLresult engCreateMetadata(SLEngineItf, SLObjectItf*, SLDataSource*, SLuint32,
                           const SLInterfaceID*, const SLboolean*) {
    return SL_RESULT_FEATURE_UNSUPPORTED;
}

SLresult engCreateExtension(SLEngineItf, SLObjectItf*, void*, SLuint32, SLuint32,
                            const SLInterfaceID*, const SLboolean*) {
    return SL_RESULT_FEATURE_UNSUPPORTED;
}

const SLInterfaceID* engineObjectIds(SLuint32 objectId, SLuint32* n);

SLresult engQueryNum(SLEngineItf, SLuint32 objectId, SLuint32* n) {
    if (!n) return SL_RESULT_PARAMETER_INVALID;
    return engineObjectIds(objectId, n) ? SL_RESULT_SUCCESS : SL_RESULT_FEATURE_UNSUPPORTED;
}

SLresult engQuery(SLEngineItf, SLuint32 objectId, SLuint32 index, SLInterfaceID* id) {
    SLuint32 n = 0;
    const SLInterfaceID* ids = engineObjectIds(objectId, &n);
    if (!id) return SL_RESULT_PARAMETER_INVALID;
    if (!ids) return SL_RESULT_FEATURE_UNSUPPORTED;
    if (index >= n) return SL_RESULT_PARAMETER_INVALID;
    *id = ids[index];
    return SL_RESULT_SUCCESS;
}

SLresult engQueryNumExt(SLEngineItf, SLuint32* n) {
    if (!n) return SL_RESULT_PARAMETER_INVALID;
    *n = 0;
    return SL_RESULT_SUCCESS;
}

SLresult engQueryExt(SLEngineItf, SLuint32, SLchar*, SLint16*) {
    return SL_RESULT_PARAMETER_INVALID;
}

SLresult engIsExt(SLEngineItf, const SLchar*, SLboolean* s) {
    if (!s) return SL_RESULT_PARAMETER_INVALID;
    *s = 0;
    return SL_RESULT_SUCCESS;
}

const SLEngineItf_ kEngine = {engUnsupported6,   engUnsupported6,  engCreatePlayer,
                              engCreateRecorder, engCreateMidi,    engUnsupported4,
                              engUnsupported4,   engCreateOutputMix, engCreateMetadata,
                              engCreateExtension, engQueryNum,     engQuery,
                              engQueryNumExt,    engQueryExt,      engIsExt};

SLresult capProfiles(SLEngineCapabilitiesItf, SLuint16* p) {
    if (!p) return SL_RESULT_PARAMETER_INVALID;
    *p = 0x1;  // SL_PROFILES_PHONE
    return SL_RESULT_SUCCESS;
}
SLresult capVoices(SLEngineCapabilitiesItf, SLuint16, SLint16*, SLboolean*, SLint16*) {
    return SL_RESULT_FEATURE_UNSUPPORTED;
}
SLresult capMidi(SLEngineCapabilitiesItf, SLint16* n) {
    if (!n) return SL_RESULT_PARAMETER_INVALID;
    *n = 0;
    return SL_RESULT_SUCCESS;
}
SLresult capVersion(SLEngineCapabilitiesItf, SLint16* major, SLint16* minor, SLint16* step) {
    if (!major || !minor || !step) return SL_RESULT_PARAMETER_INVALID;
    *major = 1;
    *minor = 0;
    *step = 1;
    return SL_RESULT_SUCCESS;
}
SLresult capLed(SLEngineCapabilitiesItf, SLuint32*, SLuint32*, void*) {
    return SL_RESULT_FEATURE_UNSUPPORTED;
}
SLresult capThreadSafe(SLEngineCapabilitiesItf, SLboolean* t) {
    if (!t) return SL_RESULT_PARAMETER_INVALID;
    *t = 1;
    return SL_RESULT_SUCCESS;
}

const SLEngineCapabilitiesItf_ kCaps = {capProfiles, capVoices, capMidi,      capVersion,
                                        capLed,      capLed,    capThreadSafe};

struct Engine : Obj {
    Itf engine{&kEngine, this};
    Itf caps{&kCaps, this};
    Engine() : Obj(Kind::Engine) {}
    void* itf(SLInterfaceID iid) override {
        if (same(iid, SL_IID_ENGINE)) return &engine;
        if (same(iid, SL_IID_ENGINECAPABILITIES)) return &caps;
        return nullptr;
    }
};

const SLInterfaceID* engineObjectIds(SLuint32 objectId, SLuint32* n) {
    // SL_OBJECTID_ENGINE 0x1001, OUTPUTMIX 0x1007, AUDIOPLAYER 0x1004,
    // AUDIORECORDER 0x1005.
    static SLInterfaceID e[3], m[2], p[6], r[4];
    r[0] = SL_IID_OBJECT, r[1] = SL_IID_RECORD, r[2] = SL_IID_ANDROIDSIMPLEBUFFERQUEUE,
    r[3] = SL_IID_ANDROIDCONFIGURATION;
    e[0] = SL_IID_OBJECT, e[1] = SL_IID_ENGINE, e[2] = SL_IID_ENGINECAPABILITIES;
    m[0] = SL_IID_OBJECT, m[1] = SL_IID_OUTPUTMIX;
    p[0] = SL_IID_OBJECT, p[1] = SL_IID_PLAY, p[2] = SL_IID_VOLUME,
    p[3] = SL_IID_ANDROIDSIMPLEBUFFERQUEUE, p[4] = SL_IID_BUFFERQUEUE,
    p[5] = SL_IID_ANDROIDCONFIGURATION;
    switch (objectId) {
        case 0x1001:
            *n = 3;
            return e;
        case 0x1007:
            *n = 2;
            return m;
        case 0x1004:
            *n = 6;
            return p;
        case 0x1005:
            *n = 4;
            return r;
        default:
            *n = 0;
            return nullptr;
    }
}

}  // namespace

extern "C" __attribute__((visibility("default"))) SLresult slCreateEngine(
        SLObjectItf* out, SLuint32 numOptions, const SLEngineOption* options, SLuint32 n,
        const SLInterfaceID* ids, const SLboolean* req) {
    if (!out || (numOptions > 0 && !options)) return SL_RESULT_PARAMETER_INVALID;
    *out = nullptr;
    SLresult r = checkRequired(Kind::Engine, false, n, ids, req);
    if (r != SL_RESULT_SUCCESS) return r;
    auto* e = new (std::nothrow) Engine();
    if (!e) return SL_RESULT_MEMORY_FAILURE;
    *out = reinterpret_cast<SLObjectItf>(&e->object);
    return SL_RESULT_SUCCESS;
}

extern "C" __attribute__((visibility("default"))) SLresult slQueryNumSupportedEngineInterfaces(
        SLuint32* n) {
    if (!n) return SL_RESULT_PARAMETER_INVALID;
    *n = 3;
    return SL_RESULT_SUCCESS;
}

extern "C" __attribute__((visibility("default"))) SLresult slQuerySupportedEngineInterfaces(
        SLuint32 index, SLInterfaceID* id) {
    SLuint32 n = 0;
    const SLInterfaceID* ids = engineObjectIds(0x1001, &n);
    if (!id || index >= n) return SL_RESULT_PARAMETER_INVALID;
    *id = ids[index];
    return SL_RESULT_SUCCESS;
}
