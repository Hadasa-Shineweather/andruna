// Andruna: libframework-connectivity-jni.so, which android.net.NetworkUtils
// (framework-connectivity, compiled into framework.jar) loads in its static
// initializer. On Android these natives go to netd through libnetd_client:
// binding the process or a socket to a network, DNS queries on a given
// network, eBPF socket filters. Andruna has no netd; an app's sockets use
// Windows' network stack and its default route (ADR 0095). So:
//
// - There is at most one network, the default one (netId 100, the system
//   server's connectivity service, java/services ConnectivityService.NET_ID),
//   present when sysd's property andruna.net.default is "100" (Windows had a
//   network when sysd started the framework). Binding the process, its DNS
//   or a socket to it or to "unspecified" succeeds and changes nothing;
//   binding to any other network fails with ENONET, as netd answers for a
//   network that does not exist.
// - DNS queries on a chosen network (DnsResolver's raw queries), eBPF
//   socket filters, TCP repair windows and socket cookies are not available:
//   the calls fail with the errno Linux gives for an unsupported operation,
//   as Java callers expect from these natives.
// - setsockoptBytes is the plain setsockopt.

#include <android/file_descriptor_jni.h>
#include <android/log.h>
#include <errno.h>
#include <jni.h>
#include <nativehelper/JNIHelp.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/system_properties.h>
#include <sys/utsname.h>

#include <atomic>

namespace {

constexpr jint kDefaultNetId = 100;
// android.net.Network.getNetworkHandle(): (netId << 32) | HANDLE_MAGIC.
constexpr jlong kHandleMagic = 0xcafed00dL;
constexpr jlong kDefaultHandle = (static_cast<jlong>(kDefaultNetId) << 32) | kHandleMagic;
constexpr jlong kUnspecified = 0;

std::atomic<jlong> gProcessNetwork{kUnspecified};

bool networkExists() {
    char v[PROP_VALUE_MAX] = {};
    __system_property_get("andruna.net.default", v);
    return strcmp(v, "100") == 0;
}

bool known(jlong handle) {
    return handle == kUnspecified || (handle == kDefaultHandle && networkExists());
}

int fdOf(JNIEnv* env, jobject javaFd) {
    return AFileDescriptor_getFd(env, javaFd);
}

jboolean bindProcessToNetworkHandle(JNIEnv*, jclass, jlong handle) {
    if (!known(handle)) {
        errno = ENONET;
        return JNI_FALSE;
    }
    gProcessNetwork.store(handle);
    return JNI_TRUE;
}

jlong getBoundNetworkHandleForProcess(JNIEnv*, jclass) {
    return gProcessNetwork.load();
}

jboolean bindProcessToNetworkForHostResolution(JNIEnv*, jclass, jint netId) {
    return netId == 0 || (netId == kDefaultNetId && networkExists()) ? JNI_TRUE : JNI_FALSE;
}

jint bindSocketToNetworkHandle(JNIEnv*, jclass, jobject, jlong handle) {
    return known(handle) ? 0 : -ENONET;
}

void attachDropAllBPFFilter(JNIEnv* env, jclass, jobject) {
    jniThrowExceptionFmt(env, "java/net/SocketException",
            "setsockopt(SO_ATTACH_FILTER): %s", strerror(ENOPROTOOPT));
}

void detachBPFFilter(JNIEnv* env, jclass, jobject) {
    jniThrowExceptionFmt(env, "java/net/SocketException",
            "setsockopt(SO_DETACH_FILTER): %s", strerror(ENOPROTOOPT));
}

jobject getTcpRepairWindow(JNIEnv* env, jclass, jobject) {
    jniThrowErrnoException(env, "getsockopt : TCP_REPAIR_WINDOW", ENOPROTOOPT);
    return nullptr;
}

jobject resNetworkSend(JNIEnv* env, jclass, jlong, jbyteArray, jint, jint) {
    jniThrowErrnoException(env, "resNetworkSend", ENOSYS);
    return nullptr;
}

jobject resNetworkQuery(JNIEnv* env, jclass, jlong, jstring, jint, jint, jint) {
    jniThrowErrnoException(env, "resNetworkQuery", ENOSYS);
    return nullptr;
}

jobject resNetworkResult(JNIEnv* env, jclass, jobject) {
    jniThrowErrnoException(env, "resNetworkResult", ENOSYS);
    return nullptr;
}

void resNetworkCancel(JNIEnv*, jclass, jobject) {
    // Nothing was started.
}

jobject getDnsNetwork(JNIEnv* env, jclass) {
    // Host names are resolved on the default network, when there is one.
    if (!networkExists()) {
        jniThrowErrnoException(env, "getDnsNetwork", ENONET);
        return nullptr;
    }
    jclass cls = env->FindClass("android/net/Network");
    if (cls == nullptr) {
        return nullptr;
    }
    jmethodID ctor = env->GetMethodID(cls, "<init>", "(I)V");
    if (ctor == nullptr) {
        return nullptr;
    }
    return env->NewObject(cls, ctor, kDefaultNetId);
}

void setsockoptBytes(JNIEnv* env, jclass, jobject javaFd, jint level, jint option,
        jbyteArray javaBytes) {
    int fd = fdOf(env, javaFd);
    jsize len = env->GetArrayLength(javaBytes);
    jbyte* bytes = env->GetByteArrayElements(javaBytes, nullptr);
    int rv = setsockopt(fd, level, option, bytes, static_cast<socklen_t>(len));
    int err = errno;
    env->ReleaseByteArrayElements(javaBytes, bytes, JNI_ABORT);
    if (rv != 0) {
        jniThrowErrnoException(env, "setsockoptBytes", err);
    }
}

jboolean isKernel64Bit(JNIEnv*, jclass) {
    utsname u;
    if (uname(&u) != 0) {
        return sizeof(void*) == 8 ? JNI_TRUE : JNI_FALSE;
    }
    return strstr(u.machine, "64") != nullptr ? JNI_TRUE : JNI_FALSE;
}

jboolean isKernelX86(JNIEnv*, jclass) {
    utsname u;
    if (uname(&u) != 0) {
        return JNI_FALSE;
    }
    return strncmp(u.machine, "x86", 3) == 0 || strncmp(u.machine, "i686", 4) == 0
            ? JNI_TRUE
            : JNI_FALSE;
}

jlong getSocketCookie(JNIEnv* env, jclass, jobject) {
    jniThrowErrnoException(env, "getsockopt(SO_COOKIE)", ENOPROTOOPT);
    return 0;
}

const JNINativeMethod kMethods[] = {
        {"bindProcessToNetworkHandle", "(J)Z", reinterpret_cast<void*>(bindProcessToNetworkHandle)},
        {"getBoundNetworkHandleForProcess", "()J",
         reinterpret_cast<void*>(getBoundNetworkHandleForProcess)},
        {"bindProcessToNetworkForHostResolution", "(I)Z",
         reinterpret_cast<void*>(bindProcessToNetworkForHostResolution)},
        {"bindSocketToNetworkHandle", "(Ljava/io/FileDescriptor;J)I",
         reinterpret_cast<void*>(bindSocketToNetworkHandle)},
        {"attachDropAllBPFFilter", "(Ljava/io/FileDescriptor;)V",
         reinterpret_cast<void*>(attachDropAllBPFFilter)},
        {"detachBPFFilter", "(Ljava/io/FileDescriptor;)V", reinterpret_cast<void*>(detachBPFFilter)},
        {"getTcpRepairWindow",
         "(Ljava/io/FileDescriptor;)Landroid/net/connectivity/android/net/TcpRepairWindow;",
         reinterpret_cast<void*>(getTcpRepairWindow)},
        {"resNetworkSend", "(J[BII)Ljava/io/FileDescriptor;", reinterpret_cast<void*>(resNetworkSend)},
        {"resNetworkQuery", "(JLjava/lang/String;III)Ljava/io/FileDescriptor;",
         reinterpret_cast<void*>(resNetworkQuery)},
        {"resNetworkResult", "(Ljava/io/FileDescriptor;)Landroid/net/DnsResolver$DnsResponse;",
         reinterpret_cast<void*>(resNetworkResult)},
        {"resNetworkCancel", "(Ljava/io/FileDescriptor;)V", reinterpret_cast<void*>(resNetworkCancel)},
        {"getDnsNetwork", "()Landroid/net/Network;", reinterpret_cast<void*>(getDnsNetwork)},
        {"setsockoptBytes", "(Ljava/io/FileDescriptor;II[B)V",
         reinterpret_cast<void*>(setsockoptBytes)},
        {"isKernel64Bit", "()Z", reinterpret_cast<void*>(isKernel64Bit)},
        {"isKernelX86", "()Z", reinterpret_cast<void*>(isKernelX86)},
        {"getSocketCookie", "(Ljava/io/FileDescriptor;)J", reinterpret_cast<void*>(getSocketCookie)},
};

}  // namespace

extern "C" jint JNI_OnLoad(JavaVM* vm, void*) {
    JNIEnv* env = nullptr;
    if (vm->GetEnv(reinterpret_cast<void**>(&env), JNI_VERSION_1_6) != JNI_OK) {
        return JNI_ERR;
    }
    jclass cls = env->FindClass("android/net/NetworkUtils");
    if (cls == nullptr) {
        __android_log_print(ANDROID_LOG_ERROR, "connectivity_jni",
                "android/net/NetworkUtils not found");
        return JNI_ERR;
    }
    // Register each method on its own: a method the build left out of
    // NetworkUtils is skipped instead of failing the whole library.
    for (const JNINativeMethod& m : kMethods) {
        if (env->RegisterNatives(cls, &m, 1) < 0) {
            env->ExceptionClear();
            __android_log_print(ANDROID_LOG_WARN, "connectivity_jni",
                    "NetworkUtils.%s%s is not in this build", m.name, m.signature);
        }
    }
    env->DeleteLocalRef(cls);
    return JNI_VERSION_1_6;
}
