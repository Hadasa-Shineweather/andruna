// Andruna's natives of android.view.Surface, android.view.SurfaceControl
// (with SurfaceControl.Transaction), android.view.SurfaceSession and
// android.graphics.BLASTBufferQueue (docs/decisions/0085).
//
// On Android these classes talk to SurfaceFlinger: a SurfaceControl is a
// layer, a BLASTBufferQueue queues the window's buffers and sends them to
// SurfaceFlinger in transactions. Andruna has no SurfaceFlinger. sysd's
// compositor owns the task window and hands its process a composition
// surface (ADR 0047, ADR 0055); the window service names it by id in the
// SurfaceControl it returns from relayout (the layer id), and this file
// gives the window's Surface andruna-gles' ANativeWindow for that surface
// (andruna_window_surface in libandruna_window.so), which HWUI renders into
// through EGL as on a device.
//
// - SurfaceControl's native object is a real libgui SurfaceControl, built
//   here without a SurfaceComposerClient (HWUI's renderer takes it as one);
//   it travels in libgui's parcel layout with a null client binder.
// - SurfaceControl.Transaction's native object is a real libgui
//   Transaction; its setters are not applied anywhere (libgui's apply drops
//   a transaction under ANDRUNA, patches/frameworks/native/0003).
// - BLASTBufferQueue's native object is Andruna's (the renderer gets none,
//   patches/frameworks/base/0004); Surface's native object is the
//   ANativeWindow itself, so libandroid's ANativeWindow_fromSurface and
//   HWUI find it.
// - Every other native method of these classes is registered with a default
//   that does nothing and returns 0, false or null (logged once per method),
//   instead of throwing UnsatisfiedLinkError: they set layer properties
//   SurfaceFlinger would apply and display queries the display service
//   answers (docs/decisions/0085 lists them).

#include "andruna_view.h"

#include <binder/Binder.h>
#include <binder/IBinder.h>
#include <binder/Parcel.h>
#include <dlfcn.h>
#include <gui/SurfaceComposerClient.h>
#include <gui/SurfaceControl.h>
#include <jni.h>
#include <log/log.h>
#include <system/window.h>

#include <array>
#include <atomic>
#include <cstring>
#include <iterator>
#include <map>
#include <mutex>
#include <set>
#include <string>
#include <utility>
#include <vector>

#undef LOG_TAG
#define LOG_TAG "AndrunaView"

using android::BBinder;
using android::IBinder;
using android::Parcel;
using android::sp;
using android::SurfaceComposerClient;
using android::SurfaceControl;
using Transaction = android::SurfaceComposerClient::Transaction;

namespace {

// The window service's metadata keys for the compositor surface id
// (org.andruna.server.WindowSession, low and high 32 bits).
constexpr int32_t kMetadataSurfaceLow = 0x414e0001;
constexpr int32_t kMetadataSurfaceHigh = 0x414e0002;
// How long a Surface waits for the compositor to attach its surface.
constexpr int kSurfaceWaitMs = 5000;
// java.lang.reflect.Modifier.NATIVE
constexpr jint kModifierNative = 0x100;

// The reference owner of the strong references held by Java objects.
int gRefOwner;

struct {
    jfieldID nativePtr;  // android.os.Parcel.mNativePtr
    jclass surface;
    jmethodID surfaceCtor;  // Surface(long)
    jclass transaction;
    jmethodID transactionCtor;  // SurfaceControl.Transaction(long)
    jclass illegalArgument;
} gJava;

Parcel* parcelOf(JNIEnv* env, jobject parcel) {
    if (parcel == nullptr) return nullptr;
    return reinterpret_cast<Parcel*>(env->GetLongField(parcel, gJava.nativePtr));
}

// --- compositor surfaces ------------------------------------------------------

using SurfaceFn = ANativeWindow* (*)(uint64_t, int);

SurfaceFn surfaceFn() {
    static SurfaceFn fn = [] {
        void* lib = dlopen("libandruna_window.so", RTLD_NOW);
        if (lib == nullptr) {
            ALOGW("libandruna_window.so: %s; windows have no surfaces", dlerror());
            return SurfaceFn(nullptr);
        }
        auto f = reinterpret_cast<SurfaceFn>(dlsym(lib, "andruna_window_surface"));
        if (f == nullptr) ALOGW("libandruna_window.so has no andruna_window_surface");
        return f;
    }();
    return fn;
}

std::mutex gWindowsLock;
// One window per compositor surface in this process (it holds a reference),
// so every Surface of a surface is the same ANativeWindow and the renderer
// keeps its EGL surface when ViewRootImpl recreates its BLASTBufferQueue.
std::map<uint64_t, ANativeWindow*> gWindows;

// The window of compositor surface `id` with one more reference for the
// caller; null when the surface is not there.
ANativeWindow* acquireWindow(uint64_t id) {
    if (id == 0) return nullptr;
    std::lock_guard<std::mutex> l(gWindowsLock);
    auto it = gWindows.find(id);
    ANativeWindow* w = nullptr;
    if (it != gWindows.end()) {
        w = it->second;
        int valid = 0;
        if (w->query(w, NATIVE_WINDOW_IS_VALID, &valid) == 0 && !valid) {
            // The compositor detached it (the window closed).
            w->common.decRef(&w->common);
            gWindows.erase(it);
            w = nullptr;
        }
    }
    if (w == nullptr) {
        SurfaceFn fn = surfaceFn();
        w = fn != nullptr ? fn(id, kSurfaceWaitMs) : nullptr;
        if (w == nullptr) {
            ALOGW("no compositor surface %llu in this process", (unsigned long long)id);
            return nullptr;
        }
        gWindows[id] = w;
    }
    w->common.incRef(&w->common);
    return w;
}

void releaseWindow(jlong ptr) {
    if (ptr == 0) return;
    auto* w = reinterpret_cast<ANativeWindow*>(ptr);
    w->common.decRef(&w->common);
}

uint64_t surfaceIdOf(const SurfaceControl* sc) {
    if (sc == nullptr) return 0;
    int32_t id = sc->getLayerId();
    return id > 0 ? uint64_t(id) : 0;
}

// The window's buffer queue: which control (and so which compositor
// surface) it is for. Frames go to the compositor through the window's
// swap chain, not through this object.
struct Bbq {
    std::mutex lock;
    std::string name;
    sp<SurfaceControl> sc;
};

uint64_t bbqSurfaceId(jlong ptr) {
    auto* q = reinterpret_cast<Bbq*>(ptr);
    if (q == nullptr) return 0;
    std::lock_guard<std::mutex> l(q->lock);
    return surfaceIdOf(q->sc.get());
}

// What libgui's SurfaceControl keeps private and its parcel carries: the
// size and format each control was made with (every control of the process
// is made here).
struct ControlInfo {
    uint32_t width;
    uint32_t height;
    uint32_t format;
};
std::mutex gControlsLock;
std::map<const SurfaceControl*, ControlInfo> gControls;

void noteControl(const SurfaceControl* sc, ControlInfo info) {
    std::lock_guard<std::mutex> l(gControlsLock);
    gControls[sc] = info;
}

ControlInfo controlInfo(const SurfaceControl* sc) {
    std::lock_guard<std::mutex> l(gControlsLock);
    auto it = gControls.find(sc);
    return it != gControls.end() ? it->second : ControlInfo{0, 0, 0};
}

// --- android.view.Surface -----------------------------------------------------

jlong Surface_createFromSurfaceControl(JNIEnv*, jclass, jlong sc) {
    return reinterpret_cast<jlong>(acquireWindow(surfaceIdOf(reinterpret_cast<SurfaceControl*>(sc))));
}

// The surface's window; `current` (owned by the Java object) when it is
// the same one.
jlong windowFor(jlong current, uint64_t id) {
    ANativeWindow* w = acquireWindow(id);
    if (w != nullptr && reinterpret_cast<jlong>(w) == current) {
        w->common.decRef(&w->common);
        return current;
    }
    return reinterpret_cast<jlong>(w);
}

jlong Surface_getFromSurfaceControl(JNIEnv*, jclass, jlong surface, jlong sc) {
    return windowFor(surface, surfaceIdOf(reinterpret_cast<SurfaceControl*>(sc)));
}

jlong Surface_getFromBlastBufferQueue(JNIEnv*, jclass, jlong surface, jlong bbq) {
    return windowFor(surface, bbqSurfaceId(bbq));
}

void Surface_release(JNIEnv*, jclass, jlong ptr) {
    releaseWindow(ptr);
}

jboolean Surface_isValid(JNIEnv*, jclass, jlong ptr) {
    if (ptr == 0) return JNI_FALSE;
    auto* w = reinterpret_cast<ANativeWindow*>(ptr);
    int valid = 1;
    w->query(w, NATIVE_WINDOW_IS_VALID, &valid);
    return valid ? JNI_TRUE : JNI_FALSE;
}

jint Surface_query(jlong ptr, int what) {
    if (ptr == 0) return 0;
    auto* w = reinterpret_cast<ANativeWindow*>(ptr);
    int v = 0;
    return w->query(w, what, &v) == 0 ? v : 0;
}

jint Surface_getWidth(JNIEnv*, jclass, jlong ptr) {
    return Surface_query(ptr, NATIVE_WINDOW_WIDTH);
}

jint Surface_getHeight(JNIEnv*, jclass, jlong ptr) {
    return Surface_query(ptr, NATIVE_WINDOW_HEIGHT);
}

jlong Surface_lockCanvas(JNIEnv* env, jclass, jlong, jobject, jobject) {
    // Window surfaces are composition swap chains rendered through EGL; a
    // CPU lock fails as Android's does when the buffer cannot be dequeued.
    env->ThrowNew(gJava.illegalArgument,
                  "Andruna: window surfaces have no CPU buffers (lockHardwareCanvas works)");
    return 0;
}

// A Surface in a parcel: the window is this process's own, so another
// process gets no surface from it.
void Surface_writeToParcel(JNIEnv* env, jclass, jlong, jobject parcel) {
    if (Parcel* p = parcelOf(env, parcel)) p->writeInt32(0);
}

jlong Surface_readFromParcel(JNIEnv* env, jclass, jlong ptr, jobject parcel) {
    if (Parcel* p = parcelOf(env, parcel)) p->readInt32();
    releaseWindow(ptr);
    return 0;
}

jint Surface_setScalingMode(JNIEnv*, jclass, jlong ptr, jint mode) {
    if (ptr == 0) return -EINVAL;
    auto* w = reinterpret_cast<ANativeWindow*>(ptr);
    return w->perform(w, NATIVE_WINDOW_SET_SCALING_MODE, int(mode));
}

void Surface_allocateBuffers(JNIEnv*, jclass, jlong) {}

jint Surface_forceScopedDisconnect(JNIEnv*, jclass, jlong) {
    return 0;
}

jlong Surface_getNextFrameNumber(JNIEnv*, jclass, jlong) {
    return 0;
}

const JNINativeMethod kSurfaceMethods[] = {
        {"nativeCreateFromSurfaceControl", "(J)J", (void*)Surface_createFromSurfaceControl},
        {"nativeGetFromSurfaceControl", "(JJ)J", (void*)Surface_getFromSurfaceControl},
        {"nativeGetFromBlastBufferQueue", "(JJ)J", (void*)Surface_getFromBlastBufferQueue},
        {"nativeRelease", "(J)V", (void*)Surface_release},
        {"nativeDestroy", "(J)V", (void*)Surface_release},
        {"nativeIsValid", "(J)Z", (void*)Surface_isValid},
        {"nativeGetWidth", "(J)I", (void*)Surface_getWidth},
        {"nativeGetHeight", "(J)I", (void*)Surface_getHeight},
        {"nativeLockCanvas", "(JLandroid/graphics/Canvas;Landroid/graphics/Rect;)J",
         (void*)Surface_lockCanvas},
        {"nativeReadFromParcel", "(JLandroid/os/Parcel;)J", (void*)Surface_readFromParcel},
        {"nativeWriteToParcel", "(JLandroid/os/Parcel;)V", (void*)Surface_writeToParcel},
        {"nativeSetScalingMode", "(JI)I", (void*)Surface_setScalingMode},
        {"nativeAllocateBuffers", "(J)V", (void*)Surface_allocateBuffers},
        {"nativeForceScopedDisconnect", "(J)I", (void*)Surface_forceScopedDisconnect},
        {"nativeGetNextFrameNumber", "(J)J", (void*)Surface_getNextFrameNumber},
};

// --- android.view.SurfaceControl ----------------------------------------------

jlong holdControl(const sp<SurfaceControl>& sc) {
    if (sc == nullptr) return 0;
    sc->incStrong(&gRefOwner);
    return reinterpret_cast<jlong>(sc.get());
}

// Reads the int metadata the window service set (SurfaceControl's metadata
// parcel: count, then key and a 4-byte array per entry).
uint64_t surfaceIdFromMetadata(Parcel* p) {
    if (p == nullptr || p->dataAvail() < sizeof(int32_t)) return 0;
    int32_t n = p->readInt32();
    uint32_t low = 0, high = 0;
    for (int32_t i = 0; i < n && p->dataAvail() > 0; i++) {
        int32_t key = p->readInt32();
        std::vector<uint8_t> v;
        if (p->readByteVector(&v) != android::OK) break;
        uint32_t value = 0;
        if (v.size() == sizeof(value)) std::memcpy(&value, v.data(), sizeof(value));
        if (key == kMetadataSurfaceLow) low = value;
        if (key == kMetadataSurfaceHigh) high = value;
    }
    return (uint64_t(high) << 32) | low;
}

jlong SurfaceControl_create(JNIEnv* env, jclass, jobject /*session*/, jstring jname, jint w,
                            jint h, jint format, jint flags, jlong /*parent*/,
                            jobject metadata) {
    std::string name;
    if (jname != nullptr) {
        const char* s = env->GetStringUTFChars(jname, nullptr);
        if (s != nullptr) {
            name = s;
            env->ReleaseStringUTFChars(jname, s);
        }
    }
    uint64_t id = surfaceIdFromMetadata(parcelOf(env, metadata));
    if (id > uint64_t(INT32_MAX)) {
        ALOGE("compositor surface id %llu does not fit a layer id", (unsigned long long)id);
        id = 0;
    }
    // A layer without a compositor surface (0) has no buffers: a Surface
    // made from it is not valid.
    sp<SurfaceControl> sc =
            sp<SurfaceControl>::make(sp<SurfaceComposerClient>(), sp<BBinder>::make(),
                                     int32_t(id), name, uint32_t(w), uint32_t(h),
                                     android::PixelFormat(format), 0u, uint32_t(flags));
    noteControl(sc.get(), {uint32_t(w), uint32_t(h), uint32_t(format)});
    return holdControl(sc);
}

// libgui's parcel layout of a SurfaceControl, with a null client binder:
// Andruna's controls have no SurfaceComposerClient.
void SurfaceControl_writeToParcel(JNIEnv* env, jclass, jlong ptr, jobject parcel) {
    Parcel* p = parcelOf(env, parcel);
    auto* sc = reinterpret_cast<SurfaceControl*>(ptr);
    if (p == nullptr || sc == nullptr) return;
    ControlInfo info = controlInfo(sc);
    p->writeStrongBinder(nullptr);
    p->writeStrongBinder(sc->getHandle());
    p->writeInt32(sc->getLayerId());
    p->writeUtf8AsUtf16(sc->getName());
    p->writeUint32(sc->getTransformHint());
    p->writeUint32(info.width);
    p->writeUint32(info.height);
    p->writeUint32(info.format);
}

jlong SurfaceControl_readFromParcel(JNIEnv* env, jclass, jobject parcel) {
    Parcel* p = parcelOf(env, parcel);
    if (p == nullptr) return 0;
    sp<IBinder> client, handle;
    int32_t layerId = 0;
    std::string name;
    uint32_t hint = 0, w = 0, h = 0, format = 0;
    if (p->readNullableStrongBinder(&client) != android::OK ||
        p->readNullableStrongBinder(&handle) != android::OK ||
        p->readInt32(&layerId) != android::OK || p->readUtf8FromUtf16(&name) != android::OK ||
        p->readUint32(&hint) != android::OK || p->readUint32(&w) != android::OK ||
        p->readUint32(&h) != android::OK || p->readUint32(&format) != android::OK) {
        ALOGE("malformed SurfaceControl parcel");
        return 0;
    }
    sp<SurfaceControl> sc = sp<SurfaceControl>::make(sp<SurfaceComposerClient>(), handle,
                                                     layerId, name, w, h,
                                                     android::PixelFormat(format), hint);
    noteControl(sc.get(), {w, h, format});
    return holdControl(sc);
}

jlong SurfaceControl_copy(JNIEnv*, jclass, jlong ptr) {
    if (ptr == 0) return 0;
    auto* from = reinterpret_cast<SurfaceControl*>(ptr);
    sp<SurfaceControl> sc = sp<SurfaceControl>::make(sp<SurfaceControl>::fromExisting(from));
    noteControl(sc.get(), controlInfo(from));
    return holdControl(sc);
}

void releaseControl(SurfaceControl* sc) {
    if (sc == nullptr) return;
    if (sc->getStrongCount() == 1) {
        std::lock_guard<std::mutex> l(gControlsLock);
        gControls.erase(sc);
    }
    sc->decStrong(&gRefOwner);
}

jlong SurfaceControl_getFinalizer(JNIEnv*, jclass) {
    return reinterpret_cast<jlong>(&releaseControl);
}

void SurfaceControl_disconnect(JNIEnv*, jclass, jlong) {
    // Nothing is connected to a control here (libgui's disconnect would
    // make a BLASTBufferQueue to find its producer).
}

void SurfaceControl_updateDefaultBufferSize(JNIEnv*, jclass, jlong ptr, jint w, jint h) {
    if (auto* sc = reinterpret_cast<SurfaceControl*>(ptr)) {
        sc->updateDefaultBufferSize(uint32_t(w), uint32_t(h));
    }
}

jlong SurfaceControl_getHandle(JNIEnv*, jclass, jlong ptr) {
    auto* sc = reinterpret_cast<SurfaceControl*>(ptr);
    return sc != nullptr ? reinterpret_cast<jlong>(sc->getHandle().get()) : 0;
}

jint SurfaceControl_getLayerId(JNIEnv*, jclass, jlong ptr) {
    auto* sc = reinterpret_cast<SurfaceControl*>(ptr);
    return sc != nullptr ? sc->getLayerId() : -1;
}

jstring SurfaceControl_getName(JNIEnv* env, jclass, jlong ptr) {
    auto* sc = reinterpret_cast<SurfaceControl*>(ptr);
    return sc != nullptr ? env->NewStringUTF(sc->getName().c_str()) : nullptr;
}

void SurfaceControl_setTransformHint(JNIEnv*, jclass, jlong ptr, jint hint) {
    if (auto* sc = reinterpret_cast<SurfaceControl*>(ptr)) sc->setTransformHint(uint32_t(hint));
}

jint SurfaceControl_getTransformHint(JNIEnv*, jclass, jlong ptr) {
    auto* sc = reinterpret_cast<SurfaceControl*>(ptr);
    return sc != nullptr ? jint(sc->getTransformHint()) : 0;
}

// Transactions: real libgui transactions, so the renderer can take them.
jlong Transaction_create(JNIEnv*, jclass) {
    return reinterpret_cast<jlong>(new Transaction);
}

void deleteTransaction(Transaction* t) {
    delete t;
}

jlong Transaction_getFinalizer(JNIEnv*, jclass) {
    return reinterpret_cast<jlong>(&deleteTransaction);
}

void Transaction_apply(JNIEnv*, jclass, jlong t, jboolean sync, jboolean oneWay) {
    if (auto* tr = reinterpret_cast<Transaction*>(t)) tr->apply(sync, oneWay);
}

void Transaction_merge(JNIEnv*, jclass, jlong t, jlong other) {
    auto* a = reinterpret_cast<Transaction*>(t);
    auto* b = reinterpret_cast<Transaction*>(other);
    if (a != nullptr && b != nullptr) a->merge(std::move(*b));
}

void Transaction_clear(JNIEnv*, jclass, jlong t) {
    if (auto* tr = reinterpret_cast<Transaction*>(t)) tr->clear();
}

jlong Transaction_getId(JNIEnv*, jclass, jlong t) {
    auto* tr = reinterpret_cast<Transaction*>(t);
    return tr != nullptr ? jlong(tr->getId()) : 0;
}

jlong Transaction_readFromParcel(JNIEnv* env, jclass, jobject parcel) {
    Parcel* p = parcelOf(env, parcel);
    if (p == nullptr) return 0;
    std::unique_ptr<Transaction> t = Transaction::createFromParcel(p);
    return reinterpret_cast<jlong>(t.release());
}

void Transaction_writeToParcel(JNIEnv* env, jclass, jlong t, jobject parcel) {
    Parcel* p = parcelOf(env, parcel);
    auto* tr = reinterpret_cast<Transaction*>(t);
    if (p != nullptr && tr != nullptr) tr->writeToParcel(p);
}

void Transaction_sanitize(JNIEnv*, jclass, jlong t, jint pid, jint uid) {
    if (auto* tr = reinterpret_cast<Transaction*>(t)) tr->sanitize(pid, uid);
}

const JNINativeMethod kSurfaceControlMethods[] = {
        {"nativeCreate",
         "(Landroid/view/SurfaceSession;Ljava/lang/String;IIIIJLandroid/os/Parcel;)J",
         (void*)SurfaceControl_create},
        {"nativeReadFromParcel", "(Landroid/os/Parcel;)J", (void*)SurfaceControl_readFromParcel},
        {"nativeWriteToParcel", "(JLandroid/os/Parcel;)V", (void*)SurfaceControl_writeToParcel},
        {"nativeCopyFromSurfaceControl", "(J)J", (void*)SurfaceControl_copy},
        {"nativeGetNativeSurfaceControlFinalizer", "()J", (void*)SurfaceControl_getFinalizer},
        {"nativeDisconnect", "(J)V", (void*)SurfaceControl_disconnect},
        {"nativeUpdateDefaultBufferSize", "(JII)V",
         (void*)SurfaceControl_updateDefaultBufferSize},
        {"nativeGetHandle", "(J)J", (void*)SurfaceControl_getHandle},
        {"nativeGetLayerId", "(J)I", (void*)SurfaceControl_getLayerId},
        {"nativeGetName", "(J)Ljava/lang/String;", (void*)SurfaceControl_getName},
        {"nativeSetTransformHint", "(JI)V", (void*)SurfaceControl_setTransformHint},
        {"nativeGetTransformHint", "(J)I", (void*)SurfaceControl_getTransformHint},
        {"nativeCreateTransaction", "()J", (void*)Transaction_create},
        {"nativeGetNativeTransactionFinalizer", "()J", (void*)Transaction_getFinalizer},
        {"nativeApplyTransaction", "(JZZ)V", (void*)Transaction_apply},
        {"nativeMergeTransaction", "(JJ)V", (void*)Transaction_merge},
        {"nativeClearTransaction", "(J)V", (void*)Transaction_clear},
        {"nativeGetTransactionId", "(J)J", (void*)Transaction_getId},
        {"nativeReadTransactionFromParcel", "(Landroid/os/Parcel;)J",
         (void*)Transaction_readFromParcel},
        {"nativeWriteTransactionToParcel", "(JLandroid/os/Parcel;)V",
         (void*)Transaction_writeToParcel},
        {"nativeSanitize", "(JII)V", (void*)Transaction_sanitize},
};

// --- android.view.SurfaceSession ----------------------------------------------

// A session needs no connection: Andruna's controls have no client.
jlong SurfaceSession_create(JNIEnv*, jclass) {
    return reinterpret_cast<jlong>(new int(0));
}

void SurfaceSession_destroy(JNIEnv*, jclass, jlong ptr) {
    delete reinterpret_cast<int*>(ptr);
}

const JNINativeMethod kSurfaceSessionMethods[] = {
        {"nativeCreate", "()J", (void*)SurfaceSession_create},
        {"nativeDestroy", "(J)V", (void*)SurfaceSession_destroy},
};

// --- android.graphics.BLASTBufferQueue ----------------------------------------

jlong Bbq_create(JNIEnv* env, jclass, jstring jname, jboolean) {
    auto* q = new Bbq;
    if (jname != nullptr) {
        const char* s = env->GetStringUTFChars(jname, nullptr);
        if (s != nullptr) {
            q->name = s;
            env->ReleaseStringUTFChars(jname, s);
        }
    }
    return reinterpret_cast<jlong>(q);
}

void Bbq_destroy(JNIEnv*, jclass, jlong ptr) {
    delete reinterpret_cast<Bbq*>(ptr);
}

void Bbq_update(JNIEnv*, jclass, jlong ptr, jlong sc, jlong, jlong, jint) {
    auto* q = reinterpret_cast<Bbq*>(ptr);
    if (q == nullptr) return;
    std::lock_guard<std::mutex> l(q->lock);
    q->sc = sp<SurfaceControl>::fromExisting(reinterpret_cast<SurfaceControl*>(sc));
}

jobject Bbq_getSurface(JNIEnv* env, jclass, jlong ptr, jboolean) {
    ANativeWindow* w = acquireWindow(bbqSurfaceId(ptr));
    // Without the compositor's surface, an invalid Surface: the window lays
    // out and does not draw.
    jobject s = env->NewObject(gJava.surface, gJava.surfaceCtor, reinterpret_cast<jlong>(w));
    if (s == nullptr) releaseWindow(reinterpret_cast<jlong>(w));
    return s;
}

jboolean Bbq_isSameSurfaceControl(JNIEnv*, jclass, jlong ptr, jlong scPtr) {
    auto* q = reinterpret_cast<Bbq*>(ptr);
    auto* sc = reinterpret_cast<SurfaceControl*>(scPtr);
    if (q == nullptr || sc == nullptr) return JNI_FALSE;
    std::lock_guard<std::mutex> l(q->lock);
    return SurfaceControl::isSameSurface(q->sc, sp<SurfaceControl>::fromExisting(sc)) ? JNI_TRUE
                                                                                      : JNI_FALSE;
}

// No frame can be held back for a transaction: the swap chain presents it.
jboolean Bbq_syncNextTransaction(JNIEnv*, jclass, jlong, jobject, jboolean) {
    return JNI_FALSE;
}

void Bbq_mergeWithNextTransaction(JNIEnv*, jclass, jlong, jlong t, jlong) {
    if (auto* tr = reinterpret_cast<Transaction*>(t)) tr->apply();
}

jobject Bbq_gatherPendingTransactions(JNIEnv* env, jclass, jlong, jlong) {
    return env->NewObject(gJava.transaction, gJava.transactionCtor,
                          reinterpret_cast<jlong>(new Transaction));
}

jlong Bbq_getLastAcquiredFrameNum(JNIEnv*, jclass, jlong) {
    return 0;
}

const JNINativeMethod kBbqMethods[] = {
        {"nativeCreate", "(Ljava/lang/String;Z)J", (void*)Bbq_create},
        {"nativeDestroy", "(J)V", (void*)Bbq_destroy},
        {"nativeUpdate", "(JJJJI)V", (void*)Bbq_update},
        {"nativeGetSurface", "(JZ)Landroid/view/Surface;", (void*)Bbq_getSurface},
        {"nativeIsSameSurfaceControl", "(JJ)Z", (void*)Bbq_isSameSurfaceControl},
        {"nativeSyncNextTransaction", "(JLjava/util/function/Consumer;Z)Z",
         (void*)Bbq_syncNextTransaction},
        {"nativeMergeWithNextTransaction", "(JJJ)V", (void*)Bbq_mergeWithNextTransaction},
        {"nativeGatherPendingTransactions", "(JJ)Landroid/view/SurfaceControl$Transaction;",
         (void*)Bbq_gatherPendingTransactions},
        {"nativeGetLastAcquiredFrameNum", "(J)J", (void*)Bbq_getLastAcquiredFrameNum},
};

// --- defaults for the other native methods --------------------------------------

struct Default {
    std::string what;  // class.method(signature)
    std::atomic<bool> reported{false};
};

constexpr size_t kMaxDefaults = 384;
std::array<Default, kMaxDefaults> gDefaults;
size_t gDefaultCount;

void reportDefault(size_t i) {
    if (!gDefaults[i].reported.exchange(true)) {
        ALOGW("%s: not implemented (no SurfaceFlinger); answered with the default",
              gDefaults[i].what.c_str());
    }
}

// The arguments are not read, so one function per return register serves
// every signature (the caller passes them as the method's descriptor says).
template <size_t N>
jlong defaultInt(JNIEnv*, jobject) {
    reportDefault(N);
    return 0;
}
template <size_t N>
jfloat defaultFloat(JNIEnv*, jobject) {
    reportDefault(N);
    return 0;
}
template <size_t N>
jdouble defaultDouble(JNIEnv*, jobject) {
    reportDefault(N);
    return 0;
}

template <size_t... I>
constexpr std::array<void*, sizeof...(I)> intDefaults(std::index_sequence<I...>) {
    return {{reinterpret_cast<void*>(&defaultInt<I>)...}};
}
template <size_t... I>
constexpr std::array<void*, sizeof...(I)> floatDefaults(std::index_sequence<I...>) {
    return {{reinterpret_cast<void*>(&defaultFloat<I>)...}};
}
template <size_t... I>
constexpr std::array<void*, sizeof...(I)> doubleDefaults(std::index_sequence<I...>) {
    return {{reinterpret_cast<void*>(&defaultDouble<I>)...}};
}

const auto kIntDefaults = intDefaults(std::make_index_sequence<kMaxDefaults>());
const auto kFloatDefaults = floatDefaults(std::make_index_sequence<kMaxDefaults>());
const auto kDoubleDefaults = doubleDefaults(std::make_index_sequence<kMaxDefaults>());

// The JNI descriptor of a class object (Class.getName form).
std::string descriptorOf(JNIEnv* env, jclass cls, jmethodID getName) {
    auto jn = static_cast<jstring>(env->CallObjectMethod(cls, getName));
    if (jn == nullptr) return "";
    const char* c = env->GetStringUTFChars(jn, nullptr);
    std::string n = c != nullptr ? c : "";
    if (c != nullptr) env->ReleaseStringUTFChars(jn, c);
    env->DeleteLocalRef(jn);
    static const std::map<std::string, std::string> kPrimitive = {
            {"void", "V"}, {"boolean", "Z"}, {"byte", "B"},  {"char", "C"},  {"short", "S"},
            {"int", "I"},  {"long", "J"},    {"float", "F"}, {"double", "D"}};
    if (auto it = kPrimitive.find(n); it != kPrimitive.end()) return it->second;
    for (char& ch : n) {
        if (ch == '.') ch = '/';
    }
    return n[0] == '[' ? n : "L" + n + ";";
}

// Registers the defaults for every native method of `className` that
// `own` does not register. Returns the number registered.
int registerDefaults(JNIEnv* env, const char* className, const JNINativeMethod* own,
                     size_t ownCount) {
    jclass cls = env->FindClass(className);
    if (cls == nullptr) {
        env->ExceptionClear();
        return 0;
    }
    jclass classClass = env->FindClass("java/lang/Class");
    jclass methodClass = env->FindClass("java/lang/reflect/Method");
    jmethodID getDeclaredMethods =
            env->GetMethodID(classClass, "getDeclaredMethods", "()[Ljava/lang/reflect/Method;");
    jmethodID className_ = env->GetMethodID(classClass, "getName", "()Ljava/lang/String;");
    jmethodID getModifiers = env->GetMethodID(methodClass, "getModifiers", "()I");
    jmethodID methodName = env->GetMethodID(methodClass, "getName", "()Ljava/lang/String;");
    jmethodID getParameterTypes =
            env->GetMethodID(methodClass, "getParameterTypes", "()[Ljava/lang/Class;");
    jmethodID getReturnType = env->GetMethodID(methodClass, "getReturnType", "()Ljava/lang/Class;");
    auto methods = static_cast<jobjectArray>(env->CallObjectMethod(cls, getDeclaredMethods));
    if (env->ExceptionCheck() || methods == nullptr) {
        env->ExceptionClear();
        ALOGW("%s: its methods cannot be listed; no defaults", className);
        return 0;
    }
    std::set<std::pair<std::string, std::string>> mine;
    for (size_t i = 0; i < ownCount; i++) mine.emplace(own[i].name, own[i].signature);
    int registered = 0;
    jsize n = env->GetArrayLength(methods);
    for (jsize i = 0; i < n; i++) {
        jobject m = env->GetObjectArrayElement(methods, i);
        if ((env->CallIntMethod(m, getModifiers) & kModifierNative) == 0) {
            env->DeleteLocalRef(m);
            continue;
        }
        auto jname = static_cast<jstring>(env->CallObjectMethod(m, methodName));
        const char* c = env->GetStringUTFChars(jname, nullptr);
        std::string name = c != nullptr ? c : "";
        if (c != nullptr) env->ReleaseStringUTFChars(jname, c);
        env->DeleteLocalRef(jname);
        std::string sig = "(";
        auto params = static_cast<jobjectArray>(env->CallObjectMethod(m, getParameterTypes));
        for (jsize k = 0; params != nullptr && k < env->GetArrayLength(params); k++) {
            auto p = static_cast<jclass>(env->GetObjectArrayElement(params, k));
            sig += descriptorOf(env, p, className_);
            env->DeleteLocalRef(p);
        }
        auto ret = static_cast<jclass>(env->CallObjectMethod(m, getReturnType));
        std::string r = descriptorOf(env, ret, className_);
        sig += ")" + r;
        env->DeleteLocalRef(ret);
        if (params != nullptr) env->DeleteLocalRef(params);
        env->DeleteLocalRef(m);
        if (env->ExceptionCheck()) {
            env->ExceptionClear();
            continue;
        }
        if (mine.count({name, sig}) != 0) continue;
        if (gDefaultCount >= kMaxDefaults) {
            ALOGE("%s.%s: no default left; it throws UnsatisfiedLinkError", className,
                  name.c_str());
            continue;
        }
        size_t idx = gDefaultCount;
        void* fn = r == "F" ? kFloatDefaults[idx] : r == "D" ? kDoubleDefaults[idx] : kIntDefaults[idx];
        JNINativeMethod one = {name.c_str(), sig.c_str(), fn};
        if (env->RegisterNatives(cls, &one, 1) != JNI_OK) {
            env->ExceptionClear();
            ALOGW("%s.%s%s: default not registered", className, name.c_str(), sig.c_str());
            continue;
        }
        gDefaults[idx].what = std::string(className) + "." + name + sig;
        gDefaultCount++;
        registered++;
    }
    env->DeleteLocalRef(methods);
    env->DeleteLocalRef(cls);
    return registered;
}

int registerClass(JNIEnv* env, const char* className, const JNINativeMethod* methods,
                  size_t count) {
    jclass cls = env->FindClass(className);
    if (cls == nullptr) {
        env->ExceptionClear();
        ALOGW("%s is not in the framework; its natives are not registered", className);
        return 0;
    }
    int r = env->RegisterNatives(cls, methods, jint(count));
    env->DeleteLocalRef(cls);
    if (r != JNI_OK) {
        ALOGE("%s: natives not registered", className);
        return -1;
    }
    int d = registerDefaults(env, className, methods, count);
    ALOGI("%s: %zu natives, %d defaults", className, count, d);
    return 0;
}

jclass globalClass(JNIEnv* env, const char* name) {
    jclass c = env->FindClass(name);
    if (c == nullptr) {
        env->ExceptionClear();
        return nullptr;
    }
    auto g = static_cast<jclass>(env->NewGlobalRef(c));
    env->DeleteLocalRef(c);
    return g;
}

}  // namespace

#define ANDRUNA_VIEW_EXPORT extern "C" __attribute__((visibility("default")))

ANDRUNA_VIEW_EXPORT int andruna_view_register(JNIEnv* env) {
    jclass parcel = env->FindClass("android/os/Parcel");
    if (parcel == nullptr) {
        env->ExceptionClear();
        return -1;
    }
    gJava.nativePtr = env->GetFieldID(parcel, "mNativePtr", "J");
    env->DeleteLocalRef(parcel);
    gJava.surface = globalClass(env, "android/view/Surface");
    gJava.transaction = globalClass(env, "android/view/SurfaceControl$Transaction");
    gJava.illegalArgument = globalClass(env, "java/lang/IllegalArgumentException");
    if (gJava.nativePtr == nullptr || gJava.surface == nullptr || gJava.transaction == nullptr ||
        gJava.illegalArgument == nullptr) {
        env->ExceptionClear();
        ALOGE("the framework's view classes are missing");
        return -1;
    }
    int r = 0;
    r |= registerClass(env, "android/view/Surface", kSurfaceMethods, std::size(kSurfaceMethods));
    r |= registerClass(env, "android/view/SurfaceControl", kSurfaceControlMethods,
                       std::size(kSurfaceControlMethods));
    r |= registerClass(env, "android/view/SurfaceSession", kSurfaceSessionMethods,
                       std::size(kSurfaceSessionMethods));
    r |= registerClass(env, "android/graphics/BLASTBufferQueue", kBbqMethods,
                       std::size(kBbqMethods));
    if (r != 0) return r;
    // Looking a constructor up initializes its class, and the static
    // initializers of Surface and SurfaceControl.Transaction call their
    // natives (the transaction finalizer): only after the registration.
    gJava.surfaceCtor = env->GetMethodID(gJava.surface, "<init>", "(J)V");
    gJava.transactionCtor = env->GetMethodID(gJava.transaction, "<init>", "(J)V");
    if (gJava.surfaceCtor == nullptr || gJava.transactionCtor == nullptr) {
        env->ExceptionClear();
        ALOGE("Surface or SurfaceControl.Transaction cannot be initialized");
        return -1;
    }
    return 0;
}

ANDRUNA_VIEW_EXPORT ANativeWindow* andruna_view_surface_window(JNIEnv* env, jobject surface) {
    if (surface == nullptr || gJava.surface == nullptr ||
        !env->IsInstanceOf(surface, gJava.surface)) {
        return nullptr;
    }
    static jfieldID nativeObject = env->GetFieldID(gJava.surface, "mNativeObject", "J");
    if (nativeObject == nullptr) {
        env->ExceptionClear();
        return nullptr;
    }
    auto* w = reinterpret_cast<ANativeWindow*>(env->GetLongField(surface, nativeObject));
    if (w != nullptr) w->common.incRef(&w->common);
    return w;
}

ANDRUNA_VIEW_EXPORT jobject andruna_view_surface_object(JNIEnv* env, ANativeWindow* window) {
    if (window == nullptr || gJava.surface == nullptr) return nullptr;
    window->common.incRef(&window->common);
    jobject s = env->NewObject(gJava.surface, gJava.surfaceCtor, reinterpret_cast<jlong>(window));
    if (s == nullptr) window->common.decRef(&window->common);
    return s;
}
