# The JIT library of andruna-xlate: dynarmic (A64 frontend, x64 backend)
# and the C interface in xlate_jit.cpp. build.rs configures and builds it.
cmake_minimum_required(VERSION 3.16)
project(andruna_xlate_jit C CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

set(DYNARMIC_FRONTENDS "A64" CACHE STRING "" FORCE)
set(DYNARMIC_TESTS OFF CACHE BOOL "" FORCE)
set(DYNARMIC_WARNINGS_AS_ERRORS OFF CACHE BOOL "" FORCE)
set(DYNARMIC_USE_BUNDLED_EXTERNALS ON CACHE BOOL "" FORCE)
set(DYNARMIC_USE_PRECOMPILED_HEADERS OFF CACHE BOOL "" FORCE)
set(BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)

add_subdirectory(${DYNARMIC_SOURCE_DIR} dynarmic EXCLUDE_FROM_ALL)

add_library(andruna_xlate_jit STATIC xlate_jit.cpp)
target_link_libraries(andruna_xlate_jit PRIVATE dynarmic)
