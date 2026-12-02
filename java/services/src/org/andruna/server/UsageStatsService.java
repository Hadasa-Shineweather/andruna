package org.andruna.server;

import android.Manifest;
import android.app.AppOpsManager;
import android.app.usage.IUsageStatsManager;
import android.app.usage.UsageEvents;
import android.app.usage.UsageEventsQuery;
import android.app.usage.UsageStatsManager;
import android.content.pm.PackageManager;
import android.content.pm.ParceledListSlice;
import android.os.Binder;
import android.os.Parcel;
import android.os.RemoteException;

import org.andruna.server.gen.UnsupportedIUsageStatsManager;

import java.util.List;

/**
 * {@code usagestats} (ADR 0138): Andruna records no app usage, so every
 * query is empty, as Android answers an app without
 * {@code PACKAGE_USAGE_STATS} (which a user grants in settings, and Andruna
 * offers no such settings): no usage, event, configuration or event
 * statistics, empty usage events. App standby is off: apps are never
 * inactive and are in the active bucket.
 *
 * <p>Implemented: queryUsageStats, queryEvents, queryEventsForPackage,
 * queryEventsWithFilter, queryEventStats, queryConfigurationStats,
 * isAppInactive, getAppStandbyBucket, isAppStandbyEnabled,
 * reportChooserSelection. Other methods: Android's unsupported path.
 */
public final class UsageStatsService extends UnsupportedIUsageStatsManager {
    public static final String NAME = "usagestats";

    private final Coverage mCoverage;

    public UsageStatsService() {
        super(Permissions.Enforcer.INSTANCE);
        mCoverage = new Coverage(NAME, getClass(), IUsageStatsManager.Stub.class);
    }

    @Override
    public boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (mCoverage.unsupported(code)) {
            return false;
        }
        return super.onTransact(code, data, reply, flags);
    }

    @Override
    public ParceledListSlice queryUsageStats(int bucketType, long beginTime, long endTime,
            String callingPackage, int userId) {
        return ParceledListSlice.emptyList();
    }

    @Override
    public ParceledListSlice queryEventStats(int bucketType, long beginTime, long endTime,
            String callingPackage) {
        return ParceledListSlice.emptyList();
    }

    @Override
    public ParceledListSlice queryConfigurationStats(int bucketType, long beginTime,
            long endTime, String callingPackage) {
        return ParceledListSlice.emptyList();
    }

    @Override
    public UsageEvents queryEvents(long beginTime, long endTime, String callingPackage) {
        return new UsageEvents(List.of(), new String[0]);
    }

    @Override
    public UsageEvents queryEventsForPackage(long beginTime, long endTime,
            String callingPackage) {
        return new UsageEvents(List.of(), new String[0]);
    }

    @Override
    public UsageEvents queryEventsWithFilter(UsageEventsQuery query, String callingPackage) {
        return new UsageEvents(List.of(), new String[0]);
    }

    @Override
    public boolean isAppInactive(String packageName, int userId, String callingPackage) {
        return false;
    }

    @Override
    public int getAppStandbyBucket(String packageName, String callingPackage, int userId) {
        return UsageStatsManager.STANDBY_BUCKET_ACTIVE;
    }

    @Override
    public boolean isAppStandbyEnabled() {
        return false;
    }

    @Override
    public void reportChooserSelection(String packageName, int userId, String contentType,
            String[] annotations, String action) {
    }
}
