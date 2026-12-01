// Andruna: the natives of the framework's Perfetto SDK classes
// (com.android.internal.dev.perfetto.sdk and android.tracing.perfetto)
// without the Perfetto SDK, which Andruna does not build. No tracing
// service runs, so no session ever enables a category or a data source:
// every "is enabled" answers false and every iteration over data source
// instances is empty, as on a device where no trace is being recorded.
// Objects the Java side owns (categories, event extras, data sources) are
// small native allocations with a real finalizer, so NativeAllocationRegistry
// works as on Android; writes into them are dropped because nothing reads
// them while tracing is off.
//
// @CriticalNative methods take no JNIEnv or jclass; @FastNative and normal
// ones do (the annotations are those of the framework's classes).

#include <jni.h>
#include <nativehelper/JNIHelp.h>
#include <stdint.h>
#include <stdlib.h>
#include <unistd.h>

#include "andruna_jni.h"

namespace {

// A native object owned by a Java object: freed by its finalizer.
jlong newObject() {
    return static_cast<jlong>(reinterpret_cast<uintptr_t>(calloc(1, 16)));
}

void freeObject(void* p) {
    free(p);
}

jlong finalizer() {
    return static_cast<jlong>(reinterpret_cast<uintptr_t>(&freeObject));
}

// ---- @CriticalNative helpers
jlong c_new() {
    return newObject();
}
jlong c_finalizer() {
    return finalizer();
}
jlong c_self(jlong ptr) {
    return ptr;
}
jboolean c_false_j(jlong) {
    return JNI_FALSE;
}
void c_void_j(jlong) {}
void c_void_jj(jlong, jlong) {}
void c_void_jz(jlong, jboolean) {}
void c_void_jd(jlong, jdouble) {}
void c_void_jjj(jlong, jlong, jlong) {}
void c_void_jjd(jlong, jlong, jdouble) {}

// ---- @FastNative and normal helpers
jlong f_new_s(JNIEnv*, jclass, jstring) {
    return newObject();
}
jlong f_new_ss(JNIEnv*, jclass, jstring, jobjectArray) {
    return newObject();
}
jlong f_new_sj(JNIEnv*, jclass, jstring, jlong) {
    return newObject();
}
jlong f_new_jsj(JNIEnv*, jclass, jlong, jstring, jlong) {
    return newObject();
}
void f_void_js(JNIEnv*, jclass, jlong, jstring) {}
void f_void_jjs(JNIEnv*, jclass, jlong, jlong, jstring) {}
void f_void_jjsj(JNIEnv*, jclass, jlong, jlong, jstring, jlong) {}

// PerfettoNativeMemoryCleaner.applyNativeFunction(function, ptr): calls a
// finalizer this file returned on the object it owns.
void applyNativeFunction(jlong function, jlong ptr) {
    auto fn = reinterpret_cast<void (*)(void*)>(static_cast<uintptr_t>(function));
    if (fn != nullptr) {
        fn(reinterpret_cast<void*>(static_cast<uintptr_t>(ptr)));
    }
}

// PerfettoTrace
void trace_register(JNIEnv*, jclass, jboolean) {}  // no tracing service to join
void trace_activateTrigger(JNIEnv*, jclass, jstring, jint) {}  // no session to trigger
jlong trace_processTrackUuid() {
    return static_cast<jlong>(getpid());
}
jlong trace_threadTrackUuid(jlong tid) {
    return tid;
}
jlong trace_startSession(JNIEnv* env, jclass, jboolean, jbyteArray) {
    // No tracing service: a session cannot be started.
    jniThrowException(env, "java/lang/UnsupportedOperationException",
                      "no tracing service on this device");
    return 0;
}
jbyteArray trace_stopSession(JNIEnv* env, jclass, jlong) {
    jniThrowException(env, "java/lang/UnsupportedOperationException",
                      "no tracing service on this device");
    return nullptr;
}

void extra_emit(JNIEnv*, jclass, jint, jlong, jstring, jlong) {}

// android.tracing.perfetto
jlong ds_create(JNIEnv*, jclass, jobject, jstring) {
    return newObject();
}
jlong ds_getFinalizer(JNIEnv*, jclass) {
    return finalizer();
}
void ds_void_j(JNIEnv*, jclass, jlong) {}
void ds_void_ji(JNIEnv*, jclass, jlong, jint) {}
void ds_register(JNIEnv*, jclass, jlong, jint, jboolean, jboolean, jboolean) {}
jint ds_instanceIndex(jlong) {
    return -1;
}
jboolean ds_iterateBegin(jlong) {
    return JNI_FALSE;  // no instance is tracing
}
jobject ds_instance(JNIEnv*, jclass, jlong, jint) {
    return nullptr;
}
void ds_writePackets(JNIEnv*, jclass, jlong, jobjectArray) {}
void producer_init(JNIEnv*, jclass, jint, jint) {}
jobject ctx_get(JNIEnv*, jclass, jlong) {
    return nullptr;
}
void ctx_set(JNIEnv*, jclass, jlong, jobject) {}

#define M(name, sig, fn) {name, sig, reinterpret_cast<void*>(fn)}

const JNINativeMethod gCleaner[] = {
        M("applyNativeFunction", "(JJ)V", applyNativeFunction),
};

const JNINativeMethod gCategory[] = {
        M("native_init", "(Ljava/lang/String;[Ljava/lang/String;)J", f_new_ss),
        M("native_delete", "()J", c_finalizer),
        M("native_register", "(J)V", c_void_j),
        M("native_unregister", "(J)V", c_void_j),
        M("native_is_enabled", "(J)Z", c_false_j),
};

const JNINativeMethod gTrace[] = {
        M("native_register", "(Z)V", trace_register),
        M("native_activate_trigger", "(Ljava/lang/String;I)V", trace_activateTrigger),
        M("native_get_process_track_uuid", "()J", trace_processTrackUuid),
        M("native_get_thread_track_uuid", "(J)J", trace_threadTrackUuid),
        M("native_start_session", "(Z[B)J", trace_startSession),
        M("native_stop_session", "(J)[B", trace_stopSession),
};

const JNINativeMethod gExtra[] = {
        M("native_init", "()J", c_new),
        M("native_delete", "()J", c_finalizer),
        M("native_add_arg", "(JJ)V", c_void_jj),
        M("native_clear_args", "(J)V", c_void_j),
        M("native_emit", "(IJLjava/lang/String;J)V", extra_emit),
};

const JNINativeMethod gArg[] = {
        M("native_init", "(Ljava/lang/String;)J", f_new_s),
        M("native_delete", "()J", c_finalizer),
        M("native_get_extra_ptr", "(J)J", c_self),
        M("native_set_value_bool", "(JZ)V", c_void_jz),
        M("native_set_value_double", "(JD)V", c_void_jd),
        M("native_set_value_int64", "(JJ)V", c_void_jj),
        M("native_set_value_string", "(JLjava/lang/String;)V", f_void_js),
};

const JNINativeMethod gCounter[] = {
        M("native_init", "()J", c_new),
        M("native_delete", "()J", c_finalizer),
        M("native_get_extra_ptr", "(J)J", c_self),
        M("native_set_value_double", "(JD)V", c_void_jd),
        M("native_set_value_int64", "(JJ)V", c_void_jj),
};

const JNINativeMethod gCounterTrack[] = {
        M("native_init", "(Ljava/lang/String;J)J", f_new_sj),
        M("native_delete", "()J", c_finalizer),
        M("native_get_extra_ptr", "(J)J", c_self),
};

const JNINativeMethod gNamedTrack[] = {
        M("native_init", "(JLjava/lang/String;J)J", f_new_jsj),
        M("native_delete", "()J", c_finalizer),
        M("native_get_extra_ptr", "(J)J", c_self),
};

const JNINativeMethod gField[] = {
        M("native_init", "()J", c_new),
        M("native_delete", "()J", c_finalizer),
        M("native_get_extra_ptr", "(J)J", c_self),
        M("native_set_value_double", "(JJD)V", c_void_jjd),
        M("native_set_value_int64", "(JJJ)V", c_void_jjj),
        M("native_set_value_string", "(JJLjava/lang/String;)V", f_void_jjs),
        M("native_set_value_with_interning", "(JJLjava/lang/String;J)V", f_void_jjsj),
};

const JNINativeMethod gFieldNested[] = {
        M("native_init", "()J", c_new),
        M("native_delete", "()J", c_finalizer),
        M("native_get_extra_ptr", "(J)J", c_self),
        M("native_add_field", "(JJ)V", c_void_jj),
        M("native_set_id", "(JJ)V", c_void_jj),
};

const JNINativeMethod gFlow[] = {
        M("native_init", "()J", c_new),
        M("native_delete", "()J", c_finalizer),
        M("native_get_extra_ptr", "(J)J", c_self),
        M("native_set_process_flow", "(JJ)V", c_void_jj),
        M("native_set_process_terminating_flow", "(JJ)V", c_void_jj),
};

const JNINativeMethod gProto[] = {
        M("native_init", "()J", c_new),
        M("native_delete", "()J", c_finalizer),
        M("native_get_extra_ptr", "(J)J", c_self),
        M("native_add_field", "(JJ)V", c_void_jj),
        M("native_clear_fields", "(J)V", c_void_j),
};

const JNINativeMethod gDataSource[] = {
        M("nativeCreate", "(Landroid/tracing/perfetto/DataSource;Ljava/lang/String;)J", ds_create),
        M("nativeGetFinalizer", "()J", ds_getFinalizer),
        M("nativeFlushAll", "(J)V", ds_void_j),
        M("nativeRegisterDataSource", "(JIZZZ)V", ds_register),
        M("nativeGetPerfettoDsInstanceIndex", "(J)I", ds_instanceIndex),
        M("nativePerfettoDsTraceIterateBegin", "(J)Z", ds_iterateBegin),
        M("nativePerfettoDsTraceIterateNext", "(J)Z", ds_iterateBegin),
        M("nativePerfettoDsTraceIterateBreak", "(J)V", c_void_j),
        M("nativeGetPerfettoInstanceLocked",
          "(JI)Landroid/tracing/perfetto/DataSourceInstance;", ds_instance),
        M("nativeReleasePerfettoInstanceLocked", "(JI)V", ds_void_ji),
        M("nativeStopDonePerfettoInstanceLocked", "(JI)V", ds_void_ji),
        M("nativeWritePackets", "(J[[B)V", ds_writePackets),
};

const JNINativeMethod gProducer[] = {
        M("nativePerfettoProducerInit", "(II)V", producer_init),
};

const JNINativeMethod gTracingContext[] = {
        M("nativeGetCustomTls", "(J)Ljava/lang/Object;", ctx_get),
        M("nativeGetIncrementalState", "(J)Ljava/lang/Object;", ctx_get),
        M("nativeSetCustomTls", "(JLjava/lang/Object;)V", ctx_set),
        M("nativeSetIncrementalState", "(JLjava/lang/Object;)V", ctx_set),
};

#undef M

struct Table {
    const char* cls;
    const JNINativeMethod* methods;
    int count;
};

#define T(cls, arr) {cls, arr, static_cast<int>(sizeof(arr) / sizeof(arr[0]))}
#define SDK "com/android/internal/dev/perfetto/sdk/"

const Table gTables[] = {
        T(SDK "PerfettoNativeMemoryCleaner", gCleaner),
        T(SDK "PerfettoTrace$Category", gCategory),
        T(SDK "PerfettoTrace", gTrace),
        T(SDK "PerfettoTrackEventExtra", gExtra),
        T(SDK "PerfettoTrackEventExtra$Arg", gArg),
        T(SDK "PerfettoTrackEventExtra$Counter", gCounter),
        T(SDK "PerfettoTrackEventExtra$CounterTrack", gCounterTrack),
        T(SDK "PerfettoTrackEventExtra$NamedTrack", gNamedTrack),
        T(SDK "PerfettoTrackEventExtra$Field", gField),
        T(SDK "PerfettoTrackEventExtra$FieldNested", gFieldNested),
        T(SDK "PerfettoTrackEventExtra$Flow", gFlow),
        T(SDK "PerfettoTrackEventExtra$Proto", gProto),
        T("android/tracing/perfetto/DataSource", gDataSource),
        T("android/tracing/perfetto/Producer", gProducer),
        T("android/tracing/perfetto/TracingContext", gTracingContext),
};

#undef SDK
#undef T

}  // namespace

int register_andruna_perfetto_sdk(JNIEnv* env) {
    for (const Table& t : gTables) {
        if (int r = andrunaRegisterNatives(env, t.cls, t.methods, t.count); r < 0) {
            return r;
        }
    }
    return 0;
}
