// Andruna: libsoundpool.so, which android.media.SoundPool loads in its
// static initializer, on a device that has no audio output yet (phase 6,
// docs/plan/quality-debt.md) and no media decoders.
//
// Android's SoundPool is created without audioserver (it only manages
// sounds), loads each sound asynchronously and reports the result through
// OnLoadCompleteListener with the decoder's status. Here:
//   native_setup   succeeds (the pool exists)
//   _load          gives the sound an id, as Android does, and reports its
//                  load as failed (status NO_INIT, non-zero) through
//                  postEventFromNative, so the listener runs on the pool's
//                  looper with a failure; nothing is decoded
//   _play          0: no stream was started (SoundPool's failure value)
//   unload         true once for an id this pool handed out
//   the stream controls (pause, resume, stop, volume, rate, loop,
//   priority, mute, autoPause, autoResume) have no stream to act on
// No sound is ever reported as playing.

#include <errno.h>
#include <stdint.h>
#include <android/log.h>
#include <jni.h>
#include <nativehelper/jni_macros.h>

#include <mutex>
#include <set>

namespace {

constexpr const char* kTag = "SoundPool-JNI";
// SoundPool.SAMPLE_LOADED.
constexpr jint kSampleLoaded = 1;
// status_t NO_INIT: the sound could not be loaded (no decoder, no output).
constexpr jint kNoInit = -ENODEV;

jfieldID gNativeContext;
jmethodID gPostEvent;

struct Pool {
    std::mutex lock;
    int32_t nextId = 0;
    std::set<int32_t> sounds;
};

Pool* pool(JNIEnv* env, jobject thiz) {
    return reinterpret_cast<Pool*>(
            static_cast<intptr_t>(env->GetLongField(thiz, gNativeContext)));
}

jint setup(JNIEnv* env, jobject thiz, jint, jobject, jstring) {
    Pool* p = new Pool();
    env->SetLongField(thiz, gNativeContext, static_cast<jlong>(reinterpret_cast<intptr_t>(p)));
    return 0;
}

void release(JNIEnv* env, jobject thiz) {
    Pool* p = pool(env, thiz);
    env->SetLongField(thiz, gNativeContext, 0);
    delete p;
}

jint load(JNIEnv* env, jobject thiz, jobject, jlong, jlong, jint) {
    Pool* p = pool(env, thiz);
    if (p == nullptr) return 0;
    int32_t id;
    {
        std::lock_guard<std::mutex> g(p->lock);
        p->nextId = p->nextId == INT32_MAX ? 1 : p->nextId + 1;
        id = p->nextId;
        p->sounds.insert(id);
    }
    __android_log_print(ANDROID_LOG_WARN, kTag,
                        "sound %d not loaded: no audio output on this device", id);
    // The listener (if one is set) gets the failure on the pool's looper.
    env->CallVoidMethod(thiz, gPostEvent, kSampleLoaded, id, kNoInit, nullptr);
    if (env->ExceptionCheck()) env->ExceptionClear();
    return id;
}

jboolean unload(JNIEnv* env, jobject thiz, jint id) {
    Pool* p = pool(env, thiz);
    if (p == nullptr) return JNI_FALSE;
    std::lock_guard<std::mutex> g(p->lock);
    return p->sounds.erase(id) > 0 ? JNI_TRUE : JNI_FALSE;
}

jint play(JNIEnv*, jobject, jint, jfloat, jfloat, jint, jint, jfloat, jint) {
    return 0;  // no stream: the sound was not loaded and there is no output
}

void stream_i(JNIEnv*, jobject, jint) {}
void stream(JNIEnv*, jobject) {}
void stream_iff(JNIEnv*, jobject, jint, jfloat, jfloat) {}
void stream_z(JNIEnv*, jobject, jboolean) {}
void stream_ii(JNIEnv*, jobject, jint, jint) {}
void stream_if(JNIEnv*, jobject, jint, jfloat) {}

const JNINativeMethod kMethods[] = {
        MAKE_JNI_NATIVE_METHOD("_load", "(Ljava/io/FileDescriptor;JJI)I", load),
        MAKE_JNI_NATIVE_METHOD("unload", "(I)Z", unload),
        MAKE_JNI_NATIVE_METHOD("_play", "(IFFIIFI)I", play),
        MAKE_JNI_NATIVE_METHOD("pause", "(I)V", stream_i),
        MAKE_JNI_NATIVE_METHOD("resume", "(I)V", stream_i),
        MAKE_JNI_NATIVE_METHOD("autoPause", "()V", stream),
        MAKE_JNI_NATIVE_METHOD("autoResume", "()V", stream),
        MAKE_JNI_NATIVE_METHOD("stop", "(I)V", stream_i),
        MAKE_JNI_NATIVE_METHOD("_setVolume", "(IFF)V", stream_iff),
        MAKE_JNI_NATIVE_METHOD("_mute", "(Z)V", stream_z),
        MAKE_JNI_NATIVE_METHOD("setPriority", "(II)V", stream_ii),
        MAKE_JNI_NATIVE_METHOD("setLoop", "(II)V", stream_ii),
        MAKE_JNI_NATIVE_METHOD("setRate", "(IF)V", stream_if),
        MAKE_JNI_NATIVE_METHOD("native_setup", "(ILjava/lang/Object;Ljava/lang/String;)I", setup),
        MAKE_JNI_NATIVE_METHOD("native_release", "()V", release),
};

}  // namespace

extern "C" jint JNI_OnLoad(JavaVM* vm, void*) {
    JNIEnv* env = nullptr;
    if (vm->GetEnv(reinterpret_cast<void**>(&env), JNI_VERSION_1_4) != JNI_OK) {
        return JNI_ERR;
    }
    jclass cls = env->FindClass("android/media/SoundPool");
    if (cls == nullptr) {
        __android_log_print(ANDROID_LOG_ERROR, kTag, "android/media/SoundPool not found");
        return JNI_ERR;
    }
    gNativeContext = env->GetFieldID(cls, "mNativeContext", "J");
    gPostEvent = env->GetMethodID(cls, "postEventFromNative", "(IIILjava/lang/Object;)V");
    if (gNativeContext == nullptr || gPostEvent == nullptr ||
        env->RegisterNatives(cls, kMethods, sizeof(kMethods) / sizeof(kMethods[0])) < 0) {
        __android_log_print(ANDROID_LOG_ERROR, kTag, "SoundPool natives not registered");
        return JNI_ERR;
    }
    env->DeleteLocalRef(cls);
    return JNI_VERSION_1_4;
}
