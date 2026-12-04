package org.andruna.server;

import java.util.LinkedHashMap;
import java.util.Map;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.TimeUnit;
import java.util.function.Consumer;

/**
 * The color of a package's Windows title bar (ADR 0166): the resumed
 * activity's status bar color when it is opaque, else its theme's primary
 * color, else none (the Windows style). sysd gets it as
 * {@code @andruna caption <package> <RRGGBB|->}.
 *
 * <p>Reports are coalesced: the colors of one package reported within
 * {@link #DELAY_MS} of the first are sent once, the last one winning (an
 * app animating its status bar color sends one line per interval, not one
 * per frame). The app is told nothing: this is Windows-side presentation.
 * Plain Java, so it is tested on the host (CaptionColorsTest).
 */
public final class CaptionColors {
    /** How long a report waits for more of the same package. */
    public static final long DELAY_MS = 50;
    /** No color: the Windows style. */
    public static final int NONE = -1;

    private final Consumer<String> mSink;
    private final ScheduledExecutorService mTimer;
    private final Map<String, Integer> mPending = new LinkedHashMap<>();

    /** Sends reply lines (without the prefix) to {@code sink}. */
    public CaptionColors(Consumer<String> sink) {
        mSink = sink;
        mTimer = Executors.newSingleThreadScheduledExecutor(r -> {
            Thread t = new Thread(r, "andruna-caption-colors");
            t.setDaemon(true);
            return t;
        });
    }

    /**
     * The title bar color of a task description's colors (ARGB, 0 when
     * unset), 0xRRGGBB, or {@link #NONE}: the status bar color if it is
     * opaque, else the primary color if it is opaque. A translucent or
     * transparent status bar (edge to edge) falls back to the primary color.
     */
    public static int pick(int statusBarColor, int primaryColor) {
        if (opaque(statusBarColor)) {
            return statusBarColor & 0xFFFFFF;
        }
        if (opaque(primaryColor)) {
            return primaryColor & 0xFFFFFF;
        }
        return NONE;
    }

    private static boolean opaque(int argb) {
        return (argb >>> 24) == 0xFF;
    }

    /** The reply line for a color. */
    public static String line(String packageName, int color) {
        return "caption " + packageName + " "
                + (color == NONE ? "-" : String.format("%06X", color & 0xFFFFFF));
    }

    /** Reports {@code packageName}'s color; sent within {@link #DELAY_MS}. */
    public void report(String packageName, int color) {
        boolean schedule;
        synchronized (mPending) {
            schedule = !mPending.containsKey(packageName);
            mPending.put(packageName, color);
        }
        if (schedule) {
            mTimer.schedule(() -> flush(packageName), DELAY_MS, TimeUnit.MILLISECONDS);
        }
    }

    private void flush(String packageName) {
        Integer color;
        synchronized (mPending) {
            color = mPending.remove(packageName);
        }
        if (color != null) {
            mSink.accept(line(packageName, color));
        }
    }
}
