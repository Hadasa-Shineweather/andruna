// What android_app_NativeActivity.cpp needs from outside libandroid_runtime
// (ADR 0113):
//
// - android_view_Surface_getNativeWindow: Android defines it with
//   android.view.Surface's natives in libandroid_runtime; Andruna's Surface
//   natives are in libandruna_view.so (the hwui stage, ADR 0085), which
//   libandroid_runtime opens when it registers the graphics natives
//   (aosp/guest/graphics/graphics_jni_loader.cpp). The window comes from
//   there.
// - libnativeloader's OpenNativeLibrary and libnativebridge's functions:
//   Android links libnativeloader.so; Andruna folds both into libart.so,
//   which libnativehelper opens at start (JniInvocation) and which
//   libandroid_runtime must not need (it would load libart with the
//   executable). Hidden forwarders call libart's.

#include <dlfcn.h>
#include <new>
#include <jni.h>
#include <log/log.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <system/window.h>
#include <utils/StrongPointer.h>

#undef LOG_TAG
#define LOG_TAG "AndrunaNativeActivity"

namespace {

void* art_symbol(const char* name) {
    void* art = dlopen("libart.so", RTLD_NOW | RTLD_NOLOAD);
    void* f = art != nullptr ? dlsym(art, name) : nullptr;
    if (f == nullptr) {
        ALOGE("libart.so has no %s", name);
    }
    return f;
}

}  // namespace

namespace android {
extern "C" {

__attribute__((visibility("hidden"))) void* OpenNativeLibrary(
        JNIEnv* env, int32_t target_sdk_version, const char* path, jobject class_loader,
        const char* caller_location, jstring library_path, bool* needs_native_bridge,
        char** error_msg) {
    using Fn = void* (*)(JNIEnv*, int32_t, const char*, jobject, const char*, jstring, bool*,
                         char**);
    static Fn fn = reinterpret_cast<Fn>(art_symbol("OpenNativeLibrary"));
    if (fn == nullptr) {
        *needs_native_bridge = false;
        *error_msg = strdup("libnativeloader is not available");
        return nullptr;
    }
    return fn(env, target_sdk_version, path, class_loader, caller_location, library_path,
              needs_native_bridge, error_msg);
}

__attribute__((visibility("hidden"))) void NativeLoaderFreeErrorMessage(char* msg) {
    // OpenNativeLibrary's messages are strdup'ed (libnativeloader frees
    // them the same way).
    free(msg);
}

__attribute__((visibility("hidden"))) void* NativeBridgeGetTrampoline(void* handle,
                                                                      const char* name,
                                                                      const char* shorty,
                                                                      uint32_t len) {
    using Fn = void* (*)(void*, const char*, const char*, uint32_t);
    static Fn fn = reinterpret_cast<Fn>(art_symbol("NativeBridgeGetTrampoline"));
    return fn != nullptr ? fn(handle, name, shorty, len) : nullptr;
}

__attribute__((visibility("hidden"))) const char* NativeBridgeGetError() {
    using Fn = const char* (*)();
    static Fn fn = reinterpret_cast<Fn>(art_symbol("NativeBridgeGetError"));
    return fn != nullptr ? fn() : "native bridge is not available";
}

}  // extern "C"

sp<ANativeWindow> android_view_Surface_getNativeWindow(JNIEnv* env, jobject surfaceObj) {
    using Fn = ANativeWindow* (*)(JNIEnv*, jobject);
    static Fn fn = [] {
        void* view = dlopen("libandruna_view.so", RTLD_NOW | RTLD_NOLOAD);
        Fn f = view != nullptr
                ? reinterpret_cast<Fn>(dlsym(view, "andruna_view_surface_window"))
                : nullptr;
        if (f == nullptr) {
            ALOGE("libandruna_view.so is not loaded: no windows for native code");
        }
        return f;
    }();
    if (fn == nullptr || surfaceObj == nullptr) {
        return nullptr;
    }
    ANativeWindow* window = fn(env, surfaceObj);
    if (window == nullptr) {
        return nullptr;
    }
    // The view natives return the window with one reference for the
    // caller; the sp takes its own.
    sp<ANativeWindow> result = window;
    window->decStrong(reinterpret_cast<void*>(fn));
    return result;
}

}  // namespace android
