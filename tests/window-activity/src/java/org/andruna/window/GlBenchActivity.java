package org.andruna.window;

import android.app.Activity;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.opengl.GLES20;
import android.opengl.GLSurfaceView;
import android.os.Bundle;
import android.os.SystemClock;
import android.util.Log;
import android.view.View;
import android.widget.FrameLayout;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.FloatBuffer;
import java.util.Arrays;

import javax.microedition.khronos.opengles.GL10;

/**
 * A GL thread drawing continuously (a GLSurfaceView with many small draw
 * calls per frame) while HWUI draws a view that changes every frame: the
 * load of a game with an animated overlay. After a warm-up it measures the
 * GL thread's time in onDrawFrame, the interval between its frames and the
 * interval between the view's frames, and reports them on standard output
 * ("glbench: ...", crates/andruna-sysd/tests/native_graphics.rs).
 */
public class GlBenchActivity extends Activity {
    private static final String TAG = "GlBench";
    private static final int WARMUP = 60;
    private static final int FRAMES = 600;
    private static final int DRAWS = 400;

    private final long[] mGlDraw = new long[FRAMES];
    private final long[] mGlInterval = new long[FRAMES];
    private final long[] mUiInterval = new long[FRAMES];
    private int mGlFrames;
    private int mUiFrames;
    private long mLastGl;
    private long mLastUi;
    private boolean mReported;
    private GLSurfaceView mGl;
    /** Meta-data org.andruna.window.solo: the view is drawn once (the GL thread alone). */
    private boolean mSolo;

    private static void out(String line) {
        System.out.println(line);
        System.out.flush();
        Log.i(TAG, line);
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        try {
            Bundle meta = getPackageManager().getActivityInfo(getComponentName(),
                    android.content.pm.PackageManager.GET_META_DATA).metaData;
            mSolo = meta != null && meta.getBoolean("org.andruna.window.solo");
        } catch (android.content.pm.PackageManager.NameNotFoundException e) {
            mSolo = false;
        }
        FrameLayout root = new FrameLayout(this);
        mGl = new GLSurfaceView(this);
        mGl.setEGLContextClientVersion(2);
        mGl.setRenderer(new GLSurfaceView.Renderer() {
            private int mProgram;
            private FloatBuffer mQuad;

            @Override
            public void onSurfaceCreated(GL10 gl,
                    javax.microedition.khronos.egl.EGLConfig config) {
                mProgram = program();
                float[] v = {-0.02f, -0.02f, 0.02f, -0.02f, 0f, 0.02f};
                mQuad = ByteBuffer.allocateDirect(v.length * 4).order(ByteOrder.nativeOrder())
                        .asFloatBuffer();
                mQuad.put(v).position(0);
            }

            @Override
            public void onSurfaceChanged(GL10 gl, int width, int height) {
                GLES20.glViewport(0, 0, width, height);
            }

            @Override
            public void onDrawFrame(GL10 gl) {
                long t0 = System.nanoTime();
                GLES20.glClearColor(0.1f, 0.2f, 0.3f, 1f);
                GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT);
                GLES20.glUseProgram(mProgram);
                int pos = GLES20.glGetAttribLocation(mProgram, "pos");
                int off = GLES20.glGetUniformLocation(mProgram, "off");
                GLES20.glEnableVertexAttribArray(pos);
                GLES20.glVertexAttribPointer(pos, 2, GLES20.GL_FLOAT, false, 0, mQuad);
                for (int i = 0; i < DRAWS; i++) {
                    GLES20.glUniform2f(off, (i % 20) / 10f - 0.95f, (i / 20) / 10f - 0.95f);
                    GLES20.glDrawArrays(GLES20.GL_TRIANGLES, 0, 3);
                }
                long t1 = System.nanoTime();
                glFrame(t1 - t0, t1);
            }
        });
        root.addView(mGl);
        View overlay = new View(this) {
            private final Paint mPaint = new Paint();
            private int mN;

            @Override
            protected void onDraw(Canvas c) {
                mPaint.setColor(Color.WHITE);
                mPaint.setTextSize(48);
                for (int i = 0; i < 20; i++) {
                    c.drawText("frame " + (mN + i), 40, 80 + i * 56, mPaint);
                }
                mN++;
                uiFrame(System.nanoTime());
                if (!mReported && !mSolo) {
                    postInvalidateOnAnimation();
                }
            }
        };
        root.addView(overlay);
        setContentView(root);
        out("glbench: started at " + SystemClock.uptimeMillis() + " ms");
    }

    private synchronized void glFrame(long draw, long now) {
        if (mLastGl != 0 && mGlFrames < WARMUP + FRAMES) {
            if (mGlFrames >= WARMUP) {
                mGlDraw[mGlFrames - WARMUP] = draw;
                mGlInterval[mGlFrames - WARMUP] = now - mLastGl;
            }
            mGlFrames++;
        }
        mLastGl = now;
        report();
    }

    private synchronized void uiFrame(long now) {
        if (mLastUi != 0 && mUiFrames < WARMUP + FRAMES) {
            if (mUiFrames >= WARMUP) {
                mUiInterval[mUiFrames - WARMUP] = now - mLastUi;
            }
            mUiFrames++;
        }
        mLastUi = now;
        report();
    }

    private void report() {
        if (mReported || mGlFrames < WARMUP + FRAMES
                || (!mSolo && mUiFrames < WARMUP + FRAMES)) {
            return;
        }
        mReported = true;
        out("glbench: gl draw " + stats(mGlDraw) + "; gl interval " + stats(mGlInterval)
                + (mSolo ? "; ui drawn once" : "; ui interval " + stats(mUiInterval))
                + "; frames " + FRAMES + ", draws per gl frame " + DRAWS);
    }

    /** Mean and 99th percentile, in milliseconds. */
    private static String stats(long[] ns) {
        long[] s = ns.clone();
        Arrays.sort(s);
        double sum = 0;
        for (long v : s) {
            sum += v;
        }
        double mean = sum / s.length / 1e6;
        double p99 = s[(int) (s.length * 0.99)] / 1e6;
        return String.format(java.util.Locale.ROOT, "mean %.2f p99 %.2f ms", mean, p99);
    }

    private static int program() {
        int vs = shader(GLES20.GL_VERTEX_SHADER,
                "attribute vec2 pos; uniform vec2 off;"
                + " void main() { gl_Position = vec4(pos + off, 0.0, 1.0); }");
        int fs = shader(GLES20.GL_FRAGMENT_SHADER,
                "precision mediump float; void main() { gl_FragColor = vec4(1.0, 0.6, 0.1, 1.0); }");
        int p = GLES20.glCreateProgram();
        GLES20.glAttachShader(p, vs);
        GLES20.glAttachShader(p, fs);
        GLES20.glLinkProgram(p);
        return p;
    }

    private static int shader(int type, String src) {
        int s = GLES20.glCreateShader(type);
        GLES20.glShaderSource(s, src);
        GLES20.glCompileShader(s);
        return s;
    }

    @Override
    protected void onResume() {
        super.onResume();
        mGl.onResume();
    }

    @Override
    protected void onPause() {
        mGl.onPause();
        super.onPause();
    }
}
