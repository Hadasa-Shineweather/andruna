// Andruna: libaaudio.so, the NDK's AAudio on the host's WASAPI streams
// (ADR 0114; aosp/guest/media/andruna_audio.h).
//
// Each AAudio stream is one host stream. The constants and functions are
// the NDK's (API 26 to 35) with the same values and ABI; the declarations
// are Andruna's own, so the library needs no AAudio header.
//
// - Shared mode only (EXCLUSIVE falls back to SHARED, as Android does when
//   MMAP is not available); LOW_LATENCY opens the engine's smallest period
//   and lets a callback client compute each period just before the
//   endpoint needs it.
// - Data callbacks run on a thread of the library; numFrames varies unless
//   setFramesPerDataCallback was called.
// - A stream that was opened on the default device is disconnected when
//   the default output changes (AAUDIO_ERROR_DISCONNECTED, the error
//   callback once), as on Android; the app reopens it.
// - Formats: I16, FLOAT, I24_PACKED, I32. No IEC61937, no offload.

#include <errno.h>
#include <pthread.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#include <algorithm>
#include <atomic>
#include <mutex>
#include <vector>

#include "andruna_audio.h"
#include "native_player.h"

extern "C" {

typedef int32_t aaudio_result_t;
typedef int32_t aaudio_direction_t;
typedef int32_t aaudio_format_t;
typedef int32_t aaudio_sharing_mode_t;
typedef int32_t aaudio_performance_mode_t;
typedef int32_t aaudio_stream_state_t;
typedef int32_t aaudio_usage_t;
typedef int32_t aaudio_content_type_t;
typedef int32_t aaudio_input_preset_t;
typedef int32_t aaudio_allowed_capture_policy_t;
typedef int32_t aaudio_session_id_t;
typedef int32_t aaudio_spatialization_behavior_t;
typedef uint32_t aaudio_channel_mask_t;
typedef int32_t aaudio_data_callback_result_t;

struct AAudioStreamStruct;
struct AAudioStreamBuilderStruct;
typedef struct AAudioStreamStruct AAudioStream;
typedef struct AAudioStreamBuilderStruct AAudioStreamBuilder;

typedef aaudio_data_callback_result_t (*AAudioStream_dataCallback)(AAudioStream* stream,
                                                                    void* userData,
                                                                    void* audioData,
                                                                    int32_t numFrames);
typedef void (*AAudioStream_errorCallback)(AAudioStream* stream, void* userData,
                                           aaudio_result_t error);
typedef void (*AAudioStream_presentationEndCallback)(AAudioStream* stream, void* userData);

}  // extern "C"

namespace {

constexpr aaudio_result_t AAUDIO_OK = 0;
constexpr aaudio_result_t AAUDIO_ERROR_DISCONNECTED = -899;
constexpr aaudio_result_t AAUDIO_ERROR_ILLEGAL_ARGUMENT = -898;
constexpr aaudio_result_t AAUDIO_ERROR_INTERNAL = -896;
constexpr aaudio_result_t AAUDIO_ERROR_INVALID_STATE = -895;
constexpr aaudio_result_t AAUDIO_ERROR_INVALID_HANDLE = -892;
constexpr aaudio_result_t AAUDIO_ERROR_UNIMPLEMENTED = -890;
constexpr aaudio_result_t AAUDIO_ERROR_UNAVAILABLE = -889;
constexpr aaudio_result_t AAUDIO_ERROR_NO_FREE_HANDLES = -888;
constexpr aaudio_result_t AAUDIO_ERROR_NO_MEMORY = -887;
constexpr aaudio_result_t AAUDIO_ERROR_NULL = -886;
constexpr aaudio_result_t AAUDIO_ERROR_TIMEOUT = -885;
constexpr aaudio_result_t AAUDIO_ERROR_WOULD_BLOCK = -884;
constexpr aaudio_result_t AAUDIO_ERROR_INVALID_FORMAT = -883;
constexpr aaudio_result_t AAUDIO_ERROR_OUT_OF_RANGE = -882;
constexpr aaudio_result_t AAUDIO_ERROR_NO_SERVICE = -881;
constexpr aaudio_result_t AAUDIO_ERROR_INVALID_RATE = -880;

constexpr int32_t AAUDIO_UNSPECIFIED = 0;
constexpr aaudio_direction_t AAUDIO_DIRECTION_OUTPUT = 0;
constexpr aaudio_direction_t AAUDIO_DIRECTION_INPUT = 1;
constexpr aaudio_format_t AAUDIO_FORMAT_PCM_I16 = 1;
constexpr aaudio_format_t AAUDIO_FORMAT_PCM_FLOAT = 2;
constexpr aaudio_format_t AAUDIO_FORMAT_PCM_I24_PACKED = 3;
constexpr aaudio_format_t AAUDIO_FORMAT_PCM_I32 = 4;
constexpr aaudio_sharing_mode_t AAUDIO_SHARING_MODE_SHARED = 1;
constexpr aaudio_performance_mode_t AAUDIO_PERFORMANCE_MODE_NONE = 10;
constexpr aaudio_performance_mode_t AAUDIO_PERFORMANCE_MODE_LOW_LATENCY = 12;

constexpr aaudio_stream_state_t AAUDIO_STREAM_STATE_UNINITIALIZED = 0;
constexpr aaudio_stream_state_t AAUDIO_STREAM_STATE_UNKNOWN = 1;
constexpr aaudio_stream_state_t AAUDIO_STREAM_STATE_OPEN = 2;
constexpr aaudio_stream_state_t AAUDIO_STREAM_STATE_STARTING = 3;
constexpr aaudio_stream_state_t AAUDIO_STREAM_STATE_STARTED = 4;
constexpr aaudio_stream_state_t AAUDIO_STREAM_STATE_PAUSING = 5;
constexpr aaudio_stream_state_t AAUDIO_STREAM_STATE_PAUSED = 6;
constexpr aaudio_stream_state_t AAUDIO_STREAM_STATE_FLUSHING = 7;
constexpr aaudio_stream_state_t AAUDIO_STREAM_STATE_FLUSHED = 8;
constexpr aaudio_stream_state_t AAUDIO_STREAM_STATE_STOPPING = 9;
constexpr aaudio_stream_state_t AAUDIO_STREAM_STATE_STOPPED = 10;
constexpr aaudio_stream_state_t AAUDIO_STREAM_STATE_CLOSING = 11;
constexpr aaudio_stream_state_t AAUDIO_STREAM_STATE_CLOSED = 12;
constexpr aaudio_stream_state_t AAUDIO_STREAM_STATE_DISCONNECTED = 13;

constexpr aaudio_data_callback_result_t AAUDIO_CALLBACK_RESULT_STOP = 1;
constexpr aaudio_session_id_t AAUDIO_SESSION_ID_NONE = -1;
constexpr aaudio_usage_t AAUDIO_USAGE_MEDIA = 1;
constexpr aaudio_content_type_t AAUDIO_CONTENT_TYPE_MUSIC = 2;
constexpr aaudio_input_preset_t AAUDIO_INPUT_PRESET_VOICE_RECOGNITION = 6;
constexpr aaudio_allowed_capture_policy_t AAUDIO_ALLOW_CAPTURE_BY_ALL = 1;
constexpr aaudio_spatialization_behavior_t AAUDIO_SPATIALIZATION_BEHAVIOR_AUTO = 1;
constexpr int64_t kNanos = 1000000000;

int64_t nowNs() {
    timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return int64_t(t.tv_sec) * kNanos + t.tv_nsec;
}

struct Params {
    int32_t deviceId = AAUDIO_UNSPECIFIED;
    int32_t sampleRate = AAUDIO_UNSPECIFIED;
    int32_t channelCount = AAUDIO_UNSPECIFIED;
    aaudio_channel_mask_t channelMask = 0;
    aaudio_format_t format = AAUDIO_UNSPECIFIED;
    aaudio_sharing_mode_t sharing = AAUDIO_SHARING_MODE_SHARED;
    aaudio_direction_t direction = AAUDIO_DIRECTION_OUTPUT;
    int32_t capacity = AAUDIO_UNSPECIFIED;
    aaudio_performance_mode_t performance = AAUDIO_PERFORMANCE_MODE_NONE;
    aaudio_usage_t usage = AAUDIO_USAGE_MEDIA;
    aaudio_content_type_t content = AAUDIO_CONTENT_TYPE_MUSIC;
    aaudio_input_preset_t preset = AAUDIO_INPUT_PRESET_VOICE_RECOGNITION;
    aaudio_allowed_capture_policy_t capturePolicy = AAUDIO_ALLOW_CAPTURE_BY_ALL;
    aaudio_session_id_t session = AAUDIO_SESSION_ID_NONE;
    aaudio_spatialization_behavior_t spatialization = AAUDIO_SPATIALIZATION_BEHAVIOR_AUTO;
    bool contentSpatialized = false;
    bool privacySensitive = false;
    AAudioStream_dataCallback dataCb = nullptr;
    void* dataUser = nullptr;
    int32_t framesPerCallback = AAUDIO_UNSPECIFIED;
    AAudioStream_errorCallback errorCb = nullptr;
    void* errorUser = nullptr;
};

int32_t bytesPerSample(aaudio_format_t f) {
    switch (f) {
        case AAUDIO_FORMAT_PCM_I16:
            return 2;
        case AAUDIO_FORMAT_PCM_I24_PACKED:
            return 3;
        default:
            return 4;
    }
}

uint32_t hostEncoding(aaudio_format_t f) {
    switch (f) {
        case AAUDIO_FORMAT_PCM_I16:
            return ANDRUNA_AUDIO_PCM_16;
        case AAUDIO_FORMAT_PCM_FLOAT:
            return ANDRUNA_AUDIO_PCM_FLOAT;
        case AAUDIO_FORMAT_PCM_I24_PACKED:
            return ANDRUNA_AUDIO_PCM_24_PACKED;
        case AAUDIO_FORMAT_PCM_I32:
            return ANDRUNA_AUDIO_PCM_32;
        default:
            return 0;
    }
}

aaudio_result_t fromErrno(int64_t e) {
    switch (e) {
        case -ENODEV:
            return AAUDIO_ERROR_DISCONNECTED;
        case -EINVAL:
            return AAUDIO_ERROR_ILLEGAL_ARGUMENT;
        case -EBUSY:
            return AAUDIO_ERROR_INVALID_STATE;
        case -ENOMEM:
            return AAUDIO_ERROR_NO_MEMORY;
        case -EACCES:
            return AAUDIO_ERROR_UNAVAILABLE;
        default:
            return AAUDIO_ERROR_INTERNAL;
    }
}

std::atomic<int32_t> gSession{1};

}  // namespace

struct AAudioStreamBuilderStruct {
    Params p;
};

struct AAudioStreamStruct {
    Params p;
    uint64_t h = 0;
    andruna_audio_info info{};
    int32_t frameBytes = 0;
    int32_t channels = 0;
    aaudio_session_id_t session = AAUDIO_SESSION_ID_NONE;
    std::mutex mu;
    // The requested state (what the host does not know: flushed, a stop
    // still draining on an input, closed).
    aaudio_stream_state_t state = AAUDIO_STREAM_STATE_OPEN;
    std::atomic<bool> cbRun{false};
    pthread_t cbThread{};
    bool cbJoinable = false;
    pthread_t cbSelf{};
    std::atomic<bool> errorReported{false};
    int32_t bufferSize = 0;
    // Output streams: registered with the audio service, which scales and
    // ducks them (ADR 0115).
    andruna::NativePlayer* player = nullptr;
};

namespace {

// The current state, the host's progress folded in.
aaudio_stream_state_t stateOf(AAudioStream* s) {
    struct andruna_audio_status st{};
    st.size = sizeof(st);
    std::lock_guard<std::mutex> l(s->mu);
    if (s->state == AAUDIO_STREAM_STATE_CLOSED) return s->state;
    if (andruna_audio_status(s->h, &st) == 0) {
        if (st.disconnected) return AAUDIO_STREAM_STATE_DISCONNECTED;
        if (s->state == AAUDIO_STREAM_STATE_STOPPING && st.state == ANDRUNA_AUDIO_STATE_STOPPED) {
            s->state = AAUDIO_STREAM_STATE_STOPPED;
        }
        if (s->state == AAUDIO_STREAM_STATE_STARTED && st.state == ANDRUNA_AUDIO_STATE_STOPPED) {
            // A callback returned STOP and the queue played out.
            s->state = AAUDIO_STREAM_STATE_STOPPED;
        }
    }
    return s->state;
}

void reportError(AAudioStream* s, aaudio_result_t e) {
    if (s->p.errorCb && !s->errorReported.exchange(true)) {
        s->p.errorCb(s, s->p.errorUser, e);
    }
}

void* callbackMain(void* arg) {
    auto* s = static_cast<AAudioStream*>(arg);
    s->cbSelf = pthread_self();
    const bool output = s->p.direction == AAUDIO_DIRECTION_OUTPUT;
    const int32_t fixed = s->p.framesPerCallback;
    const int32_t maxFrames = std::max<int32_t>(
            int32_t(s->info.capacity_frames), std::max(fixed, int32_t(s->info.burst_frames)));
    std::vector<uint8_t> buf(size_t(maxFrames) * size_t(s->frameBytes));
    while (s->cbRun.load()) {
        int64_t n;
        if (output) {
            // Room for the next callback: any amount (the endpoint's demand),
            // or the fixed size the app asked for.
            n = andruna_audio_wait(s->h, fixed > 0 ? uint32_t(fixed) : 1u, 100000000);
            if (n < 0) {
                reportError(s, fromErrno(n));
                break;
            }
            if (!s->cbRun.load()) break;
            if (fixed > 0 ? n < fixed : n <= 0) continue;
            int32_t frames = fixed > 0 ? fixed : int32_t(std::min<int64_t>(n, maxFrames));
            aaudio_data_callback_result_t r = s->p.dataCb(s, s->p.dataUser, buf.data(), frames);
            int64_t w = andruna_audio_write(s->h, buf.data(), uint32_t(frames), 1000000000);
            if (w < 0) {
                reportError(s, fromErrno(w));
                break;
            }
            if (r == AAUDIO_CALLBACK_RESULT_STOP) {
                andruna_audio_stop(s->h);
                break;
            }
        } else {
            int32_t frames = fixed > 0 ? fixed : int32_t(s->info.burst_frames);
            // Only whole callbacks: collect the frames of one, keeping
            // what each read returns.
            int32_t got = 0;
            n = 0;
            while (got < frames && s->cbRun.load()) {
                n = andruna_audio_read(s->h, buf.data() + size_t(got) * size_t(s->frameBytes),
                                       uint32_t(frames - got), 100000000);
                if (n < 0) break;
                got += int32_t(n);
            }
            if (n < 0) {
                reportError(s, fromErrno(n));
                break;
            }
            if (got < frames) break;  // stopping
            if (s->p.dataCb(s, s->p.dataUser, buf.data(), frames) == AAUDIO_CALLBACK_RESULT_STOP) {
                andruna_audio_stop_now(s->h);
                std::lock_guard<std::mutex> l(s->mu);
                s->state = AAUDIO_STREAM_STATE_STOPPED;
                break;
            }
        }
    }
    return nullptr;
}

void stopCallbacks(AAudioStream* s) {
    s->cbRun = false;
    if (s->cbJoinable) {
        if (pthread_equal(pthread_self(), s->cbSelf)) {
            // Called from the callback itself: it ends when it returns.
            pthread_detach(s->cbThread);
        } else {
            pthread_join(s->cbThread, nullptr);
        }
        s->cbJoinable = false;
    }
}

}  // namespace

extern "C" {

#define EXPORT __attribute__((visibility("default")))

EXPORT const char* AAudio_convertResultToText(aaudio_result_t r) {
    switch (r) {
        case AAUDIO_OK: return "AAUDIO_OK";
        case AAUDIO_ERROR_DISCONNECTED: return "AAUDIO_ERROR_DISCONNECTED";
        case AAUDIO_ERROR_ILLEGAL_ARGUMENT: return "AAUDIO_ERROR_ILLEGAL_ARGUMENT";
        case AAUDIO_ERROR_INTERNAL: return "AAUDIO_ERROR_INTERNAL";
        case AAUDIO_ERROR_INVALID_STATE: return "AAUDIO_ERROR_INVALID_STATE";
        case AAUDIO_ERROR_INVALID_HANDLE: return "AAUDIO_ERROR_INVALID_HANDLE";
        case AAUDIO_ERROR_UNIMPLEMENTED: return "AAUDIO_ERROR_UNIMPLEMENTED";
        case AAUDIO_ERROR_UNAVAILABLE: return "AAUDIO_ERROR_UNAVAILABLE";
        case AAUDIO_ERROR_NO_FREE_HANDLES: return "AAUDIO_ERROR_NO_FREE_HANDLES";
        case AAUDIO_ERROR_NO_MEMORY: return "AAUDIO_ERROR_NO_MEMORY";
        case AAUDIO_ERROR_NULL: return "AAUDIO_ERROR_NULL";
        case AAUDIO_ERROR_TIMEOUT: return "AAUDIO_ERROR_TIMEOUT";
        case AAUDIO_ERROR_WOULD_BLOCK: return "AAUDIO_ERROR_WOULD_BLOCK";
        case AAUDIO_ERROR_INVALID_FORMAT: return "AAUDIO_ERROR_INVALID_FORMAT";
        case AAUDIO_ERROR_OUT_OF_RANGE: return "AAUDIO_ERROR_OUT_OF_RANGE";
        case AAUDIO_ERROR_NO_SERVICE: return "AAUDIO_ERROR_NO_SERVICE";
        case AAUDIO_ERROR_INVALID_RATE: return "AAUDIO_ERROR_INVALID_RATE";
        default: return "Unrecognized AAudio error.";
    }
}

EXPORT const char* AAudio_convertStreamStateToText(aaudio_stream_state_t s) {
    static const char* const kNames[] = {
            "AAUDIO_STREAM_STATE_UNINITIALIZED", "AAUDIO_STREAM_STATE_UNKNOWN",
            "AAUDIO_STREAM_STATE_OPEN",          "AAUDIO_STREAM_STATE_STARTING",
            "AAUDIO_STREAM_STATE_STARTED",       "AAUDIO_STREAM_STATE_PAUSING",
            "AAUDIO_STREAM_STATE_PAUSED",        "AAUDIO_STREAM_STATE_FLUSHING",
            "AAUDIO_STREAM_STATE_FLUSHED",       "AAUDIO_STREAM_STATE_STOPPING",
            "AAUDIO_STREAM_STATE_STOPPED",       "AAUDIO_STREAM_STATE_CLOSING",
            "AAUDIO_STREAM_STATE_CLOSED",        "AAUDIO_STREAM_STATE_DISCONNECTED"};
    if (s < 0 || s > AAUDIO_STREAM_STATE_DISCONNECTED) return "Unrecognized AAudio state.";
    return kNames[s];
}

EXPORT aaudio_result_t AAudio_createStreamBuilder(AAudioStreamBuilder** out) {
    if (!out) return AAUDIO_ERROR_NULL;
    *out = new (std::nothrow) AAudioStreamBuilderStruct();
    return *out ? AAUDIO_OK : AAUDIO_ERROR_NO_MEMORY;
}

EXPORT aaudio_result_t AAudioStreamBuilder_delete(AAudioStreamBuilder* b) {
    delete b;
    return AAUDIO_OK;
}

#define SETTER(name, type, field) \
    EXPORT void AAudioStreamBuilder_##name(AAudioStreamBuilder* b, type v) { \
        if (b) b->p.field = v;                                                \
    }

SETTER(setDeviceId, int32_t, deviceId)
SETTER(setSampleRate, int32_t, sampleRate)
SETTER(setChannelCount, int32_t, channelCount)
SETTER(setSamplesPerFrame, int32_t, channelCount)
SETTER(setFormat, aaudio_format_t, format)
SETTER(setSharingMode, aaudio_sharing_mode_t, sharing)
SETTER(setDirection, aaudio_direction_t, direction)
SETTER(setBufferCapacityInFrames, int32_t, capacity)
SETTER(setPerformanceMode, aaudio_performance_mode_t, performance)
SETTER(setUsage, aaudio_usage_t, usage)
SETTER(setContentType, aaudio_content_type_t, content)
SETTER(setInputPreset, aaudio_input_preset_t, preset)
SETTER(setAllowedCapturePolicy, aaudio_allowed_capture_policy_t, capturePolicy)
SETTER(setSessionId, aaudio_session_id_t, session)
SETTER(setPrivacySensitive, bool, privacySensitive)
SETTER(setFramesPerDataCallback, int32_t, framesPerCallback)
SETTER(setSpatializationBehavior, aaudio_spatialization_behavior_t, spatialization)
SETTER(setIsContentSpatialized, bool, contentSpatialized)
#undef SETTER

EXPORT void AAudioStreamBuilder_setChannelMask(AAudioStreamBuilder* b, aaudio_channel_mask_t m) {
    if (!b) return;
    b->p.channelMask = m;
    // The mask's bits (without the index bit) are the channels.
    b->p.channelCount = __builtin_popcount(m & 0x7fffffffu);
}

EXPORT void AAudioStreamBuilder_setPackageName(AAudioStreamBuilder*, const char*) {}
EXPORT void AAudioStreamBuilder_setAttributionTag(AAudioStreamBuilder*, const char*) {}

EXPORT void AAudioStreamBuilder_setDataCallback(AAudioStreamBuilder* b, AAudioStream_dataCallback cb,
                                                void* user) {
    if (!b) return;
    b->p.dataCb = cb;
    b->p.dataUser = user;
}

EXPORT void AAudioStreamBuilder_setErrorCallback(AAudioStreamBuilder* b,
                                                 AAudioStream_errorCallback cb, void* user) {
    if (!b) return;
    b->p.errorCb = cb;
    b->p.errorUser = user;
}

EXPORT aaudio_result_t AAudioStreamBuilder_openStream(AAudioStreamBuilder* b, AAudioStream** out) {
    if (!b || !out) return AAUDIO_ERROR_NULL;
    *out = nullptr;
    if (!andruna_audio_available()) return AAUDIO_ERROR_NO_SERVICE;
    Params p = b->p;
    if (p.direction != AAUDIO_DIRECTION_OUTPUT && p.direction != AAUDIO_DIRECTION_INPUT) {
        return AAUDIO_ERROR_ILLEGAL_ARGUMENT;
    }
    if (p.format == AAUDIO_UNSPECIFIED) p.format = AAUDIO_FORMAT_PCM_FLOAT;
    uint32_t enc = hostEncoding(p.format);
    if (enc == 0) return AAUDIO_ERROR_INVALID_FORMAT;
    if (p.channelCount == AAUDIO_UNSPECIFIED) p.channelCount = 2;
    if (p.channelCount < 1 || p.channelCount > 8) return AAUDIO_ERROR_OUT_OF_RANGE;
    if (p.sampleRate != AAUDIO_UNSPECIFIED && (p.sampleRate < 4000 || p.sampleRate > 192000)) {
        return AAUDIO_ERROR_INVALID_RATE;
    }
    if (p.deviceId != AAUDIO_UNSPECIFIED) {
        // Only the default endpoint can be opened.
        andruna_audio_device d[32];
        int n = std::min(andruna_audio_devices(d, 32), 32);
        bool ok = false;
        for (int i = 0; i < n; i++) {
            ok |= int32_t(d[i].id) == p.deviceId && d[i].is_default &&
                  bool(d[i].input) == (p.direction == AAUDIO_DIRECTION_INPUT);
        }
        if (!ok) return AAUDIO_ERROR_ILLEGAL_ARGUMENT;
    }
    p.sharing = AAUDIO_SHARING_MODE_SHARED;
    const bool low = p.performance == AAUDIO_PERFORMANCE_MODE_LOW_LATENCY;
    if (!low) p.performance = AAUDIO_PERFORMANCE_MODE_NONE;

    auto* s = new (std::nothrow) AAudioStreamStruct();
    if (!s) return AAUDIO_ERROR_NO_MEMORY;
    andruna_audio_config c{};
    c.size = sizeof(c);
    c.direction = p.direction == AAUDIO_DIRECTION_INPUT ? ANDRUNA_AUDIO_INPUT : ANDRUNA_AUDIO_OUTPUT;
    c.sample_rate = uint32_t(p.sampleRate);
    c.channels = uint32_t(p.channelCount);
    c.encoding = enc;
    c.capacity_frames = p.capacity > 0 ? uint32_t(p.capacity) : 0;
    c.flags = ANDRUNA_AUDIO_DISCONNECT | (low ? ANDRUNA_AUDIO_LOW_LATENCY : 0);
    s->info.size = sizeof(s->info);
    int32_t r = andruna_audio_open(&c, &s->info, &s->h);
    if (r != 0) {
        delete s;
        return fromErrno(r);
    }
    if (p.capacity <= 0) {
        // Four periods on a low-latency stream, 40 ms otherwise.
        uint32_t want = low ? 4 * s->info.burst_frames : s->info.sample_rate / 25;
        if (want < s->info.capacity_frames) {
            // The host's ring is larger; the buffer size below limits it.
            s->info.capacity_frames = std::max(want, s->info.burst_frames);
        }
    }
    s->p = p;
    s->p.sampleRate = int32_t(s->info.sample_rate);
    s->channels = p.channelCount;
    s->frameBytes = p.channelCount * bytesPerSample(p.format);
    if (p.session == 0) s->session = gSession.fetch_add(1) << 3 | 1;
    // A low-latency output queues nothing beyond the endpoint's demand by
    // default; others may queue their whole capacity.
    int32_t buffer = low ? int32_t(s->info.burst_frames) : int32_t(s->info.capacity_frames);
    s->bufferSize = andruna_audio_set_buffer(s->h, uint32_t(buffer));
    if (p.direction == AAUDIO_DIRECTION_OUTPUT) {
        s->player = new andruna::NativePlayer(andruna::NativePlayer::kTypeAAudio, p.usage,
                                              p.content, s->h);
        s->player->track();
    }
    *out = s;
    return AAUDIO_OK;
}

EXPORT aaudio_result_t AAudioStream_release(AAudioStream* s) {
    if (!s) return AAUDIO_ERROR_NULL;
    stopCallbacks(s);
    std::lock_guard<std::mutex> l(s->mu);
    if (s->state != AAUDIO_STREAM_STATE_CLOSED) {
        andruna_audio_stop_now(s->h);
        s->state = AAUDIO_STREAM_STATE_CLOSING;
    }
    return AAUDIO_OK;
}

EXPORT aaudio_result_t AAudioStream_close(AAudioStream* s) {
    if (!s) return AAUDIO_ERROR_NULL;
    stopCallbacks(s);
    delete s->player;
    andruna_audio_close(s->h);
    delete s;
    return AAUDIO_OK;
}

EXPORT aaudio_result_t AAudioStream_requestStart(AAudioStream* s) {
    if (!s) return AAUDIO_ERROR_NULL;
    aaudio_stream_state_t st = stateOf(s);
    if (st == AAUDIO_STREAM_STATE_DISCONNECTED) return AAUDIO_ERROR_DISCONNECTED;
    if (st == AAUDIO_STREAM_STATE_CLOSING || st == AAUDIO_STREAM_STATE_CLOSED) {
        return AAUDIO_ERROR_INVALID_STATE;
    }
    if (st == AAUDIO_STREAM_STATE_STARTED) return AAUDIO_OK;
    stopCallbacks(s);
    int32_t r = andruna_audio_start(s->h);
    if (r != 0) return fromErrno(r);
    {
        std::lock_guard<std::mutex> l(s->mu);
        s->state = AAUDIO_STREAM_STATE_STARTED;
    }
    if (s->player) s->player->started();
    if (s->p.dataCb) {
        s->cbRun = true;
        if (pthread_create(&s->cbThread, nullptr, callbackMain, s) != 0) {
            s->cbRun = false;
            andruna_audio_stop_now(s->h);
            return AAUDIO_ERROR_NO_MEMORY;
        }
        s->cbJoinable = true;
    }
    return AAUDIO_OK;
}

EXPORT aaudio_result_t AAudioStream_requestPause(AAudioStream* s) {
    if (!s) return AAUDIO_ERROR_NULL;
    if (s->p.direction == AAUDIO_DIRECTION_INPUT) return AAUDIO_ERROR_UNIMPLEMENTED;
    aaudio_stream_state_t st = stateOf(s);
    if (st == AAUDIO_STREAM_STATE_DISCONNECTED) return AAUDIO_ERROR_DISCONNECTED;
    if (st == AAUDIO_STREAM_STATE_CLOSING || st == AAUDIO_STREAM_STATE_CLOSED) {
        return AAUDIO_ERROR_INVALID_STATE;
    }
    stopCallbacks(s);
    andruna_audio_pause(s->h);
    if (s->player) s->player->paused();
    std::lock_guard<std::mutex> l(s->mu);
    s->state = AAUDIO_STREAM_STATE_PAUSED;
    return AAUDIO_OK;
}

EXPORT aaudio_result_t AAudioStream_requestFlush(AAudioStream* s) {
    if (!s) return AAUDIO_ERROR_NULL;
    if (s->p.direction == AAUDIO_DIRECTION_INPUT) return AAUDIO_ERROR_UNIMPLEMENTED;
    aaudio_stream_state_t st = stateOf(s);
    if (st != AAUDIO_STREAM_STATE_PAUSED && st != AAUDIO_STREAM_STATE_OPEN &&
        st != AAUDIO_STREAM_STATE_STOPPED && st != AAUDIO_STREAM_STATE_FLUSHED) {
        return AAUDIO_ERROR_INVALID_STATE;
    }
    andruna_audio_flush(s->h);
    std::lock_guard<std::mutex> l(s->mu);
    s->state = AAUDIO_STREAM_STATE_FLUSHED;
    return AAUDIO_OK;
}

EXPORT aaudio_result_t AAudioStream_requestStop(AAudioStream* s) {
    if (!s) return AAUDIO_ERROR_NULL;
    aaudio_stream_state_t st = stateOf(s);
    if (st == AAUDIO_STREAM_STATE_DISCONNECTED) return AAUDIO_ERROR_DISCONNECTED;
    if (st == AAUDIO_STREAM_STATE_CLOSING || st == AAUDIO_STREAM_STATE_CLOSED) {
        return AAUDIO_ERROR_INVALID_STATE;
    }
    stopCallbacks(s);
    std::lock_guard<std::mutex> l(s->mu);
    if (s->p.direction == AAUDIO_DIRECTION_OUTPUT && st == AAUDIO_STREAM_STATE_STARTED) {
        andruna_audio_stop(s->h);  // what is queued plays out
        s->state = AAUDIO_STREAM_STATE_STOPPING;
    } else {
        andruna_audio_stop_now(s->h);
        s->state = AAUDIO_STREAM_STATE_STOPPED;
    }
    if (s->player) s->player->stopped();
    return AAUDIO_OK;
}

EXPORT aaudio_stream_state_t AAudioStream_getState(AAudioStream* s) {
    return s ? stateOf(s) : AAUDIO_STREAM_STATE_UNINITIALIZED;
}

EXPORT aaudio_result_t AAudioStream_waitForStateChange(AAudioStream* s,
                                                       aaudio_stream_state_t input,
                                                       aaudio_stream_state_t* next,
                                                       int64_t timeoutNanos) {
    if (!s) return AAUDIO_ERROR_NULL;
    int64_t end = nowNs() + std::max<int64_t>(0, timeoutNanos);
    aaudio_stream_state_t st = stateOf(s);
    while (st == input) {
        if (nowNs() >= end) {
            if (next) *next = st;
            return AAUDIO_ERROR_TIMEOUT;
        }
        usleep(1000);
        st = stateOf(s);
    }
    if (next) *next = st;
    return AAUDIO_OK;
}

EXPORT aaudio_result_t AAudioStream_write(AAudioStream* s, const void* buffer, int32_t numFrames,
                                          int64_t timeoutNanoseconds) {
    if (!s || !buffer) return AAUDIO_ERROR_NULL;
    if (s->p.direction != AAUDIO_DIRECTION_OUTPUT) return AAUDIO_ERROR_UNIMPLEMENTED;
    if (s->p.dataCb) return AAUDIO_ERROR_INVALID_STATE;
    if (numFrames < 0) return AAUDIO_ERROR_ILLEGAL_ARGUMENT;
    if (numFrames == 0) return 0;
    aaudio_stream_state_t st = stateOf(s);
    if (st == AAUDIO_STREAM_STATE_DISCONNECTED) return AAUDIO_ERROR_DISCONNECTED;
    if (st == AAUDIO_STREAM_STATE_CLOSING || st == AAUDIO_STREAM_STATE_CLOSED) {
        return AAUDIO_ERROR_INVALID_STATE;
    }
    int64_t n = andruna_audio_write(s->h, buffer, uint32_t(numFrames), std::max<int64_t>(0, timeoutNanoseconds));
    return n < 0 ? fromErrno(n) : int32_t(n);
}

EXPORT aaudio_result_t AAudioStream_read(AAudioStream* s, void* buffer, int32_t numFrames,
                                         int64_t timeoutNanoseconds) {
    if (!s || !buffer) return AAUDIO_ERROR_NULL;
    if (s->p.direction != AAUDIO_DIRECTION_INPUT) return AAUDIO_ERROR_UNIMPLEMENTED;
    if (s->p.dataCb) return AAUDIO_ERROR_INVALID_STATE;
    if (numFrames < 0) return AAUDIO_ERROR_ILLEGAL_ARGUMENT;
    if (numFrames == 0) return 0;
    int64_t n = andruna_audio_read(s->h, buffer, uint32_t(numFrames), std::max<int64_t>(0, timeoutNanoseconds));
    return n < 0 ? fromErrno(n) : int32_t(n);
}

EXPORT aaudio_result_t AAudioStream_setBufferSizeInFrames(AAudioStream* s, int32_t frames) {
    if (!s) return AAUDIO_ERROR_NULL;
    int32_t cap = int32_t(s->info.capacity_frames);
    frames = std::clamp(frames <= 0 ? cap : frames, 1, cap);
    int32_t r = andruna_audio_set_buffer(s->h, uint32_t(frames));
    if (r < 0) return fromErrno(r);
    s->bufferSize = r;
    return r;
}

EXPORT int32_t AAudioStream_getBufferSizeInFrames(AAudioStream* s) {
    return s ? s->bufferSize : AAUDIO_ERROR_NULL;
}

EXPORT int32_t AAudioStream_getFramesPerBurst(AAudioStream* s) {
    return s ? int32_t(s->info.burst_frames) : AAUDIO_ERROR_NULL;
}

EXPORT int32_t AAudioStream_getBufferCapacityInFrames(AAudioStream* s) {
    return s ? int32_t(s->info.capacity_frames) : AAUDIO_ERROR_NULL;
}

EXPORT int32_t AAudioStream_getFramesPerDataCallback(AAudioStream* s) {
    return s ? s->p.framesPerCallback : AAUDIO_ERROR_NULL;
}

EXPORT int32_t AAudioStream_getXRunCount(AAudioStream* s) {
    if (!s) return AAUDIO_ERROR_NULL;
    struct andruna_audio_status st{};
    st.size = sizeof(st);
    return andruna_audio_status(s->h, &st) == 0 ? int32_t(st.underruns) : 0;
}

EXPORT int32_t AAudioStream_getSampleRate(AAudioStream* s) {
    return s ? s->p.sampleRate : AAUDIO_ERROR_NULL;
}

EXPORT int32_t AAudioStream_getHardwareSampleRate(AAudioStream* s) {
    return s ? int32_t(s->info.device_rate) : AAUDIO_ERROR_NULL;
}

EXPORT int32_t AAudioStream_getChannelCount(AAudioStream* s) {
    return s ? s->channels : AAUDIO_ERROR_NULL;
}

EXPORT int32_t AAudioStream_getSamplesPerFrame(AAudioStream* s) {
    return s ? s->channels : AAUDIO_ERROR_NULL;
}

EXPORT int32_t AAudioStream_getHardwareChannelCount(AAudioStream* s) {
    return s ? s->channels : AAUDIO_ERROR_NULL;
}

EXPORT aaudio_channel_mask_t AAudioStream_getChannelMask(AAudioStream* s) {
    if (!s) return 0;
    if (s->p.channelMask) return s->p.channelMask;
    return s->channels == 1 ? 1u : s->channels == 2 ? 3u : (1u << s->channels) - 1;
}

EXPORT int32_t AAudioStream_getDeviceId(AAudioStream* s) {
    if (!s) return AAUDIO_ERROR_NULL;
    struct andruna_audio_status st{};
    st.size = sizeof(st);
    return andruna_audio_status(s->h, &st) == 0 ? int32_t(st.device_id) : int32_t(s->info.device_id);
}

EXPORT aaudio_format_t AAudioStream_getFormat(AAudioStream* s) {
    return s ? s->p.format : AAUDIO_ERROR_NULL;
}

EXPORT aaudio_format_t AAudioStream_getHardwareFormat(AAudioStream* s) {
    return s ? AAUDIO_FORMAT_PCM_FLOAT : AAUDIO_ERROR_NULL;  // the engine mixes in float
}

EXPORT aaudio_sharing_mode_t AAudioStream_getSharingMode(AAudioStream* s) {
    return s ? s->p.sharing : AAUDIO_ERROR_NULL;
}

EXPORT aaudio_performance_mode_t AAudioStream_getPerformanceMode(AAudioStream* s) {
    return s ? s->p.performance : AAUDIO_ERROR_NULL;
}

EXPORT aaudio_direction_t AAudioStream_getDirection(AAudioStream* s) {
    return s ? s->p.direction : AAUDIO_ERROR_NULL;
}

EXPORT int64_t AAudioStream_getFramesWritten(AAudioStream* s) {
    if (!s) return AAUDIO_ERROR_NULL;
    struct andruna_audio_status st{};
    st.size = sizeof(st);
    if (andruna_audio_status(s->h, &st) != 0) return 0;
    // Input: the frames the device wrote (captured).
    return int64_t(st.written);
}

EXPORT int64_t AAudioStream_getFramesRead(AAudioStream* s) {
    if (!s) return AAUDIO_ERROR_NULL;
    struct andruna_audio_status st{};
    st.size = sizeof(st);
    if (andruna_audio_status(s->h, &st) != 0) return 0;
    return int64_t(st.read);
}

EXPORT aaudio_session_id_t AAudioStream_getSessionId(AAudioStream* s) {
    return s ? s->session : AAUDIO_SESSION_ID_NONE;
}

EXPORT aaudio_result_t AAudioStream_getTimestamp(AAudioStream* s, clockid_t clockid,
                                                 int64_t* framePosition, int64_t* timeNanoseconds) {
    if (!s || !framePosition || !timeNanoseconds) return AAUDIO_ERROR_NULL;
    if (stateOf(s) != AAUDIO_STREAM_STATE_STARTED) return AAUDIO_ERROR_INVALID_STATE;
    struct andruna_audio_status st{};
    st.size = sizeof(st);
    if (andruna_audio_status(s->h, &st) != 0 || st.position_ns == 0) {
        return AAUDIO_ERROR_INVALID_STATE;
    }
    int64_t t = st.position_ns;
    if (clockid == CLOCK_BOOTTIME || clockid == CLOCK_REALTIME) {
        timespec a, b;
        clock_gettime(CLOCK_MONOTONIC, &a);
        clock_gettime(clockid, &b);
        t += (int64_t(b.tv_sec) - a.tv_sec) * kNanos + (b.tv_nsec - a.tv_nsec);
    }
    *framePosition = int64_t(st.position);
    *timeNanoseconds = t;
    return AAUDIO_OK;
}

EXPORT aaudio_usage_t AAudioStream_getUsage(AAudioStream* s) {
    return s ? s->p.usage : AAUDIO_ERROR_NULL;
}

EXPORT aaudio_content_type_t AAudioStream_getContentType(AAudioStream* s) {
    return s ? s->p.content : AAUDIO_ERROR_NULL;
}

EXPORT aaudio_input_preset_t AAudioStream_getInputPreset(AAudioStream* s) {
    return s ? s->p.preset : AAUDIO_ERROR_NULL;
}

EXPORT aaudio_allowed_capture_policy_t AAudioStream_getAllowedCapturePolicy(AAudioStream* s) {
    return s ? s->p.capturePolicy : AAUDIO_ERROR_NULL;
}

EXPORT bool AAudioStream_isPrivacySensitive(AAudioStream* s) {
    return s && s->p.privacySensitive;
}

EXPORT aaudio_spatialization_behavior_t AAudioStream_getSpatializationBehavior(AAudioStream* s) {
    return s ? s->p.spatialization : AAUDIO_ERROR_NULL;
}

EXPORT bool AAudioStream_isContentSpatialized(AAudioStream* s) {
    return s && s->p.contentSpatialized;
}

}  // extern "C"
