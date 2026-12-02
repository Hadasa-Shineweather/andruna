package org.andruna.window;

import android.app.Activity;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.SurfaceTexture;
import android.opengl.EGL14;
import android.opengl.EGLConfig;
import android.opengl.EGLContext;
import android.opengl.EGLDisplay;
import android.opengl.EGLSurface;
import android.opengl.GLES20;
import android.opengl.GLSurfaceView;
import android.os.Bundle;
import android.os.SystemClock;
import android.util.Log;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.TextureView;
import android.view.View;
import android.widget.LinearLayout;

import javax.microedition.khronos.opengles.GL10;

/**
 * Surfaces that are not the window's (docs/decisions/0120), side by side in
 * equal columns below a strip that fits the system bars:
 *
 * <ul>
 *   <li>with the meta-data {@code org.andruna.window.gl}, a GLSurfaceView
 *       whose renderer clears to {@link #GL_COLOR} as read back from a
 *       texture GLUtils.texImage2D uploaded (a child surface below the
 *       window, seen through the hole HWUI punches);
 *   <li>a SurfaceView drawn on the CPU with lockCanvas in {@link #CPU_COLOR};
 *   <li>with the meta-data {@code org.andruna.window.texture}, a TextureView
 *       whose SurfaceTexture is drawn with lockCanvas in
 *       {@link #TEXTURE_COLOR}, and one cleared through EGL14 and GLES20 to
 *       {@link #TEXTURE_GL_COLOR};
 *   <li>a view with a software layer and half alpha, {@link #LAYER_COLOR}
 *       over the background once a transaction's commit listener ran.
 * </ul>
 *
 * crates/andruna-sysd/tests/window_activity.rs finds each color in its
 * column of a screenshot. Each surface's first frame is reported on
 * standard output.
 */
public class SurfacesActivity extends Activity {
    private static final String TAG = "WindowSurfaces";
    public static final int BACKGROUND = 0xFF00897B;
    public static final int GL_COLOR = 0xFFE91E63;
    public static final int CPU_COLOR = 0xFF3F51B5;
    public static final int TEXTURE_COLOR = 0xFFFF9800;
    /** The second TextureView's, cleared with OpenGL ES through EGL14. */
    public static final int TEXTURE_GL_COLOR = 0xFF4CAF50;
    /** Drawn at alpha 0.5 over {@link #BACKGROUND}. */
    public static final int LAYER_COLOR = 0xFFFFFFFF;

    private GLSurfaceView mGl;

    private static void step(String name) {
        String line = "surfaces: " + name + " at " + SystemClock.uptimeMillis() + " ms";
        System.out.println(line);
        System.out.flush();
        Log.i(TAG, line);
    }

    private boolean meta(String key) {
        try {
            Bundle meta = getPackageManager().getActivityInfo(getComponentName(),
                    android.content.pm.PackageManager.GET_META_DATA).metaData;
            return meta != null && meta.getBoolean(key);
        } catch (android.content.pm.PackageManager.NameNotFoundException e) {
            return false;
        }
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        step("onCreate");
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(BACKGROUND);
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            android.graphics.Insets bars =
                    insets.getInsets(android.view.WindowInsets.Type.systemBars());
            v.setPadding(bars.left, bars.top, bars.right, bars.bottom);
            return android.view.WindowInsets.CONSUMED;
        });

        // A strip with a software layer at half alpha.
        View layer = new View(this);
        // The strip gets its color when a transaction's commit listener is
        // called (SurfaceControl.Transaction callbacks).
        layer.setBackgroundColor(BACKGROUND);
        layer.setLayerType(View.LAYER_TYPE_SOFTWARE, null);
        layer.setAlpha(0.5f);
        root.addView(layer, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f));

        LinearLayout columns = new LinearLayout(this);
        columns.setOrientation(LinearLayout.HORIZONTAL);
        root.addView(columns, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, 0, 3f));

        if (meta("org.andruna.window.gl")) {
            addGl(columns);
        }

        SurfaceView cpu = new SurfaceView(this);
        cpu.getHolder().addCallback(new SurfaceHolder.Callback() {
            @Override
            public void surfaceCreated(SurfaceHolder holder) {
                step("cpu surface created");
            }

            @Override
            public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
                Canvas c = holder.lockCanvas();
                if (c == null) {
                    step("cpu lockCanvas failed");
                    return;
                }
                c.drawColor(CPU_COLOR);
                holder.unlockCanvasAndPost(c);
                step("cpu first frame " + width + "x" + height);
            }

            @Override
            public void surfaceDestroyed(SurfaceHolder holder) {
                step("cpu surface destroyed");
            }
        });
        columns.addView(cpu, column());

        if (meta("org.andruna.window.texture")) {
            columns.addView(textureView(false), column());
            columns.addView(textureView(true), column());
        }
        setContentView(root);
        new android.view.SurfaceControl.Transaction()
                .addTransactionCommittedListener(getMainExecutor(), () -> {
                    layer.setBackgroundColor(LAYER_COLOR);
                    step("transaction committed");
                })
                .apply();
    }

    private void addGl(LinearLayout columns) {
        mGl = new GLSurfaceView(this);
        mGl.setEGLContextClientVersion(2);
        mGl.setRenderer(new GLSurfaceView.Renderer() {
            private boolean mFirst = true;
            private int mClear = Color.BLACK;

            @Override
            public void onSurfaceCreated(GL10 gl,
                    javax.microedition.khronos.egl.EGLConfig config) {
                step("gl surface created");
                mClear = colorThroughTexture(GL_COLOR);
            }

            @Override
            public void onSurfaceChanged(GL10 gl, int width, int height) {
                step("gl surface " + width + "x" + height);
                GLES20.glViewport(0, 0, width, height);
            }

            @Override
            public void onDrawFrame(GL10 gl) {
                GLES20.glClearColor(Color.red(mClear) / 255f, Color.green(mClear) / 255f,
                        Color.blue(mClear) / 255f, 1f);
                GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT);
                if (mFirst) {
                    mFirst = false;
                    step("gl first frame");
                }
            }
        });
        mGl.setRenderMode(GLSurfaceView.RENDERMODE_WHEN_DIRTY);
        columns.addView(mGl, column());
    }

    /** A TextureView drawn with lockCanvas, or with OpenGL ES ({@code gl}). */
    private TextureView textureView(boolean gl) {
        TextureView texture = new TextureView(this);
        texture.setSurfaceTextureListener(new TextureView.SurfaceTextureListener() {
            @Override
            public void onSurfaceTextureAvailable(SurfaceTexture st, int width, int height) {
                if (gl) {
                    new Thread(() -> drawWithGl(st, width, height), "TextureGL").start();
                    return;
                }
                Surface s = new Surface(st);
                try {
                    Canvas c = s.lockCanvas(null);
                    c.drawColor(TEXTURE_COLOR);
                    s.unlockCanvasAndPost(c);
                    step("texture first frame " + width + "x" + height);
                } catch (RuntimeException e) {
                    step("texture drawing failed: " + e);
                } finally {
                    s.release();
                }
            }

            @Override
            public void onSurfaceTextureSizeChanged(SurfaceTexture st, int width, int height) {}

            @Override
            public boolean onSurfaceTextureDestroyed(SurfaceTexture st) {
                return true;
            }

            @Override
            public void onSurfaceTextureUpdated(SurfaceTexture st) {}
        });
        return texture;
    }

    /** Clears a SurfaceTexture to {@link #TEXTURE_GL_COLOR} through EGL14. */
    private static void drawWithGl(SurfaceTexture st, int width, int height) {
        EGLDisplay dpy = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY);
        int[] version = new int[2];
        if (!EGL14.eglInitialize(dpy, version, 0, version, 1)) {
            step("texture gl: eglInitialize failed");
            return;
        }
        int[] attribs = {EGL14.EGL_RED_SIZE, 8, EGL14.EGL_GREEN_SIZE, 8, EGL14.EGL_BLUE_SIZE, 8,
                EGL14.EGL_ALPHA_SIZE, 8, EGL14.EGL_RENDERABLE_TYPE, EGL14.EGL_OPENGL_ES2_BIT,
                EGL14.EGL_SURFACE_TYPE, EGL14.EGL_WINDOW_BIT, EGL14.EGL_NONE};
        EGLConfig[] configs = new EGLConfig[1];
        int[] count = new int[1];
        if (!EGL14.eglChooseConfig(dpy, attribs, 0, configs, 0, 1, count, 0) || count[0] == 0) {
            step("texture gl: no config");
            return;
        }
        EGLContext ctx = EGL14.eglCreateContext(dpy, configs[0], EGL14.EGL_NO_CONTEXT,
                new int[] {EGL14.EGL_CONTEXT_CLIENT_VERSION, 2, EGL14.EGL_NONE}, 0);
        EGLSurface surface = EGL14.eglCreateWindowSurface(dpy, configs[0], st,
                new int[] {EGL14.EGL_NONE}, 0);
        if (ctx == EGL14.EGL_NO_CONTEXT || surface == EGL14.EGL_NO_SURFACE
                || !EGL14.eglMakeCurrent(dpy, surface, surface, ctx)) {
            step("texture gl: no context or surface, error 0x"
                    + Integer.toHexString(EGL14.eglGetError()));
            return;
        }
        GLES20.glViewport(0, 0, width, height);
        GLES20.glClearColor(Color.red(TEXTURE_GL_COLOR) / 255f,
                Color.green(TEXTURE_GL_COLOR) / 255f, Color.blue(TEXTURE_GL_COLOR) / 255f, 1f);
        GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT);
        boolean swapped = EGL14.eglSwapBuffers(dpy, surface);
        step("texture gl first frame " + width + "x" + height + (swapped ? "" : " (swap failed)"));
        EGL14.eglMakeCurrent(dpy, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE,
                EGL14.EGL_NO_CONTEXT);
        EGL14.eglDestroySurface(dpy, surface);
        EGL14.eglDestroyContext(dpy, ctx);
    }

    /**
     * The color a 1x1 bitmap of {@code color} has after GLUtils.texImage2D
     * uploaded it into a texture: read back from the texture through a
     * framebuffer. Black when the upload failed, so the GLSurfaceView's
     * color shows that GLUtils works.
     */
    private static int colorThroughTexture(int color) {
        android.graphics.Bitmap bitmap =
                android.graphics.Bitmap.createBitmap(1, 1, android.graphics.Bitmap.Config.ARGB_8888);
        bitmap.eraseColor(color);
        int[] ids = new int[1];
        GLES20.glGenTextures(1, ids, 0);
        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, ids[0]);
        android.opengl.GLUtils.texImage2D(GLES20.GL_TEXTURE_2D, 0, bitmap, 0);
        int[] fb = new int[1];
        GLES20.glGenFramebuffers(1, fb, 0);
        GLES20.glBindFramebuffer(GLES20.GL_FRAMEBUFFER, fb[0]);
        GLES20.glFramebufferTexture2D(GLES20.GL_FRAMEBUFFER, GLES20.GL_COLOR_ATTACHMENT0,
                GLES20.GL_TEXTURE_2D, ids[0], 0);
        java.nio.ByteBuffer px = java.nio.ByteBuffer.allocateDirect(4);
        GLES20.glReadPixels(0, 0, 1, 1, GLES20.GL_RGBA, GLES20.GL_UNSIGNED_BYTE, px);
        GLES20.glBindFramebuffer(GLES20.GL_FRAMEBUFFER, 0);
        GLES20.glDeleteFramebuffers(1, fb, 0);
        GLES20.glDeleteTextures(1, ids, 0);
        bitmap.recycle();
        int read = Color.rgb(px.get(0) & 0xFF, px.get(1) & 0xFF, px.get(2) & 0xFF);
        step("GLUtils.texImage2D read back " + Integer.toHexString(read));
        return read;
    }

    private static LinearLayout.LayoutParams column() {
        return new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.MATCH_PARENT, 1f);
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (mGl != null) {
            mGl.onResume();
        }
        step("onResume");
    }

    @Override
    protected void onPause() {
        if (mGl != null) {
            mGl.onPause();
        }
        super.onPause();
        step("onPause");
    }
}
