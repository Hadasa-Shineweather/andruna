package org.andruna.server;

/**
 * The job scheduler's device constraints from what sysd reports, as
 * Android's controllers decide them (BatteryController,
 * StorageController). Plain Java, so the host tests run it.
 */
public final class JobConstraints {
    /** Android's low battery level (config_lowBatteryWarningLevel). */
    public static final int LOW_BATTERY_PERCENT = 15;
    /** StorageManager's low storage share of the volume. */
    public static final int LOW_STORAGE_PERCENT = 5;
    /** StorageManager's cap of the low storage threshold. */
    public static final long LOW_STORAGE_MAX_BYTES = 500L * 1024 * 1024;

    private JobConstraints() {}

    /** Charging: on AC power (a PC without a battery is always on it). */
    public static boolean charging(boolean known, boolean ac) {
        return known && ac;
    }

    /**
     * Battery not low: charging, no battery, or above
     * {@link #LOW_BATTERY_PERCENT}; unknown power state counts as low.
     */
    public static boolean batteryNotLow(boolean known, boolean ac, int batteryPercent) {
        if (!known) {
            return false;
        }
        return ac || batteryPercent < 0 || batteryPercent > LOW_BATTERY_PERCENT;
    }

    /** StorageManager.getStorageLowBytes for a volume of {@code totalBytes}. */
    public static long lowStorageBytes(long totalBytes) {
        return Math.min(totalBytes * LOW_STORAGE_PERCENT / 100, LOW_STORAGE_MAX_BYTES);
    }

    /**
     * Storage not low: more usable than {@link #lowStorageBytes}; a volume
     * whose size is not known ({@code totalBytes <= 0}) counts as low.
     */
    public static boolean storageNotLow(long usableBytes, long totalBytes) {
        return totalBytes > 0 && usableBytes > lowStorageBytes(totalBytes);
    }
}
