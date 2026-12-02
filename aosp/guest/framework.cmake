# Stage framework: the framework's native libraries built so far, as Android
# ELF shared objects, and andruna_app_process (docs/plan/phase2/
# framework-build.md). They link against the ART root's libraries
# (ANDRUNA_ART_ROOT, made by the art stage: liblog, libbase,
# libnativehelper and libc++ are the ones already in the process) and the
# binder stage's (ANDRUNA_SYSTEM_ROOT: libutils, libcutils, libbinder).
#
#   libandroidfw.so         resources (AssetManager2, ApkAssets, ResTable)
#   libandroid_runtime.so   AndroidRuntime and the JNI natives listed in
#                           aosp/modules/framework_natives.cmake, with
#                           libcutils and server_configurable_flags folded in
#   andruna_app_process     AndroidRuntime::start() for one main class
#   libframework-connectivity-jni.so
#                           NetworkUtils' natives without netd
#   libnetd_client.so       bionic's way to netd's DNS proxy, which lx
#                           answers (netd_client_proxy.cpp)
#   libstats_jni.so         StatsLog.writeImpl (framework-statsd): no
#                           statsd, atoms are dropped
#   libframework-connectivity-tiramisu-jni.so
#                           TrafficStats' natives (Connectivity framework-t/jni,
#                           fetched by aosp/framework/build.py), socket
#                           tagging without netd
#   libsoundpool.so         SoundPool's natives on the host's decoders and
#                           WASAPI output (jni/soundpool.cpp, ADR 0114)
#   libmedia_jni.so         MediaPlayer's natives for audio files on the
#                           host's decoders and output (jni/media_player.cpp)
#   libaaudio.so            the NDK's AAudio on the host's WASAPI streams
#   libOpenSLES.so          and its OpenSL ES (media/aaudio.cpp,
#                           media/opensles.cpp, ADR 0114)

set(ANDRUNA_ART_ROOT "" CACHE PATH "The ART root of the art stage (out/guest/<arch>/art-root)")
if(NOT EXISTS "${ANDRUNA_ART_ROOT}/lib64/libnativehelper.so")
  message(FATAL_ERROR "ANDRUNA_ART_ROOT (${ANDRUNA_ART_ROOT}) has no lib64/libnativehelper.so; build the art stage first")
endif()

# ICU (libicuuc, libicui18n) for libandroid_runtime's SQLite.
foreach(n log base nativehelper icuuc icui18n)
  add_library(art_root_${n} SHARED IMPORTED)
  set_target_properties(art_root_${n} PROPERTIES IMPORTED_LOCATION "${ANDRUNA_ART_ROOT}/lib64/lib${n}.so")
endforeach()

# libutils, libcutils and libbinder of the binder stage (aosp/guest/binder).
set(ANDRUNA_SYSTEM_ROOT "" CACHE PATH "The system root of the binder stage (out/guest/<arch>/system-root)")
if(NOT EXISTS "${ANDRUNA_SYSTEM_ROOT}/lib64/libbinder.so")
  message(FATAL_ERROR "ANDRUNA_SYSTEM_ROOT (${ANDRUNA_SYSTEM_ROOT}) has no lib64/libbinder.so; build the binder stage first")
endif()
foreach(n utils cutils binder)
  add_library(system_root_${n} SHARED IMPORTED)
  set_target_properties(system_root_${n} PROPERTIES IMPORTED_LOCATION "${ANDRUNA_SYSTEM_ROOT}/lib64/lib${n}.so")
endforeach()

set(_empty "${CMAKE_CURRENT_BINARY_DIR}/empty.c")
file(WRITE "${_empty}" "")

# A shared object of whole static libraries (after WHOLE), linked like
# Soong links them, against the shared objects before WHOLE.
function(fw_so target soname)
  add_library(${target} SHARED "${_empty}")
  set(shared)
  set(wl)
  set(whole OFF)
  foreach(a ${ARGN})
    if(a STREQUAL "WHOLE")
      set(whole ON)
    elseif(whole)
      list(APPEND wl "$<LINK_LIBRARY:WHOLE_ARCHIVE,${a}>")
    else()
      list(APPEND shared ${a})
    endif()
  endforeach()
  # The shared objects first, so that the static libbase, liblog and
  # libandroidfw the AOSP targets carry are not linked in again.
  target_link_libraries(${target} PRIVATE art_root_log art_root_base art_root_nativehelper
    system_root_utils system_root_cutils ${shared} ${wl})
  set_target_properties(${target} PROPERTIES OUTPUT_NAME "${soname}")
  guest_shared(${target} ${soname})
  target_link_options(${target} PRIVATE -Wl,--no-undefined)
endfunction()

fw_so(androidfw_so libandroidfw.so system_root_binder WHOLE libandroidfw libincfs_utils)
target_link_libraries(androidfw_so PRIVATE libziparchive libz)

fw_so(android_runtime_so libandroid_runtime.so androidfw_so system_root_binder "${SYSLIB}/libdl_android.so"
  art_root_icuuc art_root_icui18n
  WHOLE libandroid_runtime_jni libserver_configurable_flags)
# dlopen of libhwui.so (aosp/guest/graphics/graphics_jni_loader.cpp).
target_link_libraries(android_runtime_so PRIVATE -ldl)
# The input natives link stage input's libinput.so when the system root
# has it (the same condition as in aosp/modules/framework_natives.cmake).
if(EXISTS "${ANDRUNA_SYSTEM_ROOT}/lib64/libinput.so" AND EXISTS "${ANDRUNA_INPUT_HEADERS}/android/os/InputChannelCore.h")
  add_library(system_root_input SHARED IMPORTED)
  set_target_properties(system_root_input PROPERTIES IMPORTED_LOCATION "${ANDRUNA_SYSTEM_ROOT}/lib64/libinput.so")
  target_link_libraries(android_runtime_so PRIVATE system_root_input)
endif()

# TrafficStats' natives, loaded by framework-connectivity-t.jar.
set(ANDRUNA_FRAMEWORK_OUT "${ANDRUNA_ROOT}/out/framework" CACHE PATH "aosp/framework/build.py's output")
set(_ctj "${ANDRUNA_FRAMEWORK_OUT}/deps/packages/modules/Connectivity/framework-t/jni")
if(NOT EXISTS "${_ctj}/android_net_TrafficStats.cpp")
  message(FATAL_ERROR "${_ctj} is missing; run aosp/framework/build.py first")
endif()
add_library(connectivity_t_jni SHARED "${_ctj}/android_net_TrafficStats.cpp" "${_ctj}/onload.cpp"
  "${CMAKE_CURRENT_SOURCE_DIR}/socket_tagging_unavailable.cpp")
target_include_directories(connectivity_t_jni PRIVATE
  "${AOSP}/libnativehelper/include" "${AOSP}/libnativehelper/include_jni"
  "${AOSP}/frameworks/native/include")
target_link_libraries(connectivity_t_jni PRIVATE aosp_android art_root_log art_root_nativehelper)
target_include_directories(connectivity_t_jni PRIVATE
  $<TARGET_PROPERTY:liblog,INTERFACE_INCLUDE_DIRECTORIES>)
set_target_properties(connectivity_t_jni PROPERTIES OUTPUT_NAME "libframework-connectivity-tiramisu-jni.so")
guest_shared(connectivity_t_jni libframework-connectivity-tiramisu-jni.so)
target_link_options(connectivity_t_jni PRIVATE -Wl,--no-undefined)

# NetworkUtils' natives (libframework-connectivity-jni.so, loaded by
# framework-connectivity's android.net.NetworkUtils): no netd; one network,
# Windows' default (ADR 0095).
add_library(connectivity_jni SHARED "${CMAKE_CURRENT_SOURCE_DIR}/connectivity_jni_no_netd.cpp")
target_link_libraries(connectivity_jni PRIVATE aosp_android art_root_log art_root_nativehelper)
target_include_directories(connectivity_jni PRIVATE
  "${AOSP}/libnativehelper/include" "${AOSP}/libnativehelper/include_jni"
  $<TARGET_PROPERTY:liblog,INTERFACE_INCLUDE_DIRECTORIES>)
set_target_properties(connectivity_jni PROPERTIES OUTPUT_NAME "libframework-connectivity-jni.so")
guest_shared(connectivity_jni libframework-connectivity-jni.so)
target_link_options(connectivity_jni PRIVATE -Wl,--no-undefined)

# netd's client (libnetd_client.so, loaded by libc at start): name lookups
# go to the DNS proxy lx answers at /dev/socket/dnsproxyd.
add_library(netd_client SHARED "${CMAKE_CURRENT_SOURCE_DIR}/netd_client_proxy.cpp")
target_link_libraries(netd_client PRIVATE aosp_android)
target_compile_options(netd_client PRIVATE -fvisibility=hidden)
set_target_properties(netd_client PROPERTIES OUTPUT_NAME "libnetd_client.so")
guest_shared(netd_client libnetd_client.so)
target_link_options(netd_client PRIVATE -Wl,--no-undefined)

# StatsLog's natives (libstats_jni.so, loaded by framework-statsd's
# android.util.StatsLog): no statsd, atoms are dropped.
add_library(stats_jni SHARED "${CMAKE_CURRENT_SOURCE_DIR}/stats_jni_dropped.cpp")
target_link_libraries(stats_jni PRIVATE aosp_android art_root_log)
target_include_directories(stats_jni PRIVATE
  "${AOSP}/libnativehelper/include_jni"
  $<TARGET_PROPERTY:liblog,INTERFACE_INCLUDE_DIRECTORIES>)
set_target_properties(stats_jni PROPERTIES OUTPUT_NAME "libstats_jni.so")
guest_shared(stats_jni libstats_jni.so)
target_link_options(stats_jni PRIVATE -Wl,--no-undefined)

# SoundPool's and MediaPlayer's natives on the host's decoders and output
# (ADR 0114; aosp/guest/jni/soundpool.cpp, media_player.cpp).
foreach(t soundpool media_jni)
  if(t STREQUAL "soundpool")
    set(_src "${CMAKE_CURRENT_SOURCE_DIR}/jni/soundpool.cpp")
  else()
    set(_src "${CMAKE_CURRENT_SOURCE_DIR}/jni/media_player.cpp")
  endif()
  add_library(${t}_none SHARED "${_src}")
  target_link_libraries(${t}_none PRIVATE aosp_android art_root_log art_root_nativehelper)
  target_include_directories(${t}_none PRIVATE
    "${AOSP}/libnativehelper/include_jni" "${AOSP}/libnativehelper/include"
    "${AOSP}/libnativehelper/include_platform_header_only"
    "${CMAKE_CURRENT_SOURCE_DIR}/media"
    $<TARGET_PROPERTY:liblog,INTERFACE_INCLUDE_DIRECTORIES>)
  set_target_properties(${t}_none PROPERTIES OUTPUT_NAME "lib${t}.so")
  guest_shared(${t}_none lib${t}.so)
  target_link_options(${t}_none PRIVATE -Wl,--no-undefined)
endforeach()

# The NDK's audio libraries on the host's WASAPI streams (ADR 0114;
# aosp/guest/media/andruna_audio.h). Their host functions are weak: the
# libraries load without the host and report no audio service.
foreach(t aaudio OpenSLES)
  if(t STREQUAL "aaudio")
    set(_src "${CMAKE_CURRENT_SOURCE_DIR}/media/aaudio.cpp")
  else()
    set(_src "${CMAKE_CURRENT_SOURCE_DIR}/media/opensles.cpp")
  endif()
  # native_player.cpp: the players register with the audio service over
  # Binder (ADR 0115), with the binder stage's libbinder.
  add_library(${t} SHARED "${_src}" "${CMAKE_CURRENT_SOURCE_DIR}/media/native_player.cpp")
  target_include_directories(${t} PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/media"
    "${AOSP}/frameworks/native/libs/binder/include"
    $<TARGET_PROPERTY:libandroid_runtime_jni,INTERFACE_INCLUDE_DIRECTORIES>)
  target_compile_definitions(${t} PRIVATE ANDROID_UTILS_REF_BASE_DISABLE_IMPLICIT_CONSTRUCTION)
  # libbinder is built without RTTI.
  target_compile_options(${t} PRIVATE -fno-rtti)
  target_link_libraries(${t} PRIVATE aosp_android system_root_binder system_root_utils
    art_root_log)
  target_compile_options(${t} PRIVATE -fvisibility=hidden)
  set_target_properties(${t} PROPERTIES OUTPUT_NAME "lib${t}.so")
  guest_shared(${t} lib${t}.so)
  target_link_options(${t} PRIVATE -Wl,--no-undefined)
endforeach()

add_executable(andruna_app_process "${CMAKE_CURRENT_SOURCE_DIR}/andruna_app_process.cpp")
# Only the headers of the static libraries: their code is in the .so files.
foreach(lib libandroid_runtime_jni libutils_framework)
  target_include_directories(andruna_app_process PRIVATE
    $<TARGET_PROPERTY:${lib},INTERFACE_INCLUDE_DIRECTORIES>)
endforeach()
target_compile_definitions(andruna_app_process PRIVATE ANDROID_UTILS_REF_BASE_DISABLE_IMPLICIT_CONSTRUCTION)
target_compile_options(andruna_app_process PRIVATE -fno-rtti)
target_link_libraries(andruna_app_process PRIVATE aosp_android android_runtime_so androidfw_so
  system_root_utils system_root_cutils art_root_log art_root_base art_root_nativehelper)
# Andruna: --application starts the Binder thread pool of framework
# processes (the system server, ActivityThread) with the binder stage's
# libbinder.
target_link_libraries(andruna_app_process PRIVATE system_root_binder)
target_include_directories(andruna_app_process PRIVATE "${AOSP}/frameworks/native/libs/binder/include")
target_compile_definitions(andruna_app_process PRIVATE ANDRUNA_APP_PROCESS_BINDER=1)
guest_executable(andruna_app_process)

set(FW_OUT "${CMAKE_BINARY_DIR}/out")
add_custom_target(framework_install ALL
  COMMAND "${CMAKE_COMMAND}" -E make_directory "${FW_OUT}"
  COMMAND "${CMAKE_COMMAND}" -E copy_if_different
    $<TARGET_FILE:androidfw_so> $<TARGET_FILE:android_runtime_so>
    $<TARGET_FILE:andruna_app_process> $<TARGET_FILE:connectivity_t_jni>
    $<TARGET_FILE:stats_jni> $<TARGET_FILE:connectivity_jni> $<TARGET_FILE:soundpool_none>
    $<TARGET_FILE:media_jni_none> $<TARGET_FILE:aaudio> $<TARGET_FILE:OpenSLES>
    $<TARGET_FILE:netd_client> "${FW_OUT}"
  DEPENDS androidfw_so android_runtime_so andruna_app_process connectivity_t_jni stats_jni
    connectivity_jni soundpool_none media_jni_none aaudio OpenSLES netd_client
  VERBATIM)
