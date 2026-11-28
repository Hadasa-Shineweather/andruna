// The two libincfs functions libandroidfw's map_ptr (incfs_inline.h) calls,
// for a system without incremental filesystems.
//
// AOSP's libincfs (system/incremental_delivery/incfs/incfs.cpp) talks to the
// incfs kernel driver and links SELinux and BoringSSL; Andruna has no incfs
// mounts (andruna-lx serves no such filesystem), so no file descriptor is
// on one. IncFs_IsIncFsFd checks the filesystem type as libincfs does;
// IncFs_IsFullyLoaded reports that the question does not apply.

#include <errno.h>
#include <sys/vfs.h>

#include <incfs_ndk.h>

#define INCFS_MAGIC_NUMBER 0x5346434e49ul

extern "C" bool IncFs_IsIncFsFd(int fd) {
    struct statfs fs = {};
    if (fstatfs(fd, &fs) != 0) {
        return false;
    }
    return fs.f_type == (decltype(fs.f_type))INCFS_MAGIC_NUMBER;
}

extern "C" IncFsErrorCode IncFs_IsFullyLoaded(int fd) {
    if (!IncFs_IsIncFsFd(fd)) {
        return -ENOTSUP;
    }
    // Unreachable without an incfs mount.
    return -ENOTSUP;
}
