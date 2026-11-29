// Andruna: AMatrix_getContents for MotionEvent's natives in
// libandroid_runtime (aosp/modules/framework_natives.cmake).
//
// On Android, android_view_MotionEvent.cpp calls libhwui's
// AMatrix_getContents (MotionEvent.transform and applyTransform read an
// android.graphics.Matrix). Andruna's libandroid_runtime does not link
// libhwui, which is built in another guest stage and loaded when the
// graphics natives are registered (ADR 0076, graphics_jni_loader.cpp), so
// the call is renamed to this function, which finds libhwui's on first use.
// Without libhwui.so, a Matrix cannot exist either (its constructor is a
// libhwui native), so the call fails as for a null matrix.

#include <dlfcn.h>
#include <jni.h>
#include <log/log.h>

#undef LOG_TAG
#define LOG_TAG "AndroidRuntime"

extern "C" bool andruna_AMatrix_getContents(JNIEnv* env, jobject matrixObj, float values[9]) {
    using Fn = bool (*)(JNIEnv*, jobject, float*);
    static Fn fn = []() -> Fn {
        void* hwui = dlopen("libhwui.so", RTLD_NOW | RTLD_NOLOAD);
        if (hwui == nullptr) {
            hwui = dlopen("libhwui.so", RTLD_NOW);
        }
        Fn f = hwui != nullptr ? reinterpret_cast<Fn>(dlsym(hwui, "AMatrix_getContents")) : nullptr;
        if (f == nullptr) {
            ALOGE("AMatrix_getContents: libhwui.so is not available: %s", dlerror());
        }
        return f;
    }();
    return fn != nullptr && fn(env, matrixObj, values);
}
