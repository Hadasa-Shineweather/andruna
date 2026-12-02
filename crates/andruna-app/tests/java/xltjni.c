/*
 * The JNI library of XltMain.java, built for arm64 only: on x64 it runs
 * through the arm64 translator against the real ART (tests/xlate_art.rs).
 * Uses the JNI function tables by index (xlt_jni.h of andruna-linker's
 * tests), so it needs no jni.h.
 */
#include <stdarg.h>
#include <stdio.h>
#include <string.h>

#include "xlt_jni.h"

static jint native_add(JNIEnv* env, jclass cls, jint a, jint b) {
    jmethodID mid = JNI_FN(env, JNI_GET_STATIC_METHOD_ID, GetStaticMethodIDFn)(env, cls, "scale", "(II)I");
    if (!mid) return -1;
    return JNI_FN(env, JNI_CALL_STATIC_INT_METHOD, CallStaticIntMethodFn)(env, cls, mid, a + b, 3) + 1;
}

static jstring native_greet(JNIEnv* env, jclass cls, jstring name) {
    (void)cls;
    const char* s = JNI_FN(env, JNI_GET_STRING_UTF_CHARS, GetStringUTFCharsFn)(env, name, NULL);
    char buf[128];
    snprintf(buf, sizeof buf, "hello %s (%zu) %.2f", s, strlen(s), 0.5 * 3);
    JNI_FN(env, JNI_RELEASE_STRING_UTF_CHARS, ReleaseStringUTFCharsFn)(env, name, s);
    return JNI_FN(env, JNI_NEW_STRING_UTF, NewStringUTFFn)(env, buf);
}

/* As C++'s jni.h does for env->CallStaticIntMethod(...): a variadic
 * wrapper that passes its va_list to CallStaticIntMethodV. */
static jint call_static_int(JNIEnv* env, jclass cls, jmethodID mid, ...) {
    va_list ap;
    va_start(ap, mid);
    jint r = JNI_FN(env, JNI_CALL_STATIC_INT_METHOD_V, CallStaticIntMethodVFn)(env, cls, mid, ap);
    va_end(ap);
    return r;
}

jint Java_XltMain_viaVaList(JNIEnv* env, jclass cls, jint a) {
    jmethodID mid = JNI_FN(env, JNI_GET_STATIC_METHOD_ID, GetStaticMethodIDFn)(env, cls, "mix", "(IJFDZ)I");
    if (!mid) return -1;
    return call_static_int(env, cls, mid, a, (int64_t)2, 1.5, 2.25, 1);
}

/* A variadic JNI call with more vector and integer arguments than
 * registers, interleaved: they meet on the stack in argument order. */
double Java_XltMain_manyArgs(JNIEnv* env, jclass cls) {
    jmethodID mid = JNI_FN(env, JNI_GET_STATIC_METHOD_ID, GetStaticMethodIDFn)(env, cls, "weigh", "(DIDJDDIDDIDDJDFI)D");
    if (!mid) return -1;
    return JNI_FN(env, JNI_CALL_STATIC_DOUBLE_METHOD, CallStaticDoubleMethodFn)(
        env, cls, mid, 1.5, 2, 3.25, (int64_t)4, 5.5, 6.75, 7, 8.125, 9.5, 10, 11.25, 12.5, (int64_t)13,
        14.75, (double)15.5f, 16);
}

jint Java_XltMain_twice(JNIEnv* env, jclass cls, jint v) {
    (void)env;
    (void)cls;
    return v * 2;
}

double Java_XltMain_mixed(JNIEnv* env, jclass cls, jint a, int64_t b, float c, double d, jint e,
                          int64_t f, float g, double h, jint i, int64_t j, float k, double l) {
    (void)env;
    (void)cls;
    return a + 2.0 * b + 3.0 * c + 4.0 * d + 5.0 * e + 6.0 * f + 7.0 * g + 8.0 * h + 9.0 * i +
           10.0 * j + 11.0 * k + 12.0 * l;
}

int64_t Java_XltMain_work(JNIEnv* env, jclass cls, jint n) {
    (void)env;
    (void)cls;
    uint64_t h = 1469598103934665603ull;
    for (int i = 0; i < n * 100; i++) h = (h ^ (uint64_t)i) * 1099511628211ull;
    return (int64_t)(h % 1000003);
}

jint JNI_OnLoad(JavaVM* vm, void* reserved) {
    (void)reserved;
    JNIEnv* env = NULL;
    if (((GetEnvFn)(*vm)->fns[VM_GET_ENV])(vm, (void**)&env, JNI_VERSION_1_6) != 0) return -1;
    jclass cls = JNI_FN(env, JNI_FIND_CLASS, FindClassFn)(env, "XltMain");
    if (!cls) return -1;
    static const JNINativeMethod methods[] = {
        {"add", "(II)I", (void*)native_add},
        {"greet", "(Ljava/lang/String;)Ljava/lang/String;", (void*)native_greet},
    };
    if (JNI_FN(env, JNI_REGISTER_NATIVES, RegisterNativesFn)(env, cls, methods, 2) != 0) return -1;
    return JNI_VERSION_1_6;
}
