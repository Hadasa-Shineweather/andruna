# frameworks/native libui and libgui for the guest (ANDRUNA_AOSP_GRAPHICS),
# first step: compile checks (docs/plan/phase3/hwui.md, part 2).
#
# Targets:
#   libui_gui_headers  include directories of libui, libgui and the
#                      platform headers they use, with the generated
#                      graphics headers (hwui_gen.cmake, ADR 0061)
#   libui_probe        libui's and libui-types' sources (Android.bp libui)
#   libgui_probe       libgui's sources (libgui-sources, libgui_bufferqueue_sources,
#                      libgui_window_info_static) without the HIDL
#                      bufferqueue bridges (bufferqueue/1.0, bufferqueue/2.0)
#
# The probes are OBJECT libraries outside the default build: CI compiles
# them with `ninja -k 0` and reports what compiles. Neither is linked yet.

set(_fn "${AOSP}/frameworks/native")
set(_ui "${_fn}/libs/ui")
set(_g "${_fn}/libs/gui")

aconfig_cc_package(libui_flags_aconfig "${_ui}/libui_flags.aconfig")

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
  "${_fn}/libs/nativewindow/include" "${_fn}/libs/nativewindow/include-private"
  "${_fn}/libs/nativebase/include" "${_fn}/libs/arect/include"
  "${_fn}/libs/nativedisplay/include" "${_fn}/libs/input/include"
  "${_fn}/libs/gralloc/types/include" "${_fn}/libs/binderthreadstate/include"
  "${_fn}/opengl/include" "${AOSP}/system/core/libgrallocusage/include"
  "${_fn}/libs/tonemap/include" "${AOSP}/system/core/libsync/include"
  "${AOSP}/system/libhwbinder/include" "${AOSP}/external/fmtlib/include"
  "${AOSP}/hardware/libhardware/include" "${_gui_sysprop}")
target_compile_definitions(libui_gui_headers INTERFACE ANDRUNA DEBUG_ONLY_CODE=0)
target_link_libraries(libui_gui_headers INTERFACE aosp_android
  graphics_common_ndk_headers composer3_ndk_headers gui_aidl_cpp_headers
  graphics_common_hidl
  libui_flags_aconfig libgui_flags_aconfig surfaceflinger_flags_aconfig)

function(libgui_target target)
  target_link_libraries(${target} PUBLIC libui_gui_headers)
  set_target_properties(${target} PROPERTIES CXX_STANDARD 23)
  target_compile_options(${target} PRIVATE -fvisibility=hidden
    "$<$<COMPILE_LANGUAGE:CXX>:SHELL:-include andruna/libcxx_compat.h>"
    "$<$<COMPILE_LANGUAGE:CXX>:SHELL:-include new>"
    # <ui/Rect.h> uses std::round without including <cmath>.
    "$<$<COMPILE_LANGUAGE:CXX>:SHELL:-include cmath>" -Wno-invalid-specialization)
endfunction()

add_library(libui_probe OBJECT)
aosp_sources(libui_probe "${_ui}"
  # libui-types
  ColorSpace.cpp Rect.cpp Region.cpp Transform.cpp
  # libui
  # (without Gralloc2.cpp to Gralloc5.cpp, the HIDL and AIDL gralloc HAL
  # clients, which the allocator back end of ADR 0062 replaces)
  DebugUtils.cpp DependencyMonitor.cpp DeviceProductInfo.cpp DynamicDisplayInfo.cpp
  Fence.cpp FenceTime.cpp FrameStats.cpp Gralloc.cpp GraphicBuffer.cpp
  GraphicBufferAllocator.cpp GraphicBufferMapper.cpp PictureProfileHandle.cpp
  PixelFormat.cpp PublicFormat.cpp StaticAsserts.cpp)
libgui_target(libui_probe)

add_library(libgui_probe OBJECT)
aosp_sources(libgui_probe "${_g}"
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
target_sources(libgui_probe PRIVATE "${_gui_sysprop}/LibGuiProperties.sysprop.cpp")
libgui_target(libgui_probe)
# libgui's cflags (libui does not use it).
target_compile_definitions(libgui_probe PRIVATE ANDROID_UTILS_REF_BASE_DISABLE_IMPLICIT_CONSTRUCTION)
