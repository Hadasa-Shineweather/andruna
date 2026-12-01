// Andruna: the entry of libandruna_overlay.so (aosp/guest/view/overlay.cmake)
// and libandroid_runtime's parcelForJavaObject for the AOSP source it
// builds, looked up in libandroid_runtime.so when first used (as
// libbinder_ndk's binder_android_runtime_lazy does): the hwui stage, which
// has libgui, does not link libandroid_runtime.

#include <binder/Parcel.h>
#include <dlfcn.h>
#include <jni.h>
#include <log/log.h>

#include <mutex>

#undef LOG_TAG
#define LOG_TAG "AndrunaOverlay"

int register_android_hardware_OverlayProperties(JNIEnv* env);

namespace android {

Parcel* parcelForJavaObject(JNIEnv* env, jobject obj) {
    using Fn = Parcel* (*)(JNIEnv*, jobject);
    static Fn fn = nullptr;
    static std::once_flag once;
    std::call_once(once, [] {
        void* rt = dlopen("libandroid_runtime.so", RTLD_NOW | RTLD_NOLOAD);
        if (rt != nullptr) {
            fn = reinterpret_cast<Fn>(
                    dlsym(rt, "_ZN7android19parcelForJavaObjectEP7_JNIEnvP8_jobject"));
        }
        LOG_ALWAYS_FATAL_IF(fn == nullptr,
                            "libandroid_runtime.so has no android::parcelForJavaObject");
    });
    return fn(env, obj);
}

}  // namespace android

extern "C" __attribute__((visibility("default"))) int andruna_overlay_register(JNIEnv* env) {
    return register_android_hardware_OverlayProperties(env);
}
