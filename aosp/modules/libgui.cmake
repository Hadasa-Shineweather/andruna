# frameworks/native libui, libgui, libnativewindow, libnativedisplay and the
# small libraries HWUI links, for the guest (ANDRUNA_AOSP_GRAPHICS,
# docs/plan/phase3/hwui.md).
#
# Targets:
#   libui_gui_headers        include directories of libui, libgui and the
#                            platform headers they use, with the generated
#                            graphics headers (hwui_gen.cmake, ADR 0061)
#   libui_objects            libui with libui-types (Android.bp libui) and
#                            Andruna's gralloc back end in place of the
#                            gralloc HAL clients (ADR 0062, ADR 0072)
#   libgui_objects           libgui (libgui-sources, libgui_bufferqueue_sources,
#                            libgui_window_info_static) without the HIDL
#                            bufferqueue bridges (bufferqueue/1.0, bufferqueue/2.0)
#   libnativewindow_objects  libnativewindow (ANativeWindow_*, AHardwareBuffer_*)
#   libnativedisplay_objects libnativedisplay (AChoreographer, ASurfaceTexture)
#   graphics_sync            system/core libsync (static)
#   graphics_grallocusage    system/core libgrallocusage (static)
#   graphics_tonemap         libtonemap (static)
#   graphics_shaders         libshaders (static)
#   graphics_blobcache       libEGL_blobCache (static)
#   graphics_ipcrenderbuffer libipcrenderbuffer_static (HWUI's out-of-process
#                            rendering recorder; libgui has its command buffer)
#
# The OBJECT libraries become the shared libraries of the hwui stage
# (aosp/guest/hwui.cmake), which links them with libbinder from the binder
# stage's build files. The core libraries (liblog, libbase, libcutils,
# libutils) are those shared libraries too: graphics_core
# (hwui_deps.cmake).

set(_fn "${AOSP}/frameworks/native")
set(_ui "${_fn}/libs/ui")
set(_g "${_fn}/libs/gui")
set(_nw "${_fn}/libs/nativewindow")
set(_nd "${_fn}/libs/nativedisplay")
set(_graphics "${CMAKE_CURRENT_LIST_DIR}/../guest/graphics")

aconfig_cc_package(libui_flags_aconfig "${_ui}/libui_flags.aconfig")
aconfig_cc_package(egl_flags_aconfig "${_fn}/opengl/libs/EGL/egl_flags.aconfig")

# LibGuiProperties.sysprop (libLibGuiProperties).
set(_gui_sysprop "${CMAKE_CURRENT_BINARY_DIR}/gen/gui_sysprop")
add_custom_command(
  OUTPUT "${_gui_sysprop}/LibGuiProperties.sysprop.h" "${_gui_sysprop}/LibGuiProperties.sysprop.cpp"
  COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_LIST_DIR}/../tools/sysprop_cc.py"
          "${_g}/sysprop/LibGuiProperties.sysprop" "${_gui_sysprop}"
  DEPENDS "${_g}/sysprop/LibGuiProperties.sysprop" "${CMAKE_CURRENT_LIST_DIR}/../tools/sysprop_cc.py"
  COMMENT "Generating LibGuiProperties.sysprop accessors"
  VERBATIM)

add_library(libui_gui_headers INTERFACE)
target_include_directories(libui_gui_headers INTERFACE
  "${_ui}/include" "${_ui}/include_private" "${_ui}/include_types"
  "${_g}/include" "${_fn}/include" "${_fn}/libs/math/include"
  "${_nw}/include" "${_nw}/include-private"
  "${_fn}/libs/nativebase/include" "${_fn}/libs/arect/include"
  "${_nd}/include" "${_nd}/include-private" "${_fn}/libs/input/include"
  "${_fn}/libs/gralloc/types/include" "${_fn}/libs/binderthreadstate/include"
  "${_fn}/opengl/include" "${AOSP}/system/core/libgrallocusage/include"
  "${_fn}/libs/tonemap/include" "${AOSP}/system/core/libsync/include"
  "${AOSP}/system/libhwbinder/include" "${AOSP}/external/fmtlib/include"
  "${AOSP}/hardware/libhardware/include" "${AOSP}/libnativehelper/include_jni"
  "${AOSP}/libnativehelper/header_only_include" "${_gui_sysprop}"
  # Andruna's gralloc host API (andruna/gralloc.h).
  "${_graphics}/include")
target_compile_definitions(libui_gui_headers INTERFACE ANDRUNA DEBUG_ONLY_CODE=0)
target_link_libraries(libui_gui_headers INTERFACE aosp_android graphics_core
  graphics_common_ndk_headers composer3_ndk_headers gui_aidl_cpp_headers
  graphics_common_hidl
  libui_flags_aconfig libgui_flags_aconfig surfaceflinger_flags_aconfig)

# Compile options of these libraries. libui and libgui export their
# classes by default visibility, as on Android.
function(libgui_target target)
  target_link_libraries(${target} PUBLIC libui_gui_headers)
  set_target_properties(${target} PROPERTIES CXX_STANDARD 23)
  target_compile_options(${target} PRIVATE
    "$<$<COMPILE_LANGUAGE:CXX>:SHELL:-include andruna/libcxx_compat.h>"
    "$<$<COMPILE_LANGUAGE:CXX>:SHELL:-include new>"
    # <ui/Rect.h> uses std::round without including <cmath>.
    "$<$<COMPILE_LANGUAGE:CXX>:SHELL:-include cmath>" -Wno-invalid-specialization)
endfunction()

# --- small static libraries -------------------------------------------------
add_library(graphics_sync STATIC "${AOSP}/system/core/libsync/sync.c")
target_include_directories(graphics_sync PUBLIC "${AOSP}/system/core/libsync/include")
target_link_libraries(graphics_sync PRIVATE aosp_android graphics_core)

add_library(graphics_grallocusage STATIC "${AOSP}/system/core/libgrallocusage/GrallocUsageConversion.cpp")
target_include_directories(graphics_grallocusage PUBLIC "${AOSP}/system/core/libgrallocusage/include")
target_link_libraries(graphics_grallocusage PRIVATE libui_gui_headers)

add_library(graphics_tonemap STATIC "${_fn}/libs/tonemap/tonemap.cpp")
libgui_target(graphics_tonemap)

add_library(graphics_shaders STATIC "${_fn}/libs/shaders/shaders.cpp")
libgui_target(graphics_shaders)
target_include_directories(graphics_shaders PUBLIC "${_fn}/libs/shaders/include")
target_link_libraries(graphics_shaders PRIVATE libskia graphics_tonemap)

add_library(graphics_blobcache STATIC)
aosp_sources(graphics_blobcache "${_fn}/opengl/libs/EGL"
  BlobCache.cpp FileBlobCache.cpp MultifileBlobCache.cpp)
libgui_target(graphics_blobcache)
target_include_directories(graphics_blobcache PUBLIC "${_fn}/opengl/libs/EGL")
target_link_libraries(graphics_blobcache PRIVATE egl_flags_aconfig libz)
# BlobCache.cpp uses std::lower_bound without including <algorithm>.
target_compile_options(graphics_blobcache PRIVATE "$<$<COMPILE_LANGUAGE:CXX>:SHELL:-include algorithm>")

add_library(graphics_ipcrenderbuffer STATIC)
aosp_sources(graphics_ipcrenderbuffer "${_fn}/libs/ipcrenderbuffer/src"
  RenderBufferOps.cpp RenderBufferDebugUtils.cpp IPCRecordingCanvas.cpp)
libgui_target(graphics_ipcrenderbuffer)
target_include_directories(graphics_ipcrenderbuffer PUBLIC "${_fn}/libs/ipcrenderbuffer/include")
target_link_libraries(graphics_ipcrenderbuffer PRIVATE libskia)

# --- libui ---------------------------------------------------------------------
add_library(libui_objects OBJECT)
aosp_sources(libui_objects "${_ui}"
  # libui-types
  ColorSpace.cpp Rect.cpp Region.cpp Transform.cpp
  # libui (without Gralloc2.cpp to Gralloc5.cpp, the HIDL and AIDL gralloc
  # HAL clients, which Andruna's back end replaces)
  DebugUtils.cpp DependencyMonitor.cpp DeviceProductInfo.cpp DynamicDisplayInfo.cpp
  Fence.cpp FenceTime.cpp FrameStats.cpp Gralloc.cpp GraphicBuffer.cpp
  GraphicBufferAllocator.cpp GraphicBufferMapper.cpp PictureProfileHandle.cpp
  PixelFormat.cpp PublicFormat.cpp StaticAsserts.cpp)
target_sources(libui_objects PRIVATE "${_graphics}/gralloc/AndrunaGralloc.cpp")
target_include_directories(libui_objects PRIVATE "${_graphics}/gralloc")
libgui_target(libui_objects)
target_link_libraries(libui_objects PUBLIC graphics_sync graphics_grallocusage)

# --- libgui --------------------------------------------------------------------
add_library(libgui_objects OBJECT)
aosp_sources(libgui_objects "${_g}"
  # libgui-sources
  AsyncWorker.cpp BitTube.cpp BLASTBufferQueue.cpp BufferItemConsumer.cpp
  BufferReleaseChannel.cpp Choreographer.cpp CompositorTiming.cpp ConsumerBase.cpp
  CpuConsumer.cpp DebugEGLImageTracker.cpp DisplayEventDispatcher.cpp
  DisplayEventReceiver.cpp FenceMonitor.cpp Flags.cpp GLConsumer.cpp
  GraphicBuffersRegisterInfo.cpp GraphicBuffersUnregisterInfo.cpp
  IGraphicBufferProducer.cpp IProducerListener.cpp ISurfaceComposer.cpp
  ITransactionCompletedListener.cpp LayerMetadata.cpp LayerStatePermissions.cpp
  LayerState.cpp DisplayLuts.cpp OccupancyTracker.cpp StreamSplitter.cpp
  ScreenCaptureResults.cpp Surface.cpp SurfaceControl.cpp SurfaceComposerClient.cpp
  SyncFeatures.cpp TransactionState.cpp VsyncEventData.cpp view/Surface.cpp
  WindowInfosListenerReporter.cpp
  RenderCommandBuffer.cpp RenderCommandBufferProducer.cpp RenderCommandBufferConsumer.cpp
  # libgui_bufferqueue_sources (without bufferqueue/)
  BatchBufferOps.cpp BufferItem.cpp BufferQueue.cpp BufferQueueConsumer.cpp
  BufferQueueCore.cpp BufferQueueHelpers.cpp BufferQueueProducer.cpp
  BufferQueueThreadState.cpp BufferSlot.cpp FrameRateUtils.cpp FrameTimestamps.cpp
  GLConsumerUtils.cpp HdrMetadata.cpp IGraphicBufferProducerFlattenables.cpp
  # libgui_window_info_static
  DisplayInfo.cpp WindowInfo.cpp WindowInfosUpdate.cpp)
target_sources(libgui_objects PRIVATE "${_gui_sysprop}/LibGuiProperties.sysprop.cpp")
libgui_target(libgui_objects)
# libgui's cflags (libui does not use it).
target_compile_definitions(libgui_objects PRIVATE ANDROID_UTILS_REF_BASE_DISABLE_IMPLICIT_CONSTRUCTION
  FMT_CPP_LIB_FILESYSTEM=0)

# --- libnativewindow -------------------------------------------------------------
add_library(libnativewindow_objects OBJECT)
aosp_sources(libnativewindow_objects "${_nw}" AHardwareBuffer.cpp ANativeWindow.cpp)
libgui_target(libnativewindow_objects)

# --- libnativedisplay -------------------------------------------------------------
add_library(libnativedisplay_objects OBJECT)
aosp_sources(libnativedisplay_objects "${_nd}"
  AChoreographer.cpp ADisplay.cpp
  surfacetexture/surface_texture.cpp surfacetexture/SurfaceTexture.cpp
  surfacetexture/ImageConsumer.cpp surfacetexture/EGLConsumer.cpp
  surfacetexture/LegacySurfaceTexture.cpp surfacetexture/LegacyImageConsumer.cpp
  surfacetexture/LegacyEGLConsumer.cpp)
libgui_target(libnativedisplay_objects)
target_compile_definitions(libnativedisplay_objects PRIVATE EGL_EGLEXT_PROTOTYPES GL_GLEXT_PROTOTYPES)
