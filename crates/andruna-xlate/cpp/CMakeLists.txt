# dynarmic (A64 frontend, x64 backend) for andruna-xlate. build.rs
# configures and builds it (target dynarmic) once per pinned commit and
# patch set, and compiles the C interface (xlate_jit.cpp) itself.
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

