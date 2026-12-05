package org.andruna.bgsender;

import android.app.Activity;
import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.ServiceConnection;
import android.os.Bundle;
import android.os.IBinder;
import android.os.SystemClock;
import android.util.Log;

/**
 * Background work in another app's process (ADR 0104 amendment), for
 * crates/andruna-sysd/tests/background.rs. The target app
 * (org.andruna.bgtarget) does not run; this app:
 *
 * <ul>
 *   <li>sends an ordered broadcast to the target's exported manifest
 *       receiver, which starts the target's process without a window, and
 *       reports the result the receiver set;</li>
 *   <li>starts and binds the target's exported service, then unbinds and
 *       stops it;</li>
 *   <li>binds the target's service that is not exported, which is
 *       refused with a SecurityException.</li>
 * </ul>
 *
 * Each event is logged as a warning ("bg-sender: ..."), which sysd's log
 * keeps.
 */
public class MainActivity extends Activity {
    static final String TARGET = "org.andruna.bgtarget";

    static void report(String what) {
        Log.w("BgSender", "bg-sender: " + what + " at " + SystemClock.elapsedRealtime() + " ms");
    }

    private Context mApp;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        mApp = getApplicationContext();
        Intent ping = new Intent("org.andruna.bgtarget.PING")
                .setComponent(new ComponentName(TARGET, TARGET + ".PingReceiver"));
        mApp.sendOrderedBroadcast(ping, null, new BroadcastReceiver() {
            @Override
            public void onReceive(Context c, Intent i) {
                report("broadcast result " + getResultCode() + " " + getResultData());
                services();
            }
        }, null, 0, null, null);
        report("broadcast sent");
        // Theme.NoDisplay: the activity ends before onResume; the work goes
        // on in the application context.
        finish();
    }

    private void services() {
        Intent echo = new Intent().setComponent(new ComponentName(TARGET, TARGET + ".EchoService"));
        ComponentName started = mApp.startService(echo);
        report("startService " + (started != null ? started.getClassName() : "null"));
        ServiceConnection conn = new ServiceConnection() {
            @Override
            public void onServiceConnected(ComponentName name, IBinder service) {
                report("connected " + name.getClassName() + " " + (service != null));
                mApp.unbindService(this);
                report("stopService " + mApp.stopService(echo));
                refused();
            }

            @Override
            public void onServiceDisconnected(ComponentName name) {
                report("disconnected");
            }
        };
        report("bindService " + mApp.bindService(echo, conn, Context.BIND_AUTO_CREATE));
    }

    private void refused() {
        Intent priv = new Intent()
                .setComponent(new ComponentName(TARGET, TARGET + ".PrivateService"));
        try {
            boolean bound = mApp.bindService(priv, new ServiceConnection() {
                @Override
                public void onServiceConnected(ComponentName name, IBinder service) {
                    report("private connected");
                }

                @Override
                public void onServiceDisconnected(ComponentName name) {
                }
            }, Context.BIND_AUTO_CREATE);
            report("private bindService " + bound);
        } catch (SecurityException e) {
            report("private refused");
        }
        report("done");
    }
}
