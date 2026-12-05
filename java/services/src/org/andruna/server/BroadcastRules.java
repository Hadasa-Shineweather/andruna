package org.andruna.server;

import java.util.Collection;
import java.util.Set;

/**
 * The activity manager's rules for who gets and who may send a broadcast,
 * as Android's broadcast queue applies them (ADR 0104). Plain Java, so the
 * host tests run them.
 *
 * <ul>
 *   <li>An implicit broadcast (no package, no component) reaches the
 *       manifest receivers of an app whose process runs. For one whose
 *       process does not run (the broadcast would start it), only when the
 *       broadcast carries {@code FLAG_RECEIVER_INCLUDE_BACKGROUND}, the app
 *       targets API 25 or lower, or the action is one of Android's
 *       implicit broadcast exceptions ({@link #EXEMPT}); never when it
 *       carries {@code FLAG_RECEIVER_EXCLUDE_BACKGROUND}.</li>
 *   <li>An app may not send a protected broadcast (the framework
 *       manifest's {@code protected-broadcast} actions); the system may.</li>
 *   <li>Sticky broadcasts are sent by the system, or by an app that holds
 *       {@code BROADCAST_STICKY}.</li>
 * </ul>
 */
public final class BroadcastRules {
    /** {@code Intent.FLAG_RECEIVER_EXCLUDE_BACKGROUND}. */
    public static final int FLAG_RECEIVER_EXCLUDE_BACKGROUND = 0x00800000;
    /** {@code Intent.FLAG_RECEIVER_INCLUDE_BACKGROUND}. */
    public static final int FLAG_RECEIVER_INCLUDE_BACKGROUND = 0x01000000;
    /** {@code Build.VERSION_CODES.O}: implicit broadcasts are limited from it on. */
    public static final int TARGET_O = 26;
    /** {@code Process.FIRST_APPLICATION_UID}. */
    public static final int FIRST_APPLICATION_UID = 10000;

    /**
     * The implicit broadcasts Android still delivers to manifest receivers
     * of apps targeting API 26 or higher (its documented exceptions).
     */
    public static final Set<String> EXEMPT = Set.of(
            "android.intent.action.LOCKED_BOOT_COMPLETED",
            "android.intent.action.BOOT_COMPLETED",
            "android.intent.action.USER_INITIALIZE",
            "android.intent.action.USER_ADDED",
            "android.intent.action.USER_REMOVED",
            "android.intent.action.TIME_SET",
            "android.intent.action.TIMEZONE_CHANGED",
            "android.app.action.NEXT_ALARM_CLOCK_CHANGED",
            "android.intent.action.LOCALE_CHANGED",
            "android.hardware.usb.action.USB_ACCESSORY_ATTACHED",
            "android.hardware.usb.action.USB_ACCESSORY_DETACHED",
            "android.hardware.usb.action.USB_DEVICE_ATTACHED",
            "android.hardware.usb.action.USB_DEVICE_DETACHED",
            "android.bluetooth.headset.profile.action.CONNECTION_STATE_CHANGED",
            "android.bluetooth.a2dp.profile.action.CONNECTION_STATE_CHANGED",
            "android.bluetooth.device.action.ACL_CONNECTED",
            "android.bluetooth.device.action.ACL_DISCONNECTED",
            "android.telephony.action.CARRIER_CONFIG_CHANGED",
            "android.accounts.LOGIN_ACCOUNTS_CHANGED",
            "android.accounts.action.ACCOUNT_REMOVED",
            "android.intent.action.PACKAGE_DATA_CLEARED",
            "android.intent.action.PACKAGE_FULLY_REMOVED",
            "android.intent.action.NEW_OUTGOING_CALL",
            "android.app.action.DEVICE_OWNER_CHANGED",
            "android.intent.action.EVENT_REMINDER",
            "android.intent.action.MEDIA_MOUNTED",
            "android.intent.action.MEDIA_CHECKING",
            "android.intent.action.MEDIA_UNMOUNTED",
            "android.intent.action.MEDIA_EJECT",
            "android.intent.action.MEDIA_UNMOUNTABLE",
            "android.intent.action.MEDIA_REMOVED",
            "android.intent.action.MEDIA_BAD_REMOVAL",
            "android.provider.Telephony.SMS_RECEIVED",
            "android.provider.Telephony.WAP_PUSH_RECEIVED",
            "android.intent.action.PHONE_STATE");

    private BroadcastRules() {}

    /**
     * Whether an implicit broadcast of {@code action} with {@code flags}
     * reaches a manifest receiver of an app targeting {@code targetSdk},
     * whose process runs or not.
     */
    public static boolean implicitReachesManifest(String action, int flags, int targetSdk,
            boolean running) {
        if (running) {
            return true;
        }
        if ((flags & FLAG_RECEIVER_EXCLUDE_BACKGROUND) != 0) {
            return false;
        }
        if ((flags & FLAG_RECEIVER_INCLUDE_BACKGROUND) != 0) {
            return true;
        }
        return targetSdk < TARGET_O || (action != null && EXEMPT.contains(action));
    }

    /** Whether {@code senderUid} may send a broadcast of {@code action}. */
    public static boolean maySend(String action, int senderUid, Collection<String> protectedActions) {
        return senderUid < FIRST_APPLICATION_UID || action == null || protectedActions == null
                || !protectedActions.contains(action);
    }

    /** Whether {@code senderUid} may send a sticky broadcast. */
    public static boolean maySendSticky(int senderUid, boolean holdsBroadcastSticky) {
        return senderUid < FIRST_APPLICATION_UID || holdsBroadcastSticky;
    }
}
