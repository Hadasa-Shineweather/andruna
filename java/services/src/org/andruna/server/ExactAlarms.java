package org.andruna.server;

/**
 * Who may set exact alarms, by Android's rules (AlarmManagerService and
 * the compat changes of AlarmManager), without Android types so the host
 * tests run them (ADR 0105):
 *
 * <ul>
 *   <li>Apps targeting Android 11 (API 30) or lower: always
 *       (REQUIRE_EXACT_ALARM_PERMISSION applies above R).</li>
 *   <li>USE_EXACT_ALARM, for apps targeting API 33 or higher
 *       (ENABLE_USE_EXACT_ALARM), when held.</li>
 *   <li>SCHEDULE_EXACT_ALARM: requested in the manifest is required. For
 *       apps targeting API 34 or higher it is denied by default
 *       (SCHEDULE_EXACT_ALARM_DENIED_BY_DEFAULT) and counts only when
 *       granted; below that the app op's default allows it.</li>
 *   <li>The system (uids below the first application uid): always.</li>
 * </ul>
 *
 * <p>Andruna has no separate "Alarms and reminders" setting: what the
 * user granted at install (sysd's granted permissions) is the grant.
 */
final class ExactAlarms {
    static final int R = 30;
    static final int TIRAMISU = 33;
    static final int UPSIDE_DOWN_CAKE = 34;

    private ExactAlarms() {}

    /**
     * Whether an app may set exact alarms with a PendingIntent
     * (canScheduleExactAlarms).
     *
     * @param system the caller is a core system uid
     * @param targetSdk the app's target SDK
     * @param requestsSchedule SCHEDULE_EXACT_ALARM is in its manifest
     * @param scheduleGranted SCHEDULE_EXACT_ALARM is granted
     * @param useExactGranted USE_EXACT_ALARM is requested and granted
     */
    static boolean allowed(boolean system, int targetSdk, boolean requestsSchedule,
            boolean scheduleGranted, boolean useExactGranted) {
        if (system || targetSdk <= R) {
            return true;
        }
        if (useExactGranted && targetSdk >= TIRAMISU) {
            return true;
        }
        if (!requestsSchedule) {
            return false;
        }
        return targetSdk >= UPSIDE_DOWN_CAKE ? scheduleGranted : true;
    }

    /**
     * Whether {@code set} needs the exact alarm permission: an exact alarm
     * (window 0) with a PendingIntent, for an app the change applies to
     * (targeting above API 30). Listener alarms are exempt, as on Android;
     * an alarm clock is always exact and needs it like any other.
     */
    static boolean needsPermission(int targetSdk, boolean exact, boolean listener) {
        return targetSdk > R && exact && !listener;
    }
}
