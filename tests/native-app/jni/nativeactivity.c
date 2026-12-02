// libnativeactivity.so: a NativeActivity without a framework of its own
// (no glue thread), as small NDK games are written: the lifecycle callbacks,
// an asset read through the AAssetManager, the window drawn with EGL and
// GLES 2 (a solid color), and input events from the AInputQueue on the
// main thread's ALooper. Each event is logged as a warning
// ("native-activity: ...").
#include <EGL/egl.h>
#include <GLES2/gl2.h>
#include <android/asset_manager.h>
#include <android/input.h>
#include <android/log.h>
#include <android/looper.h>
#include <android/native_activity.h>
#include <android/native_window.h>
#include <stdarg.h>
#include <stdio.h>
#include <string.h>

// The color the window is cleared to (crates/andruna-sysd/tests/native_app.rs).
#define RED 0.75f
#define GREEN 0.25f
#define BLUE 0.5f

static void ev(const char* fmt, ...) {
  char buf[512];
  va_list ap;
  va_start(ap, fmt);
  vsnprintf(buf, sizeof(buf), fmt, ap);
  va_end(ap);
  __android_log_print(ANDROID_LOG_WARN, "NativeApp", "native-activity: %s", buf);
}

static EGLDisplay g_display = EGL_NO_DISPLAY;
static EGLContext g_context = EGL_NO_CONTEXT;
static EGLSurface g_surface = EGL_NO_SURFACE;
static int g_keys;
static int g_motions;

static void draw(ANativeWindow* window) {
  if (g_display == EGL_NO_DISPLAY) {
    g_display = eglGetDisplay(EGL_DEFAULT_DISPLAY);
    if (!eglInitialize(g_display, NULL, NULL)) {
      ev("eglInitialize failed 0x%x", eglGetError());
      return;
    }
  }
  const EGLint attrs[] = {EGL_RENDERABLE_TYPE, EGL_OPENGL_ES2_BIT, EGL_SURFACE_TYPE, EGL_WINDOW_BIT,
                          EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8, EGL_NONE};
  EGLConfig config;
  EGLint n = 0;
  if (!eglChooseConfig(g_display, attrs, &config, 1, &n) || n < 1) {
    ev("eglChooseConfig failed 0x%x", eglGetError());
    return;
  }
  if (g_context == EGL_NO_CONTEXT) {
    const EGLint ctx[] = {EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE};
    g_context = eglCreateContext(g_display, config, EGL_NO_CONTEXT, ctx);
    if (g_context == EGL_NO_CONTEXT) {
      ev("eglCreateContext failed 0x%x", eglGetError());
      return;
    }
  }
  if (g_surface == EGL_NO_SURFACE) {
    g_surface = eglCreateWindowSurface(g_display, config, window, NULL);
    if (g_surface == EGL_NO_SURFACE) {
      ev("eglCreateWindowSurface failed 0x%x", eglGetError());
      return;
    }
  }
  if (!eglMakeCurrent(g_display, g_surface, g_surface, g_context)) {
    ev("eglMakeCurrent failed 0x%x", eglGetError());
    return;
  }
  EGLint w = 0, h = 0;
  eglQuerySurface(g_display, g_surface, EGL_WIDTH, &w);
  eglQuerySurface(g_display, g_surface, EGL_HEIGHT, &h);
  glViewport(0, 0, w, h);
  glClearColor(RED, GREEN, BLUE, 1.0f);
  glClear(GL_COLOR_BUFFER_BIT);
  if (!eglSwapBuffers(g_display, g_surface)) {
    ev("eglSwapBuffers failed 0x%x", eglGetError());
    return;
  }
  ev("drawn %dx%d (window %dx%d) with %s", w, h, ANativeWindow_getWidth(window),
     ANativeWindow_getHeight(window), (const char*)glGetString(GL_RENDERER));
}

static void release_surface(void) {
  if (g_surface != EGL_NO_SURFACE) {
    eglMakeCurrent(g_display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
    eglDestroySurface(g_display, g_surface);
    g_surface = EGL_NO_SURFACE;
  }
}

static int on_input(int fd, int events, void* data) {
  (void)fd;
  (void)events;
  AInputQueue* queue = (AInputQueue*)data;
  AInputEvent* e = NULL;
  while (AInputQueue_getEvent(queue, &e) >= 0) {
    if (AInputQueue_preDispatchEvent(queue, e)) continue;
    int handled = 0;
    if (AInputEvent_getType(e) == AINPUT_EVENT_TYPE_KEY) {
      if (AKeyEvent_getAction(e) == AKEY_EVENT_ACTION_DOWN) {
        ev("key %d down (%d)", AKeyEvent_getKeyCode(e), ++g_keys);
      }
      // Back stays with the framework (it finishes the activity).
      handled = AKeyEvent_getKeyCode(e) != AKEYCODE_BACK;
    } else if (AInputEvent_getType(e) == AINPUT_EVENT_TYPE_MOTION) {
      if ((AMotionEvent_getAction(e) & AMOTION_EVENT_ACTION_MASK) == AMOTION_EVENT_ACTION_DOWN) {
        ev("touch down at %.0f,%.0f (%d)", AMotionEvent_getX(e, 0), AMotionEvent_getY(e, 0),
           ++g_motions);
      }
      handled = 1;
    }
    AInputQueue_finishEvent(queue, e, handled);
  }
  return 1;
}

static void on_start(ANativeActivity* a) {
  (void)a;
  ev("onStart");
}

static void on_resume(ANativeActivity* a) {
  (void)a;
  ev("onResume");
}

static void on_pause(ANativeActivity* a) {
  (void)a;
  ev("onPause");
}

static void on_stop(ANativeActivity* a) {
  (void)a;
  ev("onStop");
}

static void on_destroy(ANativeActivity* a) {
  (void)a;
  ev("onDestroy");
}

static void on_focus(ANativeActivity* a, int focused) {
  (void)a;
  ev("focus %d", focused);
}

static void on_window_created(ANativeActivity* a, ANativeWindow* w) {
  (void)a;
  ev("window created %dx%d", ANativeWindow_getWidth(w), ANativeWindow_getHeight(w));
  draw(w);
}

static void on_window_redraw(ANativeActivity* a, ANativeWindow* w) {
  (void)a;
  draw(w);
}

static void on_window_destroyed(ANativeActivity* a, ANativeWindow* w) {
  (void)a;
  (void)w;
  release_surface();
  ev("window destroyed");
}

static void on_queue_created(ANativeActivity* a, AInputQueue* q) {
  (void)a;
  AInputQueue_attachLooper(q, ALooper_forThread(), 1, on_input, q);
  ev("input queue created");
}

static void on_queue_destroyed(ANativeActivity* a, AInputQueue* q) {
  (void)a;
  AInputQueue_detachLooper(q);
  ev("input queue destroyed");
}

static void on_config(ANativeActivity* a) {
  (void)a;
  ev("configuration changed");
}

JNIEXPORT void ANativeActivity_onCreate(ANativeActivity* activity, void* saved, size_t saved_size) {
  (void)saved;
  (void)saved_size;
  ev("onCreate sdk %d data %s", activity->sdkVersion,
     activity->internalDataPath != NULL ? "yes" : "no");
  AAsset* asset = AAssetManager_open(activity->assetManager, "hello.txt", AASSET_MODE_BUFFER);
  if (asset != NULL) {
    char buf[64] = {0};
    int n = AAsset_read(asset, buf, sizeof(buf) - 1);
    while (n > 0 && (buf[n - 1] == '\n' || buf[n - 1] == '\r')) buf[--n] = 0;
    ev("asset %s (%d bytes)", buf, (int)AAsset_getLength(asset));
    AAsset_close(asset);
  } else {
    ev("asset missing");
  }
  ANativeActivityCallbacks* cb = activity->callbacks;
  cb->onStart = on_start;
  cb->onResume = on_resume;
  cb->onPause = on_pause;
  cb->onStop = on_stop;
  cb->onDestroy = on_destroy;
  cb->onWindowFocusChanged = on_focus;
  cb->onNativeWindowCreated = on_window_created;
  cb->onNativeWindowRedrawNeeded = on_window_redraw;
  cb->onNativeWindowDestroyed = on_window_destroyed;
  cb->onInputQueueCreated = on_queue_created;
  cb->onInputQueueDestroyed = on_queue_destroyed;
  cb->onConfigurationChanged = on_config;
}
