package org.andruna.notify;

import android.app.Activity;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Intent;
import android.graphics.drawable.Icon;
import android.os.Bundle;
import android.util.Log;

/**
 * Posts one notification the way apps do (ADR 0096): it creates a channel,
 * builds the notification with a small icon made from PNG data and a
 * content intent that opens {@link ThreadActivity}, and posts it with a
 * tag. crates/andruna-sysd/tests/notification.rs checks what sysd
 * publishes. The activity shows no window (Theme.NoDisplay) and finishes.
 */
public class MainActivity extends Activity {
    private static final String TAG = "NotifyTest";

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
        System.out.println("notify: " + line);
        System.out.flush();
        Log.i(TAG, line);
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        NotificationManager nm = getSystemService(NotificationManager.class);
        nm.createNotificationChannel(
                new NotificationChannel("messages", "Messages", NotificationManager.IMPORTANCE_HIGH));
        step("enabled " + nm.areNotificationsEnabled() + ", channels "
                + nm.getNotificationChannels().size());
        PendingIntent open = PendingIntent.getActivity(this, 0,
                new Intent(this, ThreadActivity.class), PendingIntent.FLAG_IMMUTABLE);
        step("content intent " + (open != null));
        Notification n = new Notification.Builder(this, "messages")
                .setSmallIcon(Icon.createWithData(PNG, 0, PNG.length))
                .setContentTitle("Hello")
                .setContentText("From Andruna")
                .setContentIntent(open)
                .build();
        nm.notify("chat", 42, n);
        step("posted, active " + nm.getActiveNotifications().length);
    }

    @Override
    protected void onResume() {
        super.onResume();
        finish();
    }
}
