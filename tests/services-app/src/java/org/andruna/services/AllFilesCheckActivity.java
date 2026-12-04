package org.andruna.services;

import android.app.Activity;
import android.app.AppOpsManager;
import android.os.Bundle;
import android.os.Environment;
import android.os.Process;
import android.util.Log;

/**
 * Reports all files access as a new process of the app sees it (ADR 0146):
 * the user's answer is kept by sysd and announced with the package. Also
 * reports the locales a new process starts with (ADR 0139).
 */
public class AllFilesCheckActivity extends Activity {
    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        AppOpsManager ops = (AppOpsManager) getSystemService(APP_OPS_SERVICE);
        int mode = ops.unsafeCheckOpNoThrow("android:manage_external_storage",
                Process.myUid(), getPackageName());
        Log.w(MainActivity.TAG, "services: all_files_check mode=" + mode + " manager="
                + Environment.isExternalStorageManager());
        // The locales the app set in its first process: a new process
        // starts with them (ADR 0139).
        Log.w(MainActivity.TAG, "services: locale_check process="
                + MainActivity.firstLocale(getApplicationContext())
                + " activity=" + MainActivity.firstLocale(this));
        Log.w(MainActivity.TAG, "services: check_done");
        finish();
    }
}
