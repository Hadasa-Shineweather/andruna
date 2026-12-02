// Guest test of andruna-gles' libGLESv1_CM.so, built freestanding (no libc)
// as Android ELF by tools/build_guest.py and run by tests/guest.rs through
// andruna-gles-run. It links only libEGL.so and libGLESv1_CM.so, as an
// OpenGL ES 1.x app does, so every GL function below must be an export of
// libGLESv1_CM.so: the ones ES 1.x shares with ES 2.0 (glClear,
// glDrawArrays, glBlendFunc, glReadPixels, ...), which ANGLE lists under
// ES 2.0, and OES functions ANGLE exports only under their core names
// (glBlendFuncSeparateOES, glBlendEquationSeparateOES, glOrthofOES).
// An ES 2.0 context then shows the OES names reach the core functions.
//
// The loader calls main and exits with its result: 0 when every check
// passes, otherwise the number of the first failed check.

#define EGL_NO_PLATFORM_SPECIFIC_TYPES 1
#define GL_GLEXT_PROTOTYPES 1
#include <EGL/egl.h>
#include <GLES/gl.h>
#include <GLES/glext.h>

#define CHECK(n, cond) \
  do {                 \
    if (!(cond)) return (n); \
  } while (0)

static int near(unsigned a, unsigned b) { return a + 2 >= b && b + 2 >= a; }

static int pixel_is(int x, int y, unsigned r, unsigned g, unsigned b) {
  unsigned char p[4] = {0, 0, 0, 0};
  glReadPixels(x, y, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, p);
  return near(p[0], r) && near(p[1], g) && near(p[2], b);
}

// Whether the extension string `list` names `name`.
static int has(const char* list, const char* name) {
  for (const char* p = list; *p;) {
    const char* a = p;
    const char* b = name;
    while (*b && *a == *b) a++, b++;
    if (!*b && (*a == ' ' || *a == 0)) return 1;
    while (*p && *p != ' ') p++;
    while (*p == ' ') p++;
  }
  return 0;
}

int main(void) {
  EGLDisplay dpy = eglGetDisplay(EGL_DEFAULT_DISPLAY);
  CHECK(1, dpy != EGL_NO_DISPLAY);
  CHECK(2, eglInitialize(dpy, 0, 0));
  CHECK(3, eglBindAPI(EGL_OPENGL_ES_API));
  const EGLint attribs[] = {EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8,
                            EGL_SURFACE_TYPE, EGL_PBUFFER_BIT, EGL_RENDERABLE_TYPE,
                            EGL_OPENGL_ES_BIT, EGL_NONE};
  EGLConfig config;
  EGLint n = 0;
  CHECK(4, eglChooseConfig(dpy, attribs, &config, 1, &n) && n == 1);
  const EGLint pb[] = {EGL_WIDTH, 16, EGL_HEIGHT, 16, EGL_NONE};
  EGLSurface surface = eglCreatePbufferSurface(dpy, config, pb);
  CHECK(5, surface != EGL_NO_SURFACE);
  const EGLint ctx_attribs[] = {EGL_CONTEXT_CLIENT_VERSION, 1, EGL_NONE};
  EGLContext ctx = eglCreateContext(dpy, config, EGL_NO_CONTEXT, ctx_attribs);
  CHECK(6, ctx != EGL_NO_CONTEXT);
  CHECK(7, eglMakeCurrent(dpy, surface, surface, ctx));

  // Functions ES 1.x shares with ES 2.0.
  glViewport(0, 0, 16, 16);
  glClearColor(0.0f, 0.0f, 1.0f, 1.0f);
  glClear(GL_COLOR_BUFFER_BIT);
  CHECK(8, pixel_is(8, 8, 0, 0, 255));
  CHECK(9, glGetError() == GL_NO_ERROR);

  // The fixed-function pipeline: a red quad over the left half, drawn with
  // glDrawArrays from a client vertex array, in an orthographic projection
  // set with the OES name of glOrthof.
  glMatrixMode(GL_PROJECTION);
  glLoadIdentity();
  glOrthofOES(0.0f, 16.0f, 0.0f, 16.0f, -1.0f, 1.0f);
  glMatrixMode(GL_MODELVIEW);
  glLoadIdentity();
  static const GLfloat quad[] = {0, 0, 8, 0, 0, 16, 8, 16};
  glEnableClientState(GL_VERTEX_ARRAY);
  glVertexPointer(2, GL_FLOAT, 0, quad);
  glColor4f(1.0f, 0.0f, 0.0f, 1.0f);
  glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
  CHECK(10, pixel_is(4, 8, 255, 0, 0));
  CHECK(11, pixel_is(12, 8, 0, 0, 255));

  // Blending: half green over the whole surface.
  glEnable(GL_BLEND);
  glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
  static const GLfloat full[] = {0, 0, 16, 0, 0, 16, 16, 16};
  glVertexPointer(2, GL_FLOAT, 0, full);
  glColor4f(0.0f, 1.0f, 0.0f, 0.5f);
  glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
  glDisable(GL_BLEND);
  glDisableClientState(GL_VERTEX_ARRAY);
  CHECK(12, pixel_is(4, 8, 128, 128, 0));
  CHECK(13, pixel_is(12, 8, 0, 128, 128));
  CHECK(14, glGetError() == GL_NO_ERROR);

  // The ES 1.x context does not offer OES_blend_func_separate (ANGLE has
  // no ES 1.x blend_func_separate): the OES name is there, and calling it
  // is an error, not a crash.
  const char* ext = (const char*)glGetString(GL_EXTENSIONS);
  CHECK(15, ext != 0 && !has(ext, "GL_OES_blend_func_separate"));
  glBlendFuncSeparateOES(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA, GL_ONE, GL_ZERO);
  CHECK(16, glGetError() == GL_INVALID_OPERATION);

  eglMakeCurrent(dpy, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
  eglDestroyContext(dpy, ctx);

  // In an ES 2.0 context the OES names are the core functions: the blend
  // state they set reads back.
  const EGLint attribs2[] = {EGL_SURFACE_TYPE, EGL_PBUFFER_BIT, EGL_RENDERABLE_TYPE,
                             EGL_OPENGL_ES2_BIT, EGL_NONE};
  CHECK(17, eglChooseConfig(dpy, attribs2, &config, 1, &n) && n == 1);
  EGLSurface surface2 = eglCreatePbufferSurface(dpy, config, pb);
  const EGLint ctx2_attribs[] = {EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE};
  EGLContext ctx2 = eglCreateContext(dpy, config, EGL_NO_CONTEXT, ctx2_attribs);
  CHECK(18, surface2 != EGL_NO_SURFACE && ctx2 != EGL_NO_CONTEXT);
  CHECK(19, eglMakeCurrent(dpy, surface2, surface2, ctx2));
  glBlendFuncSeparateOES(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA, GL_ONE, GL_ZERO);
  glBlendEquationSeparateOES(GL_FUNC_ADD_OES, GL_FUNC_REVERSE_SUBTRACT_OES);
  CHECK(20, glGetError() == GL_NO_ERROR);
  GLint v[4] = {0, 0, 0, 0};
  glGetIntegerv(GL_BLEND_SRC_RGB_OES, &v[0]);
  glGetIntegerv(GL_BLEND_DST_RGB_OES, &v[1]);
  glGetIntegerv(GL_BLEND_SRC_ALPHA_OES, &v[2]);
  glGetIntegerv(GL_BLEND_DST_ALPHA_OES, &v[3]);
  CHECK(21, v[0] == GL_SRC_ALPHA && v[1] == GL_ONE_MINUS_SRC_ALPHA && v[2] == GL_ONE &&
                v[3] == GL_ZERO);
  glGetIntegerv(GL_BLEND_EQUATION_RGB_OES, &v[0]);
  glGetIntegerv(GL_BLEND_EQUATION_ALPHA_OES, &v[1]);
  CHECK(22, v[0] == GL_FUNC_ADD_OES && v[1] == GL_FUNC_REVERSE_SUBTRACT_OES);
  eglMakeCurrent(dpy, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
  eglDestroyContext(dpy, ctx2);
  eglDestroySurface(dpy, surface2);
  eglDestroySurface(dpy, surface);
  eglTerminate(dpy);
  return 0;
}
