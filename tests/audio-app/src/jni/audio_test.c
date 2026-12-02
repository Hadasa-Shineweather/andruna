// libaudiotest.so: plays a tone on a low-latency AAudio output stream with
// a data callback, as a native game would, and reports what the stream
// says about itself (tests/audio-app). Built by tests/audio-app/build.py
// against the guest sysroot and Andruna's libaaudio.so. The AAudio
// declarations are the NDK's ABI, written out here.

#include <jni.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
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
};

static int32_t onData(AAudioStream* s, void* user, void* data, int32_t n) {
    struct Tone* t = user;
    float* out = data;
    for (int32_t i = 0; i < n; i++) {
        float v = (float)(sin(t->phase) * 0.05);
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
    struct Tone tone = {0, 0, 0};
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
