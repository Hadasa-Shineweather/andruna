package org.andruna.bgtarget;

import android.app.Service;
import android.content.Intent;
import android.os.Binder;
import android.os.IBinder;

/** An exported service another app starts and binds. */
public class EchoService extends Service {
    private final Binder mBinder = new Binder();

    @Override
    public void onCreate() {
        MainActivity.report("service created");
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        MainActivity.report("service started");
        return START_NOT_STICKY;
    }

    @Override
    public IBinder onBind(Intent intent) {
        MainActivity.report("service bound");
        return mBinder;
    }

    @Override
    public void onDestroy() {
        MainActivity.report("service destroyed");
    }
}
