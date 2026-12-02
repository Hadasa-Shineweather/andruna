// libandroid.so's window and hardware buffer conversions (ADR 0085,
// ADR 0113). The NDK functions ANativeWindow_fromSurface and
// ANativeWindow_toSurface use Andruna's Surface natives in
// libandruna_view.so (the hwui stage), which libandroid_runtime opens at
// start; HWUI's graphics JNI looks these functions up too (HardwareRenderer).
//
// android.hardware.HardwareBuffer's natives are not built, so no Java
// HardwareBuffer can hold a buffer: the conversions answer null, as for a
// released HardwareBuffer.

#include <android/hardware_buffer.h>
#include <android/native_window.h>
#include <dlfcn.h>
#include <jni.h>
#include <log/log.h>

#undef LOG_TAG
#define LOG_TAG "AndrunaLibandroid"

namespace {

void* view_symbol(const char* name) {
    void* view = dlopen("libandruna_view.so", RTLD_NOW | RTLD_NOLOAD);
    if (view == nullptr) {
        ALOGE("libandruna_view.so is not loaded: %s is unavailable", name);
        return nullptr;
    }
    return dlsym(view, name);
}

}  // namespace

extern "C" {

ANativeWindow* ANativeWindow_fromSurface(JNIEnv* env, jobject surface) {
    using Fn = ANativeWindow* (*)(JNIEnv*, jobject);
    static Fn fn = reinterpret_cast<Fn>(view_symbol("andruna_view_surface_window"));
    return fn != nullptr ? fn(env, surface) : nullptr;
}

jobject ANativeWindow_toSurface(JNIEnv* env, ANativeWindow* window) {
    using Fn = jobject (*)(JNIEnv*, ANativeWindow*);
    static Fn fn = reinterpret_cast<Fn>(view_symbol("andruna_view_surface_object"));
    return fn != nullptr ? fn(env, window) : nullptr;
}

AHardwareBuffer* AHardwareBuffer_fromHardwareBuffer(JNIEnv*, jobject hardwareBuffer) {
    if (hardwareBuffer != nullptr) {
        ALOGW("AHardwareBuffer_fromHardwareBuffer: HardwareBuffer's natives are not built");
    }
    return nullptr;
}

jobject AHardwareBuffer_toHardwareBuffer(JNIEnv*, AHardwareBuffer* buffer) {
    if (buffer != nullptr) {
        ALOGW("AHardwareBuffer_toHardwareBuffer: HardwareBuffer's natives are not built");
    }
    return nullptr;
}

}  // extern "C"
