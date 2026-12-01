package org.andruna.server;

import android.util.Slog;

import java.util.HashMap;
import java.util.Map;

/**
 * The apps' task windows as sysd announced them (ADR 0085): one per
 * package, with the compositor surface sysd handed to the app's process
 * and the window's frame, density and caption inset. Control lines:
 *
 * <pre>
 * window &lt;package&gt; &lt;pid&gt; &lt;surface&gt; &lt;left&gt; &lt;top&gt; &lt;width&gt; &lt;height&gt; &lt;density&gt; &lt;caption&gt;
 * window-closed &lt;package&gt; &lt;pid&gt;
 * input-channel &lt;token&gt; &lt;fd|-&gt;
 * </pre>
 *
 * A package without a window line has no task window: the window service
 * keeps its windows headless.
 */
public final class TaskWindows {
    private static final String TAG = "AndrunaTaskWindows";

    /** One task window. Immutable: a change is a new object. */
    public static final class Window {
        public final String packageName;
        public final int pid;
        /** The compositor's surface id (the app's SurfaceControl carries it). */
        public final long surface;
        public final int left;
        public final int top;
        public final int width;
        public final int height;
        public final int density;
        /** The caption bar inset at the top, in pixels (ADR 0031). */
        public final int caption;

        Window(String packageName, int pid, long surface, int left, int top, int width,
                int height, int density, int caption) {
            this.packageName = packageName;
            this.pid = pid;
            this.surface = surface;
            this.left = left;
            this.top = top;
            this.width = width;
            this.height = height;
            this.density = density;
            this.caption = caption;
        }

        @Override
        public String toString() {
            return packageName + " pid " + pid + " surface " + surface + " " + width + "x"
                    + height + "+" + left + "," + top + " density " + density + " caption "
                    + caption;
        }
    }

    private final Map<String, Window> mWindows = new HashMap<>();
    private final Map<Long, Long> mInputReplies = new HashMap<>();
    private final java.util.Set<Long> mAbandoned = new java.util.HashSet<>();
    private long mNextToken = 1;

    /** The process's instance (the control reader feeds it). */
    public static final TaskWindows INSTANCE = new TaskWindows();

    TaskWindows() {}

    /** Applies a control line of this class; false when it is malformed. */
    public synchronized boolean apply(String[] w) {
        try {
            switch (w[0]) {
                case "window": {
                    if (w.length != 10) {
                        return false;
                    }
                    Window win = new Window(w[1], Integer.parseInt(w[2]), Long.parseLong(w[3]),
                            Integer.parseInt(w[4]), Integer.parseInt(w[5]),
                            Integer.parseInt(w[6]), Integer.parseInt(w[7]),
                            Integer.parseInt(w[8]), Integer.parseInt(w[9]));
                    if (win.width <= 0 || win.height <= 0 || win.density <= 0) {
                        return false;
                    }
                    mWindows.put(win.packageName, win);
                    Slog.i(TAG, "task window: " + win);
                    notifyAll();
                    return true;
                }
                case "window-closed": {
                    if (w.length != 3) {
                        return false;
                    }
                    Window old = mWindows.get(w[1]);
                    if (old != null && old.pid == Integer.parseInt(w[2])) {
                        mWindows.remove(w[1]);
                    }
                    notifyAll();
                    return true;
                }
                case "input-channel": {
                    if (w.length != 3) {
                        return false;
                    }
                    long token = Long.parseLong(w[1]);
                    long handle = w[2].equals("-") ? -1 : Long.parseLong(w[2]);
                    if (mAbandoned.remove(token)) {
                        // The request timed out: nobody takes the handle.
                        closeQuietly(handle);
                        return true;
                    }
                    mInputReplies.put(token, handle);
                    notifyAll();
                    return true;
                }
                default:
                    return false;
            }
        } catch (NumberFormatException e) {
            return false;
        }
    }

    /** The window (IWindow binder) that draws into each package's surface. */
    private final Map<String, android.os.IBinder> mSurfaceOwners = new HashMap<>();

    /**
     * Gives the package's surface to {@code window} if no other window has
     * it; true when {@code window} has it.
     */
    public synchronized boolean claimSurface(String packageName, android.os.IBinder window) {
        android.os.IBinder owner = mSurfaceOwners.get(packageName);
        if (owner != null && owner != window && owner.isBinderAlive()) {
            return false;
        }
        mSurfaceOwners.put(packageName, window);
        return true;
    }

    /** The window was removed: its surface is free again. */
    public synchronized void releaseSurface(android.os.IBinder window) {
        mSurfaceOwners.values().removeIf(b -> b == window);
    }

    /** The task window of {@code packageName}, or null (headless). */
    public synchronized Window get(String packageName) {
        return mWindows.get(packageName);
    }

    /**
     * Asks sysd for the task window's InputChannel (ADR 0086) and waits up
     * to {@code timeoutMs} for it: the value of the pipe handle sysd
     * duplicated into this process (opened with
     * {@link InputChannels#fromHandle}, ADR 0089), or -1.
     */
    public long requestInputChannel(String packageName, long timeoutMs) {
        long token;
        synchronized (this) {
            token = mNextToken++;
        }
        Control.reply("input-channel " + token + " " + packageName);
        long end = System.currentTimeMillis() + timeoutMs;
        long handle;
        synchronized (this) {
            while (!mInputReplies.containsKey(token)) {
                long left = end - System.currentTimeMillis();
                if (left <= 0) {
                    Slog.w(TAG, "no input channel for " + packageName + " in " + timeoutMs
                            + " ms");
                    mAbandoned.add(token);
                    return -1;
                }
                try {
                    wait(left);
                } catch (InterruptedException e) {
                    mAbandoned.add(token);
                    return -1;
                }
            }
            handle = mInputReplies.remove(token);
        }
        return handle;
    }

    /** Closes a handle sysd passed that nobody takes (opened, then closed). */
    private static void closeQuietly(long handle) {
        if (handle <= 0) {
            return;
        }
        try {
            android.system.Os.close(
                    Broker.openHandle(handle, android.system.OsConstants.O_RDWR));
        } catch (Exception e) {
            Slog.w(TAG, "handle " + handle + " not closed", e);
        }
    }
}
