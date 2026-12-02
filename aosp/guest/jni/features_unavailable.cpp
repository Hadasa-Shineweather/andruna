// Andruna: natives of framework classes whose AOSP JNI needs a service,
// HAL or library that Andruna does not have. Each one answers as an
// Android device without the feature does, through the class's own
// "unsupported" path. None of them reports an operation as done that was
// not done:
//
//   DebugStore             the crash-report event store (a Rust library)
//                          is not built: no event is recorded
//   PerformanceHintManager no power HAL: nativeAcquireManager answers 0 and
//                          the class reports the service as not found
//   IncrementalManager     no incremental file system
//   VerityUtils            no fs-verity: enabling fails with EOPNOTSUPP,
//                          the queries answer "not enabled" or ENODATA
//   ProtoLogNative         protolog's Perfetto back end: no tracing
//                          service, so nothing is written (logcat output
//                          stays with the Java side)
//   DisplayManagerGlobal   nSignalNativeCallbacks: no NDK display callbacks
//                          are registered (libandroid is not built)
//   SystemSensorManager    no sensor service: an empty sensor list, direct
//                          channels and operation parameters fail
//   AudioSystem            the constant limits its static initializer
//                          reads (FCC_LIMIT, SAMPLE_RATE_HZ_MIN/MAX of
//                          system/audio.h); no primary output (its rate,
//                          frame count and latency answer 0, as when
//                          AudioSystem cannot reach one); the rest of the
//                          class is not registered
//
// @CriticalNative methods take no JNIEnv or jclass; the others do.

#include <errno.h>
#include <stdint.h>
#include <jni.h>
#include <nativehelper/JNIHelp.h>

#include "andruna_jni.h"

namespace {

// ---- com.android.internal.os.DebugStore
jlong debugStoreBegin(JNIEnv*, jclass, jstring, jobject) {
    return 0;
}
void debugStoreEnd(JNIEnv*, jclass, jlong, jobject) {}
void debugStoreRecord(JNIEnv*, jclass, jstring, jobject) {}

// ---- android.os.PerformanceHintManager
jlong hintAcquireManager(JNIEnv*, jclass) {
    return 0;  // PerformanceHintManager.create throws ServiceNotFoundException
}
jlong hintCreateSession(JNIEnv*, jclass, jlong, jintArray, jlong) {
    return 0;  // createHintSession answers null
}
jlong hintPreferredRate(JNIEnv*, jclass, jlong) {
    return -1;  // not supported
}
jintArray hintThreadIds(JNIEnv*, jclass, jlong) {
    return nullptr;
}
void hintVoid_j(JNIEnv*, jclass, jlong) {}
void hintVoid_jj(JNIEnv*, jclass, jlong, jlong) {}
void hintVoid_jjjjj(JNIEnv*, jclass, jlong, jlong, jlong, jlong, jlong) {}
void hintVoid_ji(JNIEnv*, jclass, jlong, jint) {}
void hintVoid_jz(JNIEnv*, jclass, jlong, jboolean) {}
void hintVoid_jI(JNIEnv*, jclass, jlong, jintArray) {}

// ---- android.os.incremental.IncrementalManager
jboolean incFalse(JNIEnv*, jclass) {
    return JNI_FALSE;
}
jboolean incFalse_i(JNIEnv*, jclass, jint) {
    return JNI_FALSE;
}
jboolean incFalse_s(JNIEnv*, jclass, jstring) {
    return JNI_FALSE;
}
jbyteArray incSignature(JNIEnv*, jclass, jstring) {
    return nullptr;
}

// ---- com.android.internal.security.VerityUtils
jint verityEnable(JNIEnv*, jclass, jstring) {
    return EOPNOTSUPP;  // errno, as the Java side expects
}
jint verityEnableFd(JNIEnv*, jclass, jint) {
    return EOPNOTSUPP;
}
jint verityMeasure(JNIEnv*, jclass, jstring, jbyteArray) {
    return -ENODATA;  // the file has no fs-verity digest
}
jint verityStatx(JNIEnv*, jclass, jstring) {
    return 0;  // fs-verity not enabled on the file
}

// ---- com.android.internal.protolog.ProtoLogNative
void protologInit() {}  // @CriticalNative
void protologLogLong(JNIEnv*, jclass, jint, jstring, jlong, jlong, jint, jlongArray,
                     jobjectArray) {}
void protologLogString(JNIEnv*, jclass, jint, jstring, jstring, jlong, jint, jlongArray,
                       jobjectArray) {}

// ---- android.hardware.display.DisplayManagerGlobal
void signalNativeCallbacks(JNIEnv*, jclass, jfloat) {}

// ---- android.hardware.SystemSensorManager
// A manager object for the Java side to hold; it lists no sensor.
char gNoSensors;
void sensorClassInit(JNIEnv*, jclass) {}
jlong sensorCreate(JNIEnv*, jclass, jstring) {
    return static_cast<jlong>(reinterpret_cast<uintptr_t>(&gNoSensors));
}
jboolean sensorAtIndex(JNIEnv*, jclass, jlong, jobject, jint) {
    return JNI_FALSE;
}
void sensorList(JNIEnv*, jclass, jlong, jobject) {}
void sensorRuntimeList(JNIEnv*, jclass, jlong, jint, jobject) {}
jboolean sensorFalse(JNIEnv*, jclass, jlong) {
    return JNI_FALSE;
}
void sensorRegisterClient(JNIEnv*, jclass, jlong, jobject) {}
jint sensorCreateDirectChannel(JNIEnv*, jclass, jlong, jint, jlong, jint, jint, jobject) {
    return -ENODEV;
}
void sensorDestroyDirectChannel(JNIEnv*, jclass, jlong, jint) {}
jint sensorConfigDirectChannel(JNIEnv*, jclass, jlong, jint, jint, jint) {
    return -ENODEV;
}
jint sensorSetOperationParameter(JNIEnv*, jclass, jlong, jint, jint, jfloatArray, jintArray) {
    return -ENODEV;
}

// ---- android.media.AudioSystem (system/audio.h)
constexpr jint kFccLimit = 12;
constexpr jint kSampleRateHzMax = 192000;
constexpr jint kSampleRateHzMin = 4000;
jint audioMaxChannelCount(JNIEnv*, jclass) {
    return kFccLimit;
}
jint audioMaxSampleRate(JNIEnv*, jclass) {
    return kSampleRateHzMax;
}
jint audioMinSampleRate(JNIEnv*, jclass) {
    return kSampleRateHzMin;
}
// No audio output yet (audio arrives with WASAPI, phase 6): the primary
// output's rate, buffer size and latency answer 0, what AudioSystem gives
// when it cannot reach an output, so AudioManager.getProperty reports the
// property as unavailable (null).
jint audioNoOutput(JNIEnv*, jclass) {
    return 0;
}
jint audioNoOutput_i(JNIEnv*, jclass, jint) {
    return 0;
}

#define M(name, sig, fn) {name, sig, reinterpret_cast<void*>(fn)}

const JNINativeMethod gDebugStore[] = {
        M("beginEventNative", "(Ljava/lang/String;Ljava/util/List;)J", debugStoreBegin),
        M("endEventNative", "(JLjava/util/List;)V", debugStoreEnd),
        M("recordEventNative", "(Ljava/lang/String;Ljava/util/List;)V", debugStoreRecord),
};

const JNINativeMethod gHint[] = {
        M("nativeAcquireManager", "()J", hintAcquireManager),
        M("nativeGetPreferredUpdateRateNanos", "(J)J", hintPreferredRate),
        M("nativeCreateSession", "(J[IJ)J", hintCreateSession),
        M("nativeUpdateTargetWorkDuration", "(JJ)V", hintVoid_jj),
        M("nativeReportActualWorkDuration", "(JJ)V", hintVoid_jj),
        M("nativeReportActualWorkDuration", "(JJJJJ)V", hintVoid_jjjjj),
        M("nativeCloseSession", "(J)V", hintVoid_j),
        M("nativeSendHint", "(JI)V", hintVoid_ji),
        M("nativeSetThreads", "(J[I)V", hintVoid_jI),
        M("nativeGetThreadIds", "(J)[I", hintThreadIds),
        M("nativeSetPreferPowerEfficiency", "(JZ)V", hintVoid_jz),
};

const JNINativeMethod gIncremental[] = {
        M("nativeIsEnabled", "()Z", incFalse),
        M("nativeIsV2Available", "()Z", incFalse),
        M("nativeIsIncrementalPath", "(Ljava/lang/String;)Z", incFalse_s),
        M("nativeIsIncrementalFd", "(I)Z", incFalse_i),
        M("nativeUnsafeGetFileSignature", "(Ljava/lang/String;)[B", incSignature),
};

const JNINativeMethod gVerity[] = {
        M("enableFsverityNative", "(Ljava/lang/String;)I", verityEnable),
        M("enableFsverityForFdNative", "(I)I", verityEnableFd),
        M("measureFsverityNative", "(Ljava/lang/String;[B)I", verityMeasure),
        M("statxForFsverityNative", "(Ljava/lang/String;)I", verityStatx),
};

const JNINativeMethod gProtoLog[] = {
        M("init", "()V", protologInit),
        M("log", "(ILjava/lang/String;JJI[J[Ljava/lang/Object;)V", protologLogLong),
        M("log", "(ILjava/lang/String;Ljava/lang/String;JI[J[Ljava/lang/Object;)V",
          protologLogString),
};

const JNINativeMethod gDisplayManagerGlobal[] = {
        M("nSignalNativeCallbacks", "(F)V", signalNativeCallbacks),
};

const JNINativeMethod gSensors[] = {
        M("nativeClassInit", "()V", sensorClassInit),
        M("nativeCreate", "(Ljava/lang/String;)J", sensorCreate),
        M("nativeGetSensorAtIndex", "(JLandroid/hardware/Sensor;I)Z", sensorAtIndex),
        M("nativeGetDefaultDeviceSensorAtIndex", "(JLandroid/hardware/Sensor;I)Z",
          sensorAtIndex),
        M("nativeGetDynamicSensors", "(JLjava/util/List;)V", sensorList),
        M("nativeGetRuntimeSensors", "(JILjava/util/List;)V", sensorRuntimeList),
        M("nativeIsDataInjectionEnabled", "(J)Z", sensorFalse),
        M("nativeIsReplayDataInjectionEnabled", "(J)Z", sensorFalse),
        M("nativeIsHalBypassReplayDataInjectionEnabled", "(J)Z", sensorFalse),
        M("nativeRegisterClientListener", "(JLandroid/os/IBinder;)V", sensorRegisterClient),
        M("nativeCreateDirectChannel", "(JIJIILandroid/hardware/HardwareBuffer;)I",
          sensorCreateDirectChannel),
        M("nativeDestroyDirectChannel", "(JI)V", sensorDestroyDirectChannel),
        M("nativeConfigDirectChannel", "(JIII)I", sensorConfigDirectChannel),
        M("nativeSetOperationParameter", "(JII[F[I)I", sensorSetOperationParameter),
};

const JNINativeMethod gAudioSystem[] = {
        M("native_getMaxChannelCount", "()I", audioMaxChannelCount),
        M("native_getMaxSampleRate", "()I", audioMaxSampleRate),
        M("native_getMinSampleRate", "()I", audioMinSampleRate),
        M("getPrimaryOutputSamplingRate", "()I", audioNoOutput),
        M("getPrimaryOutputFrameCount", "()I", audioNoOutput),
        M("getOutputLatency", "(I)I", audioNoOutput_i),
};

#undef M

struct Table {
    const char* cls;
    const JNINativeMethod* methods;
    int count;
};

#define T(cls, arr) {cls, arr, static_cast<int>(sizeof(arr) / sizeof(arr[0]))}
const Table gTables[] = {
        T("com/android/internal/os/DebugStore", gDebugStore),
        T("android/os/PerformanceHintManager", gHint),
        T("android/os/incremental/IncrementalManager", gIncremental),
        T("com/android/internal/security/VerityUtils", gVerity),
        T("com/android/internal/protolog/ProtoLogNative", gProtoLog),
        T("android/hardware/display/DisplayManagerGlobal", gDisplayManagerGlobal),
        T("android/hardware/SystemSensorManager", gSensors),
        T("android/media/AudioSystem", gAudioSystem),
};
#undef T

}  // namespace

int register_andruna_features_unavailable(JNIEnv* env) {
    for (const Table& t : gTables) {
        if (int r = andrunaRegisterNatives(env, t.cls, t.methods, t.count); r < 0) {
            return r;
        }
    }
    return 0;
}
