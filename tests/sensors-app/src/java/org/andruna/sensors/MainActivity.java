package org.andruna.sensors;

import android.app.Activity;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.util.Log;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/**
 * The PC's sensors through SensorManager (ADR 0167). On start it reports
 * the sensor types it lists ("list 1,5"), whether the default gyroscope is
 * null, then listens to the first sensor listed for up to 3 s and reports
 * the events it got: their count, the first event's values and whether
 * its timestamp is on elapsedRealtimeNanos' clock (within 1 s of it).
 *
 * <p>Each event is logged as a warning ("sensors-app: ..."), which sysd's
 * log keeps; crates/andruna-sysd/tests/sensors_app.rs reads them.
 */
public class MainActivity extends Activity implements SensorEventListener {
    static final String TAG = "SensorsApp";
    long mStart;
    SensorManager mManager;
    Sensor mListened;
    int mEvents;
    String mFirst;
    final Handler mHandler = new Handler(Looper.getMainLooper());

    void report(String what) {
        Log.w(TAG, "sensors-app: " + what + " at " + (SystemClock.uptimeMillis() - mStart)
                + " ms");
    }

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        mStart = SystemClock.uptimeMillis();
        mManager = getSystemService(SensorManager.class);
        List<Sensor> all = mManager.getSensorList(Sensor.TYPE_ALL);
        List<Integer> types = new ArrayList<>();
        for (Sensor s : all) {
            types.add(s.getType());
        }
        Collections.sort(types);
        StringBuilder sb = new StringBuilder();
        for (int t : types) {
            sb.append(sb.length() == 0 ? "" : ",").append(t);
        }
        report("list " + (sb.length() == 0 ? "none" : sb.toString()));
        report("gyroscope " + (mManager.getDefaultSensor(Sensor.TYPE_GYROSCOPE) != null));
        if (all.isEmpty()) {
            report("done");
            finish();
            return;
        }
        mListened = all.get(0);
        boolean ok = mManager.registerListener(this, mListened, SensorManager.SENSOR_DELAY_GAME);
        report("register type=" + mListened.getType() + " ok=" + ok);
        mHandler.postDelayed(this::finishListening, 3000);
    }

    void finishListening() {
        mManager.unregisterListener(this);
        report("events type=" + mListened.getType() + " count=" + mEvents + " first="
                + mFirst);
        report("done");
        finish();
    }

    @Override
    public void onSensorChanged(SensorEvent e) {
        if (mEvents++ == 0) {
            long now = SystemClock.elapsedRealtimeNanos();
            boolean clock = Math.abs(now - e.timestamp) < 1_000_000_000L;
            mFirst = "[" + e.values[0] + "," + (e.values.length > 1 ? e.values[1] : 0f) + ","
                    + (e.values.length > 2 ? e.values[2] : 0f) + "] clock=" + clock;
        }
    }

    @Override
    public void onAccuracyChanged(Sensor s, int accuracy) {}
}
