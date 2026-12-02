// The AAsset_* functions AImageDecoder's asset stream calls
// (aassetstreamadaptor.cpp, built into libandruna_view.so, view.cmake).
// They are libandroid.so's, which is built with the framework's natives,
// not in this stage: each one is looked up there when first called. Hidden,
// so no other library binds to them.

#include <android/asset_manager.h>
#include <dlfcn.h>
#include <log/log.h>

#undef LOG_TAG
#define LOG_TAG "AndrunaView"

namespace {

void* android_symbol(const char* name) {
    void* lib = dlopen("libandroid.so", RTLD_NOW);
    void* fn = lib != nullptr ? dlsym(lib, name) : nullptr;
    if (fn == nullptr) ALOGE("libandroid.so's %s is not available", name);
    return fn;
}

}  // namespace

#define ANDRUNA_FORWARD(ret, name, params, args, fail)                       \
    extern "C" __attribute__((visibility("hidden"))) ret name params {       \
        using Fn = ret(*) params;                                            \
        static Fn fn = reinterpret_cast<Fn>(android_symbol(#name));          \
        return fn != nullptr ? fn args : fail;                               \
    }

ANDRUNA_FORWARD(int, AAsset_read, (AAsset * asset, void* buf, size_t count), (asset, buf, count),
                -1)
ANDRUNA_FORWARD(off64_t, AAsset_seek64, (AAsset * asset, off64_t offset, int whence),
                (asset, offset, whence), off64_t(-1))
ANDRUNA_FORWARD(off64_t, AAsset_getLength64, (AAsset * asset), (asset), off64_t(-1))
ANDRUNA_FORWARD(off64_t, AAsset_getRemainingLength64, (AAsset * asset), (asset), off64_t(-1))
ANDRUNA_FORWARD(const void*, AAsset_getBuffer, (AAsset * asset), (asset), nullptr)
