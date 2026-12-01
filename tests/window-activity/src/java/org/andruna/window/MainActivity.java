package org.andruna.window;

import android.app.Activity;
import android.graphics.Color;
import android.os.Bundle;
import android.os.SystemClock;
import android.util.Log;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.ViewTreeObserver;
import android.widget.FrameLayout;
import android.widget.TextView;

/**
 * An activity with a window: a solid background and a centered TextView
 * with a Hebrew and an English line, drawn by HWUI into the app's task
 * window (crates/andruna-sysd/tests/window_activity.rs checks the
 * screenshot). Lifecycle steps and the first draw are reported on standard
 * output (which sysd logs) and in the log, with the process's uptime.
 */
public class MainActivity extends Activity {
    private static final String TAG = "WindowActivity";
    /** The background: a teal no theme uses, so a screenshot shows it is the app's. */
    public static final int BACKGROUND = 0xFF00897B;
    /**
     * The background after onConfigurationChanged (window_cc.apk): the
     * screenshot shows the callback ran.
     */
    public static final int BACKGROUND_CONFIGURED = 0xFF00695C;
    public static final String TEXT = "שלום מאנדרונה\nHello from Andruna";

    private boolean mDrawn;
    private FrameLayout mRoot;

    private static void step(String name) {
        String line = "window: " + name + " at " + SystemClock.uptimeMillis() + " ms";
        System.out.println(line);
        System.out.flush();
        Log.i(TAG, line);
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        step("onCreate");
        FrameLayout root = new FrameLayout(this);
        mRoot = root;
        root.setBackgroundColor(BACKGROUND);
        TextView text = new TextView(this);
        text.setText(TEXT);
        text.setTextColor(Color.WHITE);
        text.setTextSize(TypedValue.COMPLEX_UNIT_DIP, 40);
        text.setGravity(Gravity.CENTER);
        root.addView(text, new FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT, Gravity.CENTER));
        setContentView(root);
        root.getViewTreeObserver().addOnDrawListener(new ViewTreeObserver.OnDrawListener() {
            @Override
            public void onDraw() {
                if (!mDrawn) {
                    mDrawn = true;
                    step("first draw " + root.getWidth() + "x" + root.getHeight());
                    if (showsDialog()) {
                        root.post(MainActivity.this::showDialog);
                    }
                }
            }
        });
    }

    /** window_dialog.apk's manifest asks for the dialog (meta-data). */
    private boolean showsDialog() {
        try {
            android.os.Bundle meta = getPackageManager().getActivityInfo(getComponentName(),
                    android.content.pm.PackageManager.GET_META_DATA).metaData;
            return meta != null && meta.getBoolean("org.andruna.window.dialog");
        } catch (android.content.pm.PackageManager.NameNotFoundException e) {
            return false;
        }
    }

    /** A second window of the task: an AlertDialog over the activity. */
    private void showDialog() {
        new android.app.AlertDialog.Builder(this)
                .setTitle("Andruna")
                .setMessage("A dialog over the activity")
                .setPositiveButton("OK", (d, which) -> step("dialog OK"))
                .setOnDismissListener(d -> step("dialog dismissed"))
                .show();
        step("dialog shown");
    }

    @Override
    public void onConfigurationChanged(android.content.res.Configuration config) {
        super.onConfigurationChanged(config);
        // Only with the configChanges of window_cc.apk's manifest.
        step("onConfigurationChanged " + config.screenWidthDp + "x" + config.screenHeightDp
                + " dp");
        mRoot.setBackgroundColor(BACKGROUND_CONFIGURED);
    }

    @Override
    protected void onStart() {
        super.onStart();
        step("onStart");
    }

    @Override
    protected void onResume() {
        super.onResume();
        step("onResume");
    }

    @Override
    protected void onPause() {
        super.onPause();
        step("onPause");
    }

    @Override
    protected void onStop() {
        super.onStop();
        step("onStop");
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        step("onDestroy");
    }
}
