package org.andruna.installer;

import android.app.Activity;
import android.content.pm.InstallSourceInfo;
import android.content.pm.PackageManager;
import android.os.Bundle;
import android.util.Log;

/**
 * The installer test app (crates/andruna-sysd/tests/installer_source_app.rs,
 * ADR 0174): it asks the package manager who installed it, the way apps
 * that refuse to start unless Google Play installed them do, reports the
 * answers at warning level (which sysd keeps) as one "installer: " line,
 * then "installer: ready", and finishes.
 */
public class MainActivity extends Activity {
    private static final String TAG = "InstallerTest";

    private static void report(String line) {
        Log.w(TAG, "installer: " + line);
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        try {
            PackageManager pm = getPackageManager();
            String name = pm.getInstallerPackageName(getPackageName());
            InstallSourceInfo info = pm.getInstallSourceInfo(getPackageName());
            report("name=" + name
                    + " installing=" + info.getInstallingPackageName()
                    + " initiating=" + info.getInitiatingPackageName()
                    + " initiating-signing=" + (info.getInitiatingPackageSigningInfo() == null
                            ? "null" : "set")
                    + " originating=" + info.getOriginatingPackageName()
                    + " update-owner=" + info.getUpdateOwnerPackageName()
                    + " source=" + info.getPackageSource());
            report("ready");
        } catch (Throwable t) {
            report("failed " + t);
        }
        finish();
    }
}
