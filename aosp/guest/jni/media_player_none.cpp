// Andruna: libmedia_jni.so with android.media.MediaPlayer's natives only,
// on a device that has no media playback yet: no media player service, no
// decoders, no audio output (phase 6, docs/plan/quality-debt.md).
//
// Android's MediaPlayer object is created without the media server; the
// server is first needed by setDataSource, which fails with IOException
// when it cannot be reached. Here:
//   native_init, native_setup      succeed: the player exists, Idle
//   setDataSource (every variant)  IOException, so MediaPlayer.create()
//                                  answers null as its documentation says
//                                  for a failure
//   prepare, start, stop, pause, seekTo, the position and duration
//   queries, invoke, DRM           IllegalStateException, as Android's
//                                  native player answers INVALID_OPERATION
//                                  without a data source
//   isPlaying, isLooping           false; getVideoWidth/Height 0; the
//                                  volume, looping, stream type and surface
//                                  setters are kept by nobody (nothing
//                                  plays)
//   release, reset, finalize       nothing to free
// The other classes that load media_jni (MediaCodec, MediaExtractor, ...)
// find no natives of theirs here and fail as before: no media codecs.

#include <android/log.h>
#include <jni.h>
#include <nativehelper/JNIHelp.h>
#include <nativehelper/jni_macros.h>

namespace {

constexpr const char* kTag = "MediaPlayer-JNI";
// AUDIO_STREAM_MUSIC, the native player's default stream type.
constexpr jint kStreamMusic = 3;

void noService(JNIEnv* env) {
    __android_log_print(ANDROID_LOG_WARN, kTag, "no media playback on this device");
    jniThrowException(env, "java/io/IOException",
                      "setDataSource failed: no media player service on this device");
}
void invalid(JNIEnv* env) {
    jniThrowException(env, "java/lang/IllegalStateException", nullptr);
}

void init(JNIEnv*, jclass) {}
void setup(JNIEnv*, jobject, jobject, jobject, jint) {}
void nothing(JNIEnv*, jobject) {}

void dataSourceUrl(JNIEnv* env, jobject, jobject, jstring, jobjectArray, jobjectArray) {
    noService(env);
}
void dataSourceFd(JNIEnv* env, jobject, jobject, jlong, jlong) {
    noService(env);
}
void dataSourceCallback(JNIEnv* env, jobject, jobject) {
    noService(env);
}

void ignore_o(JNIEnv*, jobject, jobject) {}
void ignore_i(JNIEnv*, jobject, jint) {}
void ignore_z(JNIEnv*, jobject, jboolean) {}
void ignore_ff(JNIEnv*, jobject, jfloat, jfloat) {}
void ignore_f(JNIEnv*, jobject, jfloat) {}

jint prepare(JNIEnv* env, jobject, jobject) {
    invalid(env);
    return 0;
}
void invalidVoid(JNIEnv* env, jobject) {
    invalid(env);
}
void invalid_o(JNIEnv* env, jobject, jobject) {
    invalid(env);
}
void invalid_ji(JNIEnv* env, jobject, jlong, jint) {
    invalid(env);
}
void invalid_j(JNIEnv* env, jobject, jlong) {
    invalid(env);
}
void invalid_i(JNIEnv* env, jobject, jint) {
    invalid(env);
}
void invalid_BB(JNIEnv* env, jobject, jbyteArray, jbyteArray) {
    invalid(env);
}
jint invalidInt(JNIEnv* env, jobject) {
    invalid(env);
    return 0;
}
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
jboolean getMetadata(JNIEnv*, jobject, jboolean, jboolean, jobject) {
    return JNI_FALSE;  // no metadata
}
jboolean falseValue(JNIEnv*, jobject) {
    return JNI_FALSE;
}
jboolean setParameter(JNIEnv*, jobject, jint, jobject) {
    return JNI_FALSE;
}
jint zero(JNIEnv*, jobject) {
    return 0;
}
jint streamType(JNIEnv*, jobject) {
    return kStreamMusic;
}
jboolean setOutputDevice(JNIEnv*, jobject, jint) {
    return JNI_FALSE;
}
jintArray routedDevices(JNIEnv* env, jobject) {
    return env->NewIntArray(0);  // routed to no device
}

#define M(name, sig, fn) MAKE_JNI_NATIVE_METHOD(name, sig, fn)
const JNINativeMethod kMethods[] = {
        M("nativeSetDataSource",
          "(Landroid/os/IBinder;Ljava/lang/String;[Ljava/lang/String;[Ljava/lang/String;)V",
          dataSourceUrl),
        M("_setDataSource", "(Ljava/io/FileDescriptor;JJ)V", dataSourceFd),
        M("_setDataSource", "(Landroid/media/MediaDataSource;)V", dataSourceCallback),
        M("_setVideoSurface", "(Landroid/view/Surface;)V", ignore_o),
        M("_prepare", "(Landroid/os/Parcel;)I", prepare),
        M("_prepareAsync", "(Landroid/os/Parcel;)I", prepare),
        M("_start", "()V", invalidVoid),
        M("_stop", "()V", invalidVoid),
        M("getVideoWidth", "()I", zero),
        M("getVideoHeight", "()I", zero),
        M("native_getMetrics", "()Landroid/os/PersistableBundle;", invalidObject),
        M("setPlaybackParams", "(Landroid/media/PlaybackParams;)V", invalid_o),
        M("getPlaybackParams", "()Landroid/media/PlaybackParams;", invalidObject),
        M("setSyncParams", "(Landroid/media/SyncParams;)V", invalid_o),
        M("getSyncParams", "()Landroid/media/SyncParams;", invalidObject),
        M("_seekTo", "(JI)V", invalid_ji),
        M("_notifyAt", "(J)V", invalid_j),
        M("_pause", "()V", invalidVoid),
        M("isPlaying", "()Z", falseValue),
        M("getCurrentPosition", "()I", invalidInt),
        M("getDuration", "()I", invalidInt),
        M("_release", "()V", nothing),
        M("_reset", "()V", nothing),
        M("_setAudioStreamType", "(I)V", ignore_i),
        M("_getAudioStreamType", "()I", streamType),
        M("setParameter", "(ILandroid/os/Parcel;)Z", setParameter),
        M("setLooping", "(Z)V", ignore_z),
        M("isLooping", "()Z", falseValue),
        M("_setVolume", "(FF)V", ignore_ff),
        M("native_invoke", "(Landroid/os/Parcel;Landroid/os/Parcel;)I", invalidInt_oo),
        M("native_setMetadataFilter", "(Landroid/os/Parcel;)I", invalidInt_o),
        M("native_getMetadata", "(ZZLandroid/os/Parcel;)Z", getMetadata),
        M("native_init", "()V", init),
        M("native_setup", "(Ljava/lang/Object;Landroid/os/Parcel;I)V", setup),
        M("native_finalize", "()V", nothing),
        M("getAudioSessionId", "()I", zero),  // no audio session was allocated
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
    jclass cls = env->FindClass("android/media/MediaPlayer");
    if (cls == nullptr) {
        __android_log_print(ANDROID_LOG_ERROR, kTag, "android/media/MediaPlayer not found");
        return JNI_ERR;
    }
    // One method at a time: a method the framework jar does not have is
    // logged and left out.
    for (const JNINativeMethod& m : kMethods) {
        if (env->RegisterNatives(cls, &m, 1) < 0) {
            env->ExceptionClear();
            __android_log_print(ANDROID_LOG_WARN, kTag, "%s%s not registered", m.name,
                                m.signature);
        }
    }
    env->DeleteLocalRef(cls);
    return JNI_VERSION_1_4;
}
