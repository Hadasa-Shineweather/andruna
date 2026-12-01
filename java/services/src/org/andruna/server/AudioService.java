package org.andruna.server;

import android.media.AudioAttributes;
import android.media.AudioDeviceAttributes;
import android.media.AudioManager;
import android.media.AudioPlaybackConfiguration;
import android.media.AudioRecordingConfiguration;
import android.media.AudioRoutesInfo;
import android.media.AudioSystem;
import android.media.IAudioFocusDispatcher;
import android.media.IAudioRoutesObserver;
import android.media.IAudioServerStateDispatcher;
import android.media.IAudioService;
import android.media.IPlaybackConfigDispatcher;
import android.media.IRecordingConfigDispatcher;
import android.media.IRingtonePlayer;
import android.media.PlayerBase;
import android.media.audiopolicy.IAudioPolicyCallback;
import android.os.IBinder;
import android.os.Parcel;
import android.os.RemoteException;

import org.andruna.server.gen.UnsupportedIAudioService;

import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * {@code audio}: the audio service of a device that has no audio output yet
 * (no audio HAL; WASAPI output comes in phase 6, docs/plan/quality-debt.md,
 * ADR 0106). It answers what AudioManager asks on the common paths as such
 * a device does, and never reports a sound as playing:
 *
 * <ul>
 *   <li>volumes: each stream keeps an index between AOSP's default minimum
 *       and maximum (AudioService's MIN/MAX_STREAM_VOLUME), starting at
 *       AudioSystem.DEFAULT_STREAM_VOLUME; setStreamVolume, adjustStreamVolume
 *       and the adjust calls change that setting (it is applied to nothing:
 *       there is no output); nothing is muted, the volume is not fixed
 *   <li>modes: ringer mode normal, audio mode normal, no speakerphone, SCO or
 *       A2DP, the microphone not muted, nothing active (music, playback or
 *       recording configurations), the audio server not running
 *   <li>devices: none (no device for any attributes, no communication device,
 *       no routes)
 *   <li>audio focus is never granted (AUDIOFOCUS_REQUEST_FAILED: there is
 *       no output to share); abandoning succeeds; no one holds focus
 *   <li>players and recorders (PlayerBase, AudioRecord) are given ids and
 *       their events are accepted; no listener is told of them, since none
 *       of them can play
 *   <li>sound effects are not loaded; a request to play one is dropped
 * </ul>
 *
 * <p>Other methods: Android's unsupported path.
 */
public final class AudioService extends UnsupportedIAudioService {
    public static final String NAME = "audio";

    /** AudioService.MAX_STREAM_VOLUME of the pinned tag, by stream type. */
    static final int[] MAX_STREAM_VOLUME = {5, 7, 7, 15, 7, 7, 15, 7, 15, 15, 15, 15};
    /** AudioService.MIN_STREAM_VOLUME of the pinned tag, by stream type. */
    static final int[] MIN_STREAM_VOLUME = {1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0};

    private final Coverage mCoverage;
    private final int[] mVolume = new int[MAX_STREAM_VOLUME.length];
    private final AtomicInteger mNextPiid = new AtomicInteger(1);
    private final AtomicInteger mNextRiid = new AtomicInteger(1);

    public AudioService() {
        super(Permissions.Enforcer.INSTANCE);
        mCoverage = new Coverage(NAME, getClass(), IAudioService.Stub.class);
        for (int i = 0; i < mVolume.length; i++) {
            mVolume[i] = Math.max(MIN_STREAM_VOLUME[i],
                    Math.min(MAX_STREAM_VOLUME[i], AudioSystem.DEFAULT_STREAM_VOLUME[i]));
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

    private static int stream(int streamType) {
        if (streamType < 0 || streamType >= MAX_STREAM_VOLUME.length) {
            throw new IllegalArgumentException("Bad stream type " + streamType);
        }
        return streamType;
    }

    // ---- players and recorders

    @Override
    public int trackPlayer(PlayerBase.PlayerIdCard pic) {
        return mNextPiid.getAndIncrement();
    }

    @Override
    public void playerAttributes(int piid, AudioAttributes attr) {}

    @Override
    public void playerEvent(int piid, int event, int[] eventId) {}

    @Override
    public void releasePlayer(int piid) {}

    @Override
    public void playerSessionId(int piid, int sessionId) {}

    @Override
    public int trackRecorder(IBinder recorder) {
        return mNextRiid.getAndIncrement();
    }

    @Override
    public void recorderEvent(int riid, int event) {}

    @Override
    public void releaseRecorder(int riid) {}

    @Override
    public void registerPlaybackCallback(IPlaybackConfigDispatcher pcdb) {
        // Nothing ever plays: no configuration change will be sent.
    }

    @Override
    public void unregisterPlaybackCallback(IPlaybackConfigDispatcher pcdb) {}

    @Override
    public List<AudioPlaybackConfiguration> getActivePlaybackConfigurations() {
        return new ArrayList<>();
    }

    @Override
    public void registerRecordingCallback(IRecordingConfigDispatcher rcdb) {}

    @Override
    public void unregisterRecordingCallback(IRecordingConfigDispatcher rcdb) {}

    @Override
    public List<AudioRecordingConfiguration> getActiveRecordingConfigurations() {
        return new ArrayList<>();
    }

    // ---- volumes

    @Override
    public int getStreamVolume(int streamType) {
        synchronized (mVolume) {
            return mVolume[stream(streamType)];
        }
    }

    @Override
    public int getStreamMinVolume(int streamType) {
        return MIN_STREAM_VOLUME[stream(streamType)];
    }

    @Override
    public int getStreamMaxVolume(int streamType) {
        return MAX_STREAM_VOLUME[stream(streamType)];
    }

    @Override
    public void setStreamVolume(int streamType, int index, int flags, String callingPackage) {
        int s = stream(streamType);
        synchronized (mVolume) {
            mVolume[s] = Math.max(MIN_STREAM_VOLUME[s], Math.min(MAX_STREAM_VOLUME[s], index));
        }
    }

    @Override
    public void adjustStreamVolume(int streamType, int direction, int flags,
            String callingPackage) {
        adjust(stream(streamType), direction);
    }

    @Override
    public void adjustVolume(int direction, int flags) {
        adjust(AudioSystem.STREAM_MUSIC, direction);
    }

    @Override
    public void adjustSuggestedStreamVolume(int direction, int suggestedStreamType, int flags) {
        int s = suggestedStreamType == AudioManager.USE_DEFAULT_STREAM_TYPE
                ? AudioSystem.STREAM_MUSIC : suggestedStreamType;
        if (s >= 0 && s < MAX_STREAM_VOLUME.length) {
            adjust(s, direction);
        }
    }

    private void adjust(int s, int direction) {
        int step;
        switch (direction) {
            case AudioManager.ADJUST_RAISE:
                step = 1;
                break;
            case AudioManager.ADJUST_LOWER:
                step = -1;
                break;
            default:
                return;  // same, mute, unmute, toggle: nothing is muted here
        }
        synchronized (mVolume) {
            mVolume[s] = Math.max(MIN_STREAM_VOLUME[s],
                    Math.min(MAX_STREAM_VOLUME[s], mVolume[s] + step));
        }
    }

    @Override
    public boolean isStreamMute(int streamType) {
        return false;
    }

    @Override
    public boolean isMasterMute() {
        return false;
    }

    @Override
    public boolean isStreamAffectedByRingerMode(int streamType) {
        return streamType == AudioSystem.STREAM_RING
                || streamType == AudioSystem.STREAM_NOTIFICATION
                || streamType == AudioSystem.STREAM_SYSTEM;
    }

    @Override
    public boolean isStreamAffectedByMute(int streamType) {
        return streamType >= 0 && streamType < MAX_STREAM_VOLUME.length;
    }

    @Override
    public boolean isStreamMutableByUi(int streamType) {
        return streamType >= 0 && streamType < MAX_STREAM_VOLUME.length
                && MIN_STREAM_VOLUME[streamType] == 0;
    }

    @Override
    public boolean isVolumeFixed() {
        return false;
    }

    @Override
    public int getUiSoundsStreamType() {
        return AudioSystem.STREAM_SYSTEM;
    }

    // ---- modes

    @Override
    public int getRingerModeExternal() {
        return AudioManager.RINGER_MODE_NORMAL;
    }

    @Override
    public int getRingerModeInternal() {
        return AudioManager.RINGER_MODE_NORMAL;
    }

    @Override
    public boolean isValidRingerMode(int ringerMode) {
        return ringerMode >= AudioManager.RINGER_MODE_SILENT
                && ringerMode <= AudioManager.RINGER_MODE_NORMAL;
    }

    @Override
    public int getMode() {
        return AudioManager.MODE_NORMAL;
    }

    @Override
    public boolean isSpeakerphoneOn() {
        return false;
    }

    @Override
    public boolean isBluetoothScoOn() {
        return false;
    }

    @Override
    public boolean isBluetoothA2dpOn() {
        return false;
    }

    @Override
    public boolean isMicrophoneMuted() {
        return false;
    }

    @Override
    public boolean isMusicActive(boolean remotely) {
        return false;
    }

    @Override
    public boolean isCameraSoundForced() {
        return false;
    }

    @Override
    public boolean isAudioServerRunning() {
        return false;
    }

    @Override
    public void registerAudioServerStateDispatcher(IAudioServerStateDispatcher asd) {
        // The audio server never starts here: no state change will be sent.
    }

    @Override
    public void unregisterAudioServerStateDispatcher(IAudioServerStateDispatcher asd) {}

    // ---- devices

    @Override
    public AudioDeviceAttributes getCommunicationDevice() {
        return null;
    }

    @Override
    public AudioRoutesInfo startWatchingRoutes(IAudioRoutesObserver observer) {
        // No route: no headphones, no dock, no HDMI, no Bluetooth.
        return new AudioRoutesInfo();
    }

    @Override
    public IRingtonePlayer getRingtonePlayer() {
        return null;
    }

    // ---- focus

    @Override
    public int requestAudioFocus(AudioAttributes aa, int focusReqType, IBinder cb,
            IAudioFocusDispatcher fd, String clientId, String callingPackageName,
            String attributionTag, int flags, IAudioPolicyCallback pcb, int sdk,
            IBinder focusEnvToken) {
        // No audio output to share: focus is not granted.
        return AudioManager.AUDIOFOCUS_REQUEST_FAILED;
    }

    @Override
    public int abandonAudioFocus(IAudioFocusDispatcher fd, String clientId, AudioAttributes aa,
            String callingPackageName, IBinder focusEnvToken) {
        return AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
    }

    @Override
    public void unregisterAudioFocusClient(String clientId) {}

    @Override
    public int getCurrentAudioFocus(IBinder focusEnvToken) {
        return AudioManager.AUDIOFOCUS_NONE;
    }

    // ---- sound effects

    @Override
    public boolean loadSoundEffects() {
        return false;  // no output to play them on
    }

    @Override
    public void unloadSoundEffects() {}

    @Override
    public void playSoundEffect(int effectType, int userId) {
        // Not loaded: dropped, as AudioService drops an effect it could not
        // load.
    }

    @Override
    public void playSoundEffectVolume(int effectType, float volume) {}

    @Override
    public boolean isHomeSoundEffectEnabled() {
        return false;
    }

    @Override
    public boolean areNavigationRepeatSoundEffectsEnabled() {
        return false;
    }
}
