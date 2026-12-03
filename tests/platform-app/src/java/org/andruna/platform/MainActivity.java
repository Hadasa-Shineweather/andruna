package org.andruna.platform;

import android.app.Activity;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.net.Uri;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.media.MediaMetadata;
import android.media.session.MediaController;
import android.media.session.MediaSession;
import android.media.session.MediaSessionManager;
import android.media.session.PlaybackState;
import android.net.ConnectivityManager;
import android.net.Network;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.storage.StorageManager;
import android.provider.MediaStore;
import android.util.Log;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.Arrays;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/**
 * The platform services test app (crates/andruna-sysd/tests/platform_services.rs):
 * what music, video and media apps ask of the platform at start (ADR 0128),
 * each step reported at warning level as "platform: <step> <result>", then
 * "platform: done". A failure reports the exception.
 */
public class MainActivity extends Activity {
    private static final String TAG = "PlatformTest";

    private static void report(String s) {
        Log.w(TAG, "platform: " + s);
    }

    private interface Step {
        void run() throws Exception;
    }

    private static void step(String name, Step s) {
        try {
            s.run();
        } catch (Throwable e) {
            report(name + " failed " + e);
        }
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        new Thread(this::probe, "platform-probe").start();
    }

    private void probe() {
        // An image or media cache sized from the storage quota.
        step("quota", () -> {
            StorageManager sm = getSystemService(StorageManager.class);
            long q = sm.getCacheQuotaBytes(sm.getUuidForPath(getCacheDir()));
            report("quota " + q);
        });

        // A network callback, as image loaders and players register.
        step("callback", () -> {
            ConnectivityManager cm = getSystemService(ConnectivityManager.class);
            CountDownLatch available = new CountDownLatch(1);
            ConnectivityManager.NetworkCallback cb = new ConnectivityManager.NetworkCallback() {
                @Override
                public void onAvailable(Network network) {
                    available.countDown();
                }
            };
            cm.registerDefaultNetworkCallback(cb, new Handler(Looper.getMainLooper()));
            boolean got = available.await(10, TimeUnit.SECONDS);
            cm.unregisterNetworkCallback(cb);
            report("callback available " + got + " unregistered");
        });

        // The media store: audio files, and its version.
        step("mediastore", () -> {
            String[] cols = {MediaStore.Audio.Media._ID, MediaStore.Audio.Media.TITLE,
                    MediaStore.Audio.Media.ARTIST};
            try (Cursor c = getContentResolver().query(
                    MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, cols, null, null, null)) {
                report("mediastore rows " + (c == null ? "null" : c.getCount())
                        + " columns " + (c == null ? 0 : c.getColumnCount()));
            }
            report("mediastore version " + !MediaStore.getVersion(this).isEmpty());
        });

        // A picture saved as apps save on Android 10 and later (ADR 0128):
        // a pending item, its file written, published, read back.
        step("mediastore image", () -> {
            Bitmap b = Bitmap.createBitmap(32, 24, Bitmap.Config.ARGB_8888);
            b.eraseColor(Color.rgb(200, 120, 40));
            ByteArrayOutputStream jpeg = new ByteArrayOutputStream();
            b.compress(Bitmap.CompressFormat.JPEG, 90, jpeg);
            byte[] want = jpeg.toByteArray();
            ContentResolver cr = getContentResolver();
            Uri images = MediaStore.Images.Media.getContentUri(
                    MediaStore.VOLUME_EXTERNAL_PRIMARY);
            ContentValues v = new ContentValues();
            v.put(MediaStore.MediaColumns.DISPLAY_NAME, "probe");
            v.put(MediaStore.MediaColumns.MIME_TYPE, "image/jpeg");
            v.put(MediaStore.MediaColumns.RELATIVE_PATH, "Pictures/Probe");
            v.put(MediaStore.MediaColumns.IS_PENDING, 1);
            Uri item = cr.insert(images, v);
            String[] cols = {MediaStore.MediaColumns.DATA, MediaStore.MediaColumns.SIZE};
            boolean hidden;
            try (Cursor c = cr.query(item, cols, null, null)) {
                hidden = c.getCount() == 0;
            }
            try (OutputStream out = cr.openOutputStream(item)) {
                out.write(want);
            }
            ContentValues done = new ContentValues();
            done.put(MediaStore.MediaColumns.IS_PENDING, 0);
            int updated = cr.update(item, done, null, null);
            String path;
            long size;
            try (Cursor c = cr.query(item, cols, null, null)) {
                c.moveToFirst();
                path = c.getString(0);
                size = c.getLong(1);
            }
            byte[] store;
            try (InputStream in = cr.openInputStream(item)) {
                store = in.readAllBytes();
            }
            byte[] file;
            try (InputStream in = new FileInputStream(path)) {
                file = in.readAllBytes();
            }
            String refused;
            try {
                ContentValues music = new ContentValues(v);
                music.put(MediaStore.MediaColumns.RELATIVE_PATH, "Music");
                refused = "no " + cr.insert(images, music);
            } catch (IllegalArgumentException e) {
                refused = "yes";
            }
            int deleted = cr.delete(item, null, null);
            report("mediastore image hidden " + hidden + " updated " + updated + " path "
                    + path + " size " + (size == want.length) + " same "
                    + Arrays.equals(store, want) + " file " + Arrays.equals(file, want)
                    + " refused " + refused + " deleted " + deleted + " gone "
                    + !new File(path).exists());
        });

        // The platform's signature, as a media browser service validates callers.
        step("platform", () -> {
            PackageInfo pi = getPackageManager().getPackageInfo("android",
                    PackageManager.GET_SIGNATURES | PackageManager.GET_SIGNING_CERTIFICATES);
            report("platform uid " + pi.applicationInfo.uid + " signatures "
                    + pi.signatures.length + " signers "
                    + pi.signingInfo.getApkContentsSigners().length);
        });

        // A media session and its controller, within the app.
        step("session", () -> {
            CountDownLatch played = new CountDownLatch(1);
            CountDownLatch changed = new CountDownLatch(1);
            Handler main = new Handler(Looper.getMainLooper());
            MediaSession s = new MediaSession(this, "probe");
            s.setCallback(new MediaSession.Callback() {
                @Override
                public void onPlay() {
                    played.countDown();
                }
            }, main);
            s.setActive(true);
            MediaController c = s.getController();
            c.registerCallback(new MediaController.Callback() {
                @Override
                public void onMetadataChanged(MediaMetadata metadata) {
                    changed.countDown();
                }
            }, main);
            s.setMetadata(new MediaMetadata.Builder()
                    .putString(MediaMetadata.METADATA_KEY_TITLE, "Song").build());
            s.setPlaybackState(new PlaybackState.Builder()
                    .setState(PlaybackState.STATE_PAUSED, 0, 1f).build());
            c.getTransportControls().play();
            boolean gotPlay = played.await(10, TimeUnit.SECONDS);
            boolean gotMeta = changed.await(10, TimeUnit.SECONDS);
            String title = c.getMetadata() != null
                    ? c.getMetadata().getString(MediaMetadata.METADATA_KEY_TITLE) : null;
            int listed = getSystemService(MediaSessionManager.class)
                    .getActiveSessions(null).size();
            report("session play " + gotPlay + " metadata " + gotMeta + " title " + title
                    + " state " + c.getPlaybackState().getState() + " listed " + listed);
            s.release();
        });
        report("done");
    }

    @Override
    protected void onResume() {
        super.onResume();
        finish();
    }
}
