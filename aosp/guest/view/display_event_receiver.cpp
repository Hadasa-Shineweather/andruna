// Andruna: the natives of android.view.DisplayEventReceiver (ADR 0087).
//
// On Android, android_view_DisplayEventReceiver.cpp builds on libgui's
// DisplayEventDispatcher, which connects to SurfaceFlinger through
// ISurfaceComposer.createDisplayEventConnection and reads its BitTube. In
// Andruna the vsync comes from the compositor in sysd: the host function
// __andruna_display_events_open (crates/andruna-app/src/display.rs) asks the
// compositor for a connection on the task window's channel and returns a
// sequenced-packet socket. On it the compositor writes libgui's
// DisplayEventReceiver::Event records (vsync with frame timelines, mode
// changes), and the receiver writes its requests (Andruna's 8-byte records;
// the framework's receivers only ask for the next vsync), which
// SurfaceFlinger takes through Binder.
//
// The Java side is unchanged: the same native methods, the same callbacks
// (dispatchVsync with the VsyncEventData fields set first, as AOSP does,
// dispatchModeChangedWithFrameRateOverrides when the receiver registered
// for mode changes), the same dispatch on the receiver's Looper. A process
// without a window channel has no display to pace to: nativeInit throws the
// RuntimeException Android throws when the event connection cannot be made.

#define LOG_TAG "DisplayEventReceiver"

#include <errno.h>
#include <inttypes.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

#include <android_runtime/AndroidRuntime.h>
#include <nativehelper/JNIHelp.h>
#include <nativehelper/ScopedLocalRef.h>
#include <utils/Log.h>
#include <utils/Looper.h>
#include <utils/RefBase.h>

#include "android_os_MessageQueue.h"
#include "core_jni_helpers.h"

// The host function (andruna-app); weak so that the library also loads in
// a host that does not provide it (every receiver then fails to connect).
extern "C" int __andruna_display_events_open(uint32_t flags) __attribute__((weak));

namespace android {

namespace {

// libgui's DisplayEventReceiver::Event (gui/DisplayEventReceiver.h), the
// part Andruna writes: the header and the VSync and ModeChange members.
constexpr uint32_t fourcc(char a, char b, char c, char d) {
    return static_cast<uint32_t>(a) << 24 | static_cast<uint32_t>(b) << 16 |
            static_cast<uint32_t>(c) << 8 | static_cast<uint32_t>(d);
}
constexpr uint32_t kTypeVsync = fourcc('v', 's', 'y', 'n');
constexpr uint32_t kTypeHotplug = fourcc('p', 'l', 'u', 'g');
constexpr uint32_t kTypeModeChange = fourcc('m', 'o', 'f', 'r');
constexpr uint32_t kRequestNext = fourcc('n', 'e', 'x', 't');
constexpr int kFrameTimelinesCapacity = 7;
// ISurfaceComposer.EventRegistration.modeChanged.
constexpr int32_t kRegistrationModeChanged = 1 << 0;

struct FrameTimeline {
    int64_t vsyncId;
    int64_t deadlineTimestamp;
    int64_t expectedPresentationTime;
};

struct VsyncData {
    int64_t frameInterval;
    uint32_t preferredFrameTimelineIndex;
    uint32_t frameTimelinesLength;
    uint32_t numberQueuedBuffers;
    uint32_t pad;
    FrameTimeline frameTimelines[kFrameTimelinesCapacity];
};

struct Event {
    struct Header {
        uint32_t type;
        uint64_t displayId __attribute__((aligned(8)));
        int64_t timestamp __attribute__((aligned(8)));
    } header;
    union {
        struct {
            uint32_t count;
            VsyncData vsyncData __attribute__((aligned(8)));
        } vsync;
        struct {
            int32_t modeId;
            int64_t vsyncPeriod __attribute__((aligned(8)));
            int64_t appVsyncOffset __attribute__((aligned(8)));
            int64_t presentationDeadline __attribute__((aligned(8)));
        } modeChange;
        struct {
            bool connected;
            int32_t connectionError __attribute__((aligned(4)));
        } hotplug;
    };
};
static_assert(sizeof(Event) == 224, "libgui's DisplayEventReceiver::Event");
static_assert(offsetof(Event, vsync.vsyncData) == 32, "libgui's layout");
static_assert(offsetof(Event, vsync.vsyncData.frameTimelines) == 56, "libgui's layout");
static_assert(offsetof(Event, modeChange.vsyncPeriod) == 32, "libgui's layout");

struct Request {
    uint32_t type;
    uint32_t count;
};
static_assert(sizeof(Request) == 8, "andruna-compositor display_event::Request");

int64_t nowNanos() {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return static_cast<int64_t>(t.tv_sec) * 1000000000LL + t.tv_nsec;
}

struct {
    jclass clazz;
    jmethodID dispatchVsync;
    jmethodID dispatchHotplug;
    jmethodID dispatchModeChangedWithFrameRateOverrides;
    struct {
        jclass clazz;
        jmethodID init;
    } frameRateOverride;
    struct {
        jclass clazz;
        jmethodID init;
        jfieldID vsyncId;
        jfieldID expectedPresentationTime;
        jfieldID deadline;
    } frameTimeline;
    struct {
        jclass clazz;
        jmethodID init;
        jfieldID frameInterval;
        jfieldID preferredFrameTimelineIndex;
        jfieldID frameTimelinesLength;
        jfieldID frameTimelines;
        jfieldID numberQueuedBuffers;
    } vsyncEventData;
} gInfo;

class NativeDisplayEventReceiver : public LooperCallback {
public:
    NativeDisplayEventReceiver(JNIEnv* env, jobject receiverWeak, jobject vsyncEventDataWeak,
                               const sp<MessageQueue>& messageQueue, jint eventRegistration)
          : mReceiverWeakGlobal(env->NewGlobalRef(receiverWeak)),
            mVsyncEventDataWeakGlobal(env->NewGlobalRef(vsyncEventDataWeak)),
            mMessageQueue(messageQueue),
            mLooper(messageQueue->getLooper()),
            mEventRegistration(eventRegistration) {}

    // 0 or a negative errno.
    int initialize() {
        if (__andruna_display_events_open == nullptr) {
            return -ENOSYS;
        }
        int fd = __andruna_display_events_open(static_cast<uint32_t>(mEventRegistration));
        if (fd < 0) {
            return fd;
        }
        mFd = fd;
        // As DisplayEventDispatcher::initialize: a negative result fails.
        if (mLooper->addFd(mFd, 0, Looper::EVENT_INPUT, sp<LooperCallback>::fromExisting(this),
                           nullptr) < 0) {
            close(mFd);
            mFd = -1;
            return -EINVAL;
        }
        return 0;
    }

    void dispose() {
        if (mFd >= 0) {
            mLooper->removeFd(mFd);
            close(mFd);
            mFd = -1;
        }
    }

    // DisplayEventDispatcher::scheduleVsync: drop vsyncs that arrived while
    // nobody waited, then ask for the next one, once.
    int scheduleVsync() {
        if (mFd < 0) {
            return -ENODEV;
        }
        if (mWaitingForVsync) {
            return 0;
        }
        int64_t ts;
        uint64_t displayId;
        uint32_t count;
        VsyncData data;
        if (processPendingEvents(&ts, &displayId, &count, &data)) {
            ALOGV("receiver %p ~ dropped a stale vsync", this);
        }
        Request r = {kRequestNext, 0};
        ssize_t n;
        do {
            n = send(mFd, &r, sizeof(r), MSG_NOSIGNAL);
        } while (n < 0 && errno == EINTR);
        if (n != static_cast<ssize_t>(sizeof(r))) {
            ALOGW("Failed to request the next vsync: %s", strerror(errno));
            return n < 0 ? -errno : -EIO;
        }
        mWaitingForVsync = true;
        return 0;
    }

    // The latest vsync's data moved to the frame now due (Choreographer asks
    // for it when its frame callback ran late).
    bool latestVsyncEventData(VsyncData* out) const {
        if (!mHaveVsync) {
            return false;
        }
        *out = mLastVsync;
        int64_t interval = mLastVsync.frameInterval;
        if (interval <= 0) {
            return true;
        }
        int64_t now = nowNanos();
        int64_t first = mLastVsync.frameTimelines[0].deadlineTimestamp;
        if (now < first) {
            return true;
        }
        int64_t periods = (now - first) / interval + 1;
        for (uint32_t i = 0; i < out->frameTimelinesLength && i < kFrameTimelinesCapacity; i++) {
            out->frameTimelines[i].vsyncId += periods;
            out->frameTimelines[i].deadlineTimestamp += periods * interval;
            out->frameTimelines[i].expectedPresentationTime += periods * interval;
        }
        return true;
    }

protected:
    ~NativeDisplayEventReceiver() override {
        dispose();
        JNIEnv* env = AndroidRuntime::getJNIEnv();
        if (env != nullptr) {
            env->DeleteGlobalRef(mReceiverWeakGlobal);
            env->DeleteGlobalRef(mVsyncEventDataWeakGlobal);
        }
    }

private:
    jobject mReceiverWeakGlobal;
    jobject mVsyncEventDataWeakGlobal;
    sp<MessageQueue> mMessageQueue;
    sp<Looper> mLooper;
    int32_t mEventRegistration;
    int mFd = -1;
    bool mWaitingForVsync = false;
    bool mHaveVsync = false;
    VsyncData mLastVsync = {};

    int handleEvent(int /* fd */, int events, void* /* data */) override {
        if (events & (Looper::EVENT_ERROR | Looper::EVENT_HANGUP)) {
            ALOGE("Display event receiver pipe was closed or an error occurred.  "
                  "events=0x%x",
                  events);
            return 0; // remove the callback
        }
        if (!(events & Looper::EVENT_INPUT)) {
            ALOGW("Received spurious callback for unhandled poll event.  events=0x%x", events);
            return 1;
        }
        int64_t ts;
        uint64_t displayId;
        uint32_t count;
        VsyncData data;
        if (processPendingEvents(&ts, &displayId, &count, &data)) {
            mWaitingForVsync = false;
            dispatchVsync(ts, displayId, count, data);
        }
        return 1;
    }

    // Reads every queued record; true with the last vsync's values when
    // there was one. Mode changes are dispatched as they come.
    bool processPendingEvents(int64_t* ts, uint64_t* displayId, uint32_t* count,
                              VsyncData* data) {
        bool gotVsync = false;
        Event e;
        for (;;) {
            ssize_t n = recv(mFd, &e, sizeof(e), MSG_DONTWAIT);
            if (n < 0 && errno == EINTR) {
                continue;
            }
            if (n != static_cast<ssize_t>(sizeof(e))) {
                break; // EAGAIN: nothing more; a short record is not ours
            }
            switch (e.header.type) {
                case kTypeVsync:
                    gotVsync = true;
                    *ts = e.header.timestamp;
                    *displayId = e.header.displayId;
                    *count = e.vsync.count;
                    *data = e.vsync.vsyncData;
                    if (data->frameTimelinesLength > kFrameTimelinesCapacity) {
                        data->frameTimelinesLength = kFrameTimelinesCapacity;
                    }
                    mLastVsync = *data;
                    mHaveVsync = true;
                    break;
                case kTypeModeChange:
                    if (mEventRegistration & kRegistrationModeChanged) {
                        dispatchModeChanged(e);
                    }
                    break;
                case kTypeHotplug:
                    dispatchHotplug(e);
                    break;
                default:
                    break;
            }
        }
        return gotVsync;
    }

    void dispatchVsync(int64_t timestamp, uint64_t displayId, uint32_t count,
                       const VsyncData& v) {
        JNIEnv* env = AndroidRuntime::getJNIEnv();
        ScopedLocalRef<jobject> receiverObj(env, GetReferent(env, mReceiverWeakGlobal));
        ScopedLocalRef<jobject> dataObj(env, GetReferent(env, mVsyncEventDataWeakGlobal));
        if (receiverObj.get() && dataObj.get()) {
            env->SetIntField(dataObj.get(), gInfo.vsyncEventData.preferredFrameTimelineIndex,
                             v.preferredFrameTimelineIndex);
            env->SetIntField(dataObj.get(), gInfo.vsyncEventData.frameTimelinesLength,
                             v.frameTimelinesLength);
            env->SetLongField(dataObj.get(), gInfo.vsyncEventData.frameInterval, v.frameInterval);
            env->SetIntField(dataObj.get(), gInfo.vsyncEventData.numberQueuedBuffers,
                             v.numberQueuedBuffers);
            ScopedLocalRef<jobjectArray> timelines(
                    env,
                    reinterpret_cast<jobjectArray>(
                            env->GetObjectField(dataObj.get(),
                                                gInfo.vsyncEventData.frameTimelines)));
            for (uint32_t i = 0; i < v.frameTimelinesLength; i++) {
                ScopedLocalRef<jobject> t(env, env->GetObjectArrayElement(timelines.get(), i));
                env->SetLongField(t.get(), gInfo.frameTimeline.vsyncId, v.frameTimelines[i].vsyncId);
                env->SetLongField(t.get(), gInfo.frameTimeline.expectedPresentationTime,
                                  v.frameTimelines[i].expectedPresentationTime);
                env->SetLongField(t.get(), gInfo.frameTimeline.deadline,
                                  v.frameTimelines[i].deadlineTimestamp);
            }
            env->CallVoidMethod(receiverObj.get(), gInfo.dispatchVsync, timestamp,
                                static_cast<jlong>(displayId), static_cast<jint>(count));
        }
        mMessageQueue->raiseAndClearException(env, "dispatchVsync");
    }

    void dispatchModeChanged(const Event& e) {
        JNIEnv* env = AndroidRuntime::getJNIEnv();
        ScopedLocalRef<jobject> receiverObj(env, GetReferent(env, mReceiverWeakGlobal));
        if (receiverObj.get()) {
            // No frame rate overrides; the one refresh rate of the mode.
            ScopedLocalRef<jobjectArray> overrides(
                    env, env->NewObjectArray(0, gInfo.frameRateOverride.clazz, nullptr));
            ScopedLocalRef<jfloatArray> rates(env, env->NewFloatArray(1));
            if (overrides.get() && rates.get()) {
                jfloat hz = e.modeChange.vsyncPeriod > 0
                        ? 1e9f / static_cast<float>(e.modeChange.vsyncPeriod)
                        : 0.f;
                env->SetFloatArrayRegion(rates.get(), 0, 1, &hz);
                env->CallVoidMethod(receiverObj.get(),
                                    gInfo.dispatchModeChangedWithFrameRateOverrides,
                                    static_cast<jlong>(e.header.timestamp),
                                    static_cast<jlong>(e.header.displayId),
                                    static_cast<jint>(e.modeChange.modeId),
                                    static_cast<jlong>(e.modeChange.vsyncPeriod),
                                    static_cast<jlong>(e.modeChange.appVsyncOffset),
                                    static_cast<jlong>(e.modeChange.presentationDeadline),
                                    overrides.get(), rates.get());
            }
        }
        mMessageQueue->raiseAndClearException(env, "dispatchModeChangedWithFrameRateOverrides");
    }

    void dispatchHotplug(const Event& e) {
        JNIEnv* env = AndroidRuntime::getJNIEnv();
        ScopedLocalRef<jobject> receiverObj(env, GetReferent(env, mReceiverWeakGlobal));
        if (receiverObj.get()) {
            env->CallVoidMethod(receiverObj.get(), gInfo.dispatchHotplug,
                                static_cast<jlong>(e.header.timestamp),
                                static_cast<jlong>(e.header.displayId),
                                static_cast<jboolean>(e.hotplug.connected));
        }
        mMessageQueue->raiseAndClearException(env, "dispatchHotplug");
    }
};

jobject createJavaVsyncEventData(JNIEnv* env, const VsyncData& v) {
    ScopedLocalRef<jobjectArray> timelines(
            env, env->NewObjectArray(v.frameTimelinesLength, gInfo.frameTimeline.clazz, nullptr));
    if (!timelines.get() || env->ExceptionCheck()) {
        env->ExceptionClear();
        return nullptr;
    }
    for (uint32_t i = 0; i < v.frameTimelinesLength; i++) {
        ScopedLocalRef<jobject> t(env,
                                  env->NewObject(gInfo.frameTimeline.clazz,
                                                 gInfo.frameTimeline.init,
                                                 v.frameTimelines[i].vsyncId,
                                                 v.frameTimelines[i].expectedPresentationTime,
                                                 v.frameTimelines[i].deadlineTimestamp));
        if (!t.get() || env->ExceptionCheck()) {
            env->ExceptionClear();
            return nullptr;
        }
        env->SetObjectArrayElement(timelines.get(), i, t.get());
    }
    return env->NewObject(gInfo.vsyncEventData.clazz, gInfo.vsyncEventData.init, timelines.get(),
                          static_cast<jint>(v.preferredFrameTimelineIndex),
                          static_cast<jint>(v.frameTimelinesLength),
                          static_cast<jlong>(v.frameInterval),
                          static_cast<jint>(v.numberQueuedBuffers));
}

jlong nativeInit(JNIEnv* env, jclass, jobject receiverWeak, jobject vsyncEventDataWeak,
                 jobject messageQueueObj, jint eventRegistration, jlong /* layerHandle */) {
    sp<MessageQueue> messageQueue = android_os_MessageQueue_getMessageQueue(env, messageQueueObj);
    if (messageQueue == nullptr) {
        jniThrowRuntimeException(env, "MessageQueue is not initialized.");
        return 0;
    }
    auto receiver = sp<NativeDisplayEventReceiver>::make(env, receiverWeak, vsyncEventDataWeak,
                                                         messageQueue, eventRegistration);
    int status = receiver->initialize();
    if (status) {
        char message[96];
        snprintf(message, sizeof(message),
                 "Failed to initialize display event receiver.  status=%d", status);
        jniThrowRuntimeException(env, message);
        return 0;
    }
    receiver->incStrong(gInfo.clazz); // a reference held by the Java object
    return reinterpret_cast<jlong>(receiver.get());
}

void release(NativeDisplayEventReceiver* receiver) {
    receiver->dispose();
    receiver->decStrong(gInfo.clazz);
}

jlong nativeGetDisplayEventReceiverFinalizer(JNIEnv*, jclass) {
    return static_cast<jlong>(reinterpret_cast<uintptr_t>(&release));
}

void nativeScheduleVsync(JNIEnv* env, jclass, jlong receiverPtr) {
    auto* receiver = reinterpret_cast<NativeDisplayEventReceiver*>(receiverPtr);
    int status = receiver->scheduleVsync();
    if (status) {
        char message[96];
        snprintf(message, sizeof(message),
                 "Failed to schedule next vertical sync pulse.  status=%d", status);
        jniThrowRuntimeException(env, message);
    }
}

jobject nativeGetLatestVsyncEventData(JNIEnv* env, jclass, jlong receiverPtr) {
    auto* receiver = reinterpret_cast<NativeDisplayEventReceiver*>(receiverPtr);
    VsyncData v;
    if (!receiver->latestVsyncEventData(&v)) {
        ALOGW("Failed to get latest vsync event data from surface flinger");
        return nullptr;
    }
    return createJavaVsyncEventData(env, v);
}

const JNINativeMethod gMethods[] = {
        {"nativeInit",
         "(Ljava/lang/ref/WeakReference;Ljava/lang/ref/WeakReference;Landroid/os/"
         "MessageQueue;IJ)J",
         (void*)nativeInit},
        {"nativeGetDisplayEventReceiverFinalizer", "()J",
         (void*)nativeGetDisplayEventReceiverFinalizer},
        // @FastNative
        {"nativeScheduleVsync", "(J)V", (void*)nativeScheduleVsync},
        {"nativeGetLatestVsyncEventData", "(J)Landroid/view/DisplayEventReceiver$VsyncEventData;",
         (void*)nativeGetLatestVsyncEventData},
};

} // namespace

int register_android_view_DisplayEventReceiver(JNIEnv* env) {
    int res = RegisterMethodsOrDie(env, "android/view/DisplayEventReceiver", gMethods,
                                   NELEM(gMethods));
    jclass clazz = FindClassOrDie(env, "android/view/DisplayEventReceiver");
    gInfo.clazz = MakeGlobalRefOrDie(env, clazz);
    gInfo.dispatchVsync = GetMethodIDOrDie(env, gInfo.clazz, "dispatchVsync", "(JJI)V");
    gInfo.dispatchHotplug = GetMethodIDOrDie(env, gInfo.clazz, "dispatchHotplug", "(JJZ)V");
    gInfo.dispatchModeChangedWithFrameRateOverrides =
            GetMethodIDOrDie(env, gInfo.clazz, "dispatchModeChangedWithFrameRateOverrides",
                             "(JJIJJJ[Landroid/view/DisplayEventReceiver$FrameRateOverride;[F)V");

    jclass fro = FindClassOrDie(env, "android/view/DisplayEventReceiver$FrameRateOverride");
    gInfo.frameRateOverride.clazz = MakeGlobalRefOrDie(env, fro);
    gInfo.frameRateOverride.init =
            GetMethodIDOrDie(env, gInfo.frameRateOverride.clazz, "<init>", "(IF)V");

    jclass ft = FindClassOrDie(env, "android/view/DisplayEventReceiver$VsyncEventData$FrameTimeline");
    gInfo.frameTimeline.clazz = MakeGlobalRefOrDie(env, ft);
    gInfo.frameTimeline.init = GetMethodIDOrDie(env, gInfo.frameTimeline.clazz, "<init>", "(JJJ)V");
    gInfo.frameTimeline.vsyncId = GetFieldIDOrDie(env, gInfo.frameTimeline.clazz, "vsyncId", "J");
    gInfo.frameTimeline.expectedPresentationTime =
            GetFieldIDOrDie(env, gInfo.frameTimeline.clazz, "expectedPresentationTime", "J");
    gInfo.frameTimeline.deadline = GetFieldIDOrDie(env, gInfo.frameTimeline.clazz, "deadline", "J");

    jclass ved = FindClassOrDie(env, "android/view/DisplayEventReceiver$VsyncEventData");
    gInfo.vsyncEventData.clazz = MakeGlobalRefOrDie(env, ved);
    gInfo.vsyncEventData.init =
            GetMethodIDOrDie(env, gInfo.vsyncEventData.clazz, "<init>",
                             "([Landroid/view/DisplayEventReceiver$VsyncEventData$FrameTimeline;"
                             "IIJI)V");
    gInfo.vsyncEventData.preferredFrameTimelineIndex =
            GetFieldIDOrDie(env, gInfo.vsyncEventData.clazz, "preferredFrameTimelineIndex", "I");
    gInfo.vsyncEventData.frameTimelinesLength =
            GetFieldIDOrDie(env, gInfo.vsyncEventData.clazz, "frameTimelinesLength", "I");
    gInfo.vsyncEventData.frameInterval =
            GetFieldIDOrDie(env, gInfo.vsyncEventData.clazz, "frameInterval", "J");
    gInfo.vsyncEventData.frameTimelines =
            GetFieldIDOrDie(env, gInfo.vsyncEventData.clazz, "frameTimelines",
                            "[Landroid/view/DisplayEventReceiver$VsyncEventData$FrameTimeline;");
    gInfo.vsyncEventData.numberQueuedBuffers =
            GetFieldIDOrDie(env, gInfo.vsyncEventData.clazz, "numberQueuedBuffers", "I");
    return res;
}

} // namespace android
