package org.andruna.services;

import android.app.Activity;
import android.app.DownloadManager;
import android.app.KeyguardManager;
import android.app.LocaleManager;
import android.app.UiModeManager;
import android.app.role.RoleManager;
import android.app.usage.UsageStatsManager;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.res.Configuration;
import android.hardware.Sensor;
import android.hardware.SensorManager;
import android.hardware.camera2.CameraManager;
import android.media.MediaRouter;
import android.media.metrics.MediaMetricsManager;
import android.os.BatteryManager;
import android.os.Bundle;
import android.os.LocaleList;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.os.VibratorManager;
import android.os.storage.StorageManager;
import android.print.PrintManager;
import android.telephony.TelephonyManager;
import android.util.Log;
import android.view.LayoutInflater;
import android.view.accessibility.AccessibilityManager;
import android.view.accessibility.CaptioningManager;

/**
 * Asks for every system service that apps ask for by name (the services
 * of ADR 0139) and makes the calls apps make right after: each result is
 * logged as a warning ("services: <name> ..."), which sysd's log keeps;
 * crates/andruna-sysd/tests/system_services.rs reads them. A manager that
 * is null is reported "null"; an exception is reported with its class.
 */
public class MainActivity extends Activity {
    static final String TAG = "ServicesApp";

    void report(String what) {
        Log.w(TAG, "services: " + what);
    }

    interface Probe {
        String run(Object manager) throws Exception;
    }

    void probe(String name, Probe p) {
        Object m;
        try {
            m = getSystemService(name);
        } catch (Throwable t) {
            report(name + " get threw " + t.getClass().getName() + ": " + t.getMessage());
            return;
        }
        if (m == null) {
            report(name + " null");
            return;
        }
        try {
            report(name + " " + p.run(m));
        } catch (Throwable t) {
            report(name + " threw " + t.getClass().getName() + ": " + t.getMessage());
        }
    }

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        new Thread(this::probes).start();
    }

    void probes() {
        probe(Context.ACCESSIBILITY_SERVICE, o -> {
            AccessibilityManager m = (AccessibilityManager) o;
            boolean added = m.addAccessibilityStateChangeListener(e -> { });
            return "enabled=" + m.isEnabled() + " touch=" + m.isTouchExplorationEnabled()
                    + " services=" + m.getEnabledAccessibilityServiceList(-1).size()
                    + " listener=" + added;
        });
        probe(Context.LAYOUT_INFLATER_SERVICE, o -> "ok=" + (o instanceof LayoutInflater));
        probe(Context.UI_MODE_SERVICE, o -> {
            UiModeManager m = (UiModeManager) o;
            int night = getResources().getConfiguration().uiMode
                    & Configuration.UI_MODE_NIGHT_MASK;
            return "type=" + m.getCurrentModeType() + " night=" + m.getNightMode()
                    + " config_night=" + (night == Configuration.UI_MODE_NIGHT_YES);
        });
        probe(Context.LOCALE_SERVICE, o -> {
            LocaleManager m = (LocaleManager) o;
            String sys = m.getSystemLocales().toLanguageTags();
            String before = m.getApplicationLocales().toLanguageTags();
            m.setApplicationLocales(LocaleList.forLanguageTags("he-IL"));
            return "system=" + (sys.isEmpty() ? "-" : "set") + " app_before=[" + before
                    + "] app_after=[" + m.getApplicationLocales().toLanguageTags() + "]";
        });
        probe(Context.PRINT_SERVICE, o -> "jobs=" + ((PrintManager) o).getPrintJobs().size());
        probe(Context.SENSOR_SERVICE, o -> {
            SensorManager m = (SensorManager) o;
            return "sensors=" + m.getSensorList(Sensor.TYPE_ALL).size() + " accelerometer="
                    + (m.getDefaultSensor(Sensor.TYPE_ACCELEROMETER) != null);
        });
        probe(Context.VIBRATOR_SERVICE, o -> {
            Vibrator v = (Vibrator) o;
            v.vibrate(VibrationEffect.createOneShot(10, VibrationEffect.DEFAULT_AMPLITUDE));
            return "has=" + v.hasVibrator();
        });
        probe(Context.VIBRATOR_MANAGER_SERVICE, o -> {
            VibratorManager m = (VibratorManager) o;
            return "ids=" + m.getVibratorIds().length + " default="
                    + m.getDefaultVibrator().hasVibrator();
        });
        probe(Context.KEYGUARD_SERVICE, o -> {
            KeyguardManager m = (KeyguardManager) o;
            return "locked=" + m.isKeyguardLocked() + " secure=" + m.isDeviceSecure();
        });
        probe(Context.TELEPHONY_SERVICE, o -> {
            TelephonyManager m = (TelephonyManager) o;
            return "type=" + m.getPhoneType() + " sim=" + m.getSimState() + " operator=["
                    + m.getNetworkOperatorName() + "] country=[" + m.getSimCountryIso() + "]";
        });
        probe(Context.CAPTIONING_SERVICE, o -> {
            CaptioningManager m = (CaptioningManager) o;
            return "enabled=" + m.isEnabled() + " scale=" + m.getFontScale();
        });
        probe(Context.MEDIA_METRICS_SERVICE, o -> {
            MediaMetricsManager m = (MediaMetricsManager) o;
            return "session=" + (m.createPlaybackSession().getSessionId() != null);
        });
        probe(Context.BATTERY_SERVICE, o -> {
            BatteryManager m = (BatteryManager) o;
            Intent sticky = registerReceiver(null, new IntentFilter(Intent.ACTION_BATTERY_CHANGED));
            return "capacity=" + m.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY)
                    + " charging=" + m.isCharging() + " sticky=" + (sticky != null)
                    + (sticky != null ? " level=" + sticky.getIntExtra(BatteryManager.EXTRA_LEVEL, -1)
                            + " scale=" + sticky.getIntExtra(BatteryManager.EXTRA_SCALE, -1)
                            + " present=" + sticky.getBooleanExtra(BatteryManager.EXTRA_PRESENT, false)
                            : "");
        });
        probe(Context.CAMERA_SERVICE, o -> "cameras=" + ((CameraManager) o).getCameraIdList().length);
        probe(Context.DOWNLOAD_SERVICE, o -> {
            DownloadManager m = (DownloadManager) o;
            long id = m.enqueue(new DownloadManager.Request(
                    android.net.Uri.parse("https://example.org/file.txt")));
            android.database.Cursor c = m.query(new DownloadManager.Query().setFilterById(id));
            String status = "none";
            if (c != null && c.moveToFirst()) {
                status = c.getInt(c.getColumnIndexOrThrow(DownloadManager.COLUMN_STATUS)) + "/"
                        + c.getInt(c.getColumnIndexOrThrow(DownloadManager.COLUMN_REASON));
            }
            if (c != null) {
                c.close();
            }
            return "enqueued=" + (id > 0) + " status=" + status;
        });
        probe(Context.MEDIA_ROUTER_SERVICE, o -> {
            MediaRouter m = (MediaRouter) o;
            return "routes=" + m.getRouteCount();
        });
        probe(Context.ROLE_SERVICE, o -> {
            RoleManager m = (RoleManager) o;
            return "home_available=" + m.isRoleAvailable(RoleManager.ROLE_HOME) + " browser_held="
                    + m.isRoleHeld(RoleManager.ROLE_BROWSER);
        });
        probe(Context.STORAGE_SERVICE, o -> {
            StorageManager m = (StorageManager) o;
            return "volumes=" + m.getStorageVolumes().size() + " primary="
                    + m.getPrimaryStorageVolume().getState();
        });
        probe(Context.USAGE_STATS_SERVICE, o -> {
            UsageStatsManager m = (UsageStatsManager) o;
            long now = System.currentTimeMillis();
            return "stats=" + m.queryUsageStats(UsageStatsManager.INTERVAL_DAILY, now - 86_400_000L, now).size()
                    + " inactive=" + m.isAppInactive(getPackageName());
        });
        report("done");
        finish();
    }
}
