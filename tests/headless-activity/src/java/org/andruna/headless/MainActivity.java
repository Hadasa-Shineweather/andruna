package org.andruna.headless;

import android.app.Activity;
import android.os.Bundle;
import android.os.SystemClock;
import android.util.Log;

/**
 * An activity with no content: it reports each lifecycle step on standard
 * output (which sysd logs) and in the log, with the process's uptime.
 */
public class MainActivity extends Activity {
    private static final String TAG = "HeadlessActivity";

    private static void step(String name) {
        String line = "headless: " + name + " at " + SystemClock.uptimeMillis() + " ms";
        System.out.println(line);
        System.out.flush();
        Log.i(TAG, line);
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        step("onCreate");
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
}
