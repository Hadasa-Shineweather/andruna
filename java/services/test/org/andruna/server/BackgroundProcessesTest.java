package org.andruna.server;

import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.atomic.AtomicBoolean;

/**
 * Host test of BackgroundProcesses: a process started for background work
 * is stopped once it has been idle for the delay, not while work runs in
 * it, and checked again while it runs services.
 */
public final class BackgroundProcessesTest {
    private static final long IDLE = 150;

    private static void check(boolean ok, String what) {
        if (!ok) {
            throw new AssertionError(what);
        }
    }

    private static final List<String> STOPS = new ArrayList<>();
    private static final AtomicBoolean SERVICES = new AtomicBoolean();

    private static void awaitStops(int n, long ms) throws InterruptedException {
        long end = System.currentTimeMillis() + ms;
        synchronized (STOPS) {
            while (STOPS.size() < n && System.currentTimeMillis() < end) {
                STOPS.wait(20);
            }
        }
    }

    private static int stops() {
        synchronized (STOPS) {
            return STOPS.size();
        }
    }

    public static void main(String[] args) throws Exception {
        BackgroundProcesses b = new BackgroundProcesses(new BackgroundProcesses.Host() {
            @Override
            public boolean otherWork(String packageName, int pid) {
                return SERVICES.get();
            }

            @Override
            public void stop(String packageName, int pid) {
                synchronized (STOPS) {
                    STOPS.add(packageName + " " + pid);
                    STOPS.notifyAll();
                }
            }
        }, IDLE);

        // Untracked packages (started for a window) are left alone.
        b.begin("org.window");
        b.end("org.window");
        check(!b.isBackground("org.window"), "window process not tracked");

        // Started, a receiver runs: no stop while it runs.
        b.started("org.example", 41);
        check(b.isBackground("org.example"), "tracked");
        b.begin("org.example");
        b.begin("org.example");
        check(b.busy("org.example") == 2, "two receivers");
        Thread.sleep(3 * IDLE);
        check(stops() == 0, "stopped while busy");
        b.end("org.example");
        Thread.sleep(3 * IDLE);
        check(stops() == 0, "stopped with one receiver left");
        // The last one ends: stopped after the delay.
        b.end("org.example");
        awaitStops(1, 20 * IDLE);
        synchronized (STOPS) {
            check(STOPS.equals(List.of("org.example 41")), "stopped once idle: " + STOPS);
        }
        // An extra end does not go negative.
        b.end("org.example");
        check(b.busy("org.example") == 0, "busy stays at 0");
        b.died("org.example", 41);
        check(!b.isBackground("org.example"), "forgotten when it died");

        // Started and never given work: stopped after the delay too.
        b.started("org.idle", 7);
        awaitStops(2, 20 * IDLE);
        check(stops() == 2, "never used process stopped");
        b.died("org.idle", 7);

        // Services keep it: checked again until they end.
        SERVICES.set(true);
        b.started("org.service", 9);
        Thread.sleep(4 * IDLE);
        check(stops() == 2, "stopped while it runs services");
        check(b.isBackground("org.service"), "still tracked");
        SERVICES.set(false);
        awaitStops(3, 20 * IDLE);
        synchronized (STOPS) {
            check(STOPS.get(2).equals("org.service 9"), "stopped once services ended: " + STOPS);
        }

        // A death of an older process does not forget a newer one.
        b.started("org.again", 1);
        b.died("org.again", 1);
        b.started("org.again", 2);
        b.died("org.again", 1);
        check(b.isBackground("org.again"), "newer process kept");
        b.died("org.again", 2);
        check(!b.isBackground("org.again"), "newer process forgotten");
        System.out.println("BackgroundProcessesTest: ok");
    }
}
