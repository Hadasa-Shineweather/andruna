# external/sqlite: libsqlite as Android builds it (dist/Android.bp,
# "libsqlite": the amalgamation with Android's defaults and ICU, and
# android/Android.bp's libsqlite3_android: the LOCALIZED and UNICODE
# collations and the phone number functions). A static library here,
# linked into libandroid_runtime.so with the database natives
# (aosp/modules/framework_natives.cmake); on Android it is libsqlite.so.
#
# dist/sqlite-default is a symbolic link to the amalgamation the release
# uses (sqlite-autoconf-3500600 at android-17.0.0_r1); the directory is
# named directly so the build does not depend on symbolic links.
#
# Needs icu.cmake (libicuuc_headers, libicui18n_headers) and liblog's
# headers. Included once.

if(TARGET libsqlite)
  return()
endif()

set(_sq "${AOSP}/external/sqlite")
set(_sqd "${_sq}/dist/sqlite-autoconf-3500600")

add_library(libsqlite STATIC
  "${_sqd}/sqlite3.c"
  "${_sq}/android/PhoneNumberUtils.cpp"
  "${_sq}/android/OldPhoneNumberUtils.cpp"
  "${_sq}/android/sqlite3_android.cpp")
target_include_directories(libsqlite PUBLIC "${_sqd}" "${_sq}/android")
target_include_directories(libsqlite PRIVATE
  $<TARGET_PROPERTY:liblog,INTERFACE_INCLUDE_DIRECTORIES>)
# sqlite-minimal-defaults, sqlite-defaults (android target), libsqlite's
# android target and libsqlite3_android's.
target_compile_definitions(libsqlite PRIVATE
  NDEBUG=1 HAVE_USLEEP=1 SQLITE_HAVE_ISNAN SQLITE_DEFAULT_JOURNAL_SIZE_LIMIT=1048576
  SQLITE_THREADSAFE=2 SQLITE_TEMP_STORE=3 SQLITE_POWERSAFE_OVERWRITE=1
  SQLITE_DEFAULT_FILE_FORMAT=4 SQLITE_DEFAULT_AUTOVACUUM=1 SQLITE_ENABLE_DBSTAT_VTAB
  SQLITE_ENABLE_MEMORY_MANAGEMENT=1 SQLITE_ENABLE_FTS3 SQLITE_ENABLE_FTS3_BACKWARDS
  SQLITE_ENABLE_FTS4 SQLITE_OMIT_BUILTIN_TEST SQLITE_OMIT_COMPILEOPTION_DIAGS
  SQLITE_OMIT_LOAD_EXTENSION SQLITE_DEFAULT_FILE_PERMISSIONS=0600 SQLITE_SECURE_DELETE
  SQLITE_ENABLE_BATCH_ATOMIC_WRITE BIONIC_IOCTL_NO_SIGNEDNESS_OVERLOAD
  SQLITE_DEFAULT_LEGACY_ALTER_TABLE SQLITE_ALLOW_ROWID_IN_VIEW SQLITE_ENABLE_BYTECODE_VTAB
  USE_PREAD64 HAVE_MALLOC_H=1 SQLITE_ENABLE_ICU
  # Android links libandroidicu (an unversioned shim) here; Andruna has no
  # libandroidicu and links the ART root's libicuuc and libicui18n, as the
  # runtime's own libraries do.
  ANDROID_LINK_SHARED_ICU4C)
target_compile_options(libsqlite PRIVATE -Wno-unused-parameter -Wno-unused-function
  -Wno-unused-variable -ftrivial-auto-var-init=pattern)
target_link_libraries(libsqlite PUBLIC aosp_android libicuuc_headers libicui18n_headers)
