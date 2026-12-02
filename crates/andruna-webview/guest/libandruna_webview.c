// libandruna_webview.so: the natives of org.andruna.webkit.HostBridge
// (ADR 0116), loaded with System.loadLibrary("andruna_webview").
//
// Each JNI function forwards its arguments unchanged to the host function
// of andruna-webview (crates/andruna-webview/src/jni.rs), which the
// loader binds from its host symbol table. Built freestanding (no libc)
// by crates/andruna-gles/tools/build_guest.py, next to the GLES stubs.

typedef void *jobject;

extern jobject __andruna_webview_call(void *env, jobject cls, jobject json, jobject data);
extern jobject __andruna_webview_next(void *env, jobject cls, int timeout_ms);

__attribute__((visibility("default"))) jobject
Java_org_andruna_webkit_HostBridge_nativeCall(void *env, jobject cls, jobject json, jobject data) {
  return __andruna_webview_call(env, cls, json, data);
}

__attribute__((visibility("default"))) jobject
Java_org_andruna_webkit_HostBridge_nativeNext(void *env, jobject cls, int timeout_ms) {
  return __andruna_webview_next(env, cls, timeout_ms);
}
