// libnativetest.so: JNI_OnLoad with RegisterNatives, a native method found
// by name, a dependency on an app library (libnativedep.so) and on a
// public system library (liblog.so), and dlopen from the app's namespace.
#include <android/log.h>
#include <dlfcn.h>
#include <jni.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

int nativedep_value(void);

static int g_onload;

static jint native_onload_count(JNIEnv* env, jclass cls) {
  (void)env;
  (void)cls;
  return g_onload;
}

static jint native_add(JNIEnv* env, jclass cls, jint a, jint b) {
  (void)env;
  (void)cls;
  return a + b;
}

static jstring native_probe(JNIEnv* env, jclass cls, jstring name) {
  (void)cls;
  const char* n = (*env)->GetStringUTFChars(env, name, NULL);
  char buf[1024];
  void* h = dlopen(n, RTLD_NOW);
  if (h != NULL) {
    snprintf(buf, sizeof(buf), "ok");
  } else {
    const char* e = dlerror();
    snprintf(buf, sizeof(buf), "refused: %s", e != NULL ? e : "(no dlerror)");
  }
  (*env)->ReleaseStringUTFChars(env, name, n);
  return (*env)->NewStringUTF(env, buf);
}

static jstring native_where(JNIEnv* env, jclass cls) {
  (void)cls;
  Dl_info info;
  if (dladdr((void*)native_add, &info) == 0 || info.dli_fname == NULL) {
    return (*env)->NewStringUTF(env, "(unknown)");
  }
  return (*env)->NewStringUTF(env, info.dli_fname);
}

JNIEXPORT jint JNICALL Java_org_andruna_nativeapp_Native_depValue(JNIEnv* env, jclass cls) {
  (void)env;
  (void)cls;
  return nativedep_value();
}

// A crash reporter's SIGSEGV handler (as Crashpad's): it ends the process
// with 191. ART's fault handler must still see the faults of its implicit
// null checks first (libsigchain, which is in front of libc for every
// library of the process), so a NullPointerException stays one.
static void on_segv(int sig, siginfo_t* info, void* uc) {
  (void)sig;
  (void)info;
  (void)uc;
  __android_log_print(ANDROID_LOG_WARN, "NativeApp", "native-app: segv handler called");
  _exit(191);
}

static jint native_install_segv_handler(JNIEnv* env, jclass cls) {
  (void)env;
  (void)cls;
  struct sigaction sa;
  memset(&sa, 0, sizeof(sa));
  sa.sa_sigaction = on_segv;
  sa.sa_flags = SA_SIGINFO | SA_ONSTACK;
  return sigaction(SIGSEGV, &sa, NULL);
}

static const JNINativeMethod kMethods[] = {
    {"onLoadCount", "()I", (void*)native_onload_count},
    {"add", "(II)I", (void*)native_add},
    {"probe", "(Ljava/lang/String;)Ljava/lang/String;", (void*)native_probe},
    {"where", "()Ljava/lang/String;", (void*)native_where},
    {"installSegvHandler", "()I", (void*)native_install_segv_handler},
};

JNIEXPORT jint JNI_OnLoad(JavaVM* vm, void* reserved) {
  (void)reserved;
  JNIEnv* env;
  if ((*vm)->GetEnv(vm, (void**)&env, JNI_VERSION_1_6) != JNI_OK) return JNI_ERR;
  jclass cls = (*env)->FindClass(env, "org/andruna/nativeapp/Native");
  if (cls == NULL) return JNI_ERR;
  if ((*env)->RegisterNatives(env, cls, kMethods, sizeof(kMethods) / sizeof(kMethods[0])) != 0) {
    return JNI_ERR;
  }
  g_onload++;
  __android_log_print(ANDROID_LOG_WARN, "NativeApp", "native-app: JNI_OnLoad");
  return JNI_VERSION_1_6;
}
