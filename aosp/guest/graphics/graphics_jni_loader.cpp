// Andruna: the android.graphics natives for libandroid_runtime (ADR 0076).
//
// On Android, libandroid_runtime links libhwui and its registration table
// calls register_android_graphics_classes after init_android_graphics has
// run in the AndroidRuntime constructor. Andruna builds libhwui in a
// separate guest stage (aosp/guest/hwui.cmake), so libandroid_runtime loads
// it when the table is registered and calls the same two functions. Without
// libhwui.so on the library path the graphics classes stay unregistered: a
// call to one of their native methods throws UnsatisfiedLinkError, as for
// every other class whose natives are not built.

#include "graphics_jni_loader.h"

#include <dlfcn.h>
#include <log/log.h>

#undef LOG_TAG
#define LOG_TAG "AndroidRuntime"

int register_android_graphics_from_hwui(JNIEnv* env) {
    void* hwui = dlopen("libhwui.so", RTLD_NOW);
    if (hwui == nullptr) {
        ALOGW("android.graphics natives not registered: %s", dlerror());
        return 0;
    }
    auto init = reinterpret_cast<void (*)()>(dlsym(hwui, "init_android_graphics"));
    auto reg = reinterpret_cast<int (*)(JNIEnv*)>(dlsym(hwui, "register_android_graphics_classes"));
    if (init == nullptr || reg == nullptr) {
        ALOGE("libhwui.so has no init_android_graphics or register_android_graphics_classes");
        return -1;
    }
    init();
    return reg(env);
}
