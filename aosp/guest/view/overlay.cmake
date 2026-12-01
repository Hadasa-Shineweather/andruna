# android.hardware.OverlayProperties' natives (frameworks/base
# core/jni/android_hardware_OverlayProperties.cpp, a libandroid_runtime
# source on Android), part of the hwui stage because they need libgui
# (included from aosp/guest/hwui.cmake). DisplayManagerGlobal reads the
# display's overlay support in every app process (bindApplication), and the
# class's static initializer calls one of these natives.
#
#   libandruna_overlay.so  the AOSP source with libnativehelper_lazy and
#                          libandroid_runtime's parcelForJavaObject looked up
#                          when first used (overlay_register.cpp);
#                          libandroid_runtime registers it with the graphics
#                          natives (aosp/guest/graphics/graphics_jni_loader.cpp)

set(_cj "${AOSP}/frameworks/base/core/jni")
add_library(andruna_overlay_so SHARED "${_cj}/android_hardware_OverlayProperties.cpp"
  "${CMAKE_CURRENT_LIST_DIR}/overlay_register.cpp"
  "${AOSP}/libnativehelper/libnativehelper_lazy.c")
libgui_target(andruna_overlay_so)
target_compile_options(andruna_overlay_so PRIVATE -fvisibility=hidden)
target_include_directories(andruna_overlay_so PRIVATE "${_cj}" "${_cj}/include"
  "${AOSP}/libnativehelper/include" "${AOSP}/libnativehelper/include_jni"
  "${AOSP}/libnativehelper/header_only_include" "${AOSP}/libnativehelper/include_platform"
  "${AOSP}/libnativehelper/include_platform_header_only"
  "${AOSP}/frameworks/native/libs/binder/include")
target_link_libraries(andruna_overlay_so PRIVATE graphics_gui_so graphics_ui_so graphics_gui_aidl
  binder_so graphics_core -ldl)
graphics_shared(andruna_overlay_so libandruna_overlay.so)
