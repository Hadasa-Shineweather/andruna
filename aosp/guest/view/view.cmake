# Andruna's view natives (docs/decisions/0085), part of the hwui stage
# (included from aosp/guest/hwui.cmake, which defines the graphics libraries
# they link):
#
#   libandruna_view.so  the natives of android.view.Surface, SurfaceControl,
#                       SurfaceSession and android.graphics.BLASTBufferQueue
#                       over sysd's compositor surfaces (andruna_view.cpp);
#                       libandroid_runtime registers them before the graphics
#                       natives (aosp/guest/graphics/graphics_jni_loader.cpp)
#
# libandroid.so, the NDK's libandroid, is built with the framework's natives
# (aosp/guest/framework.cmake, ADR 0113); its window conversions call
# andruna_view_surface_window and andruna_view_surface_object.

add_library(andruna_view_so SHARED "${CMAKE_CURRENT_LIST_DIR}/andruna_view.cpp")
libgui_target(andruna_view_so)
target_compile_options(andruna_view_so PRIVATE -fvisibility=hidden)
target_link_libraries(andruna_view_so PRIVATE graphics_gui_so graphics_ui_so graphics_gui_aidl
  binder_so graphics_core -ldl)
graphics_shared(andruna_view_so libandruna_view.so)
