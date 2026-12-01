package org.andruna.headless;

import android.app.Activity;
import android.os.Bundle;
import android.os.SystemClock;
import android.util.Log;

/**
 * A headless activity: its theme is Theme.NoDisplay, Android's theme for an
 * activity that shows no window, so no window is added when it resumes. As
 * Android requires of such an activity, it finishes before onResume
 * completes; the system then takes it through onPause, onStop and
 * onDestroy. Each lifecycle step is reported on standard output (which sysd
 * logs) and in the log, with the process's uptime.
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
        finish();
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
