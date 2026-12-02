// libaudiotest.so: plays a tone on a low-latency AAudio output stream with
// a data callback, and one through OpenSL ES, as native games do, and
// reports what the streams say about themselves (tests/audio-app). Built by tests/audio-app/build.py
// against the guest sysroot and Andruna's libaaudio.so. The AAudio
// declarations are the NDK's ABI, written out here.

#include <jni.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

typedef struct AAudioStreamStruct AAudioStream;
typedef struct AAudioStreamBuilderStruct AAudioStreamBuilder;
typedef int32_t (*AAudioStream_dataCallback)(AAudioStream*, void*, void*, int32_t);

int32_t AAudio_createStreamBuilder(AAudioStreamBuilder** builder);
void AAudioStreamBuilder_setPerformanceMode(AAudioStreamBuilder*, int32_t mode);
void AAudioStreamBuilder_setFormat(AAudioStreamBuilder*, int32_t format);
void AAudioStreamBuilder_setChannelCount(AAudioStreamBuilder*, int32_t count);
void AAudioStreamBuilder_setSharingMode(AAudioStreamBuilder*, int32_t mode);
void AAudioStreamBuilder_setDataCallback(AAudioStreamBuilder*, AAudioStream_dataCallback, void*);
int32_t AAudioStreamBuilder_openStream(AAudioStreamBuilder*, AAudioStream**);
int32_t AAudioStreamBuilder_delete(AAudioStreamBuilder*);
int32_t AAudioStream_requestStart(AAudioStream*);
int32_t AAudioStream_requestStop(AAudioStream*);
int32_t AAudioStream_waitForStateChange(AAudioStream*, int32_t, int32_t*, int64_t);
int32_t AAudioStream_close(AAudioStream*);
int32_t AAudioStream_getSampleRate(AAudioStream*);
int32_t AAudioStream_getFramesPerBurst(AAudioStream*);
int32_t AAudioStream_getBufferSizeInFrames(AAudioStream*);
int32_t AAudioStream_getXRunCount(AAudioStream*);
int32_t AAudioStream_getPerformanceMode(AAudioStream*);
int32_t AAudioStream_getState(AAudioStream*);
int64_t AAudioStream_getFramesWritten(AAudioStream*);
int32_t AAudioStream_getTimestamp(AAudioStream*, clockid_t, int64_t*, int64_t*);
const char* AAudio_convertResultToText(int32_t);

enum {
    FORMAT_PCM_FLOAT = 2,
    SHARING_SHARED = 1,
    PERFORMANCE_LOW_LATENCY = 12,
    STATE_STOPPING = 9,
};

struct Tone {
    double phase;
    double step;
    int64_t frames;
    double amplitude;
};

static int32_t onData(AAudioStream* s, void* user, void* data, int32_t n) {
    struct Tone* t = user;
    float* out = data;
    for (int32_t i = 0; i < n; i++) {
        float v = (float)(sin(t->phase) * t->amplitude);
        t->phase += t->step;
        out[2 * i] = v;
        out[2 * i + 1] = v;
    }
    t->frames += n;
    return 0;  // AAUDIO_CALLBACK_RESULT_CONTINUE
}

static int64_t now_ns(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (int64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

void AAudioStreamBuilder_setUsage(AAudioStreamBuilder*, int32_t usage);

// Plays `hz` for `ms` at `amplitude` on an AAudio stream of `usage` (for the
// audio service's stream gains and ducking); returns 0 or an AAudio error.
JNIEXPORT jint JNICALL Java_org_andruna_audio_MainActivity_aaudioPlay(JNIEnv* env, jclass cls,
                                                                      jint hz, jint ms,
                                                                      jint usage,
                                                                      jfloat amplitude) {
    AAudioStreamBuilder* b = NULL;
    AAudioStream* s = NULL;
    int32_t r = AAudio_createStreamBuilder(&b);
    if (r != 0) return r;
    struct Tone tone = {0, 0, 0, amplitude};
    AAudioStreamBuilder_setPerformanceMode(b, PERFORMANCE_LOW_LATENCY);
    AAudioStreamBuilder_setFormat(b, FORMAT_PCM_FLOAT);
    AAudioStreamBuilder_setChannelCount(b, 2);
    AAudioStreamBuilder_setUsage(b, usage);
    AAudioStreamBuilder_setDataCallback(b, onData, &tone);
    r = AAudioStreamBuilder_openStream(b, &s);
    AAudioStreamBuilder_delete(b);
    if (r != 0) return r;
    tone.step = 2 * M_PI * hz / AAudioStream_getSampleRate(s);
    r = AAudioStream_requestStart(s);
    usleep((useconds_t)ms * 1000);
    AAudioStream_requestStop(s);
    int32_t next = 0;
    AAudioStream_waitForStateChange(s, STATE_STOPPING, &next, 1000000000LL);
    AAudioStream_close(s);
    return r;
}

JNIEXPORT jstring JNICALL Java_org_andruna_audio_MainActivity_aaudioTone(JNIEnv* env, jclass cls,
                                                                         jint hz, jint ms) {
    char line[512];
    AAudioStreamBuilder* b = NULL;
    AAudioStream* s = NULL;
    int32_t r = AAudio_createStreamBuilder(&b);
    if (r != 0) {
        snprintf(line, sizeof line, "builder error %s", AAudio_convertResultToText(r));
        return (*env)->NewStringUTF(env, line);
    }
    struct Tone tone = {0, 0, 0, 0.05};
    AAudioStreamBuilder_setPerformanceMode(b, PERFORMANCE_LOW_LATENCY);
    AAudioStreamBuilder_setSharingMode(b, SHARING_SHARED);
    AAudioStreamBuilder_setFormat(b, FORMAT_PCM_FLOAT);
    AAudioStreamBuilder_setChannelCount(b, 2);
    AAudioStreamBuilder_setDataCallback(b, onData, &tone);
    r = AAudioStreamBuilder_openStream(b, &s);
    AAudioStreamBuilder_delete(b);
    if (r != 0) {
        snprintf(line, sizeof line, "open error %s", AAudio_convertResultToText(r));
        return (*env)->NewStringUTF(env, line);
    }
    int32_t rate = AAudioStream_getSampleRate(s);
    tone.step = 2 * M_PI * hz / rate;
    r = AAudioStream_requestStart(s);
    // Halfway: the latency the stream's timestamps give: when the frame
    // written last will be presented (the timestamp's time plus the frames
    // between them), less now.
    usleep((useconds_t)ms * 500);
    int64_t pos = 0, at = 0;
    double latency = -1;
    if (AAudioStream_getTimestamp(s, CLOCK_MONOTONIC, &pos, &at) == 0) {
        int64_t written = AAudioStream_getFramesWritten(s);
        int64_t now = now_ns();
        latency = (double)(written - pos) * 1000.0 / rate - (double)(now - at) / 1e6;
    }
    usleep((useconds_t)ms * 500);
    AAudioStream_requestStop(s);
    int32_t next = 0;
    AAudioStream_waitForStateChange(s, STATE_STOPPING, &next, 1000000000LL);
    snprintf(line, sizeof line,
             "start %s rate %d burst %d buffer %d performance %d xruns %d frames %lld "
             "timestamp latency %.2f ms state %d",
             AAudio_convertResultToText(r), rate, AAudioStream_getFramesPerBurst(s),
             AAudioStream_getBufferSizeInFrames(s), AAudioStream_getPerformanceMode(s),
             AAudioStream_getXRunCount(s), (long long)tone.frames, latency,
             AAudioStream_getState(s));
    AAudioStream_close(s);
    return (*env)->NewStringUTF(env, line);
}

// ---- OpenSL ES: a tone through an Android simple buffer queue, as older
// native games play. The declarations are the NDK's ABI (OpenSL ES 1.0.1
// with Android's extensions), written out here.

typedef uint32_t SLuint32;
typedef uint32_t SLresult;
typedef uint32_t SLboolean;
typedef const struct SLInterfaceID_* SLInterfaceID;
struct SLObjectItf_;
typedef const struct SLObjectItf_* const* SLObjectItf;
struct SLObjectItf_ {
    SLresult (*Realize)(SLObjectItf, SLboolean);
    SLresult (*Resume)(SLObjectItf, SLboolean);
    SLresult (*GetState)(SLObjectItf, SLuint32*);
    SLresult (*GetInterface)(SLObjectItf, const SLInterfaceID, void*);
    void* RegisterCallback;
    void* AbortAsyncOperation;
    void (*Destroy)(SLObjectItf);
    void* SetPriority;
    void* GetPriority;
    void* SetLossOfControlInterfaces;
};
struct SLEngineItf_;
typedef const struct SLEngineItf_* const* SLEngineItf;
typedef struct {
    void* pLocator;
    void* pFormat;
} SLDataSource;
typedef SLDataSource SLDataSink;
struct SLEngineItf_ {
    void* CreateLEDDevice;
    void* CreateVibraDevice;
    SLresult (*CreateAudioPlayer)(SLEngineItf, SLObjectItf*, SLDataSource*, SLDataSink*, SLuint32,
                                  const SLInterfaceID*, const SLboolean*);
    void* CreateAudioRecorder;
    void* CreateMidiPlayer;
    void* CreateListener;
    void* Create3DGroup;
    SLresult (*CreateOutputMix)(SLEngineItf, SLObjectItf*, SLuint32, const SLInterfaceID*,
                                const SLboolean*);
};
struct SLPlayItf_;
typedef const struct SLPlayItf_* const* SLPlayItf;
struct SLPlayItf_ {
    SLresult (*SetPlayState)(SLPlayItf, SLuint32);
    SLresult (*GetPlayState)(SLPlayItf, SLuint32*);
    void* GetDuration;
    SLresult (*GetPosition)(SLPlayItf, SLuint32*);
};
struct SLBufferQueueItf_;
typedef const struct SLBufferQueueItf_* const* SLBufferQueueItf;
typedef void (*slBufferQueueCallback)(SLBufferQueueItf, void*);
struct SLBufferQueueItf_ {
    SLresult (*Enqueue)(SLBufferQueueItf, const void*, SLuint32);
    SLresult (*Clear)(SLBufferQueueItf);
    void* GetState;
    SLresult (*RegisterCallback)(SLBufferQueueItf, slBufferQueueCallback, void*);
};

extern const SLInterfaceID SL_IID_ENGINE;
extern const SLInterfaceID SL_IID_PLAY;
extern const SLInterfaceID SL_IID_ANDROIDSIMPLEBUFFERQUEUE;
extern const SLInterfaceID SL_IID_VOLUME;
SLresult slCreateEngine(SLObjectItf*, SLuint32, const void*, SLuint32, const SLInterfaceID*,
                        const SLboolean*);

#define SL_FRAMES 480

struct SlTone {
    SLBufferQueueItf queue;
    int16_t buffers[2][SL_FRAMES];
    int next;
    double phase, step;
    int callbacks;
};

static void slFill(struct SlTone* t) {
    int16_t* b = t->buffers[t->next];
    for (int i = 0; i < SL_FRAMES; i++) {
        b[i] = (int16_t)(sin(t->phase) * 0.05 * 32767);
        t->phase += t->step;
    }
    (*t->queue)->Enqueue(t->queue, b, sizeof(t->buffers[0]));
    t->next ^= 1;
}

static void slDone(SLBufferQueueItf q, void* ctx) {
    struct SlTone* t = ctx;
    t->callbacks++;
    slFill(t);
}

JNIEXPORT jstring JNICALL Java_org_andruna_audio_MainActivity_openslTone(JNIEnv* env, jclass cls,
                                                                         jint hz, jint ms) {
    char line[256];
    SLObjectItf engine = NULL, mix = NULL, player = NULL;
    SLEngineItf e;
    SLPlayItf play;
    static struct SlTone tone;
    memset(&tone, 0, sizeof tone);
    tone.step = 2 * M_PI * hz / 48000.0;
    SLresult r = slCreateEngine(&engine, 0, NULL, 0, NULL, NULL);
    if (r == 0) r = (*engine)->Realize(engine, 0);
    if (r == 0) r = (*engine)->GetInterface(engine, SL_IID_ENGINE, &e);
    if (r == 0) r = (*e)->CreateOutputMix(e, &mix, 0, NULL, NULL);
    if (r == 0) r = (*mix)->Realize(mix, 0);
    if (r != 0) {
        snprintf(line, sizeof line, "engine error %u", r);
        return (*env)->NewStringUTF(env, line);
    }
    // SL_DATALOCATOR_ANDROIDSIMPLEBUFFERQUEUE with 2 buffers; SL_DATAFORMAT_PCM
    // mono 48 kHz 16-bit little endian; SL_DATALOCATOR_OUTPUTMIX.
    SLuint32 locQueue[2] = {0x800007BD, 2};
    SLuint32 fmt[7] = {2, 1, 48000000, 16, 16, 0x4, 2};
    struct {
        SLuint32 type;
        SLObjectItf mix;
    } locMix = {4, mix};
    SLDataSource src = {locQueue, fmt};
    SLDataSink sink = {&locMix, NULL};
    const SLInterfaceID ids[2] = {SL_IID_ANDROIDSIMPLEBUFFERQUEUE, SL_IID_VOLUME};
    const SLboolean req[2] = {1, 1};
    r = (*e)->CreateAudioPlayer(e, &player, &src, &sink, 2, ids, req);
    if (r == 0) r = (*player)->Realize(player, 0);
    if (r == 0) r = (*player)->GetInterface(player, SL_IID_PLAY, &play);
    if (r == 0) r = (*player)->GetInterface(player, SL_IID_ANDROIDSIMPLEBUFFERQUEUE, &tone.queue);
    if (r == 0) r = (*tone.queue)->RegisterCallback(tone.queue, slDone, &tone);
    if (r != 0) {
        snprintf(line, sizeof line, "player error %u", r);
        return (*env)->NewStringUTF(env, line);
    }
    slFill(&tone);
    slFill(&tone);
    r = (*play)->SetPlayState(play, 3);  // SL_PLAYSTATE_PLAYING
    usleep((useconds_t)ms * 1000);
    SLuint32 position = 0;
    (*play)->GetPosition(play, &position);
    (*play)->SetPlayState(play, 1);  // SL_PLAYSTATE_STOPPED
    (*tone.queue)->Clear(tone.queue);
    int callbacks = tone.callbacks;
    (*player)->Destroy(player);
    (*mix)->Destroy(mix);
    (*engine)->Destroy(engine);
    snprintf(line, sizeof line, "play %u callbacks %d position %u ms", r, callbacks, position);
    return (*env)->NewStringUTF(env, line);
}
