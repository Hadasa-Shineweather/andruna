package org.andruna.reset;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.util.Log;

/** The alarm's receiver; the test drops the alarm before it is due. */
public class Later extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        Log.w("ResetTest", "reset: alarm fired");
    }
}
