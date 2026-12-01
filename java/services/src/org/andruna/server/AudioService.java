package org.andruna.server;

import android.media.AudioManager;
import android.media.AudioRoutesInfo;
import android.media.AudioSystem;
import android.media.IAudioService;
import android.os.Binder;
import android.os.Parcel;
import android.os.Parcelable;
import android.os.RemoteException;

import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.util.HashMap;
import java.util.Map;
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
 *   <li>devices: none (no communication device, no routes)
 *   <li>audio focus is never granted (AUDIOFOCUS_REQUEST_FAILED: there is
 *       no output to share); abandoning succeeds; no one holds focus
 *   <li>players and recorders (PlayerBase, AudioRecord) are given ids and
 *       their events are accepted; no listener is told of them, since none
 *       of them can play
 *   <li>sound effects are not loaded; a request to play one is dropped
 * </ul>
 *
 * <p>Other methods: Android's unsupported path ({@link Coverage}).
 *
 * <p>The service is a plain Binder that reads and writes the parcels of
 * IAudioService's generated proxy itself, instead of extending
 * {@code IAudioService.Stub}: framework.jar's IAudioService names
 * {@code android.bluetooth.BluetoothDevice}, which the boot class path does
 * not have, and ART refuses to link a class outside the boot class loader
 * that implements an interface whose methods name a type it cannot resolve.
 * Each public method below has the name of the transaction it answers.
 */
public final class AudioService extends Binder {
    public static final String NAME = "audio";
    static final String DESCRIPTOR = "android.media.IAudioService";

    /** AudioService.MAX_STREAM_VOLUME of the pinned tag, by stream type. */
    static final int[] MAX_STREAM_VOLUME = {5, 7, 7, 15, 7, 7, 15, 7, 15, 15, 15, 15};
    /** AudioService.MIN_STREAM_VOLUME of the pinned tag, by stream type. */
    static final int[] MIN_STREAM_VOLUME = {1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0};
    private static final int RETURN = Parcelable.PARCELABLE_WRITE_RETURN_VALUE;

    private final Coverage mCoverage;
    private final Map<Integer, String> mNames = new HashMap<>();
    private final int[] mVolume = new int[MAX_STREAM_VOLUME.length];
    private final AtomicInteger mNextPiid = new AtomicInteger(1);
    private final AtomicInteger mNextRiid = new AtomicInteger(1);

    public AudioService() {
        attachInterface(null, DESCRIPTOR);
        mCoverage = new Coverage(NAME, getClass(), IAudioService.Stub.class);
        for (Field f : IAudioService.Stub.class.getDeclaredFields()) {
            if (f.getName().startsWith("TRANSACTION_") && f.getType() == int.class
                    && Modifier.isStatic(f.getModifiers())) {
                try {
                    f.setAccessible(true);
                    mNames.put(f.getInt(null), f.getName().substring("TRANSACTION_".length()));
                } catch (IllegalAccessException e) {
                    throw new IllegalStateException(e);
                }
            }
        }
        for (int i = 0; i < mVolume.length; i++) {
            mVolume[i] = Math.max(MIN_STREAM_VOLUME[i],
                    Math.min(MAX_STREAM_VOLUME[i], AudioSystem.DEFAULT_STREAM_VOLUME[i]));
        }
    }

    public Coverage coverage() {
        return mCoverage;
    }

    @Override
    protected boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (code < FIRST_CALL_TRANSACTION || code > LAST_CALL_TRANSACTION) {
            return super.onTransact(code, data, reply, flags);
        }
        if (mCoverage.unsupported(code)) {
            return false;
        }
        data.enforceInterface(DESCRIPTOR);
        String name = mNames.get(code);
        switch (name) {
            case "trackPlayer": trackPlayer(data, reply); break;
            case "playerAttributes": playerAttributes(data, reply); break;
            case "playerEvent": playerEvent(data, reply); break;
            case "releasePlayer": releasePlayer(data, reply); break;
            case "playerSessionId": playerSessionId(data, reply); break;
            case "trackRecorder": trackRecorder(data, reply); break;
            case "recorderEvent": recorderEvent(data, reply); break;
            case "releaseRecorder": releaseRecorder(data, reply); break;
            case "registerPlaybackCallback": registerPlaybackCallback(data, reply); break;
            case "unregisterPlaybackCallback": unregisterPlaybackCallback(data, reply); break;
            case "getActivePlaybackConfigurations":
                getActivePlaybackConfigurations(data, reply);
                break;
            case "registerRecordingCallback": registerRecordingCallback(data, reply); break;
            case "unregisterRecordingCallback": unregisterRecordingCallback(data, reply); break;
            case "getActiveRecordingConfigurations":
                getActiveRecordingConfigurations(data, reply);
                break;
            case "getStreamVolume": getStreamVolume(data, reply); break;
            case "getStreamMinVolume": getStreamMinVolume(data, reply); break;
            case "getStreamMaxVolume": getStreamMaxVolume(data, reply); break;
            case "setStreamVolume": setStreamVolume(data, reply); break;
            case "adjustStreamVolume": adjustStreamVolume(data, reply); break;
            case "adjustVolume": adjustVolume(data, reply); break;
            case "adjustSuggestedStreamVolume": adjustSuggestedStreamVolume(data, reply); break;
            case "isStreamMute": isStreamMute(data, reply); break;
            case "isMasterMute": isMasterMute(data, reply); break;
            case "isStreamAffectedByRingerMode": isStreamAffectedByRingerMode(data, reply); break;
            case "isStreamAffectedByMute": isStreamAffectedByMute(data, reply); break;
            case "isStreamMutableByUi": isStreamMutableByUi(data, reply); break;
            case "isVolumeFixed": isVolumeFixed(data, reply); break;
            case "getUiSoundsStreamType": getUiSoundsStreamType(data, reply); break;
            case "getRingerModeExternal": getRingerModeExternal(data, reply); break;
            case "getRingerModeInternal": getRingerModeInternal(data, reply); break;
            case "isValidRingerMode": isValidRingerMode(data, reply); break;
            case "getMode": getMode(data, reply); break;
            case "isSpeakerphoneOn": isSpeakerphoneOn(data, reply); break;
            case "isBluetoothScoOn": isBluetoothScoOn(data, reply); break;
            case "isBluetoothA2dpOn": isBluetoothA2dpOn(data, reply); break;
            case "isMicrophoneMuted": isMicrophoneMuted(data, reply); break;
            case "isMusicActive": isMusicActive(data, reply); break;
            case "isCameraSoundForced": isCameraSoundForced(data, reply); break;
            case "isAudioServerRunning": isAudioServerRunning(data, reply); break;
            case "registerAudioServerStateDispatcher":
                registerAudioServerStateDispatcher(data, reply);
                break;
            case "unregisterAudioServerStateDispatcher":
                unregisterAudioServerStateDispatcher(data, reply);
                break;
            case "getCommunicationDevice": getCommunicationDevice(data, reply); break;
            case "startWatchingRoutes": startWatchingRoutes(data, reply); break;
            case "getRingtonePlayer": getRingtonePlayer(data, reply); break;
            case "requestAudioFocus": requestAudioFocus(data, reply); break;
            case "abandonAudioFocus": abandonAudioFocus(data, reply); break;
            case "unregisterAudioFocusClient": unregisterAudioFocusClient(data, reply); break;
            case "getCurrentAudioFocus": getCurrentAudioFocus(data, reply); break;
            case "loadSoundEffects": loadSoundEffects(data, reply); break;
            case "unloadSoundEffects": unloadSoundEffects(data, reply); break;
            case "playSoundEffect": playSoundEffect(data, reply); break;
            case "playSoundEffectVolume": playSoundEffectVolume(data, reply); break;
            case "isHomeSoundEffectEnabled": isHomeSoundEffectEnabled(data, reply); break;
            case "areNavigationRepeatSoundEffectsEnabled":
                areNavigationRepeatSoundEffectsEnabled(data, reply);
                break;
            default:
                // A public method without a case: a programming error here.
                throw new IllegalStateException("audio: no handler for " + name);
        }
        return true;
    }

    private static void returnInt(Parcel reply, int v) {
        reply.writeNoException();
        reply.writeInt(v);
    }

    private static void returnBoolean(Parcel reply, boolean v) {
        reply.writeNoException();
        reply.writeBoolean(v);
    }

    private static void returnVoid(Parcel reply) {
        if (reply != null) {
            reply.writeNoException();
        }
    }

    /** An empty List of parcelables, as writeTypedList writes it. */
    private static void returnEmptyList(Parcel reply) {
        reply.writeNoException();
        reply.writeInt(0);
    }

    private static int stream(int streamType) {
        if (streamType < 0 || streamType >= MAX_STREAM_VOLUME.length) {
            throw new IllegalArgumentException("Bad stream type " + streamType);
        }
        return streamType;
    }

    private static boolean isStream(int streamType) {
        return streamType >= 0 && streamType < MAX_STREAM_VOLUME.length;
    }

    // ---- players and recorders

    public void trackPlayer(Parcel data, Parcel reply) {
        returnInt(reply, mNextPiid.getAndIncrement());
    }

    public void playerAttributes(Parcel data, Parcel reply) {}  // one-way

    public void playerEvent(Parcel data, Parcel reply) {}  // one-way

    public void releasePlayer(Parcel data, Parcel reply) {}  // one-way

    public void playerSessionId(Parcel data, Parcel reply) {}  // one-way

    public void trackRecorder(Parcel data, Parcel reply) {
        returnInt(reply, mNextRiid.getAndIncrement());
    }

    public void recorderEvent(Parcel data, Parcel reply) {}  // one-way

    public void releaseRecorder(Parcel data, Parcel reply) {}  // one-way

    /** Nothing ever plays: no configuration change will be sent. */
    public void registerPlaybackCallback(Parcel data, Parcel reply) {
        returnVoid(reply);
    }

    public void unregisterPlaybackCallback(Parcel data, Parcel reply) {}  // one-way

    public void getActivePlaybackConfigurations(Parcel data, Parcel reply) {
        returnEmptyList(reply);
    }

    public void registerRecordingCallback(Parcel data, Parcel reply) {
        returnVoid(reply);
    }

    public void unregisterRecordingCallback(Parcel data, Parcel reply) {}  // one-way

    public void getActiveRecordingConfigurations(Parcel data, Parcel reply) {
        returnEmptyList(reply);
    }

    // ---- volumes

    public void getStreamVolume(Parcel data, Parcel reply) {
        int s = stream(data.readInt());
        synchronized (mVolume) {
            returnInt(reply, mVolume[s]);
        }
    }

    public void getStreamMinVolume(Parcel data, Parcel reply) {
        returnInt(reply, MIN_STREAM_VOLUME[stream(data.readInt())]);
    }

    public void getStreamMaxVolume(Parcel data, Parcel reply) {
        returnInt(reply, MAX_STREAM_VOLUME[stream(data.readInt())]);
    }

    /** setStreamVolume(streamType, index, flags, callingPackage). */
    public void setStreamVolume(Parcel data, Parcel reply) {
        int s = stream(data.readInt());
        int index = data.readInt();
        synchronized (mVolume) {
            mVolume[s] = Math.max(MIN_STREAM_VOLUME[s], Math.min(MAX_STREAM_VOLUME[s], index));
        }
        returnVoid(reply);
    }

    /** adjustStreamVolume(streamType, direction, flags, callingPackage). */
    public void adjustStreamVolume(Parcel data, Parcel reply) {
        int s = stream(data.readInt());
        adjust(s, data.readInt());
        returnVoid(reply);
    }

    /** adjustVolume(direction, flags), one-way. */
    public void adjustVolume(Parcel data, Parcel reply) {
        adjust(AudioSystem.STREAM_MUSIC, data.readInt());
    }

    /** adjustSuggestedStreamVolume(direction, suggestedStreamType, flags), one-way. */
    public void adjustSuggestedStreamVolume(Parcel data, Parcel reply) {
        int direction = data.readInt();
        int suggested = data.readInt();
        int s = suggested == AudioManager.USE_DEFAULT_STREAM_TYPE
                ? AudioSystem.STREAM_MUSIC : suggested;
        if (isStream(s)) {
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

    public void isStreamMute(Parcel data, Parcel reply) {
        returnBoolean(reply, false);
    }

    public void isMasterMute(Parcel data, Parcel reply) {
        returnBoolean(reply, false);
    }

    public void isStreamAffectedByRingerMode(Parcel data, Parcel reply) {
        int s = data.readInt();
        returnBoolean(reply, s == AudioSystem.STREAM_RING
                || s == AudioSystem.STREAM_NOTIFICATION || s == AudioSystem.STREAM_SYSTEM);
    }

    public void isStreamAffectedByMute(Parcel data, Parcel reply) {
        returnBoolean(reply, isStream(data.readInt()));
    }

    public void isStreamMutableByUi(Parcel data, Parcel reply) {
        int s = data.readInt();
        returnBoolean(reply, isStream(s) && MIN_STREAM_VOLUME[s] == 0);
    }

    public void isVolumeFixed(Parcel data, Parcel reply) {
        returnBoolean(reply, false);
    }

    public void getUiSoundsStreamType(Parcel data, Parcel reply) {
        returnInt(reply, AudioSystem.STREAM_SYSTEM);
    }

    // ---- modes

    public void getRingerModeExternal(Parcel data, Parcel reply) {
        returnInt(reply, AudioManager.RINGER_MODE_NORMAL);
    }

    public void getRingerModeInternal(Parcel data, Parcel reply) {
        returnInt(reply, AudioManager.RINGER_MODE_NORMAL);
    }

    public void isValidRingerMode(Parcel data, Parcel reply) {
        int m = data.readInt();
        returnBoolean(reply,
                m >= AudioManager.RINGER_MODE_SILENT && m <= AudioManager.RINGER_MODE_NORMAL);
    }

    public void getMode(Parcel data, Parcel reply) {
        returnInt(reply, AudioManager.MODE_NORMAL);
    }

    public void isSpeakerphoneOn(Parcel data, Parcel reply) {
        returnBoolean(reply, false);
    }

    public void isBluetoothScoOn(Parcel data, Parcel reply) {
        returnBoolean(reply, false);
    }

    public void isBluetoothA2dpOn(Parcel data, Parcel reply) {
        returnBoolean(reply, false);
    }

    public void isMicrophoneMuted(Parcel data, Parcel reply) {
        returnBoolean(reply, false);
    }

    public void isMusicActive(Parcel data, Parcel reply) {
        returnBoolean(reply, false);
    }

    public void isCameraSoundForced(Parcel data, Parcel reply) {
        returnBoolean(reply, false);
    }

    public void isAudioServerRunning(Parcel data, Parcel reply) {
        returnBoolean(reply, false);
    }

    /** The audio server never starts here: no state change will be sent. */
    public void registerAudioServerStateDispatcher(Parcel data, Parcel reply) {
        returnVoid(reply);
    }

    public void unregisterAudioServerStateDispatcher(Parcel data, Parcel reply) {}  // one-way

    // ---- devices

    public void getCommunicationDevice(Parcel data, Parcel reply) {
        reply.writeNoException();
        reply.writeTypedObject(null, RETURN);
    }

    /** No route: no headphones, no dock, no HDMI, no Bluetooth. */
    public void startWatchingRoutes(Parcel data, Parcel reply) {
        reply.writeNoException();
        reply.writeTypedObject(new AudioRoutesInfo(), RETURN);
    }

    public void getRingtonePlayer(Parcel data, Parcel reply) {
        reply.writeNoException();
        reply.writeStrongBinder(null);
    }

    // ---- focus

    /** No audio output to share: focus is not granted. */
    public void requestAudioFocus(Parcel data, Parcel reply) {
        returnInt(reply, AudioManager.AUDIOFOCUS_REQUEST_FAILED);
    }

    public void abandonAudioFocus(Parcel data, Parcel reply) {
        returnInt(reply, AudioManager.AUDIOFOCUS_REQUEST_GRANTED);
    }

    public void unregisterAudioFocusClient(Parcel data, Parcel reply) {
        returnVoid(reply);
    }

    public void getCurrentAudioFocus(Parcel data, Parcel reply) {
        returnInt(reply, AudioManager.AUDIOFOCUS_NONE);
    }

    // ---- sound effects

    /** No output to play them on. */
    public void loadSoundEffects(Parcel data, Parcel reply) {
        returnBoolean(reply, false);
    }

    public void unloadSoundEffects(Parcel data, Parcel reply) {}  // one-way

    /** Not loaded: dropped, as AudioService drops an effect it could not load. */
    public void playSoundEffect(Parcel data, Parcel reply) {}  // one-way

    public void playSoundEffectVolume(Parcel data, Parcel reply) {}  // one-way

    public void isHomeSoundEffectEnabled(Parcel data, Parcel reply) {
        returnBoolean(reply, false);
    }

    public void areNavigationRepeatSoundEffectsEnabled(Parcel data, Parcel reply) {
        returnBoolean(reply, false);
    }
}
