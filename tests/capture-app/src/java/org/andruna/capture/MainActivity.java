package org.andruna.capture;

import android.Manifest;
import android.app.Activity;
import android.content.pm.PackageManager;
import android.media.AudioFormat;
import android.media.AudioRecord;
import android.media.AudioTimestamp;
import android.media.MediaRecorder;
import android.os.Bundle;
import android.os.SystemClock;
import android.util.Log;

/**
 * Audio capture and the RECORD_AUDIO runtime permission (ADR 0134). On start
 * it reports whether it holds the permission and whether an AudioRecord, an
 * AAudio input stream and an OpenSL ES recorder open (they must not without
 * it), then asks for the permission with {@code requestPermissions}. With
 * the result it reports the permission again and, when granted, records
 * 500 ms on each of the three (the frames each delivered).
 *
 * <p>Each event is logged as a warning ("capture-app: ..."), which sysd's
 * log keeps; crates/andruna-sysd/tests/audio_capture.rs answers the
 * permission dialog and reads them.
 */
public class MainActivity extends Activity {
    static final String TAG = "CaptureApp";
    static final int RATE = 48000;
    static final int REQUEST = 7;
    long mStart;

    static {
        System.loadLibrary("capturetest");
    }

    /** Opens an AAudio input stream and reads `ms` of it; a summary line. */
    static native String aaudioCapture(int ms);

    /** Records `ms` with an OpenSL ES recorder; a summary line. */
    static native String openslCapture(int ms);

    void report(String what) {
        Log.w(TAG, "capture-app: " + what + " at " + (SystemClock.uptimeMillis() - mStart)
                + " ms");
    }

    String held() {
        return checkSelfPermission(Manifest.permission.RECORD_AUDIO)
                == PackageManager.PERMISSION_GRANTED ? "granted" : "denied";
    }

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        mStart = SystemClock.uptimeMillis();
        report("permission " + held());
        if (held().equals("denied")) {
            // Without the permission nothing captures.
            report("record before " + audioRecord(100));
            report("aaudio before " + aaudioCapture(100));
            report("opensl before " + openslCapture(100));
        }
        requestPermissions(new String[] {Manifest.permission.RECORD_AUDIO}, REQUEST);
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] names, int[] results) {
        StringBuilder s = new StringBuilder("result " + code);
        for (int i = 0; i < names.length; i++) {
            s.append(' ').append(names[i]).append('=').append(
                    results[i] == PackageManager.PERMISSION_GRANTED ? "granted" : "denied");
        }
        report(s.toString());
        report("permission after " + held());
        new Thread(() -> {
            if (held().equals("granted")) {
                report("record " + audioRecord(500));
                report("aaudio " + aaudioCapture(500));
                report("opensl " + openslCapture(500));
            } else {
                report("record denied " + audioRecord(100));
            }
            report("done");
            finish();
        }).start();
    }

    /** Records `ms` on an AudioRecord (16-bit mono); a summary line. */
    static String audioRecord(int ms) {
        int min = AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO,
                AudioFormat.ENCODING_PCM_16BIT);
        AudioRecord r;
        try {
            r = new AudioRecord(MediaRecorder.AudioSource.MIC, RATE,
                    AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT,
                    Math.max(min, RATE / 5 * 2));
        } catch (RuntimeException e) {
            return "threw " + e;
        }
        if (r.getState() != AudioRecord.STATE_INITIALIZED) {
            r.release();
            return "uninitialized min=" + min;
        }
        short[] buf = new short[RATE / 100];
        int frames = 0;
        r.startRecording();
        int state = r.getRecordingState();
        long end = SystemClock.uptimeMillis() + ms;
        while (SystemClock.uptimeMillis() < end) {
            int n = r.read(buf, 0, buf.length);
            if (n < 0) {
                r.release();
                return "read error " + n;
            }
            frames += n;
        }
        AudioTimestamp ts = new AudioTimestamp();
        int t = r.getTimestamp(ts, AudioTimestamp.TIMEBASE_MONOTONIC);
        r.stop();
        r.release();
        return "frames=" + frames + " recording=" + (state == AudioRecord.RECORDSTATE_RECORDING)
                + " rate=" + r.getSampleRate() + " min=" + min + " timestamp=" + t + ":"
                + ts.framePosition;
    }
}
