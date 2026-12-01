package org.andruna.server;

import android.app.ActivityManager;
import android.app.PendingIntent;
import android.content.IIntentReceiver;
import android.content.IIntentSender;
import android.content.Intent;
import android.os.Binder;
import android.os.Bundle;
import android.os.IBinder;
import android.util.Slog;

import java.util.ArrayList;
import java.util.List;
import java.util.Objects;

/**
 * The activity manager's pending intents (ADR 0097): the
 * {@link IIntentSender} tokens behind {@link PendingIntent}, kept with the
 * intent, its creator and its type, so the notification service reads the
 * activity a notification's content intent starts. Equal requests (type,
 * package, request code, the intent as {@link Intent#filterEquals}) get the
 * same token, with Android's {@code FLAG_NO_CREATE}, {@code
 * FLAG_CANCEL_CURRENT}, {@code FLAG_UPDATE_CURRENT} and {@code
 * FLAG_ONE_SHOT} rules.
 *
 * <p>Sending one does what Andruna's activity manager can do: nothing yet
 * for activities, broadcasts and services (counted as missing functions);
 * the notification click opens the activity through sysd instead.
 */
public final class IntentSenders {
    private static final String TAG = "AndrunaIntentSenders";

    private final List<Sender> mSenders = new ArrayList<>();

    /** One pending intent. */
    public static final class Sender extends IIntentSender.Stub {
        public final int type;
        public final String packageName;
        public final int uid;
        public final int requestCode;
        public final int flags;
        private Intent[] mIntents;
        private boolean mCanceled;

        Sender(int type, String packageName, int uid, int requestCode, Intent[] intents,
                int flags) {
            this.type = type;
            this.packageName = packageName;
            this.uid = uid;
            this.requestCode = requestCode;
            this.flags = flags;
            mIntents = intents;
        }

        /** The last intent (the one the pending intent starts). */
        public synchronized Intent intent() {
            return mIntents.length > 0 ? new Intent(mIntents[mIntents.length - 1]) : null;
        }

        public synchronized boolean canceled() {
            return mCanceled;
        }

        synchronized void cancel() {
            mCanceled = true;
        }

        synchronized void updateExtras(Intent[] intents) {
            for (int i = 0; i < mIntents.length && i < intents.length; i++) {
                mIntents[i].replaceExtras(intents[i].getExtras());
            }
        }

        boolean sameKey(int t, String pkg, int code, Intent last) {
            Intent mine = intent();
            return type == t && packageName.equals(pkg) && requestCode == code && mine != null
                    && mine.filterEquals(last);
        }

        @Override
        public void send(int code, Intent intent, String resolvedType, IBinder whitelistToken,
                IIntentReceiver finishedReceiver, String requiredPermission, Bundle options) {
            // Nothing in Andruna's activity manager starts another app's
            // activity, delivers a broadcast or starts a service yet.
            Missing.count(Binder.getCallingUid(), "activity.IIntentSender.send");
            Slog.w(TAG, "pending intent of " + packageName + " (type " + type + ") sent: "
                    + "not delivered");
        }
    }

    /**
     * {@code getIntentSenderWithFeature}: the token for a request, or null
     * ({@code FLAG_NO_CREATE} with none, or no intent).
     */
    public synchronized Sender get(int type, String packageName, int uid, int requestCode,
            Intent[] intents, int flags) {
        if (intents == null || intents.length == 0 || packageName == null) {
            return null;
        }
        Intent[] copies = new Intent[intents.length];
        for (int i = 0; i < intents.length; i++) {
            copies[i] = new Intent(Objects.requireNonNull(intents[i]));
        }
        Intent last = copies[copies.length - 1];
        Sender existing = null;
        for (Sender s : mSenders) {
            if (!s.canceled() && s.sameKey(type, packageName, requestCode, last)) {
                existing = s;
                break;
            }
        }
        if ((flags & PendingIntent.FLAG_NO_CREATE) != 0) {
            return existing;
        }
        if (existing != null) {
            if ((flags & PendingIntent.FLAG_CANCEL_CURRENT) != 0) {
                existing.cancel();
                mSenders.remove(existing);
            } else {
                if ((flags & PendingIntent.FLAG_UPDATE_CURRENT) != 0) {
                    existing.updateExtras(copies);
                }
                return existing;
            }
        }
        Sender s = new Sender(type, packageName, uid, requestCode, copies, flags);
        mSenders.add(s);
        return s;
    }

    /** The sender behind a token of this process, or null. */
    public static Sender of(IIntentSender token) {
        return token instanceof Sender s ? s : null;
    }

    public synchronized void cancel(IIntentSender token, int callingUid) {
        Sender s = of(token);
        if (s == null) {
            return;
        }
        if (callingUid >= android.os.Process.FIRST_APPLICATION_UID && callingUid != s.uid) {
            throw new SecurityException("uid " + callingUid + " cannot cancel a pending intent of "
                    + s.packageName);
        }
        s.cancel();
        mSenders.remove(s);
    }

    /** {@code getInfoForIntentSender}. */
    public static ActivityManager.PendingIntentInfo info(IIntentSender token) {
        Sender s = of(token);
        if (s == null) {
            return new ActivityManager.PendingIntentInfo(null, -1, false,
                    ActivityManager.INTENT_SENDER_UNKNOWN);
        }
        return new ActivityManager.PendingIntentInfo(s.packageName, s.uid,
                (s.flags & PendingIntent.FLAG_IMMUTABLE) != 0, s.type);
    }
}
