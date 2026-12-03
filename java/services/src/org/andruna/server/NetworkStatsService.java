package org.andruna.server;

import android.Manifest;
import android.content.pm.PackageManager;
import android.net.DataUsageRequest;
import android.net.INetworkStatsService;
import android.net.INetworkStatsSession;
import android.net.NetworkStats;
import android.net.NetworkStatsHistory;
import android.net.NetworkTemplate;
import android.net.TrafficStats;
import android.net.netstats.IUsageCallback;
import android.net.netstats.StatsResult;
import android.net.netstats.TrafficStatsRateLimitCacheConfig;
import android.os.Binder;
import android.os.Parcel;
import android.os.RemoteException;
import android.os.SystemClock;
import android.text.format.DateUtils;

import org.andruna.server.gen.UnsupportedINetworkStatsService;
import org.andruna.server.gen.UnsupportedINetworkStatsSession;

import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

/**
 * {@code netstats} (ADR 0155): the network statistics behind TrafficStats
 * and NetworkStatsManager. With the service published, TrafficStats is
 * initialized in every app (it throws "TrafficStats not initialized"
 * without it).
 *
 * <p>What Windows counts is answered: the PC's totals
 * ({@code getTotalStats}, TrafficStats' {@code getTotalRxBytes} and the
 * like) are the counters of its network adapters, read by sysd
 * ({@code netstats-total} / {@code netstats-answer}). Windows keeps no
 * traffic counters per process, so the per-app counters
 * ({@code getUidStats}) and the per-interface ones ({@code getIfaceStats};
 * no Android interface name stands for a Windows adapter) are
 * {@link TrafficStats#UNSUPPORTED}, as Android answers on a device that
 * cannot count. There is no mobile interface. No usage history is
 * recorded: NetworkStatsManager's queries get empty statistics, and usage
 * callbacks are accepted and never called.
 *
 * <p>The rate limit cache of TrafficStats is off. The methods of the
 * network stack (notifyNetworkStatus, providers, foreground notes) take
 * Android's unsupported path; incrementOperationCount and forceUpdate
 * keep Android's permission checks.
 */
public final class NetworkStatsService extends UnsupportedINetworkStatsService {
    public static final String NAME = "netstats";
    /** sysd answers from Windows' table at once; this is a bound, not a wait. */
    private static final long TIMEOUT_MS = 2_000;
    private static final StatsResult UNSUPPORTED = new StatsResult(TrafficStats.UNSUPPORTED,
            TrafficStats.UNSUPPORTED, TrafficStats.UNSUPPORTED, TrafficStats.UNSUPPORTED);

    private static final Object LOCK = new Object();
    private static final Map<Long, StatsResult> sAnswers = new HashMap<>();
    private static final Set<Long> sWaiting = new HashSet<>();
    private static long sNextToken = 1;

    private final Control mControl;
    private final Coverage mCoverage;
    private int mNextRequestId = 1;

    public NetworkStatsService(Control control) {
        mControl = control;
        mCoverage = new Coverage(NAME, getClass(), INetworkStatsService.Stub.class);
    }

    @Override
    public boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (mCoverage.unsupported(code)) {
            return false;
        }
        return super.onTransact(code, data, reply, flags);
    }

    /**
     * A {@code netstats-answer <token> <rx bytes> <rx packets> <tx bytes>
     * <tx packets>} line ({@code -} for the counters: none).
     */
    static boolean onAnswer(String[] w) {
        if (w.length != 3 && w.length != 6) {
            return false;
        }
        long token = Long.parseLong(w[1]);
        StatsResult r = w.length == 3 ? UNSUPPORTED : new StatsResult(Long.parseLong(w[2]),
                Long.parseLong(w[3]), Long.parseLong(w[4]), Long.parseLong(w[5]));
        synchronized (LOCK) {
            if (sWaiting.contains(token)) {
                sAnswers.put(token, r);
                LOCK.notifyAll();
            }
        }
        return true;
    }

    /** The PC's totals from sysd, or UNSUPPORTED without an answer. */
    static StatsResult windowsTotals() {
        long token;
        synchronized (LOCK) {
            token = sNextToken++;
            sWaiting.add(token);
        }
        Control.reply("netstats-total " + token);
        long end = System.currentTimeMillis() + TIMEOUT_MS;
        synchronized (LOCK) {
            try {
                while (!sAnswers.containsKey(token)) {
                    long left = end - System.currentTimeMillis();
                    if (left <= 0) {
                        return UNSUPPORTED;
                    }
                    try {
                        LOCK.wait(left);
                    } catch (InterruptedException e) {
                        return UNSUPPORTED;
                    }
                }
                return sAnswers.get(token);
            } finally {
                sWaiting.remove(token);
                sAnswers.remove(token);
            }
        }
    }

    private static void enforce(String permission, String what) {
        int uid = Binder.getCallingUid();
        if (Permissions.check(permission, uid) != PackageManager.PERMISSION_GRANTED) {
            throw new SecurityException(what + ": uid " + uid + " lacks " + permission);
        }
    }

    @Override
    public StatsResult getTotalStats() {
        return windowsTotals();
    }

    @Override
    public StatsResult getUidStats(int uid) {
        // Windows counts no traffic per process.
        return UNSUPPORTED;
    }

    @Override
    public StatsResult getIfaceStats(String iface) {
        return UNSUPPORTED;
    }

    @Override
    public String[] getMobileIfaces() {
        return new String[0];
    }

    @Override
    public TrafficStatsRateLimitCacheConfig getRateLimitCacheConfig() {
        return new TrafficStatsRateLimitCacheConfig(false, 0, 0);
    }

    @Override
    public NetworkStats getDataLayerSnapshotForUid(int uid) {
        // An empty snapshot: nothing counted per app.
        return new NetworkStats(SystemClock.elapsedRealtime(), 0);
    }

    @Override
    public void incrementOperationCount(int uid, int tag, int operationCount) {
        enforce(Manifest.permission.UPDATE_DEVICE_STATS, "incrementOperationCount");
    }

    @Override
    public void forceUpdate() {
        enforce(Manifest.permission.READ_NETWORK_USAGE_HISTORY, "forceUpdate");
    }

    @Override
    public INetworkStatsSession openSession() {
        return new Session();
    }

    @Override
    public INetworkStatsSession openSessionForUsageStats(int flags, String callingPackage) {
        Callers.checkPackage(mControl, Binder.getCallingUid(), callingPackage);
        return new Session();
    }

    @Override
    public synchronized DataUsageRequest registerUsageCallback(String callingPackage,
            DataUsageRequest request, IUsageCallback callback) {
        // Accepted; no usage is recorded, so no threshold is ever reached.
        return new DataUsageRequest(mNextRequestId++, request.template,
                request.thresholdInBytes);
    }

    @Override
    public void unregisterUsageRequest(DataUsageRequest request) {
    }

    /** A statistics session over no recorded history. */
    static final class Session extends UnsupportedINetworkStatsSession {
        private static NetworkStats empty() {
            return new NetworkStats(SystemClock.elapsedRealtime(), 0);
        }

        private static NetworkStatsHistory none() {
            return new NetworkStatsHistory(DateUtils.HOUR_IN_MILLIS, 0);
        }

        @Override
        public NetworkStats getDeviceSummaryForNetwork(NetworkTemplate t, long start, long end) {
            return empty();
        }

        @Override
        public NetworkStats getSummaryForNetwork(NetworkTemplate t, long start, long end) {
            return empty();
        }

        @Override
        public NetworkStatsHistory getHistoryForNetwork(NetworkTemplate t, int fields) {
            return none();
        }

        @Override
        public NetworkStatsHistory getHistoryIntervalForNetwork(NetworkTemplate t, int fields,
                long start, long end) {
            return none();
        }

        @Override
        public NetworkStats getSummaryForAllUid(NetworkTemplate t, long start, long end,
                boolean includeTags) {
            return empty();
        }

        @Override
        public NetworkStats getTaggedSummaryForAllUid(NetworkTemplate t, long start, long end) {
            return empty();
        }

        @Override
        public NetworkStatsHistory getHistoryForUid(NetworkTemplate t, int uid, int set, int tag,
                int fields) {
            return none();
        }

        @Override
        public NetworkStatsHistory getHistoryIntervalForUid(NetworkTemplate t, int uid, int set,
                int tag, int fields, long start, long end) {
            return none();
        }

        @Override
        public int[] getRelevantUids() {
            return new int[0];
        }

        @Override
        public void close() {
        }
    }
}
