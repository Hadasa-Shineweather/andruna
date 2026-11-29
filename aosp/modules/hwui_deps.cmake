# Libraries libhwui links that no other Andruna module builds yet, for the
# guest build (ANDRUNA_AOSP_GRAPHICS):
#
#   graphics_core      liblog, libbase, libcutils and libutils as the shared
#                      libraries the binder stage's build files make
#                      (aosp/guest/binder/binder.cmake, included by the hwui
#                      stage), with their headers: every graphics library
#                      of the stage shares one copy of each, as on Android
#   libutils_full      the same (system/core/libutils, with RefBase,
#                      String8/16, Vector, Looper, Threads, Trace)
#   libminikin         frameworks/minikin/libs/minikin, without the Rust
#                      parts (patches/frameworks/minikin/0001), static
#   *_aconfig          aconfig flag headers (aosp/tools/aconfig_cc.py; every
#                      flag at its default value, disabled)

set(_core "${AOSP}/system/core")

# --- aconfig flag libraries ---------------------------------------------------
# A package declared in several .aconfig files gets one header: the files are
# concatenated at configure time.
function(aconfig_cc_package target)
  set(merged "${CMAKE_CURRENT_BINARY_DIR}/gen/${target}.aconfig")
  set(text "")
  foreach(f ${ARGN})
    file(READ "${f}" t)
    if(text)
      # Only the first file's package line is kept.
      string(REGEX REPLACE "(^|\n)[ \t]*package[ \t]*:[^\n]*" "\\1" t "${t}")
      string(REGEX REPLACE "(^|\n)[ \t]*container[ \t]*:[^\n]*" "\\1" t "${t}")
    endif()
    string(APPEND text "${t}\n")
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${f}")
  endforeach()
  file(WRITE "${merged}.tmp" "${text}")
  file(COPY_FILE "${merged}.tmp" "${merged}" ONLY_IF_DIFFERENT)
  aconfig_cc_library(${target} "${merged}")
endfunction()

set(_fb "${AOSP}/frameworks/base")
aconfig_cc_package(text_flags_aconfig
  "${_fb}/core/java/android/text/flags/flags.aconfig"
  "${_fb}/core/java/android/text/flags/24Q3.aconfig")
aconfig_cc_package(view_accessibility_flags_aconfig
  "${_fb}/core/java/android/view/accessibility/flags/accessibility_flags.aconfig")
aconfig_cc_package(hwui_flags_aconfig "${_fb}/libs/hwui/aconfig/hwui_flags.aconfig")
aconfig_cc_package(libgui_flags_aconfig "${AOSP}/frameworks/native/libs/gui/libgui_flags.aconfig")
aconfig_cc_package(surfaceflinger_flags_aconfig
  "${AOSP}/frameworks/native/services/surfaceflinger/surfaceflinger_flags.aconfig"
  "${AOSP}/frameworks/native/services/surfaceflinger/surfaceflinger_flags_new.aconfig")

# --- graphics_core, libutils_full ----------------------------------------------
# The binder_*_so targets are defined after this file (the stage's build
# files include binder.cmake); target names resolve when CMake generates.
set(_u "${_core}/libutils")
add_library(graphics_core INTERFACE)
target_include_directories(graphics_core INTERFACE
  "${_u}/include" "${_u}/binder/include" "${_core}/libsystem/include"
  "${_core}/libcutils/include" "${_core}/libprocessgroup/include"
  "${AOSP}/system/logging/liblog/include" "${AOSP}/system/libbase/include"
  "${AOSP}/external/fmtlib/include")
target_link_libraries(graphics_core INTERFACE aosp_android
  binder_utils_so binder_cutils_so binder_base_so binder_log_so)
add_library(libutils_full INTERFACE)
target_link_libraries(libutils_full INTERFACE graphics_core)

# --- libminikin ---------------------------------------------------------------
set(_m "${AOSP}/frameworks/minikin")
add_library(libminikin STATIC)
aosp_sources(libminikin "${_m}/libs/minikin"
  BidiUtils.cpp CmapCoverage.cpp Emoji.cpp Font.cpp FontCollection.cpp
  FontFakery.cpp FontFamily.cpp FontFeatureUtils.cpp FontFileParser.cpp
  FontUtils.cpp GraphemeBreak.cpp GreedyLineBreaker.cpp Hyphenator.cpp
  HyphenatorMap.cpp Layout.cpp LayoutCore.cpp LayoutUtils.cpp LineBreaker.cpp
  LineBreakerUtil.cpp Locale.cpp LocaleListCache.cpp MeasuredText.cpp
  Measurement.cpp MinikinFontFactory.cpp MinikinInternal.cpp
  OptimalLineBreaker.cpp ScriptUtils.cpp SparseBitSet.cpp SystemFonts.cpp
  U16StringPiece.cpp WordBreaker.cpp)
# ANDRUNA gates the patch that drops the Rust hyphenator.
target_compile_definitions(libminikin PRIVATE ANDRUNA "LOG_TAG=\"Minikin\"")
set_target_properties(libminikin PROPERTIES CXX_STANDARD 23)
target_compile_options(libminikin PRIVATE
  "$<$<COMPILE_LANGUAGE:CXX>:SHELL:-include andruna/libcxx_compat.h>"
  # <utils/StrongPointer.h> uses std::nothrow without including <new>.
  "$<$<COMPILE_LANGUAGE:CXX>:SHELL:-include new>")
target_include_directories(libminikin PUBLIC "${_m}/include")
# Not libs/minikin itself: its Locale.h would shadow <locale.h> on a
# case-insensitive file system; the sources find their own headers with
# quoted includes anyway.
target_include_directories(libminikin PRIVATE
  "${AOSP}/external/googletest/googletest/include")
target_link_libraries(libminikin PUBLIC aosp_android libharfbuzz_ng libicuuc
  libicuuc_headers libicui18n_headers icu4c_defaults text_flags_aconfig
  graphics_core)
