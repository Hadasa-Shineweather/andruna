import android.content.res.Configuration;
import android.content.res.Resources;
import android.os.Handler;
import android.os.Looper;
import android.os.Message;
import android.os.SystemClock;
import android.os.SystemProperties;
import android.util.DisplayMetrics;
import android.util.Log;

import java.util.ArrayList;
import java.util.List;

/**
 * The framework basics an app process needs before anything else, run by
 * andruna-app --framework (andruna_app_process, AndroidRuntime::start):
 * Looper, Handler, Message, SystemClock, android.util.Log, SystemProperties,
 * the system Resources from framework-res.apk and the audio classes on a
 * device without audio output. Prints one line per check
 * and exits with the number of failed checks.
 */
public class FrameworkBasics {
    private static final String TAG = "FrameworkBasics";
    private static final List<String> failures = new ArrayList<>();

    private static void check(String name, boolean ok, Object detail) {
        System.out.println((ok ? "PASS " : "FAIL ") + name + ": " + detail);
        System.out.flush();
        if (!ok) {
            failures.add(name);
        }
    }

    /** The container file of the method's AOT code (VMDebug), or "none". */
    private static String compiledCodeFile(java.lang.reflect.Method m) {
        try {
            Class<?> vmDebug = Class.forName("dalvik.system.VMDebug");
            Object offsets = vmDebug.getMethod("getExecutableMethodFileOffsets",
                    java.lang.reflect.Method.class).invoke(null, m);
            if (offsets == null) {
                return "none";
            }
            return (String) offsets.getClass().getMethod("getContainerPath").invoke(offsets);
        } catch (ReflectiveOperationException | RuntimeException e) {
            return "unknown (" + e + ")";
        }
    }

    public static void main(String[] args) throws Exception {
        System.out.println("main: " + String.join(" ", args));
        System.out.flush();
        // SystemClock: monotonic clocks from the natives.
        long up1 = SystemClock.uptimeMillis();
        long el1 = SystemClock.elapsedRealtime();
        long elNanos = SystemClock.elapsedRealtimeNanos();
        check("SystemClock.uptimeMillis", up1 > 0, up1);
        check("SystemClock.elapsedRealtime", el1 >= up1 && elNanos / 1000000 >= el1 - 1, el1);

        // SystemProperties: the read-only area andruna-lx serves (ADR 0019).
        String sdk = SystemProperties.get("ro.build.version.sdk");
        check("SystemProperties.get ro.build.version.sdk", "37".equals(sdk), sdk);
        check("SystemProperties.getInt", SystemProperties.getInt("ro.build.version.sdk", -1) == 37,
                SystemProperties.getInt("ro.build.version.sdk", -1));
        check("SystemProperties.get missing", SystemProperties.get("andruna.test.missing", "dflt")
                .equals("dflt"), "default returned");

        // android.util.Log: to the logd stand-in (andruna-linker's logd.rs).
        int written = Log.println(Log.WARN, TAG, "framework log line from FrameworkBasics");
        check("Log.println", written > 0, written + " bytes");
        check("Log.isLoggable", !Log.isLoggable(TAG, Log.VERBOSE), "VERBOSE is off by default");

        // Looper, Handler, Message: a message delivered on this thread's
        // looper, one posted with a delay, then the loop quits (a main looper
        // cannot quit).
        Looper.prepare();
        Looper main = Looper.myLooper();
        check("Looper.prepare", main != null && main.getThread() == Thread.currentThread(), main);
        final long[] delivered = new long[2];
        final int[] what = new int[1];
        Handler handler = new Handler(main) {
            @Override
            public void handleMessage(Message msg) {
                what[0] = msg.what;
                delivered[0] = SystemClock.uptimeMillis();
            }
        };
        long posted = SystemClock.uptimeMillis();
        handler.sendMessage(handler.obtainMessage(42));
        handler.postDelayed(() -> {
            delivered[1] = SystemClock.uptimeMillis();
            main.quitSafely();
        }, 50);
        Looper.loop();
        check("Handler.sendMessage", what[0] == 42, "what=" + what[0]);
        check("Handler.postDelayed", delivered[1] - posted >= 50,
                (delivered[1] - posted) + " ms after posting (50 requested)");

        // Resources: the system resources from /system/framework/framework-res.apk.
        Resources res = Resources.getSystem();
        String ok = res.getString(android.R.string.ok);
        check("Resources.getString(android.R.string.ok)", "OK".equals(ok), ok);
        String cancel = res.getString(android.R.string.cancel);
        check("Resources.getString(android.R.string.cancel)", "Cancel".equals(cancel), cancel);
        int config = res.getInteger(com.android.internal.R.integer.config_shortAnimTime);
        check("Resources.getInteger(config_shortAnimTime)", config > 0, config);
        Configuration c = res.getConfiguration();
        check("Resources.getConfiguration", c != null, c);
        DisplayMetrics dm = res.getDisplayMetrics();
        check("Resources.getDisplayMetrics", dm != null, dm);

        // RuntimeInit.commonInit (andruna_app_process --runtime-init): the
        // default uncaught exception handler, the HTTP user agent.
        Thread.UncaughtExceptionHandler h = Thread.getDefaultUncaughtExceptionHandler();
        check("RuntimeInit uncaught exception handler",
                h != null && h.getClass().getName().endsWith("KillApplicationHandler"),
                h == null ? null : h.getClass().getName());
        String agent = System.getProperty("http.agent");
        check("RuntimeInit http.agent", agent != null && agent.startsWith("Dalvik/"), agent);

        // MimeMap (RuntimeInit.preForkInit, mimemap's resources).
        String png = android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension("png");
        check("MimeTypeMap png", "image/png".equals(png), png);

        // android.os.Process natives.
        int pid = android.os.Process.myPid();
        check("Process.myPid", pid > 0, pid);
        android.os.Process.setArgV0("FrameworkBasics");
        check("Process.setArgV0", true, "no exception");
        int prio = android.os.Process.getThreadPriority(android.os.Process.myTid());
        check("Process.getThreadPriority", prio >= -20 && prio <= 19, prio);
        long cpu = android.os.Process.getElapsedCpuTime();
        check("Process.getElapsedCpuTime", cpu >= 0, cpu + " ms");
        long total = android.os.Process.getTotalMemory();
        check("Process.getTotalMemory", total > 0, total);

        // ApplicationSharedMemory: a memfd mapped read-write, then read-only
        // through a second descriptor.
        try {
            com.android.internal.os.ApplicationSharedMemory shm =
                    com.android.internal.os.ApplicationSharedMemory.create();
            shm.setCurrentAnimatorScale(0.5f);
            float scale = shm.getCurrentAnimatorScale();
            java.io.FileDescriptor ro = shm.getReadOnlyFileDescriptor();
            com.android.internal.os.ApplicationSharedMemory view =
                    com.android.internal.os.ApplicationSharedMemory.fromFileDescriptor(ro, false);
            float seen = view.getCurrentAnimatorScale();
            check("ApplicationSharedMemory", scale == 0.5f && seen == 0.5f && !view.isMutable(),
                    "scale " + scale + ", read-only view " + seen);
            view.close();
            shm.close();
        } catch (RuntimeException e) {
            check("ApplicationSharedMemory", false, e);
        }

        // Audio on a device without audio output (ADR 0106): AOSP's stream
        // to usage table, tracks that stay uninitialized, a failing tone
        // generator; no exception reaches the app on these paths.
        try {
            android.media.AudioAttributes alarm = new android.media.AudioAttributes.Builder()
                    .setLegacyStreamType(android.media.AudioManager.STREAM_ALARM).build();
            check("Audio attributes of a legacy stream",
                    alarm.getUsage() == android.media.AudioAttributes.USAGE_ALARM
                            && alarm.getVolumeControlStream()
                                    == android.media.AudioManager.STREAM_ALARM,
                    alarm);
            int min = android.media.AudioTrack.getMinBufferSize(22050,
                    android.media.AudioFormat.CHANNEL_OUT_MONO,
                    android.media.AudioFormat.ENCODING_PCM_16BIT);
            check("AudioTrack.getMinBufferSize", min == android.media.AudioTrack.ERROR, min);
            android.media.AudioTrack track = new android.media.AudioTrack(
                    android.media.AudioManager.STREAM_ALARM, 22050,
                    android.media.AudioFormat.CHANNEL_OUT_MONO,
                    android.media.AudioFormat.ENCODING_PCM_16BIT, 4096,
                    android.media.AudioTrack.MODE_STATIC);
            int state = track.getState();
            boolean playThrows = false;
            try {
                track.play();
            } catch (IllegalStateException e) {
                playThrows = true;
            }
            track.release();
            check("AudioTrack without audio output",
                    state == android.media.AudioTrack.STATE_UNINITIALIZED && playThrows,
                    "state " + state + ", play throws " + playThrows);
        } catch (Throwable e) {
            check("AudioTrack without audio output", false, e);
        }
        try {
            new android.media.ToneGenerator(android.media.AudioManager.STREAM_SYSTEM, 50);
            check("ToneGenerator without audio output", false, "created");
        } catch (RuntimeException e) {
            check("ToneGenerator without audio output", "Init failed".equals(e.getMessage()), e);
        } catch (Throwable e) {
            check("ToneGenerator without audio output", false, e);
        }

        // Where the framework's code runs from: the file holding the AOT code
        // of a framework method (the boot image extension's oat file when it
        // is loaded), or none (interpreted or JIT-compiled). Information
        // only; the test of the extension checks the line.
        System.out.println("CODE android.os.Handler.dispatchMessage: "
                + compiledCodeFile(Handler.class.getMethod("dispatchMessage", Message.class)));

        System.out.println(failures.isEmpty() ? "ALL PASSED" : "FAILED: " + failures);
        System.out.flush();
        System.exit(failures.size());
    }
}
