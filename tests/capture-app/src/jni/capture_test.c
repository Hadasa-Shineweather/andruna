// libcapturetest.so: records from the default microphone on an AAudio
// input stream and on an OpenSL ES recorder, as native apps do, and
// reports what each delivered (tests/capture-app). Built by
// tests/capture-app/build.py against the guest sysroot and Andruna's
// libaaudio.so and libOpenSLES.so. The declarations are the NDK's ABI,
// written out here.

#include <jni.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

typedef struct AAudioStreamStruct AAudioStream;
typedef struct AAudioStreamBuilderStruct AAudioStreamBuilder;

int32_t AAudio_createStreamBuilder(AAudioStreamBuilder** builder);
void AAudioStreamBuilder_setDirection(AAudioStreamBuilder*, int32_t direction);
void AAudioStreamBuilder_setFormat(AAudioStreamBuilder*, int32_t format);
void AAudioStreamBuilder_setChannelCount(AAudioStreamBuilder*, int32_t count);
void AAudioStreamBuilder_setSampleRate(AAudioStreamBuilder*, int32_t rate);
int32_t AAudioStreamBuilder_openStream(AAudioStreamBuilder*, AAudioStream**);
int32_t AAudioStreamBuilder_delete(AAudioStreamBuilder*);
int32_t AAudioStream_requestStart(AAudioStream*);
int32_t AAudioStream_requestStop(AAudioStream*);
int32_t AAudioStream_read(AAudioStream*, void*, int32_t, int64_t);
int32_t AAudioStream_close(AAudioStream*);
int32_t AAudioStream_getSampleRate(AAudioStream*);
const char* AAudio_convertResultToText(int32_t);

enum {
    DIRECTION_INPUT = 1,
    FORMAT_PCM_I16 = 1,
};

static int64_t now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (int64_t)t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

JNIEXPORT jstring JNICALL Java_org_andruna_capture_MainActivity_aaudioCapture(JNIEnv* env,
                                                                             jclass cls,
                                                                             jint ms) {
    char line[160];
    AAudioStreamBuilder* b = NULL;
    AAudioStream* s = NULL;
    AAudio_createStreamBuilder(&b);
    AAudioStreamBuilder_setDirection(b, DIRECTION_INPUT);
    AAudioStreamBuilder_setFormat(b, FORMAT_PCM_I16);
    AAudioStreamBuilder_setChannelCount(b, 1);
    AAudioStreamBuilder_setSampleRate(b, 48000);
    int32_t r = AAudioStreamBuilder_openStream(b, &s);
    AAudioStreamBuilder_delete(b);
    if (r != 0) {
        snprintf(line, sizeof line, "open %s", AAudio_convertResultToText(r));
        return (*env)->NewStringUTF(env, line);
    }
    AAudioStream_requestStart(s);
    int16_t buf[480];
    int64_t frames = 0;
    int64_t end = now_ms() + ms;
    while (now_ms() < end) {
        int32_t n = AAudioStream_read(s, buf, 480, 100000000);
        if (n < 0) {
            snprintf(line, sizeof line, "read %s", AAudio_convertResultToText(n));
            AAudioStream_close(s);
            return (*env)->NewStringUTF(env, line);
        }
        frames += n;
    }
    AAudioStream_requestStop(s);
    snprintf(line, sizeof line, "frames=%lld rate=%d", (long long)frames,
             AAudioStream_getSampleRate(s));
    AAudioStream_close(s);
    return (*env)->NewStringUTF(env, line);
}

// ---- OpenSL ES: a recorder into an Android simple buffer queue.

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
    void* CreateAudioPlayer;
    SLresult (*CreateAudioRecorder)(SLEngineItf, SLObjectItf*, SLDataSource*, SLDataSink*,
                                    SLuint32, const SLInterfaceID*, const SLboolean*);
};
struct SLRecordItf_;
typedef const struct SLRecordItf_* const* SLRecordItf;
struct SLRecordItf_ {
    SLresult (*SetRecordState)(SLRecordItf, SLuint32);
    SLresult (*GetRecordState)(SLRecordItf, SLuint32*);
    void* SetDurationLimit;
    SLresult (*GetPosition)(SLRecordItf, SLuint32*);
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
typedef struct {
    SLuint32 locatorType;
    SLuint32 deviceType;
    SLuint32 deviceID;
    SLObjectItf device;
} SLDataLocator_IODevice;
typedef struct {
    SLuint32 locatorType;
    SLuint32 numBuffers;
} SLDataLocator_AndroidSimpleBufferQueue;
typedef struct {
    SLuint32 formatType;
    SLuint32 numChannels;
    SLuint32 samplesPerSec;
    SLuint32 bitsPerSample;
    SLuint32 containerSize;
    SLuint32 channelMask;
    SLuint32 endianness;
} SLDataFormat_PCM;

extern const SLInterfaceID SL_IID_ENGINE;
extern const SLInterfaceID SL_IID_RECORD;
extern const SLInterfaceID SL_IID_ANDROIDSIMPLEBUFFERQUEUE;
SLresult slCreateEngine(SLObjectItf*, SLuint32, const void*, SLuint32, const SLInterfaceID*,
                        const SLboolean*);

#define SL_FRAMES 480

struct SlRec {
    SLBufferQueueItf queue;
    int16_t buffers[2][SL_FRAMES];
    int next;
    int callbacks;
};

static void slFull(SLBufferQueueItf q, void* ctx) {
    struct SlRec* r = ctx;
    r->callbacks++;
    (*q)->Enqueue(q, r->buffers[r->next], sizeof r->buffers[0]);
    r->next ^= 1;
}

JNIEXPORT jstring JNICALL Java_org_andruna_capture_MainActivity_openslCapture(JNIEnv* env,
                                                                             jclass cls,
                                                                             jint ms) {
    char line[160];
    SLObjectItf engine = NULL, rec = NULL;
    SLEngineItf e;
    SLRecordItf record;
    static struct SlRec r;
    memset(&r, 0, sizeof r);
    slCreateEngine(&engine, 0, NULL, 0, NULL, NULL);
    (*engine)->Realize(engine, 0);
    (*engine)->GetInterface(engine, SL_IID_ENGINE, &e);
    SLDataLocator_IODevice dev = {3 /* IODEVICE */, 1 /* AUDIOINPUT */,
                                  0xFFFFFFFF /* DEFAULTDEVICEID_AUDIOINPUT */, NULL};
    SLDataSource src = {&dev, NULL};
    SLDataLocator_AndroidSimpleBufferQueue loc = {0x800007BD, 2};
    SLDataFormat_PCM fmt = {2 /* PCM */, 1, 48000000, 16, 16, 0x4 /* FRONT_CENTER */,
                            2 /* LITTLEENDIAN */};
    SLDataSink sink = {&loc, &fmt};
    const SLInterfaceID ids[] = {SL_IID_ANDROIDSIMPLEBUFFERQUEUE};
    const SLboolean req[] = {1};
    SLresult res = (*e)->CreateAudioRecorder(e, &rec, &src, &sink, 1, ids, req);
    if (res != 0) {
        (*engine)->Destroy(engine);
        snprintf(line, sizeof line, "create result %u", res);
        return (*env)->NewStringUTF(env, line);
    }
    (*rec)->Realize(rec, 0);
    (*rec)->GetInterface(rec, SL_IID_RECORD, &record);
    (*rec)->GetInterface(rec, SL_IID_ANDROIDSIMPLEBUFFERQUEUE, &r.queue);
    (*r.queue)->RegisterCallback(r.queue, slFull, &r);
    (*r.queue)->Enqueue(r.queue, r.buffers[0], sizeof r.buffers[0]);
    (*r.queue)->Enqueue(r.queue, r.buffers[1], sizeof r.buffers[1]);
    r.next = 0;
    (*record)->SetRecordState(record, 3 /* RECORDING */);
    usleep((useconds_t)ms * 1000);
    (*record)->SetRecordState(record, 1 /* STOPPED */);
    SLuint32 pos = 0;
    (*record)->GetPosition(record, &pos);
    int callbacks = r.callbacks;
    (*rec)->Destroy(rec);
    (*engine)->Destroy(engine);
    snprintf(line, sizeof line, "callbacks=%d position=%u", callbacks, pos);
    return (*env)->NewStringUTF(env, line);
}
