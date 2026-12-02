package org.andruna.audioduck;

import android.app.Activity;
import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.os.Bundle;
import android.os.SystemClock;
import android.util.Log;

/**
 * Takes audio focus for a moment, as a navigation prompt would (ADR 0115):
 * a transient request that lets others duck, held for one second, then
 * abandoned. crates/andruna-sysd/tests/audio_app.rs starts it while
 * tests/audio-app plays, and checks that the other app's tone is ducked
 * and restored. Events are logged as warnings ("audio-duck: ...").
 */
public class MainActivity extends Activity {
    static void report(String what) {
        Log.w("AudioDuck", "audio-duck: " + what + " at " + SystemClock.elapsedRealtime() + " ms");
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        AudioManager am = (AudioManager) getSystemService(Context.AUDIO_SERVICE);
        AudioFocusRequest r = new AudioFocusRequest.Builder(
                AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK)
                .setAudioAttributes(new AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_ASSISTANCE_NAVIGATION_GUIDANCE)
                        .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                        .build())
                .build();
        new Thread(() -> {
            report("focus " + am.requestAudioFocus(r));
            SystemClock.sleep(1000);
            report("abandon " + am.abandonAudioFocusRequest(r));
        }, "duck").start();
        finish();
    }
}
