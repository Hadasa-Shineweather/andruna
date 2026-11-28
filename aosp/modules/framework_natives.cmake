# The framework's native side, the part built so far (Android ELF only;
# docs/plan/phase2/framework-build.md). Static libraries, linked into the
# shared objects of aosp/guest/framework.cmake:
#
#   libutils_framework      libutils' and libcutils' headers (the code is
#                           the binder stage's libutils.so and libcutils.so)
#   libserver_configurable_flags
#   libincfs_utils          system/incremental_delivery incfs/util (map_ptr)
#   libandroidfw            frameworks/base/libs/androidfw, without the PNG
#                           sources (aapt2's crunching), BackupData /
#                           BackupHelpers (backup natives) and CursorWindow
#                           (database natives, needs libbinder's Parcel)
#   libmeminfo_framework    system/memory/libmeminfo's ProcMemInfo and
#                           Andruna's SysMemInfo::ReadMemInfo (sysmeminfo_proc.cpp)
#   libprocessgroup_unavailable
#                           libprocessgroup's API without cgroups
#                           (processgroup_unavailable.cpp)
#   libandroid_runtime_jni  frameworks/base/core/jni: AndroidRuntime and the
#                           JNI sources listed below
#
# Needs art_elf.cmake (libnativehelper_headers) and libartbase.cmake
# (aconfig_cc_library).

set(_fw "${AOSP}/frameworks/base")
set(_cu "${AOSP}/system/core/libutils")

# --- libutils, libcutils: headers --------------------------------------------
# The libraries themselves are the binder stage's shared objects
# (libutils.so, libcutils.so; aosp/guest/binder), which the framework's
# natives link against.
set(_cu "${AOSP}/system/core/libutils")
add_library(libutils_framework INTERFACE)
target_include_directories(libutils_framework INTERFACE
  "${_cu}/include" "${_cu}/binder/include"
  "${AOSP}/system/core/libsystem/include"
  "${AOSP}/system/core/libcutils/include")
target_link_libraries(libutils_framework INTERFACE aosp_android)
target_include_directories(libutils_framework INTERFACE
  $<TARGET_PROPERTY:libbase,INTERFACE_INCLUDE_DIRECTORIES>
  $<TARGET_PROPERTY:liblog,INTERFACE_INCLUDE_DIRECTORIES>)

# --- server_configurable_flags ------------------------------------------------
add_library(libserver_configurable_flags STATIC
  "${AOSP}/system/server_configurable_flags/libflags/server_configurable_flags.cc")
target_include_directories(libserver_configurable_flags PUBLIC
  "${AOSP}/system/server_configurable_flags/libflags/include")
target_link_libraries(libserver_configurable_flags PUBLIC aosp_android libutils_framework)

# --- incfs utils -------------------------------------------------------------
set(_incfs "${AOSP}/system/incremental_delivery/incfs")
add_library(libincfs_utils STATIC "${_incfs}/util/map_ptr.cpp"
  # Andruna: IncFs_IsIncFsFd and IncFs_IsFullyLoaded without libincfs (no
  # incfs mounts exist).
  "${CMAKE_CURRENT_LIST_DIR}/../guest/incfs_unavailable.cpp")
target_include_directories(libincfs_utils PUBLIC "${_incfs}/util/include")
target_include_directories(libincfs_utils PRIVATE "${_incfs}/include" "${_incfs}/kernel-headers")
target_link_libraries(libincfs_utils PUBLIC aosp_android libutils_framework)
# Soong compiles C++ without RTTI unless a module asks for it; libutils.so
# has no typeinfo for its classes.
add_library(framework_defaults INTERFACE)
target_compile_options(framework_defaults INTERFACE $<$<COMPILE_LANGUAGE:CXX>:-fno-rtti>)
target_link_libraries(libincfs_utils PRIVATE framework_defaults)
target_link_libraries(libserver_configurable_flags PRIVATE framework_defaults)

# --- libmeminfo, libprocessgroup (android.os.Process) --------------------------
set(_mi "${AOSP}/system/memory/libmeminfo")
add_library(libmeminfo_framework STATIC
  "${_mi}/procmeminfo.cpp" "${_mi}/pageacct.cpp"
  # Andruna: SysMemInfo::ReadMemInfo without the BPF and dmabuf readers of
  # sysmeminfo.cpp.
  "${CMAKE_CURRENT_LIST_DIR}/../guest/sysmeminfo_proc.cpp")
target_include_directories(libmeminfo_framework PUBLIC "${_mi}/include"
  "${_mi}/libdmabufinfo/include")
target_link_libraries(libmeminfo_framework PUBLIC aosp_android libbase libprocinfo)
set(_pg "${AOSP}/system/core/libprocessgroup")
# Andruna: no cgroups in the guest; every cgroup operation reports failure.
add_library(libprocessgroup_unavailable STATIC
  "${CMAKE_CURRENT_LIST_DIR}/../guest/processgroup_unavailable.cpp")
target_include_directories(libprocessgroup_unavailable PUBLIC "${_pg}/include"
  "${_pg}/include_platform")
target_link_libraries(libprocessgroup_unavailable PUBLIC aosp_android)
set_target_properties(libmeminfo_framework libprocessgroup_unavailable PROPERTIES CXX_STANDARD 23)
target_link_libraries(libmeminfo_framework PRIVATE framework_defaults)
target_link_libraries(libprocessgroup_unavailable PRIVATE framework_defaults)
# Headers AOSP's older libc++ included transitively (sysmeminfo.h uses
# std::vector without including it).
target_compile_options(libmeminfo_framework PRIVATE
  "$<$<COMPILE_LANGUAGE:CXX>:SHELL:-include andruna/libcxx_compat.h>")

# --- aconfig flag headers (all flags disabled, aosp/tools/aconfig_cc.py) ------
aconfig_cc_library(android_content_res_flags_lib "${_fw}/core/java/android/content/res/flags.aconfig")
aconfig_cc_library(android_os_flags_lib "${_fw}/core/java/android/os/flags.aconfig")

# --- libandroidfw --------------------------------------------------------------
set(_afw "${_fw}/libs/androidfw")
add_library(libandroidfw STATIC)
aosp_sources(libandroidfw "${_afw}"
  ApkAssets.cpp ApkParsing.cpp Asset.cpp AssetDir.cpp AssetManager.cpp AssetManager2.cpp
  AssetsProvider.cpp AttributeResolution.cpp BigBuffer.cpp BigBufferStream.cpp
  ChunkIterator.cpp ConfigDescription.cpp FileStream.cpp Idmap.cpp
  LoadedArsc.cpp Locale.cpp LocaleData.cpp LocaleDataLookup.cpp misc.cpp NinePatch.cpp
  ObbFile.cpp PosixUtils.cpp ResourceTimer.cpp ResourceTypes.cpp ResourceUtils.cpp
  StreamingZipInflater.cpp StringPool.cpp TypeWrappers.cpp Util.cpp ZipFileRO.cpp
  ZipUtils.cpp
  # libandroidfw_pathutils
  PathUtils.cpp)
target_include_directories(libandroidfw PUBLIC "${_afw}/include" "${_afw}/include_pathutils"
  # NDK headers (android/configuration.h, android/asset_manager.h).
  "${AOSP}/frameworks/native/include")
# LocaleDataLookup.h declares constexpr functions clang rejects as never
# constant; Soong's clang accepts them.
target_compile_options(libandroidfw PRIVATE -Wno-invalid-constexpr)
set_target_properties(libandroidfw PROPERTIES CXX_STANDARD 23)
target_link_libraries(libandroidfw PRIVATE framework_defaults)
target_link_libraries(libandroidfw PUBLIC aosp_android libutils_framework libincfs_utils
  libziparchive libz android_content_res_flags_lib)
# ResourceTypes.cpp prints with libbinder's TextOutput.
target_include_directories(libandroidfw PRIVATE "${AOSP}/frameworks/native/libs/binder/include")

# --- libandroid_runtime: the JNI sources built so far --------------------------
set(_jni "${_fw}/core/jni")
set(ANDRUNA_BINDER_HEADERS "" CACHE PATH "The binder stage's generated AIDL headers (out/guest/<arch>/binder/gen/binder/h)")
set(ANDRUNA_FRAMEWORK_JNI
  # source                                registration function
  "android_os_SystemClock.cpp"            register_android_os_SystemClock
  "android_util_CharsetUtils.cpp"         register_android_util_CharsetUtils
  "android_util_EventLog.cpp"             register_android_util_EventLog
  "android_util_Log.cpp"                  register_android_util_Log
  "android_util_AssetManager.cpp"         register_android_content_AssetManager
  "android_util_StringBlock.cpp"          register_android_content_StringBlock
  "android_util_XmlBlock.cpp"             register_android_content_XmlBlock
  "android_content_res_ApkAssets.cpp"     register_android_content_res_ApkAssets
  "android_content_res_ResourceTimer.cpp" register_android_content_res_ResourceTimer
  "android_os_SystemProperties.cpp"       register_android_os_SystemProperties
  "android_os_MessageQueue.cpp"           register_android_os_MessageQueue
  "android_os_Trace.cpp"                  register_android_os_Trace
  "android_content_res_Configuration.cpp" register_android_content_res_Configuration
  # Binder, Parcel and ServiceManager on the binder stage's libbinder.
  "android_util_Binder.cpp"               register_android_os_Binder
  "android_os_Parcel.cpp"                 register_android_os_Parcel
  "android_os_ServiceManager.cpp"         register_android_os_ServiceManager
  "android_os_ServiceManagerNative.cpp"   register_android_os_ServiceManagerNative
  # The application shared memory and the property cache nonces
  # (ActivityThread.bindApplication, the system server).
  "com_android_internal_os_ApplicationSharedMemory.cpp" register_com_android_internal_os_ApplicationSharedMemory
  "android_app_PropertyInvalidatedCache.cpp" register_android_app_PropertyInvalidatedCache
  # android.os.Process (setArgV0, thread priorities, uids, memory): cgroup
  # operations fail (no cgroups), memory from /proc when the guest has it.
  "android_util_Process.cpp"              register_android_os_Process
)
set(_srcs)
set(_inc "${CMAKE_CURRENT_BINARY_DIR}/gen/andruna_reg_jni")
file(MAKE_DIRECTORY "${_inc}")
set(_reg "// Generated by aosp/modules/framework_natives.cmake.\n")
string(APPEND _reg "        REG_JNI(register_com_android_internal_os_RuntimeInit),\n")
string(APPEND _reg "        REG_JNI(register_com_android_internal_os_ZygoteInit_nativeZygoteInit),\n")
list(LENGTH ANDRUNA_FRAMEWORK_JNI _n)
math(EXPR _last "${_n} - 1")
foreach(i RANGE 0 ${_last} 2)
  math(EXPR j "${i} + 1")
  list(GET ANDRUNA_FRAMEWORK_JNI ${i} _s)
  list(GET ANDRUNA_FRAMEWORK_JNI ${j} _r)
  list(APPEND _srcs "${_jni}/${_s}")
  string(APPEND _reg "        REG_JNI(${_r}),\n")
endforeach()
file(WRITE "${_inc}/andruna_reg_jni.inc.tmp" "${_reg}")
configure_file("${_inc}/andruna_reg_jni.inc.tmp" "${_inc}/andruna_reg_jni.inc" COPYONLY)

add_library(libandroid_runtime_jni STATIC
  "${_jni}/AndroidRuntime.cpp" "${_jni}/core_jni_helpers.cpp" ${_srcs}
  # Andruna: tracing_perfetto's API on cutils' atrace (the perfetto SDK is
  # not built).
  "${CMAKE_CURRENT_LIST_DIR}/../guest/tracing_atrace.cpp"
  # Andruna: the two hwbinder functions the Binder JNI reaches (no HIDL).
  "${CMAKE_CURRENT_LIST_DIR}/../guest/hwbinder_minimal.cpp")
aconfig_cc_library(android_core_jni_flags_lib "${_jni}/flags.aconfig")
target_include_directories(libandroid_runtime_jni PUBLIC "${_jni}" "${_jni}/include")
target_include_directories(libandroid_runtime_jni PRIVATE
  "${_inc}"
  "${AOSP}/frameworks/native/libs/tracing_perfetto/include"
  "${AOSP}/frameworks/native/include"
  "${AOSP}/bionic/libc/platform"
  "${AOSP}/libnativehelper/header_only_include"
  "${AOSP}/libnativehelper/include_platform"
  "${AOSP}/libnativehelper/include_platform_header_only"
  "${AOSP}/frameworks/native/libs/binder/include"
  "${AOSP}/frameworks/native/libs/binder/include_private"
  # libbinder's AIDL-generated headers (IServiceManager.h, ...), from the
  # binder stage's build.
  "${ANDRUNA_BINDER_HEADERS}"
  "${AOSP}/frameworks/native/libs/binder/ndk/include_platform"
  "${AOSP}/frameworks/native/libs/binder/ndk/include_ndk"
  "${AOSP}/frameworks/native/libs/binder/ndk/include_cpp"
  "${AOSP}/frameworks/native/libs/binderthreadstate/include"
  "${AOSP}/system/libhwbinder/include")
target_compile_definitions(libandroid_runtime_jni PRIVATE
  ANDROID_UTILS_REF_BASE_DISABLE_IMPLICIT_CONSTRUCTION
  ANDRUNA=1 U_USING_ICU_NAMESPACE=0 GL_GLEXT_PROTOTYPES EGL_EGLEXT_PROTOTYPES)
target_compile_options(libandroid_runtime_jni PRIVATE $<$<COMPILE_LANGUAGE:CXX>:-fno-rtti>)
set_target_properties(libandroid_runtime_jni PROPERTIES CXX_STANDARD 23)
target_link_libraries(libandroid_runtime_jni PUBLIC aosp_android libnativehelper_headers
  libandroidfw libutils_framework libserver_configurable_flags
  libmeminfo_framework libprocessgroup_unavailable
  android_os_flags_lib android_content_res_flags_lib android_core_jni_flags_lib)
# Headers AOSP's older libc++ included transitively (as the binder stage).
target_compile_options(libandroid_runtime_jni PRIVATE
  "$<$<COMPILE_LANGUAGE:CXX>:SHELL:-include andruna/libcxx_compat.h>")
