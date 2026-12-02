// Andruna: libmedia_jni.so with android.media.MediaPlayer's natives, for
// audio files, on the host's decoders and WASAPI output (ADR 0114;
// aosp/guest/media/andruna_audio.h).
//
//   setDataSource      a file path, a file:// URI or a file descriptor
//                      range (MediaPlayer resolves content URIs and assets
//                      to descriptors itself); network URIs and
//                      MediaDataSource fail with IOException
//   prepare,           the file is decoded on the host with Media
//   prepareAsync       Foundation (WAV, MP3, AAC, FLAC, Ogg where Windows
//                      has the decoder); MEDIA_PREPARED is posted, as
//                      Android does for both; a format without a decoder
//                      fails with IOException (prepare) or MEDIA_ERROR
//                      MEDIA_ERROR_UNSUPPORTED (prepareAsync), data that is
//                      not sound with MEDIA_ERROR_MALFORMED
//   start, pause,      a thread writes the decoded sound to a host output
//   stop, seekTo       stream; MEDIA_PLAYBACK_COMPLETE at the end unless
//                      looping, MEDIA_SEEK_COMPLETE after a seek
//   invoke             the track list (empty), for prepare's subtitle scan
//   position,          from the stream's presented frames
//   duration, volume,
//   looping, reset,
//   release
// Video, DRM, timed text, playback rate and the other media_jni classes
// (MediaCodec, MediaExtractor, ...) are not here: they fail as before.
// Without the host's audio functions every setDataSource fails as on a
// device without media playback.

#include <errno.h>
#include <fcntl.h>
#include <jni.h>
#include <nativehelper/JNIHelp.h>
#include <nativehelper/jni_macros.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#include <android/log.h>

#include <algorithm>
#include <condition_variable>
#include <mutex>
#include <string>
#include <vector>

#include "andruna_audio.h"

namespace {

constexpr const char* kTag = "MediaPlayer-JNI";
constexpr jint kStreamMusic = 3;  // AUDIO_STREAM_MUSIC
constexpr jint MEDIA_PREPARED = 1;
constexpr jint MEDIA_PLAYBACK_COMPLETE = 2;
constexpr jint MEDIA_SEEK_COMPLETE = 4;
constexpr jint MEDIA_ERROR = 100;
constexpr jint MEDIA_ERROR_UNKNOWN = 1;
constexpr jint MEDIA_ERROR_UNSUPPORTED = -1010;
constexpr jint MEDIA_ERROR_MALFORMED = -1007;
// The longest sound decoded: 20 minutes at 48 kHz stereo (about 460 MB
// would be too much; 16-bit stereo is 11.5 MB a minute).
constexpr uint64_t kMaxFrames = 48000ull * 60 * 20;

jfieldID gNativeContext;
jfieldID gDescriptor;
jclass gClass;
jmethodID gPost;
JavaVM* gVm;

struct Player {
    jobject weakRef = nullptr;  // global: the WeakReference<MediaPlayer>
    std::mutex mu;
    std::condition_variable cv;
    std::vector<uint8_t> source;  // the file, until prepared
    std::vector<int16_t> pcm;
    uint32_t rate = 0;
    uint32_t channels = 0;
    uint64_t frames = 0;
    bool prepared = false;
    bool playing = false;
    bool looping = false;
    bool quit = false;
    uint64_t cursor = 0;  // next frame to write
    uint64_t posBase = 0;  // stream position of frame `startFrame`
    uint64_t startFrame = 0;
    float left = 1.0f, right = 1.0f;
    uint64_t h = 0;
    pthread_t thread{};
    bool threadRunning = false;
    pthread_t preparer{};
    bool preparing = false;
};

Player* playerOf(JNIEnv* env, jobject thiz) {
    return reinterpret_cast<Player*>(static_cast<intptr_t>(env->GetLongField(thiz, gNativeContext)));
}

void post(JNIEnv* env, Player* p, jint what, jint arg1, jint arg2) {
    env->CallStaticVoidMethod(gClass, gPost, p->weakRef, what, arg1, arg2, nullptr);
    if (env->ExceptionCheck()) env->ExceptionClear();
}

// Posts from a thread of this library.
void postAttached(Player* p, jint what, jint arg1, jint arg2) {
    JNIEnv* env = nullptr;
    JavaVMAttachArgs a{JNI_VERSION_1_6, "MediaPlayerEvents", nullptr};
    bool attached = false;
    if (gVm->GetEnv(reinterpret_cast<void**>(&env), JNI_VERSION_1_6) != JNI_OK) {
        if (gVm->AttachCurrentThread(&env, &a) != JNI_OK) return;
        attached = true;
    }
    post(env, p, what, arg1, arg2);
    if (attached) gVm->DetachCurrentThread();
}

uint64_t streamPosition(Player* p) {
    struct andruna_audio_status st{};
    st.size = sizeof(st);
    return andruna_audio_status(p->h, &st) == 0 ? st.position : 0;
}

// The frame being presented, within the sound.
uint64_t currentFrame(Player* p) {
    if (!p->h) return 0;
    uint64_t pos = streamPosition(p);
    uint64_t played = pos >= p->posBase ? pos - p->posBase : 0;
    uint64_t f = p->startFrame + played;
    if (p->frames == 0) return 0;
    return p->looping ? f % p->frames : std::min(f, p->frames);
}

void* playMain(void* arg) {
    Player* p = static_cast<Player*>(arg);
    std::unique_lock<std::mutex> g(p->mu);
    while (!p->quit) {
        if (!p->playing) {
            p->cv.wait(g);
            continue;
        }
        if (p->cursor >= p->frames) {
            if (p->looping && p->frames > 0) {
                p->cursor = 0;
                continue;
            }
            // Play out what is queued, then report the end.
            g.unlock();
            andruna_audio_stop(p->h);
            struct andruna_audio_status st{};
            st.size = sizeof(st);
            while (andruna_audio_status(p->h, &st) == 0 &&
                   st.state == ANDRUNA_AUDIO_STATE_STOPPING) {
                usleep(5000);
            }
            g.lock();
            if (p->quit || !p->playing || p->cursor < p->frames) continue;
            p->playing = false;
            g.unlock();
            postAttached(p, MEDIA_PLAYBACK_COMPLETE, 0, 0);
            g.lock();
            continue;
        }
        uint64_t from = p->cursor;
        uint32_t n = uint32_t(std::min<uint64_t>(p->frames - from, 4096));
        const int16_t* src = p->pcm.data() + from * p->channels;
        g.unlock();
        int64_t w = andruna_audio_write(p->h, src, n, 100000000);
        g.lock();
        if (w > 0 && p->cursor == from) p->cursor = from + uint64_t(w);
    }
    return nullptr;
}

// Decodes the source and opens the output; returns 0 or an errno.
int decodeLocked(Player* p) {
    andruna_audio_pcm pcm{};
    pcm.size = sizeof(pcm);
    int r = andruna_audio_decode(p->source.data(), p->source.size(), kMaxFrames, &pcm);
    std::vector<uint8_t>().swap(p->source);
    if (r != 0) return r;
    p->pcm.assign(pcm.data, pcm.data + pcm.frames * pcm.channels);
    p->frames = pcm.frames;
    p->rate = pcm.sample_rate;
    p->channels = pcm.channels;
    andruna_audio_pcm_free(pcm.token);
    andruna_audio_config c{};
    c.size = sizeof(c);
    c.direction = ANDRUNA_AUDIO_OUTPUT;
    c.sample_rate = p->rate;
    c.channels = p->channels;
    c.encoding = ANDRUNA_AUDIO_PCM_16;
    andruna_audio_info info{};
    info.size = sizeof(info);
    r = andruna_audio_open(&c, &info, &p->h);
    if (r != 0) {
        p->h = 0;
        return r;
    }
    andruna_audio_set_volume(p->h, p->left, p->right);
    if (pthread_create(&p->thread, nullptr, playMain, p) != 0) return -ENOMEM;
    p->threadRunning = true;
    p->prepared = true;
    return 0;
}

void stopThreads(Player* p) {
    {
        std::lock_guard<std::mutex> g(p->mu);
        p->quit = true;
        p->cv.notify_all();
    }
    if (p->h) andruna_audio_stop_now(p->h);
    if (p->preparing) {
        pthread_join(p->preparer, nullptr);
        p->preparing = false;
    }
    if (p->threadRunning) {
        pthread_join(p->thread, nullptr);
        p->threadRunning = false;
    }
    if (p->h) {
        andruna_audio_close(p->h);
        p->h = 0;
    }
}

void* prepareMain(void* arg) {
    Player* p = static_cast<Player*>(arg);
    int r;
    {
        std::lock_guard<std::mutex> g(p->mu);
        r = decodeLocked(p);
    }
    if (r == 0) {
        postAttached(p, MEDIA_PREPARED, 0, 0);
    } else {
        postAttached(p, MEDIA_ERROR, MEDIA_ERROR_UNKNOWN,
                     r == -EOPNOTSUPP ? MEDIA_ERROR_UNSUPPORTED : MEDIA_ERROR_MALFORMED);
    }
    return nullptr;
}

Player* need(JNIEnv* env, jobject thiz) {
    Player* p = playerOf(env, thiz);
    if (!p) jniThrowException(env, "java/lang/IllegalStateException", nullptr);
    return p;
}

bool readRange(int fd, int64_t off, int64_t len, std::vector<uint8_t>& out) {
    if (len < 0) {
        struct stat st;
        if (fstat(fd, &st) != 0) return false;
        len = int64_t(st.st_size) - off;
    }
    if (len <= 0 || len > (int64_t(512) << 20)) return false;
    out.resize(size_t(len));
    size_t done = 0;
    while (done < out.size()) {
        ssize_t n = pread(fd, out.data() + done, out.size() - done, off + off_t(done));
        if (n <= 0) break;
        done += size_t(n);
    }
    return done == out.size();
}

void cannotOpen(JNIEnv* env, const char* why) {
    __android_log_print(ANDROID_LOG_WARN, kTag, "setDataSource failed: %s", why);
    jniThrowException(env, "java/io/IOException", why);
}

void init(JNIEnv*, jclass) {}

void setup(JNIEnv* env, jobject thiz, jobject weakThis, jobject, jint) {
    Player* p = new Player();
    p->weakRef = env->NewGlobalRef(weakThis);
    env->SetLongField(thiz, gNativeContext, static_cast<jlong>(reinterpret_cast<intptr_t>(p)));
}

void release(JNIEnv* env, jobject thiz) {
    Player* p = playerOf(env, thiz);
    if (!p) return;
    env->SetLongField(thiz, gNativeContext, 0);
    stopThreads(p);
    env->DeleteGlobalRef(p->weakRef);
    delete p;
}

void reset(JNIEnv* env, jobject thiz) {
    Player* p = playerOf(env, thiz);
    if (!p) return;
    stopThreads(p);
    std::lock_guard<std::mutex> g(p->mu);
    std::vector<uint8_t>().swap(p->source);
    std::vector<int16_t>().swap(p->pcm);
    p->rate = p->channels = 0;
    p->frames = p->cursor = p->posBase = p->startFrame = 0;
    p->prepared = p->playing = p->looping = p->quit = false;
    p->left = p->right = 1.0f;
}

void dataSourceUrl(JNIEnv* env, jobject thiz, jobject, jstring path, jobjectArray, jobjectArray) {
    Player* p = need(env, thiz);
    if (!p) return;
    if (!andruna_audio_available() || !andruna_audio_decode) {
        cannotOpen(env, "no media playback on this device");
        return;
    }
    if (!path) {
        jniThrowException(env, "java/lang/IllegalArgumentException", nullptr);
        return;
    }
    const char* s = env->GetStringUTFChars(path, nullptr);
    std::string file = s ? s : "";
    env->ReleaseStringUTFChars(path, s);
    if (file.rfind("file://", 0) == 0) file = file.substr(7);
    if (file.empty() || file[0] != '/') {
        cannotOpen(env, "only local files can be played");
        return;
    }
    int fd = open(file.c_str(), O_RDONLY | O_CLOEXEC);
    if (fd < 0) {
        cannotOpen(env, "the file cannot be opened");
        return;
    }
    std::lock_guard<std::mutex> g(p->mu);
    bool ok = readRange(fd, 0, -1, p->source);
    close(fd);
    if (!ok) cannotOpen(env, "the file cannot be read");
}

void dataSourceFd(JNIEnv* env, jobject thiz, jobject fileDescriptor, jlong offset, jlong length) {
    Player* p = need(env, thiz);
    if (!p) return;
    if (!andruna_audio_available() || !andruna_audio_decode) {
        cannotOpen(env, "no media playback on this device");
        return;
    }
    int fd = fileDescriptor ? env->GetIntField(fileDescriptor, gDescriptor) : -1;
    if (fd < 0) {
        jniThrowException(env, "java/lang/IllegalArgumentException", nullptr);
        return;
    }
    std::lock_guard<std::mutex> g(p->mu);
    // MediaPlayer passes 0x7ffffffffffffff for "to the end of the file".
    int64_t len = length >= (int64_t(1) << 50) ? -1 : int64_t(length);
    if (!readRange(fd, int64_t(offset), len, p->source)) cannotOpen(env, "the file cannot be read");
}

void dataSourceCallback(JNIEnv* env, jobject, jobject) {
    cannotOpen(env, "MediaDataSource is not supported");
}

jint prepare(JNIEnv* env, jobject thiz, jobject) {
    Player* p = need(env, thiz);
    if (!p) return -EINVAL;
    int r;
    {
        std::lock_guard<std::mutex> g(p->mu);
        if (p->prepared) {
            // Prepared again after stop(): the sound is decoded already.
            r = 0;
        } else if (p->source.empty()) {
            jniThrowException(env, "java/lang/IllegalStateException", nullptr);
            return -EINVAL;
        } else {
            r = decodeLocked(p);
        }
    }
    if (r != 0) {
        // As Android's prepare: IOException with the status.
        char msg[96];
        snprintf(msg, sizeof msg, "Prepare failed.: status=0x%X (%s)", unsigned(r),
                 r == -EOPNOTSUPP ? "no decoder for this format on this Windows"
                                  : "not a supported sound file");
        jniThrowException(env, "java/io/IOException", msg);
        return r;
    }
    post(env, p, MEDIA_PREPARED, 0, 0);
    return 0;
}

jint prepareAsync(JNIEnv* env, jobject thiz, jobject) {
    Player* p = need(env, thiz);
    if (!p) return -EINVAL;
    std::unique_lock<std::mutex> g(p->mu);
    if (p->prepared) {
        g.unlock();
        post(env, p, MEDIA_PREPARED, 0, 0);
        return 0;
    }
    if (p->source.empty() || p->preparing) {
        jniThrowException(env, "java/lang/IllegalStateException", nullptr);
        return -EINVAL;
    }
    if (pthread_create(&p->preparer, nullptr, prepareMain, p) != 0) return -ENOMEM;
    p->preparing = true;
    return 0;
}

Player* needPrepared(JNIEnv* env, jobject thiz) {
    Player* p = need(env, thiz);
    if (p && !p->prepared) {
        jniThrowException(env, "java/lang/IllegalStateException", nullptr);
        return nullptr;
    }
    return p;
}

void start(JNIEnv* env, jobject thiz) {
    Player* p = needPrepared(env, thiz);
    if (!p) return;
    std::lock_guard<std::mutex> g(p->mu);
    if (p->playing) return;
    struct andruna_audio_status st{};
    st.size = sizeof(st);
    andruna_audio_status(p->h, &st);
    if (p->cursor >= p->frames) {
        // Started again after the end: from the start.
        p->cursor = 0;
        andruna_audio_flush(p->h);
        st.position = streamPosition(p);
        p->posBase = st.position;
        p->startFrame = 0;
    } else if (st.state != ANDRUNA_AUDIO_STATE_PAUSED) {
        p->posBase = st.position;
        p->startFrame = p->cursor;
    }
    andruna_audio_start(p->h);
    p->playing = true;
    p->cv.notify_all();
}

void pause(JNIEnv* env, jobject thiz) {
    Player* p = needPrepared(env, thiz);
    if (!p) return;
    std::lock_guard<std::mutex> g(p->mu);
    andruna_audio_pause(p->h);
    p->playing = false;
}

void stop(JNIEnv* env, jobject thiz) {
    Player* p = needPrepared(env, thiz);
    if (!p) return;
    std::lock_guard<std::mutex> g(p->mu);
    andruna_audio_stop_now(p->h);
    andruna_audio_flush(p->h);
    p->playing = false;
    p->cursor = 0;
    p->startFrame = 0;
    p->posBase = streamPosition(p);
    // Android needs prepare() again after stop(); the decoded sound is kept
    // and prepare() then only reports it.
}

void seekTo(JNIEnv* env, jobject thiz, jlong ms, jint) {
    Player* p = needPrepared(env, thiz);
    if (!p) return;
    {
        std::lock_guard<std::mutex> g(p->mu);
        uint64_t f = std::min<uint64_t>(uint64_t(std::max<jlong>(0, ms)) * p->rate / 1000, p->frames);
        andruna_audio_stop_now(p->h);
        andruna_audio_flush(p->h);
        p->cursor = f;
        p->startFrame = f;
        p->posBase = streamPosition(p);
        if (p->playing) andruna_audio_start(p->h);
        p->cv.notify_all();
    }
    post(env, p, MEDIA_SEEK_COMPLETE, 0, 0);
}

jboolean isPlaying(JNIEnv* env, jobject thiz) {
    Player* p = playerOf(env, thiz);
    if (!p) return JNI_FALSE;
    std::lock_guard<std::mutex> g(p->mu);
    return p->playing ? JNI_TRUE : JNI_FALSE;
}

jint currentPosition(JNIEnv* env, jobject thiz) {
    Player* p = need(env, thiz);
    if (!p) return 0;
    std::lock_guard<std::mutex> g(p->mu);
    if (!p->prepared || p->rate == 0) return 0;
    return jint(currentFrame(p) * 1000 / p->rate);
}

jint duration(JNIEnv* env, jobject thiz) {
    Player* p = need(env, thiz);
    if (!p) return 0;
    std::lock_guard<std::mutex> g(p->mu);
    if (!p->prepared || p->rate == 0) return -1;
    return jint(p->frames * 1000 / p->rate);
}

void setLooping(JNIEnv* env, jobject thiz, jboolean loop) {
    Player* p = need(env, thiz);
    if (!p) return;
    std::lock_guard<std::mutex> g(p->mu);
    p->looping = loop;
}

jboolean isLooping(JNIEnv* env, jobject thiz) {
    Player* p = playerOf(env, thiz);
    return p && p->looping ? JNI_TRUE : JNI_FALSE;
}

void setVolume(JNIEnv* env, jobject thiz, jfloat l, jfloat r) {
    Player* p = need(env, thiz);
    if (!p) return;
    std::lock_guard<std::mutex> g(p->mu);
    p->left = std::clamp(l, 0.0f, 1.0f);
    p->right = std::clamp(r, 0.0f, 1.0f);
    if (p->h) andruna_audio_set_volume(p->h, p->left, p->right);
}

jintArray routedDevices(JNIEnv* env, jobject thiz) {
    Player* p = playerOf(env, thiz);
    struct andruna_audio_status st{};
    st.size = sizeof(st);
    if (!p || !p->h || andruna_audio_status(p->h, &st) != 0 || st.device_id == 0) {
        return env->NewIntArray(0);
    }
    jintArray a = env->NewIntArray(1);
    jint id = jint(st.device_id);
    if (a) env->SetIntArrayRegion(a, 0, 1, &id);
    return a;
}

// MediaPlayer.invoke: the only request the framework itself sends on these
// paths is the track list (prepare scans it for subtitles): no tracks
// other than the audio, which is not listed (an empty list). Other
// requests get the same empty reply.
jint invoke(JNIEnv* env, jobject thiz, jobject, jobject reply) {
    if (!need(env, thiz)) return -EINVAL;
    jclass c = env->FindClass("android/os/Parcel");
    jmethodID writeInt = c ? env->GetMethodID(c, "writeInt", "(I)V") : nullptr;
    if (!writeInt || !reply) {
        env->ExceptionClear();
        return -EINVAL;
    }
    env->CallVoidMethod(reply, writeInt, 0);
    return 0;
}

// What stays as on a device without the feature.
void invalid(JNIEnv* env) {
    jniThrowException(env, "java/lang/IllegalStateException", nullptr);
}
void nothing(JNIEnv*, jobject) {}
void ignore_o(JNIEnv*, jobject, jobject) {}
void ignore_i(JNIEnv*, jobject, jint) {}
void ignore_z(JNIEnv*, jobject, jboolean) {}
void ignore_f(JNIEnv*, jobject, jfloat) {}
void invalid_o(JNIEnv* env, jobject, jobject) { invalid(env); }
void invalid_j(JNIEnv* env, jobject, jlong) { invalid(env); }
void invalid_i(JNIEnv* env, jobject, jint) { invalid(env); }
void invalid_BB(JNIEnv* env, jobject, jbyteArray, jbyteArray) { invalid(env); }
jint invalidInt_oo(JNIEnv* env, jobject, jobject, jobject) {
    invalid(env);
    return 0;
}
jint invalidInt_o(JNIEnv* env, jobject, jobject) {
    invalid(env);
    return 0;
}
jint invalidInt_si(JNIEnv* env, jobject, jstring, jint) {
    invalid(env);
    return 0;
}
jobject invalidObject(JNIEnv* env, jobject) {
    invalid(env);
    return nullptr;
}
jobject invalidObject_i(JNIEnv* env, jobject, jint) {
    invalid(env);
    return nullptr;
}
jboolean getMetadata(JNIEnv*, jobject, jboolean, jboolean, jobject) { return JNI_FALSE; }
jboolean setParameter(JNIEnv*, jobject, jint, jobject) { return JNI_FALSE; }
jint zero(JNIEnv*, jobject) { return 0; }
jint streamType(JNIEnv*, jobject) { return kStreamMusic; }
jboolean setOutputDevice(JNIEnv*, jobject, jint id) { return id == 0 ? JNI_TRUE : JNI_FALSE; }

#define M(name, sig, fn) MAKE_JNI_NATIVE_METHOD(name, sig, fn)
const JNINativeMethod kMethods[] = {
        M("nativeSetDataSource",
          "(Landroid/os/IBinder;Ljava/lang/String;[Ljava/lang/String;[Ljava/lang/String;)V",
          dataSourceUrl),
        M("_setDataSource", "(Ljava/io/FileDescriptor;JJ)V", dataSourceFd),
        M("_setDataSource", "(Landroid/media/MediaDataSource;)V", dataSourceCallback),
        M("_setVideoSurface", "(Landroid/view/Surface;)V", ignore_o),
        M("_prepare", "(Landroid/os/Parcel;)I", prepare),
        M("_prepareAsync", "(Landroid/os/Parcel;)I", prepareAsync),
        M("_start", "()V", start),
        M("_stop", "()V", stop),
        M("getVideoWidth", "()I", zero),
        M("getVideoHeight", "()I", zero),
        M("native_getMetrics", "()Landroid/os/PersistableBundle;", invalidObject),
        M("setPlaybackParams", "(Landroid/media/PlaybackParams;)V", invalid_o),
        M("getPlaybackParams", "()Landroid/media/PlaybackParams;", invalidObject),
        M("setSyncParams", "(Landroid/media/SyncParams;)V", invalid_o),
        M("getSyncParams", "()Landroid/media/SyncParams;", invalidObject),
        M("_seekTo", "(JI)V", seekTo),
        M("_notifyAt", "(J)V", invalid_j),
        M("_pause", "()V", pause),
        M("isPlaying", "()Z", isPlaying),
        M("getCurrentPosition", "()I", currentPosition),
        M("getDuration", "()I", duration),
        M("_release", "()V", release),
        M("_reset", "()V", reset),
        M("_setAudioStreamType", "(I)V", ignore_i),
        M("_getAudioStreamType", "()I", streamType),
        M("setParameter", "(ILandroid/os/Parcel;)Z", setParameter),
        M("setLooping", "(Z)V", setLooping),
        M("isLooping", "()Z", isLooping),
        M("_setVolume", "(FF)V", setVolume),
        M("native_invoke", "(Landroid/os/Parcel;Landroid/os/Parcel;)I", invoke),
        M("native_setMetadataFilter", "(Landroid/os/Parcel;)I", invalidInt_o),
        M("native_getMetadata", "(ZZLandroid/os/Parcel;)Z", getMetadata),
        M("native_init", "()V", init),
        M("native_setup", "(Ljava/lang/Object;Landroid/os/Parcel;I)V", setup),
        M("native_finalize", "()V", release),
        M("getAudioSessionId", "()I", zero),
        M("native_setAudioSessionId", "(I)V", ignore_i),
        M("_setAuxEffectSendLevel", "(F)V", ignore_f),
        M("attachAuxEffect", "(I)V", invalid_i),
        M("native_pullBatteryData", "(Landroid/os/Parcel;)I", invalidInt_o),
        M("native_setRetransmitEndpoint", "(Ljava/lang/String;I)I", invalidInt_si),
        M("setNextMediaPlayer", "(Landroid/media/MediaPlayer;)V", invalid_o),
        M("native_applyVolumeShaper",
          "(Landroid/media/VolumeShaper$Configuration;Landroid/media/VolumeShaper$Operation;)I",
          invalidInt_oo),
        M("native_getVolumeShaperState", "(I)Landroid/media/VolumeShaper$State;",
          invalidObject_i),
        M("_prepareDrm", "([B[B)V", invalid_BB),
        M("_releaseDrm", "()V", nothing),
        M("native_setOutputDevice", "(I)Z", setOutputDevice),
        M("native_getRoutedDeviceIds", "()[I", routedDevices),
        M("native_enableDeviceCallback", "(Z)V", ignore_z),
};
#undef M

}  // namespace

extern "C" jint JNI_OnLoad(JavaVM* vm, void*) {
    JNIEnv* env = nullptr;
    if (vm->GetEnv(reinterpret_cast<void**>(&env), JNI_VERSION_1_4) != JNI_OK) {
        return JNI_ERR;
    }
    gVm = vm;
    jclass cls = env->FindClass("android/media/MediaPlayer");
    jclass fdClass = env->FindClass("java/io/FileDescriptor");
    if (cls == nullptr || fdClass == nullptr) {
        env->ExceptionClear();
        __android_log_print(ANDROID_LOG_ERROR, kTag, "android/media/MediaPlayer not found");
        return JNI_ERR;
    }
    gClass = static_cast<jclass>(env->NewGlobalRef(cls));
    // The natives first: looking up a static method initializes the class,
    // whose static block calls native_init (the library may be loaded by
    // another class first, MediaRecorder's for an AudioRecord).
    // One method at a time: a method the framework jar does not have is
    // logged and left out.
    for (const JNINativeMethod& m : kMethods) {
        if (env->RegisterNatives(cls, &m, 1) < 0) {
            env->ExceptionClear();
            __android_log_print(ANDROID_LOG_WARN, kTag, "%s%s not registered", m.name,
                                m.signature);
        }
    }
    gNativeContext = env->GetFieldID(cls, "mNativeContext", "J");
    gDescriptor = env->GetFieldID(fdClass, "descriptor", "I");
    gPost = env->GetStaticMethodID(cls, "postEventFromNative",
                                   "(Ljava/lang/Object;IIILjava/lang/Object;)V");
    if (!gNativeContext || !gDescriptor || !gPost) {
        env->ExceptionClear();
        __android_log_print(ANDROID_LOG_ERROR, kTag, "MediaPlayer's fields changed");
        return JNI_ERR;
    }
    env->DeleteLocalRef(cls);
    // MediaRecorder's static block loads this library and calls its
    // native_init; AudioRecord uses MediaRecorder's constants and checks.
    // Recording to a file is not implemented (no encoders): its other
    // natives are not registered (docs/plan/quality-debt.md).
    if (jclass rec = env->FindClass("android/media/MediaRecorder")) {
        static const JNINativeMethod kInit[] = {
                {"native_init", "()V", reinterpret_cast<void*>(+[](JNIEnv*, jclass) {})},
        };
        if (env->RegisterNatives(rec, kInit, 1) < 0) env->ExceptionClear();
        env->DeleteLocalRef(rec);
    } else {
        env->ExceptionClear();
    }
    return JNI_VERSION_1_4;
}
