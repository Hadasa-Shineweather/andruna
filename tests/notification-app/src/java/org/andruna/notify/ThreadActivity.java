package org.andruna.notify;

import android.app.Activity;
import android.os.Bundle;

/** The activity the notification's content intent opens. */
public class ThreadActivity extends Activity {
    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        finish();
    }
}
