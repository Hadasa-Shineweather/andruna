/*
 * Loads libhwui.so (docs/plan/phase3/hwui.md, part 3): dlopen binds every
 * library it needs (libgui, libui, libnativewindow, libnativedisplay,
 * libbinder, the GLES libraries, ...) and every relocation, then one of
 * the symbols its version script exports is looked up and called.
 *
 *   hwui_load      exit code 0 when everything resolved
 */

#include <dlfcn.h>

#include <cstdio>

int main() {
    void* h = dlopen("libhwui.so", RTLD_NOW | RTLD_LOCAL);
    if (h == nullptr) {
        std::printf("FAILED: dlopen(libhwui.so): %s\n", dlerror());
        return 1;
    }
    std::printf("ok: dlopen(libhwui.so)\n");
    // android::uirenderer::logBitmapDecode(const SkImageInfo&, bool)
    // (LIBHWUI_PLATFORM): with no statsd it returns before reading the
    // image info (ADR 0071), so a zeroed one is enough.
    auto log = reinterpret_cast<void (*)(const void*, bool)>(
            dlsym(h, "_ZN7android10uirenderer15logBitmapDecodeERK11SkImageInfob"));
    if (log == nullptr) {
        std::printf("FAILED: dlsym(logBitmapDecode): %s\n", dlerror());
        return 2;
    }
    alignas(16) unsigned char info[64] = {};
    log(info, false);
    std::printf("ok: logBitmapDecode\n");
    // Symbols outside the version script stay local.
    if (dlsym(h, "_ZN7android10uirenderer12renderthread11RenderProxy15syncAndDrawFrameEv") != nullptr) {
        std::printf("FAILED: an internal symbol is exported\n");
        return 3;
    }
    std::printf("ok: internal symbols are local\nhwui_load: ok\n");
    return 0;
}
