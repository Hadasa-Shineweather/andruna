package org.andruna.bgtarget;

import android.app.Activity;
import android.os.Bundle;
import android.os.Process;
import android.os.SystemClock;
import android.util.Log;

/**
 * The target app of crates/andruna-sysd/tests/background.rs. Its activity
 * is never started there: the test checks that its process runs only for
 * its receiver and services. Each event is logged as a warning
 * ("bg-target: ..."), which sysd's log keeps.
 */
public class MainActivity extends Activity {
    static void report(String what) {
        Log.w("BgTarget", "bg-target: " + what + " pid=" + Process.myPid() + " at "
                + SystemClock.elapsedRealtime() + " ms");
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        report("activity");
        finish();
    }
}
