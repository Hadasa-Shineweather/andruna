package org.andruna.alarm;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/** The manifest receiver: an explicit broadcast reaches it in the running process. */
public class PingReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context c, Intent i) {
        MainActivity.report("manifest receiver");
    }
}
