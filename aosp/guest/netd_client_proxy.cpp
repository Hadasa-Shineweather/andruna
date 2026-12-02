// Andruna: libnetd_client.so, which bionic's libc loads when it starts
// (bionic/libc/bionic/NetdClient.cpp, netdClientInitImpl) to reach netd.
// Andruna has no netd: an app's sockets use Windows' network stack (ADR
// 0100), and lx answers netd's DNS proxy protocol at /dev/socket/dnsproxyd
// from Windows' resolver (crates/andruna-lx/src/inet/dns.rs).
//
// bionic's getaddrinfo, gethostbyname and gethostbyaddr ask that proxy only
// through the dispatch entry this library fills in (dnsOpenProxy). Without
// the library the entry returns -1, and bionic falls back to its own
// resolver, which has no name servers (netd gives them on Android): every
// name lookup of an app (java.net.InetAddress, OkHttp, the platform's
// HttpURLConnection) times out and fails with EAI_NODATA.
//
// So this library provides what reaches the proxy, as netd's client does:
// - dnsOpenProxy: a stream connection to /dev/socket/dnsproxyd, or -1 (and
//   bionic's own resolver) when ANDROID_DNS_MODE is "local", as on Android;
// - netIdForResolv: the network id as given (one network, ADR 0095).
// The socket calls (accept4, connect, socket, send*) keep libc's own: there
// is no netd to mark sockets for.

#include <errno.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

namespace {

int dnsOpenProxy() {
    const char* mode = getenv("ANDROID_DNS_MODE");
    if (mode != nullptr && strcmp(mode, "local") == 0) {
        errno = ENOSYS;
        return -1;
    }
    int s = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (s < 0) {
        return -1;
    }
    sockaddr_un addr = {};
    addr.sun_family = AF_UNIX;
    static const char kPath[] = "/dev/socket/dnsproxyd";
    memcpy(addr.sun_path, kPath, sizeof(kPath));
    if (connect(s, reinterpret_cast<const sockaddr*>(&addr), sizeof(addr)) != 0) {
        int e = errno;
        close(s);
        errno = e;
        return -1;
    }
    return s;
}

unsigned netIdForResolv(unsigned netId) {
    return netId;
}

}  // namespace

extern "C" __attribute__((visibility("default"))) void netdClientInitDnsOpenProxy(
        int (**function)()) {
    if (function != nullptr) {
        *function = dnsOpenProxy;
    }
}

extern "C" __attribute__((visibility("default"))) void netdClientInitNetIdForResolv(
        unsigned (**function)(unsigned)) {
    if (function != nullptr) {
        *function = netIdForResolv;
    }
}
