// Andruna's class loader namespaces for libnativeloader (ADR 0112).
//
// Andruna builds libnativeloader's host variant (art_elf.cmake): Android's
// target variant reads the linker configuration, the APEX layout and the
// partitions' public library lists. Under ANDRUNA, the host variant's
// OpenNativeLibrary and CreateClassLoaderNamespace call this file for a
// class loader other than the boot class loader (patches/art), which does
// what the target variant does for an app installed on the data partition:
//
// - one linker namespace per class loader, created by
//   CreateClassLoaderNamespace (ClassLoaderFactory) or on the first library
//   the class loader opens: named clns-<n>, isolated, its library path the
//   class loader's (the app's native library directory and
//   <apk>!/lib/<abi>), its permitted paths /data and /mnt/expand plus the
//   class loader's permitted path, the exempt list enabled for apps that
//   target API 23 or lower, the first one with a library path also used as
//   the anonymous namespace;
// - linked to the default namespace with Android's public libraries only
//   (public.libraries.txt of the platform, kPublicLibraries below);
// - libraries opened with android_dlopen_ext in that namespace.
//
// No class loader has a native bridge (FindNativeLoaderNamespaceByClassLoader
// returns no NativeLoaderNamespace object, IsNamespaceNativeBridged false):
// arm64 libraries on x64 are not translated yet and fail to load with the
// linker's error.

#include <android/dlext.h>
#include <dlfcn.h>
#include <jni.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include <mutex>
#include <string>
#include <vector>

#include <log/log.h>
#include <nativeloader/native_loader.h>

#include "nativehelper/scoped_utf_chars.h"

#undef LOG_TAG
#define LOG_TAG "nativeloader"

// bionic's libdl_android.so (bionic/libdl/libdl_android.cpp).
extern "C" {
android_namespace_t* android_create_namespace(const char* name, const char* ld_library_path,
                                              const char* default_library_path, uint64_t type,
                                              const char* permitted_when_isolated_path,
                                              android_namespace_t* parent);
bool android_link_namespaces(android_namespace_t* from, android_namespace_t* to,
                             const char* shared_libs_sonames);
}

namespace android {
namespace andruna {
namespace {

// ANDROID_NAMESPACE_TYPE_* (bionic's linker_namespaces.h).
constexpr uint64_t kIsolated = 1;
constexpr uint64_t kShared = 2;
constexpr uint64_t kExemptListEnabled = 0x08000000;
constexpr uint64_t kAlsoUsedAsAnonymous = 0x10000000;

// Android's public libraries (the platform's public.libraries.txt): what an
// application namespace sees of the system. A library Andruna does not
// ship yet is simply not found.
constexpr const char* kPublicLibraries =
    "libandroid.so:libaaudio.so:libamidi.so:libbinder_ndk.so:libc.so:libcamera2ndk.so:"
    "libdl.so:libEGL.so:libGLESv1_CM.so:libGLESv2.so:libGLESv3.so:libicu.so:libicui18n.so:"
    "libicuuc.so:libjnigraphics.so:liblog.so:libmediandk.so:libm.so:libnativehelper.so:"
    "libnativewindow.so:libneuralnetworks.so:libOpenMAXAL.so:libOpenSLES.so:libRS.so:"
    "libstdc++.so:libsync.so:libvulkan.so:libwebviewchromium_plat_support.so:libz.so";

// Directories every application namespace may load from by path.
constexpr const char* kAlwaysPermittedDirectories = "/data:/mnt/expand";

struct Entry {
  jweak loader;
  android_namespace_t* ns;
};

std::mutex g_mutex;
std::vector<Entry> g_namespaces;
bool g_have_anonymous = false;
int g_count = 0;

android_namespace_t* FindLocked(JNIEnv* env, jobject loader) {
  for (const Entry& e : g_namespaces) {
    if (env->IsSameObject(e.loader, loader)) return e.ns;
  }
  return nullptr;
}

std::string Str(JNIEnv* env, jstring s) {
  if (s == nullptr) return std::string();
  ScopedUtfChars c(env, s);
  return c.c_str() != nullptr ? std::string(c.c_str()) : std::string();
}

android_namespace_t* CreateLocked(JNIEnv* env, int32_t target_sdk_version, jobject loader,
                                  bool is_shared, jstring library_path_j,
                                  jstring permitted_path_j, std::string* error) {
  std::string library_path = Str(env, library_path_j);
  std::string permitted_path = kAlwaysPermittedDirectories;
  std::string extra = Str(env, permitted_path_j);
  if (!extra.empty()) permitted_path += ":" + extra;

  uint64_t type = kIsolated;
  if (is_shared) type |= kShared;
  if (target_sdk_version < 24) type |= kExemptListEnabled;
  // The first class loader with a library path is the app's main one; its
  // namespace is also the anonymous namespace.
  if (!g_have_anonymous && !library_path.empty()) {
    type |= kAlsoUsedAsAnonymous;
    g_have_anonymous = true;
  }
  std::string name = std::string(is_shared ? "clns-shared-" : "clns-") + std::to_string(++g_count);
  android_namespace_t* ns =
      android_create_namespace(name.c_str(), library_path.c_str(), nullptr, type,
                               permitted_path.c_str(), nullptr);
  if (ns == nullptr) {
    const char* e = dlerror();
    *error = e != nullptr ? e : "android_create_namespace failed";
    return nullptr;
  }
  if (!android_link_namespaces(ns, nullptr, kPublicLibraries)) {
    const char* e = dlerror();
    *error = e != nullptr ? e : "android_link_namespaces failed";
    return nullptr;
  }
  g_namespaces.push_back(Entry{env->NewWeakGlobalRef(loader), ns});
  return ns;
}

}  // namespace

jstring CreateClassLoaderNamespace(JNIEnv* env, int32_t target_sdk_version, jobject class_loader,
                                   bool is_shared, jstring library_path_j,
                                   jstring permitted_path_j) {
  std::lock_guard<std::mutex> guard(g_mutex);
  if (FindLocked(env, class_loader) != nullptr) {
    return env->NewStringUTF("There is already a namespace associated with this classloader");
  }
  std::string error;
  if (CreateLocked(env, target_sdk_version, class_loader, is_shared, library_path_j,
                   permitted_path_j, &error) == nullptr) {
    return env->NewStringUTF(error.c_str());
  }
  return nullptr;
}

void* OpenClassLoaderLibrary(JNIEnv* env, int32_t target_sdk_version, const char* path,
                             jobject class_loader, jstring library_path_j,
                             bool* needs_native_bridge, char** error_msg) {
  *needs_native_bridge = false;
  android_namespace_t* ns;
  {
    std::lock_guard<std::mutex> guard(g_mutex);
    ns = FindLocked(env, class_loader);
    if (ns == nullptr) {
      // A class loader that ClassLoaderFactory did not set up: an isolated
      // namespace with its library path, as Android creates one.
      std::string error;
      ns = CreateLocked(env, target_sdk_version, class_loader, /*is_shared=*/false,
                        library_path_j, /*permitted_path_j=*/nullptr, &error);
      if (ns == nullptr) {
        *error_msg = strdup(error.c_str());
        return nullptr;
      }
    }
  }
  // Without the lock: the library's constructors may load libraries too.
  android_dlextinfo info;
  memset(&info, 0, sizeof(info));
  info.flags = ANDROID_DLEXT_USE_NAMESPACE;
  info.library_namespace = ns;
  void* handle = android_dlopen_ext(path, RTLD_NOW, &info);
  if (handle == nullptr) {
    const char* e = dlerror();
    *error_msg = strdup(e != nullptr ? e : "dlopen failed");
    ALOGW("Load %s using class loader ns: %s", path, *error_msg);
  } else {
    // Android logs this at debug level; Andruna at info, so that an app
    // run with ANDRUNA_LOG_PRIORITY=I (the app sweep's native section)
    // shows which libraries its class loader opened.
    ALOGI("Load %s using class loader ns: ok", path);
  }
  return handle;
}

}  // namespace andruna

extern "C" {

// libart's two namespace queries: no class loader has a NativeLoaderNamespace
// object of the target variant, so none is natively bridged (and GPU layers
// get no application namespace).
NativeLoaderNamespace* FindNativeLoaderNamespaceByClassLoader(JNIEnv*, jobject) {
  return nullptr;
}

bool IsNamespaceNativeBridged(const NativeLoaderNamespace*) {
  return false;
}

}  // extern "C"
}  // namespace android
