// Andruna: android.hardware.SystemSensorManager's natives and its
// BaseEventQueue's (ADR 0167), on the sensor service client
// (sensor_client.cpp) instead of libsensor: the same sensor list, the same
// event queue per listener on the app's Looper, and the same dispatch to
// dispatchSensorEvent and dispatchFlushCompleteEvent as
// frameworks/base/core/jni/android_hardware_SensorManager.cpp.
//
// Not offered, as on a device without them: dynamic and runtime (virtual
// device) sensors, direct channels, operation parameters and data
// injection.

#include <errno.h>
#include <stdint.h>

#include <android/looper.h>
#include <android/sensor.h>
#include <jni.h>
#include <nativehelper/JNIHelp.h>
#include <nativehelper/ScopedLocalRef.h>
#include <nativehelper/ScopedUtfChars.h>
#include <android_runtime/AndroidRuntime.h>
#include <utils/Looper.h>

#include "android_os_MessageQueue.h"
#include "andruna_jni.h"
#include "andruna_sensors.h"
#include "core_jni_helpers.h"

namespace {

namespace sensors = andruna::sensors;
using android::Looper;
using android::LooperCallback;
using android::MessageQueue;
using android::sp;

// The data type of a flush-complete event (SENSOR_TYPE_META_DATA in
// hardware/sensors.h); the NDK header does not export it.
constexpr int32_t kTypeMetaData = 0;

struct {
    jfieldID name, vendor, version, handle, range, resolution, power, minDelay,
            fifoReserved, fifoMax, stringType, permission, maxDelay, flags;
    jmethodID setType;
} gSensor;

struct {
    jmethodID dispatchSensorEvent;
    jmethodID dispatchFlushCompleteEvent;
} gQueue;

// What nativeCreate returns: the package the list is for.
struct Manager {
    int unused;
};
Manager gManager;

void classInit(JNIEnv* env, jclass) {
    jclass c = android::FindClassOrDie(env, "android/hardware/Sensor");
    gSensor.name = android::GetFieldIDOrDie(env, c, "mName", "Ljava/lang/String;");
    gSensor.vendor = android::GetFieldIDOrDie(env, c, "mVendor", "Ljava/lang/String;");
    gSensor.version = android::GetFieldIDOrDie(env, c, "mVersion", "I");
    gSensor.handle = android::GetFieldIDOrDie(env, c, "mHandle", "I");
    gSensor.range = android::GetFieldIDOrDie(env, c, "mMaxRange", "F");
    gSensor.resolution = android::GetFieldIDOrDie(env, c, "mResolution", "F");
    gSensor.power = android::GetFieldIDOrDie(env, c, "mPower", "F");
    gSensor.minDelay = android::GetFieldIDOrDie(env, c, "mMinDelay", "I");
    gSensor.fifoReserved = android::GetFieldIDOrDie(env, c, "mFifoReservedEventCount", "I");
    gSensor.fifoMax = android::GetFieldIDOrDie(env, c, "mFifoMaxEventCount", "I");
    gSensor.stringType = android::GetFieldIDOrDie(env, c, "mStringType", "Ljava/lang/String;");
    gSensor.permission =
            android::GetFieldIDOrDie(env, c, "mRequiredPermission", "Ljava/lang/String;");
    gSensor.maxDelay = android::GetFieldIDOrDie(env, c, "mMaxDelay", "I");
    gSensor.flags = android::GetFieldIDOrDie(env, c, "mFlags", "I");
    gSensor.setType = android::GetMethodIDOrDie(env, c, "setType", "(I)Z");
}

jlong create(JNIEnv* env, jclass, jstring opPackage) {
    ScopedUtfChars pkg(env, opPackage);
    sensors::list(pkg.c_str());
    return static_cast<jlong>(reinterpret_cast<uintptr_t>(&gManager));
}

jboolean sensorAtIndex(JNIEnv* env, jclass, jlong, jobject sensor, jint index) {
    const auto& list = sensors::list(nullptr);
    if (index < 0 || static_cast<size_t>(index) >= list.size()) return JNI_FALSE;
    const sensors::Sensor& s = list[static_cast<size_t>(index)];
    ScopedLocalRef<jstring> name(env, env->NewStringUTF(s.name.c_str()));
    ScopedLocalRef<jstring> vendor(env, env->NewStringUTF(s.vendor.c_str()));
    ScopedLocalRef<jstring> permission(env, env->NewStringUTF(s.requiredPermission.c_str()));
    env->SetObjectField(sensor, gSensor.name, name.get());
    env->SetObjectField(sensor, gSensor.vendor, vendor.get());
    env->SetIntField(sensor, gSensor.version, s.version);
    env->SetIntField(sensor, gSensor.handle, s.handle);
    env->SetFloatField(sensor, gSensor.range, s.maxValue);
    env->SetFloatField(sensor, gSensor.resolution, s.resolution);
    env->SetFloatField(sensor, gSensor.power, s.power);
    env->SetIntField(sensor, gSensor.minDelay, s.minDelay);
    env->SetIntField(sensor, gSensor.fifoReserved, s.fifoReservedEventCount);
    env->SetIntField(sensor, gSensor.fifoMax, s.fifoMaxEventCount);
    env->SetObjectField(sensor, gSensor.permission, permission.get());
    env->SetIntField(sensor, gSensor.maxDelay, s.maxDelay);
    env->SetIntField(sensor, gSensor.flags, static_cast<jint>(s.flags));
    if (env->CallBooleanMethod(sensor, gSensor.setType, s.type) == JNI_FALSE) {
        ScopedLocalRef<jstring> t(env, env->NewStringUTF(s.stringType.c_str()));
        env->SetObjectField(sensor, gSensor.stringType, t.get());
    }
    return JNI_TRUE;
}

void noSensors(JNIEnv*, jclass, jlong, jobject) {}
void noRuntimeSensors(JNIEnv*, jclass, jlong, jint, jobject) {}
jboolean noInjection(JNIEnv*, jclass, jlong) {
    return JNI_FALSE;
}
void registerClientListener(JNIEnv*, jclass, jlong, jobject) {}
jint createDirectChannel(JNIEnv*, jclass, jlong, jint, jlong, jint, jint, jobject) {
    return -ENODEV;
}
void destroyDirectChannel(JNIEnv*, jclass, jlong, jint) {}
jint configDirectChannel(JNIEnv*, jclass, jlong, jint, jint, jint) {
    return -ENODEV;
}
jint setOperationParameter(JNIEnv*, jclass, jlong, jint, jint, jfloatArray, jintArray) {
    return -ENODEV;
}

// One BaseEventQueue: its connection, read on the queue's Looper.
class Receiver : public LooperCallback {
  public:
    Receiver(JNIEnv* env, sensors::Queue* q, const sp<MessageQueue>& mq, jobject weak)
        : mQueue(q), mMessageQueue(mq) {
        mWeak = env->NewGlobalRef(weak);
        mFloats = static_cast<jfloatArray>(env->NewGlobalRef(env->NewFloatArray(16)));
    }

    void start() {
        mMessageQueue->getLooper()->addFd(sensors::queueFd(mQueue), 0, Looper::EVENT_INPUT,
                                          sp<LooperCallback>::fromExisting(this), nullptr);
    }

    void destroy(JNIEnv* env) {
        mMessageQueue->getLooper()->removeFd(sensors::queueFd(mQueue));
        sensors::destroyQueue(mQueue);
        mQueue = nullptr;
        env->DeleteGlobalRef(mWeak);
        env->DeleteGlobalRef(mFloats);
    }

    sensors::Queue* queue() const { return mQueue; }

  private:
    int handleEvent(int, int events, void*) override {
        if (mQueue == nullptr) return 0;
        if ((events & (Looper::EVENT_ERROR | Looper::EVENT_HANGUP)) != 0 &&
            !sensors::hasEvents(mQueue)) {
            // sysd ended the channel.
            return 0;
        }
        JNIEnv* env = android::AndroidRuntime::getJNIEnv();
        ScopedLocalRef<jobject> obj(env, android::GetReferent(env, mWeak));
        ssize_t n;
        while ((n = sensors::read(mQueue, mBuffer, kCount)) > 0) {
            for (ssize_t i = 0; i < n; i++) {
                const ASensorEvent& e = mBuffer[i];
                if (obj.get() == nullptr) continue;
                if (e.type == kTypeMetaData) {
                    env->CallVoidMethod(obj.get(), gQueue.dispatchFlushCompleteEvent,
                                        e.meta_data.sensor);
                } else {
                    jint status = ASENSOR_STATUS_ACCURACY_HIGH;
                    if (e.type == ASENSOR_TYPE_STEP_COUNTER) {
                        float v = static_cast<float>(e.u64.step_counter);
                        env->SetFloatArrayRegion(mFloats, 0, 1, &v);
                    } else {
                        env->SetFloatArrayRegion(mFloats, 0, 16, e.data);
                    }
                    switch (e.type) {
                        case ASENSOR_TYPE_ACCELEROMETER:
                        case ASENSOR_TYPE_MAGNETIC_FIELD:
                        case ASENSOR_TYPE_GYROSCOPE:
                            status = e.vector.status;
                            break;
                        default:
                            break;
                    }
                    env->CallVoidMethod(obj.get(), gQueue.dispatchSensorEvent, e.sensor,
                                        mFloats, status, e.timestamp);
                }
                if (env->ExceptionCheck()) {
                    mMessageQueue->raiseAndClearException(env, "handleReceiveCallback");
                    return 1;
                }
            }
        }
        return 1;
    }

    static constexpr size_t kCount = 16;
    sensors::Queue* mQueue;
    sp<MessageQueue> mMessageQueue;
    jobject mWeak = nullptr;
    jfloatArray mFloats = nullptr;
    ASensorEvent mBuffer[kCount];
};

jlong initQueue(JNIEnv* env, jclass, jlong, jobject weak, jobject msgQueue, jstring packageName,
                jint, jstring, jstring) {
    ScopedUtfChars pkg(env, packageName);
    sensors::Queue* q = sensors::createQueue(pkg.c_str());
    if (q == nullptr) {
        jniThrowRuntimeException(env, "Cannot construct native SensorEventQueue.");
        return 0;
    }
    sp<MessageQueue> mq = android::android_os_MessageQueue_getMessageQueue(env, msgQueue);
    if (mq == nullptr) {
        sensors::destroyQueue(q);
        jniThrowRuntimeException(env, "MessageQueue is not initialized.");
        return 0;
    }
    sp<Receiver> r = sp<Receiver>::make(env, q, mq, weak);
    r->start();
    r->incStrong(reinterpret_cast<void*>(initQueue));
    return static_cast<jlong>(reinterpret_cast<uintptr_t>(r.get()));
}

Receiver* receiver(jlong q) {
    return reinterpret_cast<Receiver*>(static_cast<uintptr_t>(q));
}

jint enableSensor(JNIEnv*, jclass, jlong q, jint handle, jint rateUs, jint latencyUs) {
    return sensors::enable(receiver(q)->queue(), handle, rateUs, latencyUs);
}

jint disableSensor(JNIEnv*, jclass, jlong q, jint handle) {
    return sensors::disable(receiver(q)->queue(), handle);
}

void destroyQueue(JNIEnv* env, jclass, jlong q) {
    Receiver* r = receiver(q);
    r->destroy(env);
    r->decStrong(reinterpret_cast<void*>(initQueue));
}

jint flushSensor(JNIEnv*, jclass, jlong q) {
    return sensors::flush(receiver(q)->queue());
}

jint injectSensorData(JNIEnv*, jclass, jlong, jint, jfloatArray, jint, jlong) {
    // INVALID_OPERATION: data injection is not offered.
    return -ENOSYS;
}

#define M(name, sig, fn) {name, sig, reinterpret_cast<void*>(fn)}

const JNINativeMethod gManagerMethods[] = {
        M("nativeClassInit", "()V", classInit),
        M("nativeCreate", "(Ljava/lang/String;)J", create),
        M("nativeGetSensorAtIndex", "(JLandroid/hardware/Sensor;I)Z", sensorAtIndex),
        M("nativeGetDefaultDeviceSensorAtIndex", "(JLandroid/hardware/Sensor;I)Z",
          sensorAtIndex),
        M("nativeGetDynamicSensors", "(JLjava/util/List;)V", noSensors),
        M("nativeGetRuntimeSensors", "(JILjava/util/List;)V", noRuntimeSensors),
        M("nativeIsDataInjectionEnabled", "(J)Z", noInjection),
        M("nativeIsReplayDataInjectionEnabled", "(J)Z", noInjection),
        M("nativeIsHalBypassReplayDataInjectionEnabled", "(J)Z", noInjection),
        M("nativeRegisterClientListener", "(JLandroid/os/IBinder;)V", registerClientListener),
        M("nativeCreateDirectChannel", "(JIJIILandroid/hardware/HardwareBuffer;)I",
          createDirectChannel),
        M("nativeDestroyDirectChannel", "(JI)V", destroyDirectChannel),
        M("nativeConfigDirectChannel", "(JIII)I", configDirectChannel),
        M("nativeSetOperationParameter", "(JII[F[I)I", setOperationParameter),
};

const JNINativeMethod gQueueMethods[] = {
        M("nativeInitBaseEventQueue",
          "(JLjava/lang/ref/WeakReference;Landroid/os/MessageQueue;Ljava/lang/String;I"
          "Ljava/lang/String;Ljava/lang/String;)J",
          initQueue),
        M("nativeEnableSensor", "(JIII)I", enableSensor),
        M("nativeDisableSensor", "(JI)I", disableSensor),
        M("nativeDestroySensorEventQueue", "(J)V", destroyQueue),
        M("nativeFlushSensor", "(J)I", flushSensor),
        M("nativeInjectSensorData", "(JI[FIJ)I", injectSensorData),
};

#undef M

}  // namespace

int register_andruna_sensors(JNIEnv* env) {
    android::RegisterMethodsOrDie(env, "android/hardware/SystemSensorManager", gManagerMethods,
                                  NELEM(gManagerMethods));
    const char* queue = "android/hardware/SystemSensorManager$BaseEventQueue";
    android::RegisterMethodsOrDie(env, queue, gQueueMethods, NELEM(gQueueMethods));
    jclass c = android::FindClassOrDie(env, queue);
    gQueue.dispatchSensorEvent = android::GetMethodIDOrDie(env, c, "dispatchSensorEvent",
                                                           "(I[FIJ)V");
    gQueue.dispatchFlushCompleteEvent =
            android::GetMethodIDOrDie(env, c, "dispatchFlushCompleteEvent", "(I)V");
    return 0;
}
