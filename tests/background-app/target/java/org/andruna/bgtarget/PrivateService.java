package org.andruna.bgtarget;

import android.app.Service;
import android.content.Intent;
import android.os.IBinder;

/** A service that is not exported: another app may not bind it. */
public class PrivateService extends Service {
    @Override
    public void onCreate() {
        MainActivity.report("private service created");
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
