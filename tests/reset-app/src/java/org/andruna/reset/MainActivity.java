package org.andruna.reset;

import android.app.Activity;
import android.app.AlarmManager;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.job.JobInfo;
import android.app.job.JobScheduler;
import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ShortcutInfo;
import android.content.pm.ShortcutManager;
import android.graphics.drawable.Icon;
import android.os.Bundle;
import android.os.SystemClock;
import android.util.Log;

/**
 * The reset test app (crates/andruna-sysd/tests/package_reset.rs): it leaves
 * in the system server what clearing its data or uninstalling it must drop
 * (ADR 0096, 0104, 0105): a notification on a channel, an alarm an hour
 * away (a pending intent), a job a day away, a dynamic shortcut and a
 * runtime receiver. Each step is reported at warning level (which sysd
 * keeps) as "reset: <step>", then "reset: ready".
 */
public class MainActivity extends Activity {
    private static final String TAG = "ResetTest";

    /** A 1 by 1 PNG (a red pixel). */
    static final byte[] PNG = {
        (byte) 0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
        0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00,
        (byte) 0x90, 0x77, 0x53, (byte) 0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54,
        0x08, (byte) 0xd7, 0x63, (byte) 0xf8, (byte) 0xcf, (byte) 0xc0, 0x00, 0x00, 0x03, 0x01,
        0x01, 0x00, 0x18, (byte) 0xdd, (byte) 0x8d, (byte) 0xb0, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4e, 0x44, (byte) 0xae, 0x42, 0x60, (byte) 0x82,
    };

    private static void step(String line) {
        Log.w(TAG, "reset: " + line);
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        try {
            Context app = getApplicationContext();
            NotificationManager nm = getSystemService(NotificationManager.class);
            nm.createNotificationChannel(
                    new NotificationChannel("news", "News", NotificationManager.IMPORTANCE_DEFAULT));
            nm.notify(7, new Notification.Builder(this, "news")
                    .setSmallIcon(Icon.createWithData(PNG, 0, PNG.length))
                    .setContentTitle("Reset")
                    .setContentText("Dropped when the data is cleared")
                    .build());
            step("notification, active " + nm.getActiveNotifications().length);

            AlarmManager am = getSystemService(AlarmManager.class);
            PendingIntent later = PendingIntent.getBroadcast(app, 1,
                    new Intent(app, Later.class), PendingIntent.FLAG_IMMUTABLE);
            am.set(AlarmManager.ELAPSED_REALTIME, SystemClock.elapsedRealtime() + 3_600_000, later);
            step("alarm");

            JobScheduler js = getSystemService(JobScheduler.class);
            int r = js.schedule(new JobInfo.Builder(3, new ComponentName(app, Work.class))
                    .setMinimumLatency(86_400_000L)
                    .build());
            step("job " + (r == JobScheduler.RESULT_SUCCESS ? "scheduled" : "refused")
                    + ", pending " + js.getAllPendingJobs().size());

            ShortcutManager sm = getSystemService(ShortcutManager.class);
            sm.pushDynamicShortcut(new ShortcutInfo.Builder(app, "compose")
                    .setShortLabel("Compose")
                    .setIntent(new Intent(Intent.ACTION_VIEW).setClass(app, MainActivity.class))
                    .build());
            step("shortcut, dynamic " + sm.getDynamicShortcuts().size());

            app.registerReceiver(new BroadcastReceiver() {
                @Override
                public void onReceive(Context c, Intent i) {
                    step("received " + i.getAction());
                }
            }, new IntentFilter("org.andruna.reset.PING"), Context.RECEIVER_NOT_EXPORTED);
            step("receiver");
            step("ready");
        } catch (Throwable e) {
            Log.w(TAG, "reset: failed " + e, e);
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        finish();
    }
}
