package org.andruna.interact;

import android.app.Activity;
import android.content.res.Configuration;
import android.graphics.Color;
import android.os.Bundle;
import android.text.Editable;
import android.text.TextWatcher;
import android.util.Log;
import android.util.TypedValue;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewTreeObserver;
import android.widget.EditText;
import android.widget.LinearLayout;

import java.nio.charset.StandardCharsets;

/**
 * The window interaction test app (crates/andruna-sysd/tests/window_interaction.rs):
 * an EditText at the top and an orange touch target filling the rest, on a
 * teal background. Everything the test checks is reported in the log at
 * warning level (the level sysd's log of the app's output keeps; standard
 * output goes to the log at info level, which it drops), one line each,
 * prefixed "interact: ":
 *
 * <pre>
 * config &lt;screenWidthDp&gt; &lt;screenHeightDp&gt; &lt;densityDpi&gt;   onCreate and onConfigurationChanged
 * layout &lt;width&gt; &lt;height&gt;      the root's size in px, when it changes
 * draw &lt;width&gt; &lt;height&gt;        the first draw at a new size
 * target &lt;x&gt; &lt;y&gt; &lt;width&gt; &lt;height&gt;   the target's position in the window, px
 * touch &lt;action&gt; &lt;x&gt; &lt;y&gt; &lt;toolType&gt;   in the target, view coordinates, px
 * click
 * text &lt;hex&gt;                   the EditText's text, UTF-8 in hex, on each change
 * focus &lt;0|1&gt;                   the EditText's focus
 * window-focus &lt;0|1&gt;            the window's input focus (keys go to a focused window only)
 * </pre>
 */
public class MainActivity extends Activity {
    private static final String TAG = "Interact";
    public static final int BACKGROUND = 0xFF00897B;
    public static final int TARGET = 0xFFFB8C00;

    private int mLaidW = -1;
    private int mLaidH = -1;
    private int mDrawnW = -1;
    private int mDrawnH = -1;

    static void report(String line) {
        Log.w(TAG, "interact: " + line);
    }

    private void reportConfig(Configuration c) {
        report("config " + c.screenWidthDp + " " + c.screenHeightDp + " " + c.densityDpi);
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        reportConfig(getResources().getConfiguration());
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(BACKGROUND);

        EditText edit = new EditText(this);
        edit.setSingleLine(true);
        edit.setBackgroundColor(Color.WHITE);
        edit.setTextColor(Color.BLACK);
        edit.setTextSize(TypedValue.COMPLEX_UNIT_DIP, 20);
        edit.setShowSoftInputOnFocus(false);
        edit.addTextChangedListener(new TextWatcher() {
            @Override
            public void beforeTextChanged(CharSequence s, int start, int count, int after) {}

            @Override
            public void onTextChanged(CharSequence s, int start, int before, int count) {}

            @Override
            public void afterTextChanged(Editable s) {
                report("text " + hex(s.toString()));
            }
        });
        edit.setOnFocusChangeListener((v, has) -> report("focus " + (has ? 1 : 0)));
        int pad = (int) TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, 8,
                getResources().getDisplayMetrics());
        LinearLayout.LayoutParams ep = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        ep.setMargins(pad, pad, pad, pad);
        root.addView(edit, ep);

        View target = new View(this) {
            @Override
            public boolean onTouchEvent(MotionEvent e) {
                report("touch " + e.getActionMasked() + " " + Math.round(e.getX()) + " "
                        + Math.round(e.getY()) + " " + e.getToolType(0));
                return super.onTouchEvent(e);
            }
        };
        target.setBackgroundColor(TARGET);
        target.setClickable(true);
        target.setOnClickListener(v -> report("click"));
        LinearLayout.LayoutParams tp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f);
        tp.setMargins(pad, pad, pad, pad);
        root.addView(target, tp);
        // Edge to edge (target SDK 36): the content keeps clear of the
        // system bars, the caption bar included (ADR 0031), as apps do.
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            android.graphics.Insets bars =
                    insets.getInsets(android.view.WindowInsets.Type.systemBars());
            v.setPadding(bars.left, bars.top, bars.right, bars.bottom);
            return android.view.WindowInsets.CONSUMED;
        });
        setContentView(root);

        root.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> {
            int w = r - l;
            int h = b - t;
            if (w != mLaidW || h != mLaidH) {
                mLaidW = w;
                mLaidH = h;
                report("layout " + w + " " + h);
                int[] at = new int[2];
                target.getLocationInWindow(at);
                report("target " + at[0] + " " + at[1] + " " + target.getWidth() + " "
                        + target.getHeight());
            }
        });
        root.getViewTreeObserver().addOnDrawListener(new ViewTreeObserver.OnDrawListener() {
            @Override
            public void onDraw() {
                if (root.getWidth() != mDrawnW || root.getHeight() != mDrawnH) {
                    mDrawnW = root.getWidth();
                    mDrawnH = root.getHeight();
                    report("draw " + mDrawnW + " " + mDrawnH);
                }
            }
        });
        edit.requestFocus();
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        report("window-focus " + (hasFocus ? 1 : 0));
    }

    @Override
    public void onConfigurationChanged(Configuration c) {
        super.onConfigurationChanged(c);
        reportConfig(c);
    }

    static String hex(String s) {
        StringBuilder b = new StringBuilder();
        for (byte x : s.getBytes(StandardCharsets.UTF_8)) {
            b.append(String.format("%02x", x & 0xff));
        }
        return b.length() == 0 ? "-" : b.toString();
    }
}
