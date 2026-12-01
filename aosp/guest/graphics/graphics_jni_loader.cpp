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
    // Andruna's view natives first: Surface, SurfaceControl and
    // BLASTBufferQueue over sysd's compositor surfaces (docs/decisions/0085),
    // in libandruna_view.so beside libhwui.so. HardwareRenderer's
    // registration initializes SurfaceControl.Transaction, whose static
    // initializer calls one of them. Without the library windows stay
    // headless: those classes' natives throw UnsatisfiedLinkError.
    void* view = dlopen("libandruna_view.so", RTLD_NOW);
    if (view == nullptr) {
        ALOGW("android.view surface natives not registered: %s", dlerror());
    } else {
        auto view_reg = reinterpret_cast<int (*)(JNIEnv*)>(dlsym(view, "andruna_view_register"));
        if (view_reg == nullptr) {
            ALOGE("libandruna_view.so has no andruna_view_register");
            return -1;
        }
        if (int r = view_reg(env); r < 0) {
            return r;
        }
    }
    // OverlayProperties' natives (aosp/guest/view/overlay.cmake), on libgui
    // like libhwui; DisplayManagerGlobal uses the class in every app.
    void* overlay = dlopen("libandruna_overlay.so", RTLD_NOW);
    if (overlay == nullptr) {
        ALOGW("android.hardware.OverlayProperties natives not registered: %s", dlerror());
    } else {
        auto overlay_reg =
                reinterpret_cast<int (*)(JNIEnv*)>(dlsym(overlay, "andruna_overlay_register"));
        if (overlay_reg == nullptr) {
            ALOGE("libandruna_overlay.so has no andruna_overlay_register");
            return -1;
        }
        if (int r = overlay_reg(env); r < 0) {
            return r;
        }
    }
    return reg(env);
}
