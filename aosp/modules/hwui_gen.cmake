# Generated headers and sources of the graphics stack (ADR 0061), for the
# hwui stage (ANDRUNA_AOSP_GRAPHICS):
#
#   graphics_common_ndk   android.hardware.graphics.common, AIDL NDK backend,
#                         frozen version 7 (Soong's
#                         android.hardware.graphics.common-ndk_shared)
#   gui_aidl_cpp          libgui's AIDL (cpp backend): android.gui,
#                         android.view (frameworks/native/aidl/gui), the
#                         input constants (libs/input)
#   graphics_common_hidl  the enum types of android.hardware.graphics.common
#                         @1.0 to @1.2, from aosp/tools/hidl_types_h.py
#
# Each is a static library of the generated sources whose include directory
# holds the generated headers; targets that only need the headers link
# the matching *_headers interface library, which depends on the
# generation.
#
# ANDRUNA_AIDL is the host AIDL compiler (aosp/tools/build_host.py, ADR 0026).

set(ANDRUNA_AIDL "" CACHE FILEPATH "The AIDL compiler (out/host/<arch>/bin/aidl.exe)")
if(NOT EXISTS "${ANDRUNA_AIDL}")
  message(FATAL_ERROR "AIDL compiler not found at '${ANDRUNA_AIDL}'; run aosp/tools/build_host.py")
endif()

set(_fn "${AOSP}/frameworks/native")
set(_hi "${AOSP}/hardware/interfaces")
set(_gen "${CMAKE_CURRENT_BINARY_DIR}/gen/graphics")

# The binder headers generated code includes (libbinder, libbinder_ndk),
# without the libraries: the hwui stage compiles against them; the link
# with libbinder.so and libbinder_ndk.so comes with libgui.
add_library(graphics_binder_headers INTERFACE)
target_include_directories(graphics_binder_headers INTERFACE
  "${_fn}/libs/binder/include" "${_fn}/libs/binder/ndk/include_cpp"
  "${_fn}/libs/binder/ndk/include_ndk" "${_fn}/libs/binder/ndk/include_platform"
  "${AOSP}/system/core/libutils/include" "${AOSP}/system/core/libutils/binder/include"
  "${AOSP}/system/core/libcutils/include" "${AOSP}/system/logging/liblog/include"
  "${AOSP}/system/libbase/include" "${AOSP}/system/core/libsystem/include"
  "${AOSP}/libnativehelper/include_jni" "${AOSP}/external/fmtlib/include")

# graphics_aidl(<name> LANG ndk|cpp ROOT <import root> [FLAGS ...]
#               [INCLUDES <dir>...] FILES <file.aidl relative to ROOT>...)
# Generates <name>: a static library of the generated sources, and
# <name>_headers: the include directory of the generated headers. aidl
# matches files against import roots textually, so paths are given with
# Windows separators on Windows (as in the binder stage).
function(graphics_aidl name)
  cmake_parse_arguments(A "" "LANG;ROOT" "FLAGS;INCLUDES;FILES" ${ARGN})
  set(hdir "${_gen}/${name}/include")
  set(sdir "${_gen}/${name}/src")
  set(inc)
  foreach(i ${A_ROOT} ${A_INCLUDES})
    file(TO_NATIVE_PATH "${i}" n)
    list(APPEND inc "-I${n}")
  endforeach()
  file(TO_NATIVE_PATH "${hdir}" nh)
  file(TO_NATIVE_PATH "${sdir}" ns)
  set(srcs)
  foreach(f ${A_FILES})
    string(REGEX REPLACE "\\.aidl$" ".cpp" rel "${f}")
    set(in "${A_ROOT}/${f}")
    file(TO_NATIVE_PATH "${in}" nin)
    add_custom_command(
      OUTPUT "${sdir}/${rel}"
      COMMAND "${ANDRUNA_AIDL}" --lang=${A_LANG} ${A_FLAGS} ${inc} -h "${nh}" -o "${ns}" "${nin}"
      DEPENDS "${in}" "${ANDRUNA_AIDL}"
      COMMENT "aidl --lang=${A_LANG} ${f}"
      VERBATIM)
    list(APPEND srcs "${sdir}/${rel}")
  endforeach()
  add_custom_target(${name}_gen DEPENDS ${srcs})
  add_library(${name}_headers INTERFACE)
  add_dependencies(${name}_headers ${name}_gen)
  target_include_directories(${name}_headers INTERFACE "${hdir}")
  target_link_libraries(${name}_headers INTERFACE graphics_binder_headers)
  add_library(${name} STATIC ${srcs})
  target_link_libraries(${name} PUBLIC aosp_android ${name}_headers)
  set_target_properties(${name} PROPERTIES CXX_STANDARD 23)
  target_compile_options(${name} PRIVATE
    "$<$<COMPILE_LANGUAGE:CXX>:SHELL:-include andruna/libcxx_compat.h>" -fno-rtti)
endfunction()

# --- android.hardware.graphics.common, NDK backend, version 7 -------------------
# It imports android.hardware.common version 2 (NativeHandle).
set(_hc "${_hi}/common/aidl/aidl_api/android.hardware.common/2")
file(READ "${_hc}/.hash" _hc_hash)
string(STRIP "${_hc_hash}" _hc_hash)
file(GLOB _hc_files RELATIVE "${_hc}" "${_hc}/android/hardware/common/*.aidl")
graphics_aidl(hardware_common_ndk LANG ndk ROOT "${_hc}"
  FLAGS --structured --stability=vintf --min_sdk_version=29 --version=2 "--hash=${_hc_hash}"
  FILES ${_hc_files})

set(_gc "${_hi}/graphics/common/aidl/aidl_api/android.hardware.graphics.common/7")
file(READ "${_gc}/.hash" _gc_hash)
string(STRIP "${_gc_hash}" _gc_hash)
file(GLOB _gc_files RELATIVE "${_gc}" "${_gc}/android/hardware/graphics/common/*.aidl")
graphics_aidl(graphics_common_ndk LANG ndk ROOT "${_gc}" INCLUDES "${_hc}"
  FLAGS --structured --stability=vintf --min_sdk_version=29 --version=7 "--hash=${_gc_hash}"
  FILES ${_gc_files})
target_link_libraries(graphics_common_ndk_headers INTERFACE hardware_common_ndk_headers)
target_link_libraries(graphics_common_ndk PUBLIC hardware_common_ndk)

# --- android.hardware.graphics.composer3, NDK backend, version 5 ----------------
# Soong's android.hardware.graphics.composer3-ndk_shared; libtonemap's header
# (HWUI's Tonemapper, LayerDrawable, Readback) uses its RenderIntent. It
# imports android.hardware.drm.common version 1.
set(_dc "${_hi}/drm/common/aidl/aidl_api/android.hardware.drm.common/1")
file(READ "${_dc}/.hash" _dc_hash)
string(STRIP "${_dc_hash}" _dc_hash)
file(GLOB _dc_files RELATIVE "${_dc}" "${_dc}/android/hardware/drm/*.aidl")
graphics_aidl(drm_common_ndk LANG ndk ROOT "${_dc}"
  FLAGS --structured --stability=vintf --min_sdk_version=29 --version=1 "--hash=${_dc_hash}"
  FILES ${_dc_files})

set(_c3 "${_hi}/graphics/composer/aidl/aidl_api/android.hardware.graphics.composer3/5")
file(READ "${_c3}/.hash" _c3_hash)
string(STRIP "${_c3_hash}" _c3_hash)
file(GLOB _c3_files RELATIVE "${_c3}" "${_c3}/android/hardware/graphics/composer3/*.aidl")
graphics_aidl(composer3_ndk LANG ndk ROOT "${_c3}" INCLUDES "${_gc}" "${_hc}" "${_dc}"
  FLAGS --structured --stability=vintf --min_sdk_version=29 --version=5 "--hash=${_c3_hash}"
  FILES ${_c3_files})
target_link_libraries(composer3_ndk_headers INTERFACE graphics_common_ndk_headers
  drm_common_ndk_headers)

# --- libgui's AIDL, cpp backend ---------------------------------------------------
set(_g "${_fn}/libs/gui")
set(_gui_roots "${_g}/aidl" "${_g}" "${_fn}/aidl/gui" "${_fn}/aidl/binder" "${_fn}/libs/input")
file(GLOB_RECURSE _gui_a RELATIVE "${_g}/aidl" "${_g}/aidl/android/gui/*.aidl")
file(GLOB _gui_b RELATIVE "${_g}" "${_g}/android/gui/*.aidl")
graphics_aidl(gui_aidl_a LANG cpp ROOT "${_g}/aidl" INCLUDES ${_gui_roots} FILES ${_gui_a})
graphics_aidl(gui_aidl_b LANG cpp ROOT "${_g}" INCLUDES ${_gui_roots} FILES ${_gui_b})
# :inputconstants_aidl
graphics_aidl(gui_aidl_input LANG cpp ROOT "${_fn}/libs/input" INCLUDES ${_gui_roots}
  FILES android/os/IInputConstants.aidl android/os/InputConfig.aidl
        android/os/InputEventInjectionResult.aidl android/os/InputEventInjectionSync.aidl
        android/os/MotionEventFlag.aidl android/os/PointerCaptureMode.aidl
        android/os/PointerIconType.aidl)
# :framework_native_aidl_gui (android.view.LayerMetadataKey; Surface is a
# declaration of the hand-written parcelable).
graphics_aidl(gui_aidl_view LANG cpp ROOT "${_fn}/aidl/gui" INCLUDES ${_gui_roots}
  FILES android/view/LayerMetadataKey.aidl)
add_library(gui_aidl_cpp_headers INTERFACE)
target_link_libraries(gui_aidl_cpp_headers INTERFACE
  gui_aidl_a_headers gui_aidl_b_headers gui_aidl_input_headers gui_aidl_view_headers)

# --- HIDL enum types of android.hardware.graphics.common ---------------------------
set(_hidl_out "${_gen}/graphics_common_hidl/include")
set(_hidl_args)
set(_hidl_deps)
foreach(v 1.0 1.1 1.2)
  list(APPEND _hidl_args "android.hardware.graphics.common@${v}=${_hi}/graphics/common/${v}/types.hal")
  list(APPEND _hidl_deps "${_hi}/graphics/common/${v}/types.hal")
endforeach()
set(_hidl_stamp "${_gen}/graphics_common_hidl/types.stamp")
add_custom_command(
  OUTPUT "${_hidl_stamp}"
  COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_LIST_DIR}/../tools/hidl_types_h.py" "${_hidl_out}" ${_hidl_args}
  COMMAND "${CMAKE_COMMAND}" -E touch "${_hidl_stamp}"
  DEPENDS ${_hidl_deps} "${CMAKE_CURRENT_LIST_DIR}/../tools/hidl_types_h.py"
  COMMENT "Generating graphics.common HIDL enum headers"
  VERBATIM)
add_custom_target(graphics_common_hidl_gen DEPENDS "${_hidl_stamp}")
add_library(graphics_common_hidl INTERFACE)
add_dependencies(graphics_common_hidl graphics_common_hidl_gen)
target_include_directories(graphics_common_hidl INTERFACE "${_hidl_out}")

# The generated libgui sources use libgui's and libui's hand-written
# parcelables (gui/VsyncEventData.h, ui/Rect.h, ...): they compile with
# libgui's headers (libui_gui_headers, libgui.cmake) and its options.
foreach(t gui_aidl_a gui_aidl_b gui_aidl_input gui_aidl_view)
  target_link_libraries(${t} PRIVATE libui_gui_headers)
  target_compile_options(${t} PRIVATE
    "$<$<COMPILE_LANGUAGE:CXX>:SHELL:-include new>"
    "$<$<COMPILE_LANGUAGE:CXX>:SHELL:-include cmath>" -Wno-invalid-specialization)
endforeach()
