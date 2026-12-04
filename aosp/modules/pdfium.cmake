# PDFium for PdfRenderer (docs/decisions/0168-pdf-rendering-with-pdfium.md),
# as Android builds it for the MediaProvider module, as static libraries of
# the guest stage framework:
#
#   libpdfium_static    external/pdfium     libpdfium_static of its Android.bp:
#                                           every libpdfium-* module (BSD-3-Clause;
#                                           AGG 2.3, lcms2 MIT, OpenJPEG
#                                           BSD-2-Clause in third_party/)
#   libft2_pdf          external/freetype   FreeType (FTL), with PNG glyphs
#   libpng_pdf          external/libpng     (libpng license)
#   libjpeg_pdf         external/libjpeg-turbo (IJG, BSD-3-Clause)
#
# FreeType, libpng and libjpeg are the modules the hwui stage builds for Skia
# (skia_deps.cmake); they are built here again under their own names so that
# the two stages keep separate inputs. libz is libz.cmake's; ICU is the NDK's
# libicu, as Android's libpdfium links it: icu.cmake's libicu_ndk_headers,
# and the ART root's libicu.so at link time.
#
# Sources and flags come from the Android.bp files (blueprint.py); pdfium's
# own flags (-fexceptions, -fvisibility=hidden, gnu++20) are kept.

include("${CMAKE_CURRENT_LIST_DIR}/../cmake/blueprint.cmake")
if(ANDRUNA_ARCH STREQUAL "x64")
  set(BP_ARCH x86_64)
else()
  set(BP_ARCH arm64)
endif()

set(_pdfium_modules
  fpdfsdk/Android.bp:libpdfium-fpdfsdk
  fpdfsdk/formfiller/Android.bp:libpdfium-formfiller
  fpdfsdk/pwl/Android.bp:libpdfium-pwl
  constants/Android.bp:libpdfium-constants
  core/fdrm/Android.bp:libpdfium-fdrm
  core/fpdfapi/cmaps/Android.bp:libpdfium-cmaps
  core/fpdfapi/edit/Android.bp:libpdfium-edit
  core/fpdfapi/font/Android.bp:libpdfium-font
  core/fpdfapi/page/Android.bp:libpdfium-page
  core/fpdfapi/parser/Android.bp:libpdfium-parser
  core/fpdfapi/render/Android.bp:libpdfium-render
  core/fpdfdoc/Android.bp:libpdfium-fpdfdoc
  core/fpdftext/Android.bp:libpdfium-fpdftext
  core/fxcodec/Android.bp:libpdfium-fxcodec
  core/fxcrt/Android.bp:libpdfium-fxcrt
  core/fxge/Android.bp:libpdfium-fxge
  fxjs/Android.bp:libpdfium-fxjs
  third_party/Android.bp:libpdfium-agg
  third_party/Android.bp:libpdfium-lcms2
  third_party/Android.bp:libpdfium-libopenjpeg2
  third_party/Android.bp:libpdfium-skia_shared
  third_party/Android.bp:libpdfium-third_party-base)
set(_bp_modules)
foreach(m ${_pdfium_modules})
  list(APPEND _bp_modules "external/pdfium/${m}")
endforeach()
list(APPEND _bp_modules
  external/freetype/Android.bp:libft2
  external/libpng/Android.bp:libpng
  external/libjpeg-turbo/Android.bp:libjpeg)
bp_read(pdfium ARCH ${BP_ARCH} READ external/pdfium/Android.bp MODULES ${_bp_modules})

set(_ext "${AOSP}/external")
set(_pdf_saved_base "${ANDRUNA_BP_BASE_OPTIONS}")
set(_pdf_saved_late "${ANDRUNA_BP_LATE_OPTIONS}")
# Module flags come after aosp_android's; -w and no -Werror as elsewhere.
set(ANDRUNA_BP_BASE_OPTIONS)
set(ANDRUNA_BP_LATE_OPTIONS -w -Wno-error)

# --- libpng_pdf, libft2_pdf, libjpeg_pdf --------------------------------------
bp_object(libpng_pdf_obj libpng)
target_include_directories(libpng_pdf_obj PRIVATE "${_ext}/zlib")
target_link_libraries(libpng_pdf_obj PUBLIC aosp_android)
add_library(libpng_pdf STATIC $<TARGET_OBJECTS:libpng_pdf_obj>)
target_include_directories(libpng_pdf PUBLIC "${_ext}/libpng")
target_link_libraries(libpng_pdf PUBLIC aosp_android libz)

bp_object(libft2_pdf_obj libft2)
target_include_directories(libft2_pdf_obj PRIVATE "${_ext}/libpng" "${_ext}/zlib")
target_link_libraries(libft2_pdf_obj PUBLIC aosp_android)
add_library(libft2_pdf STATIC $<TARGET_OBJECTS:libft2_pdf_obj>)
target_include_directories(libft2_pdf PUBLIC "${_ext}/freetype/include")
target_link_libraries(libft2_pdf PUBLIC aosp_android libpng_pdf libz)

# On x86_64 Android assembles libjpeg-turbo's SIMD routines with NASM, which
# the guest toolchain does not have: x64 uses jsimd_none.c (portable C), as
# the hwui stage does (skia_deps.cmake). arm64 keeps the NEON intrinsics.
if(BP_ARCH STREQUAL "x86_64")
  set(_jpeg_excl)
  foreach(s ${BP_libjpeg_SRCS})
    if(s MATCHES "/simd/")
      get_filename_component(n "${s}" NAME)
      list(APPEND _jpeg_excl "simd/x86_64/${n}")
    endif()
  endforeach()
  bp_object(libjpeg_pdf_obj libjpeg EXCLUDE ${_jpeg_excl}
    SOURCES "${_ext}/libjpeg-turbo/jsimd_none.c")
  target_compile_options(libjpeg_pdf_obj PRIVATE -UWITH_SIMD)
else()
  bp_object(libjpeg_pdf_obj libjpeg)
endif()
target_link_libraries(libjpeg_pdf_obj PUBLIC aosp_android)
add_library(libjpeg_pdf STATIC $<TARGET_OBJECTS:libjpeg_pdf_obj>)
target_include_directories(libjpeg_pdf PUBLIC "${_ext}/libjpeg-turbo")
target_link_libraries(libjpeg_pdf PUBLIC aosp_android)

# --- libpdfium_static -----------------------------------------------------------
set(_pdfium_objs)
foreach(m ${_pdfium_modules})
  string(REGEX REPLACE "^.*:" "" name "${m}")
  string(REPLACE "-" "_" var "${name}")
  bp_object(${var}_obj ${var}
    INCLUDES "${_ext}/libjpeg-turbo" "${_ext}/zlib" "${_ext}/freetype/include")
  get_target_property(_type ${var}_obj TYPE)
  if(_type STREQUAL "OBJECT_LIBRARY")
    target_link_libraries(${var}_obj PUBLIC aosp_android libicu_ndk_headers)
    # The NDK's uconfig_local.h includes android/log.h.
    target_include_directories(${var}_obj PRIVATE
      $<TARGET_PROPERTY:liblog,INTERFACE_INCLUDE_DIRECTORIES>)
    set_target_properties(${var}_obj PROPERTIES CXX_STANDARD 20 CXX_EXTENSIONS ON)
    list(APPEND _pdfium_objs $<TARGET_OBJECTS:${var}_obj>)
  endif()
endforeach()
add_library(libpdfium_static STATIC ${_pdfium_objs})
target_include_directories(libpdfium_static PUBLIC "${_ext}/pdfium/public" "${_ext}/pdfium")
target_link_libraries(libpdfium_static PUBLIC aosp_android libft2_pdf libjpeg_pdf libz)

set(ANDRUNA_BP_BASE_OPTIONS "${_pdf_saved_base}")
set(ANDRUNA_BP_LATE_OPTIONS "${_pdf_saved_late}")
