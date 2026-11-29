// The NDK's socket tagging calls (android/multinetwork.h) for
// libframework-connectivity-tiramisu-jni.so (TrafficStats). On Android they
// go to netd, which tags the socket in its eBPF traffic accounting maps.
// Andruna has no netd and no per-UID traffic accounting, so tagging fails
// with ENOSYS, as the call does where netd cannot do it; TrafficStats'
// socket tagger logs the failure and the socket is used untagged.

#include <android/multinetwork.h>
#include <errno.h>

extern "C" int android_tag_socket_with_uid(int, uint32_t, uid_t) {
    return -ENOSYS;
}

extern "C" int android_tag_socket(int, uint32_t) {
    return -ENOSYS;
}

extern "C" int android_untag_socket(int) {
    return -ENOSYS;
}
