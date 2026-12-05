package org.andruna.bgtarget;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/** An exported manifest receiver: answers an ordered broadcast with 42 "pong". */
public class PingReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context c, Intent i) {
        MainActivity.report("receiver");
        setResultCode(42);
        setResultData("pong");
    }
}
