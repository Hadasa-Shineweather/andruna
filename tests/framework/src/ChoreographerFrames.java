import android.hardware.display.DisplayManagerGlobal;
import android.hardware.display.IDisplayManager;
import android.os.Looper;
import android.view.Choreographer;
import android.view.Display;
import android.view.DisplayEventReceiver;
import android.view.DisplayInfo;
import android.view.Surface;

import java.lang.reflect.Field;
import java.util.Arrays;

/**
 * Choreographer frames in an app process, paced by the compositor's
 * display events (ADR 0087): the framework's own Choreographer, its
 * FrameDisplayEventReceiver and the DisplayEventReceiver natives on the
 * display event channel of the process's window (andruna-app
 * --compositor). Run by crates/andruna-app/tests/choreographer.rs.
 *
 * <p>Arguments: width height densityDpi refreshHz frames. The display
 * service is the system server's in a real app; this process has no
 * servicemanager, so a display with these values is installed in
 * DisplayManagerGlobal (Choreographer reads the refresh rate from it).
 *
 * <p>DisplayManagerGlobal needs the graphics natives (libhwui.so, ColorSpace).
 * Without them the program drives a DisplayEventReceiver itself, exactly as
 * Choreographer's FrameDisplayEventReceiver does (one scheduleVsync per
 * frame, after the previous vsync was handled), and says so
 * ({@code CHOREO mode receiver}).
 *
 * <p>Prints {@code CHOREO ...} lines: the frame interval taken from the
 * vsync events, the frame times' intervals (median, mean, min, max), the
 * frame timelines, and {@code CHOREO done}.
 */
public class ChoreographerFrames {
    /** The display: one mode, the window's monitor. */
    static final class OneDisplay extends IDisplayManager.Default {
        private final DisplayInfo mInfo = new DisplayInfo();

        OneDisplay(int width, int height, int density, float hz) {
            DisplayInfo d = mInfo;
            d.displayId = Display.DEFAULT_DISPLAY;
            d.type = Display.TYPE_INTERNAL;
            d.name = "Built-in Screen";
            d.appWidth = d.logicalWidth = width;
            d.appHeight = d.logicalHeight = height;
            d.rotation = Surface.ROTATION_0;
            Display.Mode mode = new Display.Mode(1, width, height, hz);
            d.modeId = d.defaultModeId = d.userPreferredModeId = 1;
            d.supportedModes = new Display.Mode[] {mode};
            d.supportedRefreshRates = new float[] {hz};
            d.renderFrameRate = hz;
            d.logicalDensityDpi = density;
            d.physicalXDpi = d.physicalYDpi = density;
            d.state = Display.STATE_ON;
        }

        @Override
        public DisplayInfo getDisplayInfo(int displayId) {
            return displayId == Display.DEFAULT_DISPLAY ? new DisplayInfo(mInfo) : null;
        }

        @Override
        public int[] getDisplayIds(boolean includeDisabled) {
            return new int[] {Display.DEFAULT_DISPLAY};
        }
    }

    static void report(long[] times, long interval, long[] vsyncIds, int m, int timelines,
            long deadline) {
        int frames = times.length;
        long[] iv = new long[frames - 1];
        long sum = 0;
        long min = Long.MAX_VALUE;
        long max = 0;
        for (int k = 1; k < frames; k++) {
            iv[k - 1] = times[k] - times[k - 1];
            sum += iv[k - 1];
            min = Math.min(min, iv[k - 1]);
            max = Math.max(max, iv[k - 1]);
        }
        System.out.println("CHOREO frame_interval_ns " + interval);
        System.out.println("CHOREO frames " + frames + " median_ns " + median(iv)
                + " mean_ns " + sum / iv.length + " min_ns " + min + " max_ns " + max);
        boolean increasing = m > 1;
        for (int k = 1; k < m; k++) {
            increasing &= vsyncIds[k] > vsyncIds[k - 1];
        }
        System.out.println("CHOREO vsync_callbacks " + m + " ids_increasing " + increasing
                + " timelines " + timelines + " deadline_ns " + deadline);
        System.out.println("CHOREO done");
        System.out.flush();
        System.exit(0);
    }

    /** Frames from a DisplayEventReceiver, paced as Choreographer paces them. */
    static void receiver(final int frames) {
        final long[] times = new long[frames];
        final long[] ids = new long[frames];
        final int[] n = {0};
        DisplayEventReceiver r = new DisplayEventReceiver(Looper.myLooper()) {
            @Override
            public void onVsync(long timestampNanos, long physicalDisplayId, int frame,
                    DisplayEventReceiver.VsyncEventData data) {
                int i = n[0]++;
                times[i] = timestampNanos;
                ids[i] = data.preferredFrameTimeline().vsyncId;
                if (i + 1 < frames) {
                    scheduleVsync();
                    return;
                }
                DisplayEventReceiver.VsyncEventData.FrameTimeline t =
                        data.preferredFrameTimeline();
                report(times, data.frameInterval, ids, frames, data.frameTimelinesLength,
                        t.deadline - timestampNanos);
            }
        };
        r.scheduleVsync();
        Looper.loop();
    }

    static long median(long[] v) {
        long[] c = v.clone();
        Arrays.sort(c);
        return c[c.length / 2];
    }

    public static void main(String[] args) throws Exception {
        int width = Integer.parseInt(args[0]);
        int height = Integer.parseInt(args[1]);
        int density = Integer.parseInt(args[2]);
        float hz = Float.parseFloat(args[3]);
        final int frames = Integer.parseInt(args[4]);

        Looper.prepareMainLooper();
        DisplayManagerGlobal dmg;
        try {
            dmg = new DisplayManagerGlobal(new OneDisplay(width, height, density, hz));
        } catch (UnsatisfiedLinkError e) {
            System.out.println("CHOREO mode receiver (no graphics natives: " + e.getMessage()
                    + ")");
            receiver(frames);
            return;
        }
        System.out.println("CHOREO mode choreographer");
        Field f = DisplayManagerGlobal.class.getDeclaredField("sInstance");
        f.setAccessible(true);
        f.set(null, dmg);

        final long t0 = System.nanoTime();
        final Choreographer c = Choreographer.getInstance();
        System.out.println("CHOREO created in " + (System.nanoTime() - t0) / 1000 + " us");
        final long[] times = new long[frames];
        final long[] vsyncIds = new long[frames];
        final int[] timelines = new int[frames];
        final long[] deadlines = new long[frames];
        final int[] n = {0};
        final int[] vn = {0};

        c.postVsyncCallback(new Choreographer.VsyncCallback() {
            @Override
            public void onVsync(Choreographer.FrameData data) {
                int i = vn[0]++;
                if (i < frames) {
                    Choreographer.FrameTimeline t = data.getPreferredFrameTimeline();
                    vsyncIds[i] = t.getVsyncId();
                    deadlines[i] = t.getDeadlineNanos() - data.getFrameTimeNanos();
                    timelines[i] = data.getFrameTimelines().length;
                    c.postVsyncCallback(this);
                }
            }
        });
        c.postFrameCallback(new Choreographer.FrameCallback() {
            @Override
            public void doFrame(long frameTimeNanos) {
                int i = n[0]++;
                times[i] = frameTimeNanos;
                if (i + 1 < frames) {
                    c.postFrameCallback(this);
                    return;
                }
                int m = Math.min(vn[0], frames);
                report(times, c.getFrameIntervalNanos(), vsyncIds, m,
                        m > 0 ? timelines[m - 1] : 0, m > 0 ? deadlines[m - 1] : 0);
            }
        });
        Looper.loop();
    }
}
