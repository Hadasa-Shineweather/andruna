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
import android.telephony.CarrierConfigManager;
import android.telephony.PhoneStateListener;
import android.telephony.PreciseDataConnectionState;
import android.telephony.ServiceState;
import android.telephony.SignalStrength;
import android.telephony.SubscriptionManager;
import android.telephony.TelephonyCallback;
import android.telephony.TelephonyDisplayInfo;
import android.telephony.TelephonyManager;
import android.telephony.ims.ImsManager;
import android.util.Log;
import android.view.LayoutInflater;
import android.view.accessibility.AccessibilityManager;
import android.view.accessibility.CaptioningManager;

import java.util.concurrent.atomic.AtomicInteger;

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
        telephonyListeners();
        report("done");
        finish();
    }

    /** Counts the calls of every telephony state listener. */
    static final class StateCallback extends TelephonyCallback implements
            TelephonyCallback.ServiceStateListener, TelephonyCallback.SignalStrengthsListener,
            TelephonyCallback.DataConnectionStateListener, TelephonyCallback.DisplayInfoListener,
            TelephonyCallback.CallStateListener {
        final AtomicInteger calls = new AtomicInteger();
        final StringBuffer seen = new StringBuffer();

        void saw(String what) {
            calls.incrementAndGet();
            seen.append(' ').append(what);
        }

        @Override
        public void onServiceStateChanged(ServiceState s) {
            saw("service=" + s.getState());
        }

        @Override
        public void onSignalStrengthsChanged(SignalStrength s) {
            saw("signal=" + s.getLevel());
        }

        @Override
        public void onDataConnectionStateChanged(int state, int networkType) {
            saw("data=" + state);
        }

        @Override
        public void onDisplayInfoChanged(TelephonyDisplayInfo info) {
            saw("display=" + info.getNetworkType());
        }

        @Override
        public void onCallStateChanged(int state) {
            saw("call=" + state);
        }
    }

    static final class PreciseCallback extends TelephonyCallback implements
            TelephonyCallback.PreciseDataConnectionStateListener {
        @Override
        public void onPreciseDataConnectionStateChanged(PreciseDataConnectionState s) {
        }
    }

    /**
     * The telephony listeners apps register at startup (media libraries'
     * network type observers, subscription and carrier configuration
     * listeners): each is accepted, and on a device without telephony
     * none is called, not even with an initial state.
     */
    void telephonyListeners() {
        TelephonyManager tm = getSystemService(TelephonyManager.class);
        try {
            StateCallback cb = new StateCallback();
            tm.registerTelephonyCallback(Runnable::run, cb);
            AtomicInteger legacy = new AtomicInteger();
            PhoneStateListener l = new PhoneStateListener(Runnable::run) {
                @Override
                public void onServiceStateChanged(ServiceState s) {
                    legacy.incrementAndGet();
                }

                @Override
                public void onDataConnectionStateChanged(int state) {
                    legacy.incrementAndGet();
                }
            };
            tm.listen(l, PhoneStateListener.LISTEN_SERVICE_STATE
                    | PhoneStateListener.LISTEN_DATA_CONNECTION_STATE);
            Thread.sleep(1500);
            tm.unregisterTelephonyCallback(cb);
            tm.listen(l, PhoneStateListener.LISTEN_NONE);
            report("telephony_callback registered=true calls=" + cb.calls.get() + cb.seen
                    + " legacy=" + legacy.get());
        } catch (Throwable t) {
            report("telephony_callback threw " + t.getClass().getName() + ": " + t.getMessage());
        }
        try {
            tm.registerTelephonyCallback(Runnable::run, new PreciseCallback());
            report("telephony_precise accepted");
        } catch (Throwable t) {
            report("telephony_precise threw " + t.getClass().getName());
        }
        try {
            SubscriptionManager sm = getSystemService(SubscriptionManager.class);
            AtomicInteger changed = new AtomicInteger();
            SubscriptionManager.OnSubscriptionsChangedListener sl =
                    new SubscriptionManager.OnSubscriptionsChangedListener() {
                        @Override
                        public void onSubscriptionsChanged() {
                            changed.incrementAndGet();
                        }
                    };
            sm.addOnSubscriptionsChangedListener(Runnable::run, sl);
            java.util.List<?> active = sm.getActiveSubscriptionInfoList();
            int count = sm.getActiveSubscriptionInfoCount();
            Thread.sleep(500);
            sm.removeOnSubscriptionsChangedListener(sl);
            report("isub active=" + (active == null ? "null" : active.size()) + " count="
                    + count + " default_data=" + SubscriptionManager.getDefaultDataSubscriptionId()
                    + " changed=" + changed.get());
        } catch (Throwable t) {
            report("isub threw " + t.getClass().getName() + ": " + t.getMessage());
        }
        try {
            CarrierConfigManager cc = getSystemService(CarrierConfigManager.class);
            if (cc == null) {
                // Android builds it only with FEATURE_TELEPHONY_SUBSCRIPTION.
                report("carrier_config null");
            } else {
                AtomicInteger changed = new AtomicInteger();
                CarrierConfigManager.CarrierConfigChangeListener cl =
                        (slot, sub, carrier, specific) -> changed.incrementAndGet();
                cc.registerCarrierConfigChangeListener(Runnable::run, cl);
                android.os.PersistableBundle config = cc.getConfig();
                Thread.sleep(500);
                cc.unregisterCarrierConfigChangeListener(cl);
                report("carrier_config config=" + (config == null ? "null" : "set")
                        + " changed=" + changed.get());
            }
        } catch (Throwable t) {
            report("carrier_config threw " + t.getClass().getName() + ": " + t.getMessage());
        }
        try {
            ImsManager im = getSystemService(ImsManager.class);
            report("telephony_ims " + (im == null ? "null" : "set"));
        } catch (Throwable t) {
            report("telephony_ims threw " + t.getClass().getName() + ": " + t.getMessage());
        }
    }
}
