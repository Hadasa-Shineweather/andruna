package org.andruna.server;

import android.app.PendingIntent;
import android.content.ComponentName;
import android.content.Intent;
import android.content.pm.ParceledListSlice;
import android.media.AudioAttributes;
import android.media.MediaMetadata;
import android.media.Rating;
import android.media.session.IActiveSessionsListener;
import android.media.session.ISession;
import android.media.session.ISessionCallback;
import android.media.session.ISessionController;
import android.media.session.ISessionControllerCallback;
import android.media.session.ISessionManager;
import android.media.session.MediaController;
import android.media.session.MediaSession;
import android.media.session.ParcelableListBinder;
import android.media.session.PlaybackState;
import android.net.Uri;
import android.os.Binder;
import android.os.Bundle;
import android.os.IBinder;
import android.os.Parcel;
import android.os.RemoteException;
import android.os.ResultReceiver;
import android.util.Slog;
import android.view.KeyEvent;

import org.andruna.server.gen.UnsupportedISession;
import org.andruna.server.gen.UnsupportedISessionController;
import org.andruna.server.gen.UnsupportedISessionManager;

import java.util.ArrayList;
import java.util.List;

/**
 * {@code media_session}: media sessions within each app (ADR 0128).
 *
 * <p>An app creates its sessions here, as MediaSession and the support
 * libraries' sessions (MediaSessionCompat, Media3) do, and gets a session
 * and a controller that work as Android's do for the app itself: what the
 * session sets (metadata, playback state, queue, extras, events) reaches
 * the controllers registered on it, and the controller's transport calls
 * (play, pause, seek, custom actions, commands, media buttons) reach the
 * session's callback. Nothing outside the app sees the sessions:
 * {@code getSessions} and the active-session listeners answer the
 * caller's own sessions only and a session's controller answers only its
 * own app.
 *
 * <p>Windows' media transport controls show each app's playing session
 * (ADR 0133, {@link MediaControls}): the session that last reported itself
 * active with a playback state. Windows' buttons and media keys come back
 * as media button events to that session's callback (a key down and up,
 * from the system), as Android's media key dispatch delivers them.
 *
 * <p>Implemented: createSession, getSessions, addSessionsListener,
 * removeSessionsListener, isGlobalPriorityActive, and ISession and
 * ISessionController (below). Other methods: Android's unsupported path.
 */
public final class MediaSessionService extends UnsupportedISessionManager {
    public static final String NAME = "media_session";
    private static final String TAG = "AndrunaMediaSession";

    private final Control mControl;
    private final Coverage mCoverage;
    private final List<Session> mSessions = new ArrayList<>();
    private final MediaControls mMedia = new MediaControls();
    /** The session each package shows in Windows' media controls. */
    private final java.util.Map<String, Session> mShown = new java.util.HashMap<>();

    public MediaSessionService(Control control) {
        mControl = control;
        mCoverage = new Coverage(NAME, getClass(), ISessionManager.Stub.class);
        Control.setMediaButtonHandler(this::mediaButton);
    }

    /**
     * Shows {@code s} in Windows' media controls when it is active with a
     * playback state, or takes it away when it was shown and is not.
     */
    private void publish(Session s) {
        PlaybackState state;
        MediaMetadata metadata;
        boolean show;
        synchronized (s) {
            state = s.mState;
            metadata = s.mMetadata;
            show = s.mActive && !s.mDestroyed && state != null
                    && state.getState() != PlaybackState.STATE_NONE;
        }
        synchronized (mShown) {
            if (show) {
                mShown.put(s.mPackage, s);
            } else if (mShown.get(s.mPackage) == s) {
                mShown.remove(s.mPackage);
            } else {
                return;
            }
        }
        if (!show) {
            mMedia.end(s.mPackage);
            return;
        }
        try {
            mMedia.show(s.mPackage, state, metadata);
        } catch (RuntimeException | LinkageError e) {
            // Metadata this process cannot read (a bitmap without the
            // graphics natives): the state alone.
            Slog.w(TAG, "metadata of " + s.mPackage + " not shown: " + e);
            mMedia.show(s.mPackage, state, null);
        }
    }

    /**
     * A Windows media button for {@code pkg}'s shown session: the key down
     * and up reach its callback as a media button intent from the system.
     */
    private void mediaButton(String pkg, int keyCode) {
        Session s;
        synchronized (mShown) {
            s = mShown.get(pkg);
        }
        if (s == null) {
            Slog.i(TAG, "media button " + keyCode + " for " + pkg + ": no session shown");
            return;
        }
        long now = android.os.SystemClock.uptimeMillis();
        for (int action : new int[] {KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP}) {
            KeyEvent e = new KeyEvent(now, now, action, keyCode, 0);
            Intent i = new Intent(Intent.ACTION_MEDIA_BUTTON).putExtra(Intent.EXTRA_KEY_EVENT, e);
            try {
                s.mCallback.onMediaButton("android", android.os.Process.myPid(),
                        android.os.Process.SYSTEM_UID, i, 0, null);
            } catch (RemoteException ex) {
                Slog.w(TAG, "the session of " + pkg + " is gone: " + ex);
                return;
            }
        }
    }

    public Coverage coverage() {
        return mCoverage;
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
    public ISession createSession(String packageName, String overridePackageName,
            ISessionCallback cb, String tag, Bundle sessionInfo, int userId) {
        int uid = Binder.getCallingUid();
        Callers.checkPackage(mControl, uid, packageName);
        if (cb == null || tag == null) {
            throw new IllegalArgumentException("a session needs a callback and a tag");
        }
        Session s = new Session(uid, packageName, tag, cb, sessionInfo);
        try {
            cb.asBinder().linkToDeath(s::destroySession, 0);
        } catch (RemoteException e) {
            throw new IllegalStateException("the app is gone", e);
        }
        synchronized (mSessions) {
            mSessions.add(s);
        }
        return s;
    }

    @Override
    public List<MediaSession.Token> getSessions(ComponentName compName, int userId,
            String callingPackage) {
        int uid = Binder.getCallingUid();
        List<MediaSession.Token> out = new ArrayList<>();
        synchronized (mSessions) {
            for (Session s : mSessions) {
                if (s.mUid == uid && s.isActive()) {
                    out.add(new MediaSession.Token(uid, s.mController));
                }
            }
        }
        return out;
    }

    @Override
    public void addSessionsListener(IActiveSessionsListener listener, ComponentName compName,
            int userId, String callingPackage) {
        // Accepted; the caller's own sessions do not change other apps',
        // and nothing else is listed.
    }

    @Override
    public void removeSessionsListener(IActiveSessionsListener listener) {
    }

    @Override
    public boolean isGlobalPriorityActive() {
        return false;
    }

    private void removed(Session s) {
        synchronized (mSessions) {
            mSessions.remove(s);
        }
    }

    /** Only the session's own app uses it. */
    private static void checkOwner(int uid) {
        if (Binder.getCallingUid() != uid) {
            throw new SecurityException("a media session is used by its own app only here");
        }
    }

    /** One app's session. */
    final class Session extends UnsupportedISession {
        final int mUid;
        final String mPackage;
        final String mTag;
        final ISessionCallback mCallback;
        final Bundle mInfo;
        final Controller mController = new Controller(this);
        private final List<ISessionControllerCallback> mControllers = new ArrayList<>();
        private long mFlags;
        private boolean mActive;
        private boolean mDestroyed;
        private MediaMetadata mMetadata;
        private PlaybackState mState;
        private List<MediaSession.QueueItem> mQueue;
        private CharSequence mQueueTitle;
        private Bundle mExtras;
        private int mRatingType;
        private PendingIntent mLaunch;
        private AudioAttributes mAudio = new AudioAttributes.Builder().build();
        private int mVolumeControl = 0;
        private int mMaxVolume = 0;
        private int mVolume = 0;
        private boolean mRemote;
        private String mVolumeControlId;

        Session(int uid, String pkg, String tag, ISessionCallback cb, Bundle info) {
            mUid = uid;
            mPackage = pkg;
            mTag = tag;
            mCallback = cb;
            mInfo = info;
        }

        synchronized boolean isActive() {
            return mActive && !mDestroyed;
        }

        private List<ISessionControllerCallback> controllers() {
            synchronized (this) {
                return new ArrayList<>(mControllers);
            }
        }

        private interface Notify {
            void to(ISessionControllerCallback c) throws RemoteException;
        }

        private void notifyControllers(Notify n) {
            for (ISessionControllerCallback c : controllers()) {
                try {
                    n.to(c);
                } catch (RemoteException e) {
                    synchronized (this) {
                        mControllers.remove(c);
                    }
                }
            }
        }

        @Override
        public void sendEvent(String event, Bundle data) {
            checkOwner(mUid);
            notifyControllers(c -> c.onEvent(event, data));
        }

        @Override
        public ISessionController getController() {
            checkOwner(mUid);
            return mController;
        }

        @Override
        public void setFlags(int flags) {
            checkOwner(mUid);
            synchronized (this) {
                mFlags = flags;
            }
        }

        @Override
        public void setActive(boolean active) {
            checkOwner(mUid);
            synchronized (this) {
                mActive = active;
            }
            publish(this);
        }

        @Override
        public void setMediaButtonReceiver(PendingIntent pi) {
            checkOwner(mUid);
            // Media buttons go to the shown session's callback; a receiver
            // for a session that is not running is not used.
        }

        @Override
        public void setMediaButtonBroadcastReceiver(ComponentName receiver) {
            checkOwner(mUid);
        }

        @Override
        public void setLaunchPendingIntent(PendingIntent pi) {
            checkOwner(mUid);
            synchronized (this) {
                mLaunch = pi;
            }
        }

        @Override
        public void destroySession() {
            synchronized (this) {
                if (mDestroyed) {
                    return;
                }
                mDestroyed = true;
            }
            notifyControllers(ISessionControllerCallback::onSessionDestroyed);
            synchronized (this) {
                mControllers.clear();
            }
            removed(this);
            publish(this);
        }

        @Override
        public void setMetadata(MediaMetadata metadata, long duration, String description) {
            checkOwner(mUid);
            synchronized (this) {
                mMetadata = metadata;
            }
            notifyControllers(c -> c.onMetadataChanged(metadata));
            publish(this);
        }

        @Override
        public void setPlaybackState(PlaybackState state) {
            checkOwner(mUid);
            synchronized (this) {
                mState = state;
            }
            notifyControllers(c -> c.onPlaybackStateChanged(state));
            publish(this);
        }

        @Override
        public void resetQueue() {
            checkOwner(mUid);
            synchronized (this) {
                mQueue = null;
            }
            notifyControllers(c -> c.onQueueChanged(null));
        }

        @Override
        public IBinder getBinderForSetQueue() {
            checkOwner(mUid);
            return new ParcelableListBinder<MediaSession.QueueItem>(
                    MediaSession.QueueItem.class, list -> {
                        synchronized (this) {
                            mQueue = new ArrayList<>(list);
                        }
                        notifyControllers(c -> c.onQueueChanged(new ParceledListSlice<>(list)));
                    });
        }

        @Override
        public void setQueueTitle(CharSequence title) {
            checkOwner(mUid);
            synchronized (this) {
                mQueueTitle = title;
            }
            notifyControllers(c -> c.onQueueTitleChanged(title));
        }

        @Override
        public void setExtras(Bundle extras) {
            checkOwner(mUid);
            synchronized (this) {
                mExtras = extras;
            }
            notifyControllers(c -> c.onExtrasChanged(extras));
        }

        @Override
        public void setRatingType(int type) {
            checkOwner(mUid);
            synchronized (this) {
                mRatingType = type;
            }
        }

        @Override
        public void setPlaybackToLocal(AudioAttributes attributes) {
            checkOwner(mUid);
            synchronized (this) {
                mRemote = false;
                if (attributes != null) {
                    mAudio = attributes;
                }
            }
            notifyControllers(c -> c.onVolumeInfoChanged(playbackInfo()));
        }

        @Override
        public void setPlaybackToRemote(int control, int max, String controlId) {
            checkOwner(mUid);
            synchronized (this) {
                mRemote = true;
                mVolumeControl = control;
                mMaxVolume = max;
                mVolumeControlId = controlId;
            }
            notifyControllers(c -> c.onVolumeInfoChanged(playbackInfo()));
        }

        @Override
        public void setCurrentVolume(int volume) {
            checkOwner(mUid);
            synchronized (this) {
                mVolume = volume;
            }
            notifyControllers(c -> c.onVolumeInfoChanged(playbackInfo()));
        }

        synchronized MediaController.PlaybackInfo playbackInfo() {
            return mRemote
                    ? new MediaController.PlaybackInfo(
                            MediaController.PlaybackInfo.PLAYBACK_TYPE_REMOTE, mVolumeControl,
                            mMaxVolume, mVolume, mAudio, mVolumeControlId)
                    : new MediaController.PlaybackInfo(
                            MediaController.PlaybackInfo.PLAYBACK_TYPE_LOCAL,
                            android.media.VolumeProvider.VOLUME_CONTROL_ABSOLUTE, 100, 100,
                            mAudio, null);
        }
    }

    /** The controller of a session, for its own app. */
    final class Controller extends UnsupportedISessionController {
        private final Session mS;

        Controller(Session s) {
            mS = s;
        }

        /** The caller, checked; then the session's callback gets the call. */
        private int[] caller() {
            checkOwner(mS.mUid);
            return new int[] {Binder.getCallingPid(), Binder.getCallingUid()};
        }

        private interface Call {
            void on(ISessionCallback cb, int pid, int uid) throws RemoteException;
        }

        private void toSession(Call c) {
            int[] who = caller();
            try {
                c.on(mS.mCallback, who[0], who[1]);
            } catch (RemoteException e) {
                Slog.w(TAG, "the session of " + mS.mPackage + " is gone: " + e);
            }
        }

        @Override
        public void sendCommand(String pkg, String command, Bundle args, ResultReceiver cb) {
            toSession((s, pid, uid) -> s.onCommand(pkg, pid, uid, command, args, cb));
        }

        @Override
        public boolean sendMediaButton(String pkg, KeyEvent event) {
            Intent i = new Intent(Intent.ACTION_MEDIA_BUTTON).putExtra(Intent.EXTRA_KEY_EVENT, event);
            toSession((s, pid, uid) -> s.onMediaButtonFromController(pkg, pid, uid, i));
            return true;
        }

        @Override
        public void registerCallback(String pkg, ISessionControllerCallback cb) {
            checkOwner(mS.mUid);
            synchronized (mS) {
                if (!mS.mControllers.contains(cb)) {
                    mS.mControllers.add(cb);
                }
            }
        }

        @Override
        public void unregisterCallback(ISessionControllerCallback cb) {
            checkOwner(mS.mUid);
            synchronized (mS) {
                mS.mControllers.removeIf(c -> c.asBinder() == cb.asBinder());
            }
        }

        @Override
        public String getPackageName() {
            return mS.mPackage;
        }

        @Override
        public String getTag() {
            return mS.mTag;
        }

        @Override
        public Bundle getSessionInfo() {
            return mS.mInfo;
        }

        @Override
        public PendingIntent getLaunchPendingIntent() {
            checkOwner(mS.mUid);
            synchronized (mS) {
                return mS.mLaunch;
            }
        }

        @Override
        public long getFlags() {
            synchronized (mS) {
                return mS.mFlags;
            }
        }

        @Override
        public MediaController.PlaybackInfo getVolumeAttributes() {
            return mS.playbackInfo();
        }

        @Override
        public void adjustVolume(String pkg, String opPkg, int direction, int flags) {
            toSession((s, pid, uid) -> s.onAdjustVolume(pkg, pid, uid, direction));
        }

        @Override
        public void setVolumeTo(String pkg, String opPkg, int value, int flags) {
            toSession((s, pid, uid) -> s.onSetVolumeTo(pkg, pid, uid, value));
        }

        @Override
        public void prepare(String pkg) {
            toSession((s, pid, uid) -> s.onPrepare(pkg, pid, uid));
        }

        @Override
        public void prepareFromMediaId(String pkg, String mediaId, Bundle extras) {
            toSession((s, pid, uid) -> s.onPrepareFromMediaId(pkg, pid, uid, mediaId, extras));
        }

        @Override
        public void prepareFromSearch(String pkg, String query, Bundle extras) {
            toSession((s, pid, uid) -> s.onPrepareFromSearch(pkg, pid, uid, query, extras));
        }

        @Override
        public void prepareFromUri(String pkg, Uri uri, Bundle extras) {
            toSession((s, pid, uid) -> s.onPrepareFromUri(pkg, pid, uid, uri, extras));
        }

        @Override
        public void play(String pkg) {
            toSession((s, pid, uid) -> s.onPlay(pkg, pid, uid));
        }

        @Override
        public void playFromMediaId(String pkg, String mediaId, Bundle extras) {
            toSession((s, pid, uid) -> s.onPlayFromMediaId(pkg, pid, uid, mediaId, extras));
        }

        @Override
        public void playFromSearch(String pkg, String query, Bundle extras) {
            toSession((s, pid, uid) -> s.onPlayFromSearch(pkg, pid, uid, query, extras));
        }

        @Override
        public void playFromUri(String pkg, Uri uri, Bundle extras) {
            toSession((s, pid, uid) -> s.onPlayFromUri(pkg, pid, uid, uri, extras));
        }

        @Override
        public void skipToQueueItem(String pkg, long id) {
            toSession((s, pid, uid) -> s.onSkipToTrack(pkg, pid, uid, id));
        }

        @Override
        public void pause(String pkg) {
            toSession((s, pid, uid) -> s.onPause(pkg, pid, uid));
        }

        @Override
        public void stop(String pkg) {
            toSession((s, pid, uid) -> s.onStop(pkg, pid, uid));
        }

        @Override
        public void next(String pkg) {
            toSession((s, pid, uid) -> s.onNext(pkg, pid, uid));
        }

        @Override
        public void previous(String pkg) {
            toSession((s, pid, uid) -> s.onPrevious(pkg, pid, uid));
        }

        @Override
        public void fastForward(String pkg) {
            toSession((s, pid, uid) -> s.onFastForward(pkg, pid, uid));
        }

        @Override
        public void rewind(String pkg) {
            toSession((s, pid, uid) -> s.onRewind(pkg, pid, uid));
        }

        @Override
        public void seekTo(String pkg, long pos) {
            toSession((s, pid, uid) -> s.onSeekTo(pkg, pid, uid, pos));
        }

        @Override
        public void rate(String pkg, Rating rating) {
            toSession((s, pid, uid) -> s.onRate(pkg, pid, uid, rating));
        }

        @Override
        public void setPlaybackSpeed(String pkg, float speed) {
            toSession((s, pid, uid) -> s.onSetPlaybackSpeed(pkg, pid, uid, speed));
        }

        @Override
        public void sendCustomAction(String pkg, String action, Bundle args) {
            toSession((s, pid, uid) -> s.onCustomAction(pkg, pid, uid, action, args));
        }

        @Override
        public MediaMetadata getMetadata() {
            synchronized (mS) {
                return mS.mMetadata;
            }
        }

        @Override
        public PlaybackState getPlaybackState() {
            synchronized (mS) {
                return mS.mState;
            }
        }

        @Override
        public ParceledListSlice getQueue() {
            synchronized (mS) {
                return mS.mQueue != null ? new ParceledListSlice<>(mS.mQueue) : null;
            }
        }

        @Override
        public CharSequence getQueueTitle() {
            synchronized (mS) {
                return mS.mQueueTitle;
            }
        }

        @Override
        public Bundle getExtras() {
            synchronized (mS) {
                return mS.mExtras;
            }
        }

        @Override
        public int getRatingType() {
            synchronized (mS) {
                return mS.mRatingType;
            }
        }
    }
}
