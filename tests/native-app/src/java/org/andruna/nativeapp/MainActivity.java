package org.andruna.nativeapp;

import android.app.Activity;
import android.app.NativeActivity;
import android.content.Intent;
import android.content.pm.ApplicationInfo;
import android.os.Bundle;
import android.util.Log;

/**
 * App native libraries (ADR 0112): loads libnativetest.so with
 * System.loadLibrary, which needs libnativedep.so from the app and liblog.so
 * from the system, then checks JNI_OnLoad and RegisterNatives, a native
 * method found by name, the library's path, a public system library and a
 * private one from the library's namespace, and a missing library. Then it
 * starts the NativeActivity (libnativeactivity.so).
 *
 * Each event is logged as a warning ("native-app: ..."), which sysd's log
 * keeps; crates/andruna-sysd/tests/native_app.rs reads it.
 */
public class MainActivity extends Activity {
    static final String TAG = "NativeApp";

    static void event(String s) {
        Log.w(TAG, "native-app: " + s);
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        ApplicationInfo ai = getApplicationInfo();
        event("extract "
                + ((ai.flags & ApplicationInfo.FLAG_EXTRACT_NATIVE_LIBS) != 0)
                + " dir " + ai.nativeLibraryDir);
        try {
            System.loadLibrary("nativetest");
            event("loaded");
        } catch (UnsatisfiedLinkError e) {
            event("load failed " + e.getMessage());
            // The NativeActivity is checked on its own.
            startActivity(new Intent(this, NativeActivity.class));
            finish();
            return;
        }
        event("onload " + Native.onLoadCount());
        event("add " + Native.add(2, 3));
        event("dep " + Native.depValue());
        event("path " + Native.where());
        event("public " + Native.probe("liblog.so"));
        event("private " + Native.probe("libart.so"));
        try {
            System.loadLibrary("absent");
            event("absent loaded");
        } catch (UnsatisfiedLinkError e) {
            event("absent refused");
        }
        // Loading it again is the same library: JNI_OnLoad does not run again.
        System.loadLibrary("nativetest");
        event("onload again " + Native.onLoadCount());
        // The power service (ADR 0121): a partial wake lock keeps the PC
        // awake while held.
        android.os.PowerManager pm = getSystemService(android.os.PowerManager.class);
        event("power interactive " + pm.isInteractive() + " partial supported "
                + pm.isWakeLockLevelSupported(android.os.PowerManager.PARTIAL_WAKE_LOCK)
                + " proximity supported " + pm.isWakeLockLevelSupported(
                        android.os.PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK));
        android.os.PowerManager.WakeLock wl =
                pm.newWakeLock(android.os.PowerManager.PARTIAL_WAKE_LOCK, "nativeapp:test");
        wl.acquire();
        event("wake lock held " + wl.isHeld());
        wl.release();
        event("wake lock released");
        event("checks done");
        startActivity(new Intent(this, NativeActivity.class));
        finish();
    }
}
