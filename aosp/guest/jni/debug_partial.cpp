// Andruna: the natives of android.os.Debug that need nothing Andruna does
// not build, with AOSP's semantics (frameworks/base core/jni
// android_os_Debug.cpp): the native heap from mallinfo, RSS and PSS from
// /proc through libmeminfo, the system memory counters from /proc/meminfo,
// the binder object counts from the Binder JNI. There is no memtrack HAL,
// no dmabuf heap, no binder statistics file and no CMA, so those answer
// as AOSP does when they are unreadable (0 or -1). The heap dumps,
// backtrace dumps, unreachable memory and Debug.MemoryInfo (debuggerd,
// libmemunreachable, the per-heap smaps parser) are not registered.

#include <jni.h>
#include <malloc.h>
#include <meminfo/procmeminfo.h>
#include <meminfo/sysmeminfo.h>
#include <nativehelper/JNIHelp.h>
#include <stdio.h>
#include <unistd.h>

#include <string_view>
#include <vector>

#include "andruna_jni.h"

namespace android {
// android_util_Binder.cpp
jint android_os_Debug_getLocalObjectCount(JNIEnv* env, jobject clazz);
jint android_os_Debug_getProxyObjectCount(JNIEnv* env, jobject clazz);
jint android_os_Debug_getDeathObjectCount(JNIEnv* env, jobject clazz);
}  // namespace android

namespace {

// @CriticalNative
jlong getNativeHeapSize() {
    struct mallinfo info = mallinfo();
    return static_cast<jlong>(info.usmblks);
}

jlong getNativeHeapAllocatedSize() {
    struct mallinfo info = mallinfo();
    return static_cast<jlong>(info.uordblks);
}

jlong getNativeHeapFreeSize() {
    struct mallinfo info = mallinfo();
    return static_cast<jlong>(info.fordblks);
}

void storeLongs(JNIEnv* env, jlongArray out, std::initializer_list<jlong> values) {
    if (out == nullptr) {
        return;
    }
    jsize n = env->GetArrayLength(out);
    jlong* a = env->GetLongArrayElements(out, nullptr);
    if (a == nullptr) {
        return;
    }
    jsize i = 0;
    for (jlong v : values) {
        if (i >= n) {
            break;
        }
        a[i++] = v;
    }
    env->ReleaseLongArrayElements(out, a, 0);
}

// No memtrack HAL: graphics memory is 0, as AOSP when memtrack fails.
jlong getPssPid(JNIEnv* env, jclass, jint pid, jlongArray outUssSwapPssRss,
                jlongArray outMemtrack) {
    android::meminfo::ProcMemInfo proc(pid);
    android::meminfo::MemUsage stats;
    if (!proc.SmapsOrRollup(&stats)) {
        return 0;
    }
    jlong swapPss = static_cast<jlong>(stats.swap_pss);
    jlong pss = static_cast<jlong>(stats.pss) + swapPss;
    storeLongs(env, outUssSwapPssRss,
               {static_cast<jlong>(stats.uss), swapPss, static_cast<jlong>(stats.rss)});
    storeLongs(env, outMemtrack, {0, 0, 0, 0});
    return pss;
}

jlong getPss(JNIEnv* env, jclass clazz) {
    return getPssPid(env, clazz, getpid(), nullptr, nullptr);
}

jlong getRssPid(JNIEnv* env, jclass, jint pid, jlongArray outMemtrack) {
    android::meminfo::ProcMemInfo proc(pid);
    uint64_t rss;
    if (!proc.StatusVmRSS(&rss)) {
        return 0;
    }
    storeLongs(env, outMemtrack, {0, 0, 0, 0});
    return static_cast<jlong>(rss);
}

jlong getRss(JNIEnv* env, jclass clazz) {
    return getRssPid(env, clazz, getpid(), nullptr);
}

// Debug.MEMINFO_* order (android_os_Debug.cpp): SysMemInfo's default tags
// with "Zram:" at MEMINFO_ZRAM_TOTAL.
constexpr int kMeminfoZramTotal = 10;
constexpr int kMeminfoCount = 29;

void getMemInfo(JNIEnv* env, jclass, jlongArray out) {
    if (out == nullptr) {
        jniThrowNullPointerException(env, "out == null");
        return;
    }
    if (env->GetArrayLength(out) < kMeminfoCount) {
        jniThrowRuntimeException(env, "outLen < MEMINFO_COUNT");
        return;
    }
    std::vector<std::string_view> tags(
            android::meminfo::SysMemInfo::kDefaultSysMemInfoTags.begin(),
            android::meminfo::SysMemInfo::kDefaultSysMemInfoTags.end());
    tags.insert(tags.begin() + kMeminfoZramTotal, "Zram:");
    std::vector<uint64_t> mem(tags.size());
    android::meminfo::SysMemInfo smi;
    if (!smi.ReadMemInfo(tags.size(), tags.data(), mem.data())) {
        jniThrowRuntimeException(env, "SysMemInfo read failed");
        return;
    }
    jlong* a = env->GetLongArrayElements(out, nullptr);
    if (a == nullptr) {
        return;
    }
    for (int i = 0; i < kMeminfoCount && i < static_cast<int>(mem.size()); i++) {
        a[i] = static_cast<jlong>(mem[i]);
    }
    env->ReleaseLongArrayElements(out, a, 0);
}

// No binder statistics file in the guest: AOSP's answer when it cannot be read.
jint binderTransactions(JNIEnv*, jclass) {
    return -1;
}

jlong getZramFreeKb(JNIEnv*, jclass) {
    jlong kb = 0;
    FILE* f = fopen("/proc/meminfo", "re");
    if (f == nullptr) {
        return 0;
    }
    char line[256];
    while (fgets(line, sizeof(line), f) != nullptr) {
        long long v;
        if (sscanf(line, "SwapFree: %lld kB", &v) == 1) {
            kb = v;
            break;
        }
    }
    fclose(f);
    return kb;
}

// No dmabuf heaps, GPU memory accounting or CMA: unavailable.
jlong unavailableKb(JNIEnv*, jclass) {
    return -1;
}

// No process maps a dmabuf.
jlong getDmabufMappedSizeKb(JNIEnv*, jclass) {
    return 0;
}

// The guest's kernel configuration is not readable (no /proc/config.gz).
jboolean isVmapStack(JNIEnv*, jclass) {
    return JNI_FALSE;
}

jboolean logAllocatorStats(JNIEnv*, jclass) {
    return mallopt(M_LOG_STATS, 0) == 1 ? JNI_TRUE : JNI_FALSE;
}

jint localObjects(JNIEnv* env, jclass clazz) {
    return android::android_os_Debug_getLocalObjectCount(env, clazz);
}
jint proxyObjects(JNIEnv* env, jclass clazz) {
    return android::android_os_Debug_getProxyObjectCount(env, clazz);
}
jint deathObjects(JNIEnv* env, jclass clazz) {
    return android::android_os_Debug_getDeathObjectCount(env, clazz);
}

#define M(name, sig, fn) {name, sig, reinterpret_cast<void*>(fn)}
const JNINativeMethod gMethods[] = {
        M("getNativeHeapSize", "()J", getNativeHeapSize),
        M("getNativeHeapAllocatedSize", "()J", getNativeHeapAllocatedSize),
        M("getNativeHeapFreeSize", "()J", getNativeHeapFreeSize),
        M("getPss", "()J", getPss),
        M("getPss", "(I[J[J)J", getPssPid),
        M("getRss", "()J", getRss),
        M("getRss", "(I[J)J", getRssPid),
        M("getMemInfo", "([J)V", getMemInfo),
        M("getBinderSentTransactions", "()I", binderTransactions),
        M("getBinderReceivedTransactions", "()I", binderTransactions),
        M("getBinderLocalObjectCount", "()I", localObjects),
        M("getBinderProxyObjectCount", "()I", proxyObjects),
        M("getBinderDeathObjectCount", "()I", deathObjects),
        M("getZramFreeKb", "()J", getZramFreeKb),
        M("getDmabufTotalExportedKb", "()J", unavailableKb),
        M("getDmabufUserspaceKb", "()J", unavailableKb),
        M("getDmabufHeapTotalExportedKb", "()J", unavailableKb),
        M("getDmabufHeapPoolsSizeKb", "()J", unavailableKb),
        M("getGpuPrivateMemoryKb", "()J", unavailableKb),
        M("getGpuTotalUsageKb", "()J", unavailableKb),
        M("getKernelCmaUsageKb", "()J", unavailableKb),
        M("getDmabufMappedSizeKb", "()J", getDmabufMappedSizeKb),
        M("isVmapStack", "()Z", isVmapStack),
        M("logAllocatorStats", "()Z", logAllocatorStats),
};
#undef M

}  // namespace

int register_andruna_os_Debug(JNIEnv* env) {
    return andrunaRegisterNatives(env, "android/os/Debug", gMethods,
                                    sizeof(gMethods) / sizeof(gMethods[0]));
}
