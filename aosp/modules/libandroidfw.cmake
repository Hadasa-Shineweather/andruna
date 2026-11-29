# frameworks/base/libs/androidfw (resources: AssetManager2, ApkAssets,
# ResTable) as a static library, with what it links: the framework stage's
# libandroidfw.so (aosp/guest/framework.cmake) and the hwui stage, whose
# graphics JNI links against libandroidfw.so (aosp/guest/hwui.cmake), make
# it from these targets.
#
#   libutils_framework      libutils' and libcutils' headers (the code is
#                           the binder stage's libutils.so and libcutils.so)
#   libincfs_utils          system/incremental_delivery incfs/util (map_ptr)
#   framework_defaults      Soong's C++ defaults of the framework (no RTTI)
#   libandroidfw            without the PNG sources (aapt2's crunching),
#                           BackupData / BackupHelpers (backup natives) and
#                           CursorWindow (database natives, needs libbinder's
#                           Parcel)
#
# Needs libartbase.cmake (aconfig_cc_library), libziparchive.cmake and
# libz.cmake. Included once.

if(TARGET libandroidfw)
  return()
endif()

set(_fw "${AOSP}/frameworks/base")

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

# --- aconfig flag headers (all flags disabled, aosp/tools/aconfig_cc.py) ------
aconfig_cc_library(android_content_res_flags_lib "${_fw}/core/java/android/content/res/flags.aconfig")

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
