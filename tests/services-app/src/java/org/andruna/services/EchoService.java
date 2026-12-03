package org.andruna.services;

import android.app.Service;
import android.content.Intent;
import android.os.Binder;
import android.os.IBinder;

/** A service the app binds to itself; records its lifecycle for MainActivity. */
public class EchoService extends Service {
    static volatile EchoService sInstance;
    static volatile int sCreated;
    static volatile int sBinds;
    static volatile int sUnbinds;
    static volatile int sDestroyed;

    final Binder mBinder = new Binder();

    @Override
    public void onCreate() {
        sInstance = this;
        sCreated++;
    }

    @Override
    public IBinder onBind(Intent intent) {
        sBinds++;
        return mBinder;
    }

    @Override
    public boolean onUnbind(Intent intent) {
        sUnbinds++;
        return false;
    }

    @Override
    public void onDestroy() {
        sDestroyed++;
    }
}
