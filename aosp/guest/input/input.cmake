# Stage input: libinput (frameworks/native/libs/input) as Android ELF, on
# the libraries of stage binder (docs/plan/phase3/input-framework.md):
#
#   libinput.so     InputTransport (InputChannel, InputPublisher,
#                   InputConsumer, InputConsumerNoResampling, Resampler),
#                   Input (KeyEvent, MotionEvent, PointerCoords),
#                   InputDevice, KeyCharacterMap, KeyLayoutMap,
#                   VirtualKeyMap, VelocityTracker, VelocityControl and
#                   their helpers, with libui-types (Transform) and the
#                   AIDL types inputconstants and InputChannelCore
#   input test programs in aosp/guest/input/tests (one per .cpp file)
#
# Included by binder/binder.cmake's stage (aosp/guest/CMakeLists.txt), so
# binder_so, binder_utils_so and the aidl_cpp / binder_aconfig helpers are
# defined. Departures from Android.bp, each for a library Andruna does not
# have:
#   - InputVerifier.cpp (a Rust library behind a cxx bridge) is replaced by
#     input_verifier.cpp: the publisher-side verifier accepts every event.
#     It is off by default on Android too (debug.input.verify_events); the
#     compositor is the publisher of app windows.
#   - The motion predictor (TensorFlow Lite), KeyboardClassifier (Rust)
#     and DisplayTopologyGraph are not built: no app-visible input path of
#     a window uses them (MotionPredictor is a separate framework class).
#   - statslog atoms are not reported (statslog_input.h is Andruna's, with
#     the one atom InputConsumer reports); kernel configs are empty, so key
#     layout lines that require a kernel config are not used (no Andruna
#     layout has them).
#   - rust/cxx.h is Andruna's minimal header: the types InputVerifier.h
#     names (rust::Box) without the cxx library.

set(_in "${_fn}/libs/input")
set(_ihere "${CMAKE_CURRENT_LIST_DIR}")

# --- generated sources ----------------------------------------------------------
binder_aconfig(input_flags "${_in}/input_flags.aconfig")

# input.h-labels.h (system/core/toolbox, genrule toolbox_input_labels) from
# the kernel's input event codes.
set(_lbl "${_gen}/input_labels")
file(MAKE_DIRECTORY "${_lbl}")
set(_kin "${AOSP}/bionic/libc/kernel/uapi/linux")
add_custom_command(
  OUTPUT "${_lbl}/input.h-labels.h"
  COMMAND "${Python3_EXECUTABLE}" "${_ihere}/stdout_to.py" "${_lbl}/input.h-labels.h"
          "${AOSP}/system/core/toolbox/generate-input.h-labels.py"
          "${_kin}/input.h" "${_kin}/input-event-codes.h"
  DEPENDS "${AOSP}/system/core/toolbox/generate-input.h-labels.py" "${_ihere}/stdout_to.py"
  VERBATIM)
add_custom_target(input_labels_gen DEPENDS "${_lbl}/input.h-labels.h")

# --- libinput.so -------------------------------------------------------------------
add_library(input_so SHARED)
aosp_sources(input_so "${_in}"
  AccelerationCurve.cpp CoordinateFilter.cpp Input.cpp InputConsumer.cpp
  InputConsumerNoResampling.cpp InputDevice.cpp InputEventLabels.cpp InputTransport.cpp
  KeyCharacterMap.cpp KeyLayoutMap.cpp Keyboard.cpp OneEuroFilter.cpp PrintTools.cpp
  PropertyMap.cpp Resampler.cpp TouchVideoFrame.cpp VelocityControl.cpp
  VelocityTracker.cpp VirtualKeyMap.cpp)
# libui-types (Transform, and the Rect and Region it uses).
set(_ui "${_fn}/libs/ui/Transform.cpp" "${_fn}/libs/ui/Rect.cpp" "${_fn}/libs/ui/Region.cpp")
target_sources(input_so PRIVATE ${_ui}
  "${_ihere}/input_verifier.cpp" "${_ihere}/kernel_configs.cpp")
add_dependencies(input_so input_labels_gen)
# libui-types: math/half.h specializes std::is_floating_point (an error
# in the newer libc++, a warning in AOSP's), ui/Rect.h relies on <cmath>
# arriving transitively.
set_source_files_properties(${_ui} PROPERTIES
  COMPILE_OPTIONS "-Wno-invalid-specialization;-include;cmath")
# inputconstants (aidl_interface, cpp backend) and InputChannelCore
# (iinputflinger_aidl_lib_static's parcelable).
aidl_cpp(input_so "${_gen}/input/h" "${_gen}/input/src"
  INCLUDES "${_in}" "${_fn}/aidl/binder"
  FILES "${_in}"
    android/os/IInputConstants.aidl android/os/InputConfig.aidl
    android/os/InputEventInjectionResult.aidl android/os/InputEventInjectionSync.aidl
    android/os/MotionEventFlag.aidl android/os/PointerCaptureMode.aidl
    android/os/PointerIconType.aidl android/os/InputChannelCore.aidl)
target_include_directories(input_so PUBLIC
  "${_ihere}/include"
  "${_fn}/include"
  "${_fn}/libs/ui/include" "${_fn}/libs/ui/include_types" "${_fn}/libs/ui/include_private"
  "${_fn}/libs/math/include" "${_fn}/libs/arect/include"
  "${_fn}/libs/nativewindow/include" "${_fn}/libs/nativebase/include"
  "${AOSP}/libnativehelper/include_jni"
  "${AOSP}/system/core/libcutils/include" "${AOSP}/system/libbase/include")
target_include_directories(input_so PRIVATE "${_lbl}" "${_in}")
# libbase's and fmtlib's headers (their code is in libbase.so).
target_include_directories(input_so PUBLIC
  $<TARGET_PROPERTY:libbase,INTERFACE_INCLUDE_DIRECTORIES>
  $<TARGET_PROPERTY:fmtlib,INTERFACE_INCLUDE_DIRECTORIES>)
target_compile_definitions(input_so PRIVATE ANDROID_UTILS_REF_BASE_DISABLE_IMPLICIT_CONSTRUCTION)
target_compile_options(input_so PRIVATE -Wno-unused-parameter)
target_link_libraries(input_so PUBLIC binder_defaults binder_so binder_utils_so)
target_link_libraries(input_so PRIVATE input_flags liblog_headers_guest binder_base_so
  binder_cutils_so binder_log_so)
set_target_properties(input_so PROPERTIES OUTPUT_NAME libinput.so)
guest_shared(input_so libinput.so)
target_link_options(input_so PRIVATE -Wl,--no-undefined)

# --- test programs (aosp/guest/input/tests) ------------------------------------------
file(GLOB _itests "${_ihere}/tests/*.cpp")
foreach(s ${_itests})
  get_filename_component(n "${s}" NAME_WE)
  add_executable(${n} "${s}")
  target_compile_definitions(${n} PRIVATE ANDROID_UTILS_REF_BASE_DISABLE_IMPLICIT_CONSTRUCTION)
  target_link_libraries(${n} PRIVATE input_so binder_defaults binder_so binder_utils_so
    binder_base_so binder_cutils_so binder_log_so input_flags)
  target_compile_options(${n} PRIVATE -UNDEBUG)
  guest_executable(${n})
endforeach()

# --- andruna_inputd (aosp/guest/input/inputd, ADR 0054) ---------------------------------
# Transaction codes of the framework interfaces it serves and calls, from
# their .aidl files.
set(_codes "${_gen}/inputd_codes")
file(MAKE_DIRECTORY "${_codes}")
set(_jv "${_fb}/core/java")
set(_code_outs)
foreach(spec
    "android/hardware/input/IInputManager.aidl|input_manager"
    "com/android/internal/view/IInputMethodManager.aidl|input_method_manager"
    "com/android/internal/inputmethod/IRemoteInputConnection.aidl|remote_input_connection"
    "com/android/internal/inputmethod/IInputMethodClient.aidl|input_method_client"
    "android/hardware/input/IInputDevicesChangedListener.aidl|input_devices_changed_listener")
  string(REPLACE "|" ";" parts "${spec}")
  list(GET parts 0 aidl)
  list(GET parts 1 ns)
  get_filename_component(stem "${aidl}" NAME_WE)
  set(out "${_codes}/${stem}_codes.h")
  add_custom_command(OUTPUT "${out}"
    COMMAND "${Python3_EXECUTABLE}" "${_ihere}/aidl_codes.py" "${_jv}/${aidl}" "${out}" "${ns}"
    DEPENDS "${_jv}/${aidl}" "${_ihere}/aidl_codes.py"
    VERBATIM)
  list(APPEND _code_outs "${out}")
endforeach()
add_custom_target(inputd_codes DEPENDS ${_code_outs})

add_executable(andruna_inputd "${_ihere}/inputd/inputd.cpp")
add_dependencies(andruna_inputd inputd_codes)
target_include_directories(andruna_inputd PRIVATE "${_codes}")
target_compile_definitions(andruna_inputd PRIVATE ANDROID_UTILS_REF_BASE_DISABLE_IMPLICIT_CONSTRUCTION)
target_link_libraries(andruna_inputd PRIVATE input_so binder_defaults binder_so binder_utils_so
  binder_base_so binder_cutils_so binder_log_so)
guest_executable(andruna_inputd)
# The test programs use the same codes.
foreach(s ${_itests})
  get_filename_component(n "${s}" NAME_WE)
  add_dependencies(${n} inputd_codes)
  target_include_directories(${n} PRIVATE "${_codes}")
endforeach()
