// Forwarding NDK functions of the framework stage's libraries (libandroid,
// libjnigraphics) to their implementation in libandruna_view.so, the hwui
// stage's library with the graphics headers they need (docs/decisions/0121).
// libandroid_runtime opens libandruna_view.so in every app process; a
// function is looked up there under its own name when first called.

#pragma once

#include <dlfcn.h>
#include <log/log.h>

namespace andruna_view_forward {

// `name` in libandruna_view.so, or null (logged) when it is not there or
// resolves to the caller's own function `self`.
inline void* symbol(const char* name, const void* self) {
    void* view = dlopen("libandruna_view.so", RTLD_NOW | RTLD_NOLOAD);
    void* fn = view != nullptr ? dlsym(view, name) : nullptr;
    if (fn == self) fn = nullptr;
    if (fn == nullptr) {
        __android_log_print(ANDROID_LOG_ERROR, "AndrunaNdk",
                            "%s: libandruna_view.so does not provide it", name);
    }
    return fn;
}

}  // namespace andruna_view_forward

// Defines `ret name params` calling libandruna_view.so's `name` with
// `args`; `fail` when it is not there.
#define ANDRUNA_VIEW_FORWARD(ret, name, params, args, fail)                           \
    extern "C" ret name params {                                                      \
        using Fn = ret(*) params;                                                     \
        static Fn fn = reinterpret_cast<Fn>(                                          \
                andruna_view_forward::symbol(#name, reinterpret_cast<const void*>(&name))); \
        return fn != nullptr ? fn args : fail;                                        \
    }
