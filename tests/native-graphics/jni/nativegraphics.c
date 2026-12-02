// A NativeActivity drawing with the NDK's graphics paths
// (docs/decisions/0121), checked by crates/andruna-sysd/tests/native_graphics.rs
// in a screenshot of its window:
//
// - the window's buffers are a quarter of the window in each direction
//   (ANativeWindow_setBuffersGeometry), which the compositor stretches to
//   the window;
// - every frame is drawn when AChoreographer calls back (the first frame
//   too: until then the window shows the splash);
// - "cpu" (the default): ANativeWindow_lock in RGB_565, unlockAndPost;
//   "egl" (meta-data org.andruna.native.mode): EGL and GLES 2 with
//   scissored clears;
// - the left half is blue; the right half is green when an
//   android.graphics.Bitmap made through JNI was filled with
//   AndroidBitmap_lockPixels and reads back the color with getPixel, red
//   otherwise;
// - "sc" draws as "cpu" and shows, above the window's content in its middle,
//   a layer of its own (ASurfaceControl_createFromWindow) whose buffer is an
//   AHardwareBuffer holding the asset quadrants.png decoded by AImageDecoder:
//   four colored quadrants, magenta, yellow, cyan and white.
//
// Progress is logged under the tag NativeGraphics.

#include <EGL/egl.h>
#include <GLES2/gl2.h>
#include <android/asset_manager.h>
#include <android/bitmap.h>
#include <android/choreographer.h>
#include <android/hardware_buffer.h>
#include <android/imagedecoder.h>
#include <android/surface_control.h>
#include <android/log.h>
#include <android/native_activity.h>
#include <android/native_window.h>
#include <jni.h>
#include <stdint.h>
#include <string.h>

#define TAG "NativeGraphics"
#define LOG(...) __android_log_print(ANDROID_LOG_INFO, TAG, __VA_ARGS__)

#define BITMAP_COLOR 0xFF4CAF50u  // ARGB, what the bitmap check fills

struct app {
  ANativeActivity* activity;
  ANativeWindow* window;
  int egl;
  int sc;  // "sc" mode: a layer of its own
  int bitmap_ok;
  int32_t window_w, window_h;  // the window's size before the buffers' geometry
  ASurfaceControl* layer;
  int frames;
  EGLDisplay dpy;
  EGLSurface surface;
  EGLContext ctx;
};

static struct app g_app;

// Makes a 4x4 ARGB_8888 Bitmap through JNI, fills it through
// AndroidBitmap_lockPixels and reads one pixel back with getPixel.
static int check_bitmap(JNIEnv* env) {
  jclass bitmap_class = (*env)->FindClass(env, "android/graphics/Bitmap");
  jclass config_class = (*env)->FindClass(env, "android/graphics/Bitmap$Config");
  if (!bitmap_class || !config_class) return 0;
  jfieldID argb = (*env)->GetStaticFieldID(env, config_class, "ARGB_8888",
                                           "Landroid/graphics/Bitmap$Config;");
  jobject config = (*env)->GetStaticObjectField(env, config_class, argb);
  jmethodID create = (*env)->GetStaticMethodID(
      env, bitmap_class, "createBitmap",
      "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;");
  jobject bitmap = (*env)->CallStaticObjectMethod(env, bitmap_class, create, 4, 4, config);
  if ((*env)->ExceptionCheck(env) || !bitmap) {
    (*env)->ExceptionClear(env);
    return 0;
  }
  AndroidBitmapInfo info;
  if (AndroidBitmap_getInfo(env, bitmap, &info) != ANDROID_BITMAP_RESULT_SUCCESS) return 0;
  LOG("bitmap %ux%u stride %u format %d", info.width, info.height, info.stride, info.format);
  void* pixels = NULL;
  if (AndroidBitmap_lockPixels(env, bitmap, &pixels) != ANDROID_BITMAP_RESULT_SUCCESS || !pixels) {
    return 0;
  }
  // RGBA_8888 in memory: R, G, B, A.
  for (uint32_t y = 0; y < info.height; y++) {
    uint8_t* row = (uint8_t*)pixels + y * info.stride;
    for (uint32_t x = 0; x < info.width; x++) {
      row[4 * x + 0] = (BITMAP_COLOR >> 16) & 0xFF;
      row[4 * x + 1] = (BITMAP_COLOR >> 8) & 0xFF;
      row[4 * x + 2] = BITMAP_COLOR & 0xFF;
      row[4 * x + 3] = 0xFF;
    }
  }
  AndroidBitmap_unlockPixels(env, bitmap);
  jmethodID get_pixel = (*env)->GetMethodID(env, bitmap_class, "getPixel", "(II)I");
  jint px = (*env)->CallIntMethod(env, bitmap, get_pixel, 2, 2);
  (*env)->ExceptionClear(env);
  LOG("bitmap pixel %08x", (unsigned)px);
  return (uint32_t)px == BITMAP_COLOR;
}

static uint16_t rgb565(uint32_t argb) {
  return (uint16_t)((((argb >> 16) & 0xF8) << 8) | (((argb >> 8) & 0xFC) << 3) |
                    ((argb & 0xFF) >> 3));
}

static void draw_cpu(struct app* a) {
  ANativeWindow_Buffer buf;
  if (ANativeWindow_lock(a->window, &buf, NULL) != 0) {
    LOG("ANativeWindow_lock failed");
    return;
  }
  uint16_t left = rgb565(0xFF0000FFu);
  uint16_t right = rgb565(a->bitmap_ok ? 0xFF00FF00u : 0xFFFF0000u);
  for (int y = 0; y < buf.height; y++) {
    uint16_t* row = (uint16_t*)buf.bits + y * buf.stride;
    for (int x = 0; x < buf.width; x++) row[x] = x < buf.width / 2 ? left : right;
  }
  ANativeWindow_unlockAndPost(a->window);
}

static int start_egl(struct app* a) {
  a->dpy = eglGetDisplay(EGL_DEFAULT_DISPLAY);
  if (!eglInitialize(a->dpy, NULL, NULL)) return 0;
  const EGLint attribs[] = {EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8,
                            EGL_RENDERABLE_TYPE, EGL_OPENGL_ES2_BIT, EGL_SURFACE_TYPE,
                            EGL_WINDOW_BIT, EGL_NONE};
  EGLConfig config;
  EGLint n = 0;
  if (!eglChooseConfig(a->dpy, attribs, &config, 1, &n) || n == 0) return 0;
  const EGLint ctx_attribs[] = {EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE};
  a->ctx = eglCreateContext(a->dpy, config, EGL_NO_CONTEXT, ctx_attribs);
  a->surface = eglCreateWindowSurface(a->dpy, config, a->window, NULL);
  if (a->ctx == EGL_NO_CONTEXT || a->surface == EGL_NO_SURFACE) return 0;
  return eglMakeCurrent(a->dpy, a->surface, a->surface, a->ctx);
}

static void draw_egl(struct app* a) {
  EGLint w = 0, h = 0;
  eglQuerySurface(a->dpy, a->surface, EGL_WIDTH, &w);
  eglQuerySurface(a->dpy, a->surface, EGL_HEIGHT, &h);
  glViewport(0, 0, w, h);
  glEnable(GL_SCISSOR_TEST);
  glScissor(0, 0, w / 2, h);
  glClearColor(0, 0, 1, 1);
  glClear(GL_COLOR_BUFFER_BIT);
  glScissor(w / 2, 0, w - w / 2, h);
  if (a->bitmap_ok) {
    glClearColor(0, 1, 0, 1);
  } else {
    glClearColor(1, 0, 0, 1);
  }
  glClear(GL_COLOR_BUFFER_BIT);
  glDisable(GL_SCISSOR_TEST);
  eglSwapBuffers(a->dpy, a->surface);
}

static void on_complete(void* context, ASurfaceTransactionStats* stats) {
  (void)context;
  ASurfaceControl** controls = NULL;
  size_t n = 0;
  ASurfaceTransactionStats_getASurfaceControls(stats, &controls, &n);
  ASurfaceTransactionStats_releaseASurfaceControls(controls);
  LOG("surface transaction complete: %zu controls, latch time %s, present fence %d", n,
      ASurfaceTransactionStats_getLatchTime(stats) > 0 ? "set" : "unset",
      ASurfaceTransactionStats_getPresentFenceFd(stats));
}

// Decodes the asset quadrants.png into a new AHardwareBuffer; null on failure.
static AHardwareBuffer* decode_asset(struct app* a) {
  AAsset* asset = AAssetManager_open(a->activity->assetManager, "quadrants.png",
                                     AASSET_MODE_STREAMING);
  if (!asset) {
    LOG("image decoder: no asset quadrants.png");
    return NULL;
  }
  AImageDecoder* decoder = NULL;
  int r = AImageDecoder_createFromAAsset(asset, &decoder);
  if (r != ANDROID_IMAGE_DECODER_SUCCESS) {
    LOG("image decoder: create failed: %s", AImageDecoder_resultToString(r));
    AAsset_close(asset);
    return NULL;
  }
  const AImageDecoderHeaderInfo* info = AImageDecoder_getHeaderInfo(decoder);
  int32_t w = AImageDecoderHeaderInfo_getWidth(info), h = AImageDecoderHeaderInfo_getHeight(info);
  LOG("image decoder: %dx%d %s, format %d", w, h, AImageDecoderHeaderInfo_getMimeType(info),
      AImageDecoderHeaderInfo_getAndroidBitmapFormat(info));
  AHardwareBuffer_Desc desc = {
      .width = (uint32_t)w,
      .height = (uint32_t)h,
      .layers = 1,
      .format = AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM,
      .usage = AHARDWAREBUFFER_USAGE_CPU_WRITE_OFTEN | AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN |
               AHARDWAREBUFFER_USAGE_GPU_SAMPLED_IMAGE | AHARDWAREBUFFER_USAGE_COMPOSER_OVERLAY,
  };
  AHardwareBuffer* buffer = NULL;
  void* pixels = NULL;
  if (AHardwareBuffer_allocate(&desc, &buffer) != 0 ||
      AHardwareBuffer_lock(buffer, AHARDWAREBUFFER_USAGE_CPU_WRITE_OFTEN, -1, NULL, &pixels) !=
          0) {
    LOG("image decoder: no hardware buffer");
    AImageDecoder_delete(decoder);
    AAsset_close(asset);
    if (buffer) AHardwareBuffer_release(buffer);
    return NULL;
  }
  AHardwareBuffer_describe(buffer, &desc);
  size_t stride = (size_t)desc.stride * 4;
  r = AImageDecoder_decodeImage(decoder, pixels, stride, stride * desc.height);
  AHardwareBuffer_unlock(buffer, NULL);
  LOG("image decoder: decoded %dx%d into a hardware buffer (stride %u, minimum %zu): %s", w, h,
      desc.stride, AImageDecoder_getMinimumStride(decoder), AImageDecoder_resultToString(r));
  AImageDecoder_delete(decoder);
  AAsset_close(asset);
  if (r != ANDROID_IMAGE_DECODER_SUCCESS) {
    AHardwareBuffer_release(buffer);
    return NULL;
  }
  return buffer;
}

// A layer of its own above the window's content, in its middle.
static void show_layer(struct app* a) {
  AHardwareBuffer* buffer = decode_asset(a);
  if (!buffer) return;
  AHardwareBuffer_Desc desc;
  AHardwareBuffer_describe(buffer, &desc);
  a->layer = ASurfaceControl_createFromWindow(a->window, "nativegraphics-layer");
  if (!a->layer) {
    LOG("surface control: createFromWindow failed");
    AHardwareBuffer_release(buffer);
    return;
  }
  int32_t x = (a->window_w - (int32_t)desc.width) / 2, y = (a->window_h - (int32_t)desc.height) / 2;
  ASurfaceTransaction* t = ASurfaceTransaction_create();
  ASurfaceTransaction_setBuffer(t, a->layer, buffer, -1);
  ASurfaceTransaction_setBufferTransparency(t, a->layer, ASURFACE_TRANSACTION_TRANSPARENCY_OPAQUE);
  ASurfaceTransaction_setPosition(t, a->layer, x, y);
  ASurfaceTransaction_setZOrder(t, a->layer, 1);
  ASurfaceTransaction_setVisibility(t, a->layer, ASURFACE_TRANSACTION_VISIBILITY_SHOW);
  ASurfaceTransaction_setOnComplete(t, a, on_complete);
  ASurfaceTransaction_apply(t);
  ASurfaceTransaction_delete(t);
  AHardwareBuffer_release(buffer);
  LOG("surface control: layer %ux%u at %d,%d", desc.width, desc.height, x, y);
}

static void on_frame(int64_t frame_time_nanos, void* data) {
  struct app* a = data;
  (void)frame_time_nanos;
  if (!a->window) return;
  if (a->egl) {
    draw_egl(a);
  } else {
    draw_cpu(a);
  }
  if (a->frames++ == 0) {
    int32_t w = ANativeWindow_getWidth(a->window), h = ANativeWindow_getHeight(a->window);
    LOG("first frame from AChoreographer: %s, buffers %dx%d", a->egl ? "egl" : "cpu", w, h);
  }
  // The layer once the window has shown a frame.
  if (a->sc && a->frames == 2 && !a->layer) show_layer(a);
  // A few frames, each from the next vsync.
  if (a->frames < 30) AChoreographer_postFrameCallback64(AChoreographer_getInstance(), on_frame, a);
}

static void on_window_created(ANativeActivity* activity, ANativeWindow* window) {
  struct app* a = activity->instance;
  a->window = window;
  int32_t w = ANativeWindow_getWidth(window), h = ANativeWindow_getHeight(window);
  a->window_w = w;
  a->window_h = h;
  int32_t format = a->egl ? 0 : WINDOW_FORMAT_RGB_565;
  int r = ANativeWindow_setBuffersGeometry(window, w / 4 > 0 ? w / 4 : 1, h / 4 > 0 ? h / 4 : 1,
                                           format);
  ANativeWindow_setFrameRate(window, 60.0f, ANATIVEWINDOW_FRAME_RATE_COMPATIBILITY_DEFAULT);
  LOG("window %dx%d, buffers set to %dx%d: %d, format %d", w, h, w / 4, h / 4, r,
      ANativeWindow_getFormat(window));
  if (a->egl && !start_egl(a)) {
    LOG("EGL failed: 0x%x", eglGetError());
    return;
  }
  a->frames = 0;
  AChoreographer_postFrameCallback64(AChoreographer_getInstance(), on_frame, a);
}

static void on_window_destroyed(ANativeActivity* activity, ANativeWindow* window) {
  struct app* a = activity->instance;
  (void)window;
  if (a->layer) {
    ASurfaceControl_release(a->layer);
    a->layer = NULL;
  }
  if (a->egl && a->dpy != EGL_NO_DISPLAY) {
    eglMakeCurrent(a->dpy, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
    if (a->surface != EGL_NO_SURFACE) eglDestroySurface(a->dpy, a->surface);
    if (a->ctx != EGL_NO_CONTEXT) eglDestroyContext(a->dpy, a->ctx);
    a->surface = EGL_NO_SURFACE;
    a->ctx = EGL_NO_CONTEXT;
  }
  a->window = NULL;
}

// The activity's meta-data org.andruna.native.mode ("cpu", "egl" or "sc").
static int mode_is(ANativeActivity* activity, const char* mode) {
  JNIEnv* env = activity->env;
  jclass cls = (*env)->GetObjectClass(env, activity->clazz);
  jmethodID pm_m = (*env)->GetMethodID(env, cls, "getPackageManager",
                                       "()Landroid/content/pm/PackageManager;");
  jmethodID cn_m = (*env)->GetMethodID(env, cls, "getComponentName",
                                       "()Landroid/content/ComponentName;");
  jobject pm = (*env)->CallObjectMethod(env, activity->clazz, pm_m);
  jobject cn = (*env)->CallObjectMethod(env, activity->clazz, cn_m);
  jclass pm_class = (*env)->GetObjectClass(env, pm);
  jmethodID info_m = (*env)->GetMethodID(env, pm_class, "getActivityInfo",
                                         "(Landroid/content/ComponentName;I)"
                                         "Landroid/content/pm/ActivityInfo;");
  jobject info = (*env)->CallObjectMethod(env, pm, info_m, cn, 0x80 /* GET_META_DATA */);
  int egl = 0;
  if (!(*env)->ExceptionCheck(env) && info) {
    jclass info_class = (*env)->GetObjectClass(env, info);
    jfieldID meta_f = (*env)->GetFieldID(env, info_class, "metaData", "Landroid/os/Bundle;");
    jobject meta = (*env)->GetObjectField(env, info, meta_f);
    if (meta) {
      jclass bundle = (*env)->GetObjectClass(env, meta);
      jmethodID get = (*env)->GetMethodID(env, bundle, "getString",
                                          "(Ljava/lang/String;)Ljava/lang/String;");
      jstring key = (*env)->NewStringUTF(env, "org.andruna.native.mode");
      jstring v = (*env)->CallObjectMethod(env, meta, get, key);
      if (v) {
        const char* s = (*env)->GetStringUTFChars(env, v, NULL);
        egl = s && strcmp(s, mode) == 0;
        (*env)->ReleaseStringUTFChars(env, v, s);
      }
    }
  }
  (*env)->ExceptionClear(env);
  return egl;
}

JNIEXPORT void ANativeActivity_onCreate(ANativeActivity* activity, void* saved, size_t size) {
  (void)saved;
  (void)size;
  memset(&g_app, 0, sizeof(g_app));
  g_app.activity = activity;
  g_app.dpy = EGL_NO_DISPLAY;
  g_app.surface = EGL_NO_SURFACE;
  g_app.ctx = EGL_NO_CONTEXT;
  activity->instance = &g_app;
  g_app.egl = mode_is(activity, "egl");
  g_app.sc = mode_is(activity, "sc");
  g_app.bitmap_ok = check_bitmap(activity->env);
  LOG("onCreate: mode %s, AndroidBitmap %s", g_app.egl ? "egl" : g_app.sc ? "sc" : "cpu",
      g_app.bitmap_ok ? "ok" : "failed");
  activity->callbacks->onNativeWindowCreated = on_window_created;
  activity->callbacks->onNativeWindowDestroyed = on_window_destroyed;
}
