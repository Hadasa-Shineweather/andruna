package org.andruna.server;

import android.graphics.Bitmap;
import android.media.MediaMetadata;
import android.media.session.PlaybackState;

import java.io.ByteArrayOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.Base64;
import java.util.HashMap;
import java.util.Map;

/**
 * What sysd shows in Windows' media transport controls (ADR 0133): per
 * package, the session that last reported itself active with a playback
 * state, as Android's media session service picks the session media keys
 * go to. sysd puts it on the package's task window (the media overlay,
 * the lock screen, media keys) and sends Windows' buttons back as
 * {@code media-button} lines.
 *
 * <p>Lines to sysd:
 * <pre>
 * media-session &lt;package&gt; &lt;state&gt; &lt;position ms&gt; &lt;speed&gt; &lt;duration ms&gt;
 *     &lt;actions&gt; &lt;title&gt; &lt;artist&gt; &lt;album&gt;
 * media-art &lt;package&gt; &lt;PNG&gt;
 * media-session-end &lt;package&gt;
 * </pre>
 * Texts and the PNG are base64 ({@code -}: none); the position is the
 * session's at the time of the line (the state's position advanced at its
 * speed since its update).
 */
final class MediaControls {
    /** The longest side of the artwork sent (sysd's lines are below 64 KiB). */
    private static final int ART_SIZE = 128;

    /** What was sent per package: the line and the artwork's identity. */
    private final Map<String, String> mSent = new HashMap<>();
    private final Map<String, Object> mArt = new HashMap<>();

    /** The session's package shows {@code state} and {@code metadata}. */
    synchronized void show(String pkg, PlaybackState state, MediaMetadata metadata) {
        long now = android.os.SystemClock.elapsedRealtime();
        long position = state.getPosition();
        if (state.getState() == PlaybackState.STATE_PLAYING && state.getLastPositionUpdateTime() > 0) {
            position += (long) ((now - state.getLastPositionUpdateTime()) * state.getPlaybackSpeed());
        }
        long duration = metadata != null ? metadata.getLong(MediaMetadata.METADATA_KEY_DURATION) : 0;
        String line = "media-session " + pkg + " " + state.getState() + " " + Math.max(0, position)
                + " " + state.getPlaybackSpeed() + " " + Math.max(0, duration) + " "
                + state.getActions() + " " + text(metadata, MediaMetadata.METADATA_KEY_TITLE)
                + " " + text(metadata, MediaMetadata.METADATA_KEY_ARTIST) + " "
                + text(metadata, MediaMetadata.METADATA_KEY_ALBUM);
        Bitmap art = metadata == null ? null
                : metadata.getBitmap(MediaMetadata.METADATA_KEY_ART) != null
                        ? metadata.getBitmap(MediaMetadata.METADATA_KEY_ART)
                        : metadata.getBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART);
        if (mArt.get(pkg) != art) {
            mArt.put(pkg, art);
            Control.reply("media-art " + pkg + " " + png(art));
        }
        if (!line.equals(mSent.get(pkg))) {
            mSent.put(pkg, line);
            Control.reply(line);
        }
    }

    /** The package shows no session any more. */
    synchronized void end(String pkg) {
        if (mSent.remove(pkg) != null) {
            mArt.remove(pkg);
            Control.reply("media-session-end " + pkg);
        }
    }

    private static String text(MediaMetadata m, String key) {
        CharSequence t = m == null ? null : m.getText(key);
        if (t == null || t.length() == 0) {
            return "-";
        }
        return Base64.getEncoder().encodeToString(t.toString().getBytes(StandardCharsets.UTF_8));
    }

    private static String png(Bitmap art) {
        if (art == null || art.getWidth() <= 0 || art.getHeight() <= 0) {
            return "-";
        }
        float scale = Math.min(1f, (float) ART_SIZE / Math.max(art.getWidth(), art.getHeight()));
        Bitmap b = scale < 1f
                ? Bitmap.createScaledBitmap(art, Math.max(1, (int) (art.getWidth() * scale)),
                        Math.max(1, (int) (art.getHeight() * scale)), true)
                : art;
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        if (!b.compress(Bitmap.CompressFormat.PNG, 100, out)) {
            return "-";
        }
        return Base64.getEncoder().encodeToString(out.toByteArray());
    }
}
