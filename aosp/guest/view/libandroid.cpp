// libandroid.so: the parts of the NDK's libandroid that the framework's
// own native code looks up at run time (docs/decisions/0085). HWUI's
// graphics JNI requires them when it registers (dlopen("libandroid.so"),
// fatal without them): ANativeWindow_fromSurface for
// HardwareRenderer.setSurface, and AHardwareBuffer_fromHardwareBuffer and
// AHardwareBuffer_toHardwareBuffer for Bitmap and HardwareBufferRenderer.
//
// The window functions use Andruna's Surface natives (libandruna_view.so).
// android.hardware.HardwareBuffer's natives are not built, so no Java
// HardwareBuffer can hold a buffer: the conversions answer null, as for a
// released HardwareBuffer.

#include <android/hardware_buffer.h>
#include <android/native_window.h>
#include <jni.h>
#include <log/log.h>

#include "andruna_view.h"

#undef LOG_TAG
#define LOG_TAG "AndrunaLibandroid"

extern "C" {

__attribute__((visibility("default"))) ANativeWindow* ANativeWindow_fromSurface(JNIEnv* env,
                                                                                 jobject surface) {
    return andruna_view_surface_window(env, surface);
}

__attribute__((visibility("default"))) jobject ANativeWindow_toSurface(JNIEnv* env,
                                                                       ANativeWindow* window) {
    return andruna_view_surface_object(env, window);
}

__attribute__((visibility("default"))) AHardwareBuffer* AHardwareBuffer_fromHardwareBuffer(
        JNIEnv*, jobject hardwareBuffer) {
    if (hardwareBuffer != nullptr) {
        ALOGW("AHardwareBuffer_fromHardwareBuffer: HardwareBuffer's natives are not built");
    }
    return nullptr;
}

__attribute__((visibility("default"))) jobject AHardwareBuffer_toHardwareBuffer(
        JNIEnv*, AHardwareBuffer* buffer) {
    if (buffer != nullptr) {
        ALOGW("AHardwareBuffer_toHardwareBuffer: HardwareBuffer's natives are not built");
    }
    return nullptr;
}

}  // extern "C"
