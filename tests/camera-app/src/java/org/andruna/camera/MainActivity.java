package org.andruna.camera;

import android.Manifest;
import android.app.Activity;
import android.content.pm.PackageManager;
import android.graphics.SurfaceTexture;
import android.hardware.Camera;
import android.hardware.camera2.CameraManager;
import android.os.Bundle;
import android.os.SystemClock;
import android.util.Log;

import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/**
 * The camera and the CAMERA runtime permission (ADR 0151). On start it
 * reports the camera features, the cameras the legacy API and Camera2 list,
 * whether it holds the permission and whether a camera opens without it
 * (it must not), then asks for the permission. With the result it reports
 * the permission again and, when granted, opens the back camera, receives
 * preview frames (their arrival times must increase) into callback
 * buffers while a SurfaceTexture is the preview target, takes a JPEG
 * picture, and opens the front camera for a few frames.
 *
 * <p>Each event is logged as a warning ("camera-app: ..."), which sysd's
 * log keeps; crates/andruna-sysd/tests/camera_app.rs answers the
 * permission dialog and reads them. On a PC without a camera the lists are
 * empty and the test says so.
 */
public class MainActivity extends Activity {
    static final String TAG = "CameraApp";
    static final int REQUEST = 9;
    static final int FRAMES = 10;
    long mStart;

    void report(String what) {
        Log.w(TAG, "camera-app: " + what + " at " + (SystemClock.uptimeMillis() - mStart)
                + " ms");
    }

    String held() {
        return checkSelfPermission(Manifest.permission.CAMERA)
                == PackageManager.PERMISSION_GRANTED ? "granted" : "denied";
    }

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        mStart = SystemClock.uptimeMillis();
        PackageManager pm = getPackageManager();
        report("features any=" + pm.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)
                + " back=" + pm.hasSystemFeature(PackageManager.FEATURE_CAMERA)
                + " front=" + pm.hasSystemFeature(PackageManager.FEATURE_CAMERA_FRONT));
        int n = Camera.getNumberOfCameras();
        StringBuilder s = new StringBuilder("legacy cameras=" + n);
        for (int i = 0; i < n; i++) {
            Camera.CameraInfo info = new Camera.CameraInfo();
            Camera.getCameraInfo(i, info);
            s.append(' ').append(info.facing == Camera.CameraInfo.CAMERA_FACING_FRONT
                    ? "front" : "back").append(':').append(info.orientation);
        }
        report(s.toString());
        try {
            CameraManager cm = getSystemService(CameraManager.class);
            report("camera2 ids=" + String.join(",", cm.getCameraIdList()) + ";");
        } catch (Exception e) {
            report("camera2 threw " + e);
        }
        report("permission " + held());
        if (n > 0 && held().equals("denied")) {
            report("open before " + tryOpen(0));
        }
        requestPermissions(new String[] {Manifest.permission.CAMERA}, REQUEST);
    }

    static String tryOpen(int id) {
        try {
            Camera c = Camera.open(id);
            c.release();
            return "opened";
        } catch (RuntimeException e) {
            return "threw " + e.getMessage();
        }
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
            if (Camera.getNumberOfCameras() == 0) {
                report("no camera");
            } else if (held().equals("granted")) {
                report("back " + preview(0, true));
                if (Camera.getNumberOfCameras() > 1) {
                    report("front " + preview(1, false));
                }
            } else {
                report("open denied " + tryOpen(0));
            }
            report("done");
            finish();
        }).start();
    }

    /** Opens camera `id`, receives FRAMES preview frames; a summary line. */
    static String preview(int id, boolean picture) {
        Camera c;
        try {
            c = Camera.open(id);
        } catch (RuntimeException e) {
            return "open threw " + e.getMessage();
        }
        try {
            Camera.Parameters p = c.getParameters();
            Camera.Size size = p.getPreviewSize();
            for (Camera.Size z : p.getSupportedPreviewSizes()) {
                if (z.width == 640 && z.height == 480) size = z;
            }
            p.setPreviewSize(size.width, size.height);
            c.setParameters(p);
            int bytes = size.width * size.height * 3 / 2;
            for (int i = 0; i < 3; i++) c.addCallbackBuffer(new byte[bytes]);
            List<Long> times = new ArrayList<>();
            CountDownLatch frames = new CountDownLatch(FRAMES);
            int[] first = new int[1];
            c.setPreviewCallbackWithBuffer((data, cam) -> {
                synchronized (times) {
                    times.add(SystemClock.elapsedRealtimeNanos());
                    if (times.size() == 1) first[0] = data[0] & 0xff;
                }
                frames.countDown();
                cam.addCallbackBuffer(data);
            });
            SurfaceTexture texture = new SurfaceTexture(0);
            texture.setDefaultBufferSize(size.width, size.height);
            c.setPreviewTexture(texture);
            c.startPreview();
            boolean all = frames.await(60, TimeUnit.SECONDS);
            c.stopPreview();
            boolean increasing = true;
            synchronized (times) {
                for (int i = 1; i < times.size(); i++) {
                    if (times.get(i) <= times.get(i - 1)) increasing = false;
                }
            }
            String r = "frames=" + times.size() + " all=" + all + " increasing=" + increasing
                    + " size=" + size.width + "x" + size.height + " format="
                    + p.getPreviewFormat() + " focus=" + p.getFocusMode();
            if (picture) {
                byte[][] jpeg = new byte[1][];
                CountDownLatch taken = new CountDownLatch(1);
                c.takePicture(null, null, (data, cam) -> {
                    jpeg[0] = data;
                    taken.countDown();
                });
                taken.await(60, TimeUnit.SECONDS);
                byte[] j = jpeg[0];
                r += " jpeg=" + (j == null ? 0 : j.length) + " soi="
                        + (j != null && j.length > 2 && (j[0] & 0xff) == 0xff
                                && (j[1] & 0xff) == 0xd8);
            }
            texture.release();
            return r;
        } catch (Exception e) {
            return "threw " + e;
        } finally {
            c.release();
        }
    }
}
