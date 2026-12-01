// Andruna: libstats_jni.so, which android.util.StatsLog (framework-statsd,
// compiled into framework.jar) loads in its static initializer. On Android
// its one native, StatsLog.writeImpl, sends the encoded atom to statsd's
// socket (AStatsSocket_write of libstatssocket) and ignores the result.
// Andruna has no statsd, so metrics are not collected: the atom is dropped.
// writeImpl returns nothing, so no caller is told that an atom was stored.

#include <android/log.h>
#include <jni.h>

namespace {

void statsLogWrite(JNIEnv*, jclass, jbyteArray, jint, jint) {
    // No statsd: the atom is dropped.
}

const JNINativeMethod kMethods[] = {
        {"writeImpl", "([BII)V", reinterpret_cast<void*>(statsLogWrite)},
};

}  // namespace

extern "C" jint JNI_OnLoad(JavaVM* vm, void*) {
    JNIEnv* env = nullptr;
    if (vm->GetEnv(reinterpret_cast<void**>(&env), JNI_VERSION_1_4) != JNI_OK) {
        return JNI_ERR;
    }
    jclass cls = env->FindClass("android/util/StatsLog");
    if (cls == nullptr) {
        __android_log_print(ANDROID_LOG_ERROR, "stats_jni", "android/util/StatsLog not found");
        return JNI_ERR;
    }
    if (env->RegisterNatives(cls, kMethods, sizeof(kMethods) / sizeof(kMethods[0])) < 0) {
        __android_log_print(ANDROID_LOG_ERROR, "stats_jni", "RegisterNatives failed");
        return JNI_ERR;
    }
    env->DeleteLocalRef(cls);
    return JNI_VERSION_1_4;
}
