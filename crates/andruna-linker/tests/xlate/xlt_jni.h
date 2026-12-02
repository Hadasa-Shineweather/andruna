/*
 * The part of the JNI interface the arm64 translation test uses: the
 * function tables by index (the JNI specification's order), so that the
 * test library and its host program need no jni.h. The host program
 * fills a JNIEnv table with test functions (a test double of the VM).
 */
#pragma once

#include <stdarg.h>
#include <stdint.h>

typedef int32_t jint;
typedef void* jobject;
typedef jobject jclass;
typedef jobject jstring;
typedef void* jmethodID;

typedef struct {
    const char* name;
    const char* signature;
    void* fnPtr;
} JNINativeMethod;

/* JNINativeInterface: 4 reserved slots, then the functions. */
struct XltJniTable {
    void* fns[232];
};
typedef const struct XltJniTable* JNIEnv;

/* JNIInvokeInterface: 3 reserved slots, then the functions. */
struct XltVmTable {
    void* fns[8];
};
typedef const struct XltVmTable* JavaVM;

enum {
    JNI_GET_VERSION = 4,
    JNI_FIND_CLASS = 6,
    JNI_GET_STATIC_METHOD_ID = 113,
    JNI_CALL_STATIC_INT_METHOD = 129,
    JNI_CALL_STATIC_INT_METHOD_V = 130,
    JNI_CALL_STATIC_DOUBLE_METHOD = 138,
    JNI_NEW_STRING_UTF = 167,
    JNI_GET_STRING_UTF_CHARS = 169,
    JNI_RELEASE_STRING_UTF_CHARS = 170,
    JNI_REGISTER_NATIVES = 215,
    VM_GET_ENV = 6,
};

#define JNI_VERSION_1_6 0x00010006

typedef jclass (*FindClassFn)(JNIEnv*, const char*);
typedef jmethodID (*GetStaticMethodIDFn)(JNIEnv*, jclass, const char*, const char*);
typedef jint (*CallStaticIntMethodFn)(JNIEnv*, jclass, jmethodID, ...);
typedef double (*CallStaticDoubleMethodFn)(JNIEnv*, jclass, jmethodID, ...);
typedef jint (*CallStaticIntMethodVFn)(JNIEnv*, jclass, jmethodID, va_list);
typedef jstring (*NewStringUTFFn)(JNIEnv*, const char*);
typedef const char* (*GetStringUTFCharsFn)(JNIEnv*, jstring, void*);
typedef void (*ReleaseStringUTFCharsFn)(JNIEnv*, jstring, const char*);
typedef jint (*RegisterNativesFn)(JNIEnv*, jclass, const JNINativeMethod*, jint);
typedef jint (*GetEnvFn)(JavaVM*, void**, jint);

#define JNI_FN(env, idx, type) ((type)((*(env))->fns[idx]))
