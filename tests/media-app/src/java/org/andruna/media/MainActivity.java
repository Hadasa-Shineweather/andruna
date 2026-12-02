package org.andruna.media;

import android.app.Activity;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Bundle;
import android.os.SystemClock;
import android.util.Log;
import android.widget.TextView;

/**
 * The media controls test app (crates/andruna-sysd/tests/media_controls.rs,
 * ADR 0133): a media session that plays a song with a title, an artist and
 * artwork, as a music app's does. The session's transport callbacks change
 * its state and are reported at warning level as "media: <callback>"
 * ("media: playing" once the session plays).
 */
public class MainActivity extends Activity {
    private static final String TAG = "MediaTest";
    private static final long ACTIONS = PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE
            | PlaybackState.ACTION_PLAY_PAUSE | PlaybackState.ACTION_STOP
            | PlaybackState.ACTION_SKIP_TO_NEXT | PlaybackState.ACTION_SKIP_TO_PREVIOUS;

    private MediaSession mSession;
    private long mPosition;
    private int mTrack = 1;

    private static void report(String s) {
        Log.w(TAG, "media: " + s);
    }

    private void state(int state) {
        mSession.setPlaybackState(new PlaybackState.Builder()
                .setActions(ACTIONS)
                .setState(state, mPosition, state == PlaybackState.STATE_PLAYING ? 1f : 0f,
                        SystemClock.elapsedRealtime())
                .build());
    }

    private void track() {
        Bitmap art = Bitmap.createBitmap(64, 64, Bitmap.Config.ARGB_8888);
        art.eraseColor(Color.rgb(0x21, 0x96, 0xF3));
        mSession.setMetadata(new MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, "Andruna Song " + mTrack)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, "Andruna")
                .putString(MediaMetadata.METADATA_KEY_ALBUM, "Tests")
                .putLong(MediaMetadata.METADATA_KEY_DURATION, 180_000)
                .putBitmap(MediaMetadata.METADATA_KEY_ART, art)
                .build());
    }

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        TextView t = new TextView(this);
        t.setText("Media");
        setContentView(t);
        mSession = new MediaSession(this, "andruna-media");
        mSession.setCallback(new MediaSession.Callback() {
            @Override
            public void onPlay() {
                report("play");
                state(PlaybackState.STATE_PLAYING);
            }

            @Override
            public void onPause() {
                report("pause");
                state(PlaybackState.STATE_PAUSED);
            }

            @Override
            public void onStop() {
                report("stop");
                state(PlaybackState.STATE_STOPPED);
            }

            @Override
            public void onSkipToNext() {
                report("next");
                mTrack++;
                mPosition = 0;
                track();
                state(PlaybackState.STATE_PLAYING);
            }

            @Override
            public void onSkipToPrevious() {
                report("previous");
                mTrack = Math.max(1, mTrack - 1);
                mPosition = 0;
                track();
                state(PlaybackState.STATE_PLAYING);
            }
        });
        mSession.setActive(true);
        track();
        mPosition = 1000;
        state(PlaybackState.STATE_PLAYING);
        report("playing");
    }

    @Override
    protected void onDestroy() {
        mSession.release();
        super.onDestroy();
    }
}
