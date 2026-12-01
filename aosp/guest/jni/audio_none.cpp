// Andruna: the audio natives of libandroid_runtime on a device that has no
// audio output yet (no audio HAL, no audioserver; WASAPI output comes in
// phase 6, docs/plan/quality-debt.md). Android's JNI for these classes is a
// client of audioserver (libaudioclient); here each native answers what
// that JNI answers when audioserver is not there, so applications take the
// paths they already have for a device without audio:
//
//   AudioSystem            the capability limits of system/audio.h; the
//                          queries an application process makes answer
//                          "nothing" (no ports, patches, devices,
//                          microphones, surround formats, nothing active,
//                          no session id); commands fail with the status
//                          Android's JNI maps a missing audio server to
//                          (AUDIO_STATUS_ERROR for the commands that report
//                          an AudioSystem status, NO_INIT for the others).
//                          The policy and routing setters only the audio
//                          service calls are not registered.
//   AudioPortEventHandler  registers nothing: no port ever changes
//   AudioProductStrategy   no audio policy: the attributes of a legacy
//                          stream fail (NO_INIT) and the stream of
//                          attributes is AUDIO_STREAM_DEFAULT, after which
//                          AudioAttributes uses its own usage/stream table
//                          (the AOSP defaults); the strategy list fails
//   AudioVolumeGroup       the volume group list fails (NO_INIT)
//   AudioTrack             native_setup fails (NATIVEINITFAILED), so every
//                          track stays STATE_UNINITIALIZED and play() throws
//                          IllegalStateException, as AudioTrack does when
//                          the output cannot be opened; the instance
//                          natives throw IllegalStateException as Android's
//                          do without a native track; getMinBufferSize
//                          fails (ERROR)
//   AudioRecord            native_setup fails the same way: no capture
//   ToneGenerator          native_setup throws RuntimeException("Init
//                          failed"), as Android's does when the tone
//                          generator cannot open its track
//
// SoundPool and MediaPlayer live in their own libraries (soundpool_none.cpp,
// media_player_none.cpp). Nothing here reports a sound as played.

#include <math.h>
#include <stdint.h>
#include <jni.h>
#include <nativehelper/JNIHelp.h>
#include <nativehelper/jni_macros.h>

#include "andruna_jni.h"

namespace {

// android_media_AudioErrors.h (AudioSystem.SUCCESS, ERROR, ...).
constexpr jint AUDIO_JAVA_SUCCESS = 0;
constexpr jint AUDIO_JAVA_ERROR = -1;
constexpr jint AUDIO_JAVA_NO_INIT = -5;
// AudioSystem.AUDIO_STATUS_ERROR: check_AudioSystem_Command's answer to a
// failed command.
constexpr jint AUDIO_STATUS_ERROR = 1;
// status_t NO_INIT, for the natives that return a raw status.
constexpr jint STATUS_NO_INIT = -19;
// AudioPlaybackConfiguration.PLAYER_PIID_INVALID,
// AudioRecordingConfiguration RIID invalid.
constexpr jint PIID_INVALID = -1;
// AUDIO_STREAM_DEFAULT.
constexpr jint STREAM_DEFAULT = -1;
// AudioTrack's and AudioRecord's ERROR_SETUP_NATIVEINITFAILED.
constexpr jint SETUP_NATIVEINITFAILED = -20;
// AudioTrack.getNativeOutputSampleRate's answer when the output cannot be
// queried (DEFAULT_OUTPUT_SAMPLE_RATE of the JNI).
constexpr jint DEFAULT_OUTPUT_SAMPLE_RATE = 44100;
// The port and patch list generation: constant, nothing ever changes.
constexpr jint GENERATION = 1;

// system/audio.h.
constexpr jint kFccLimit = 12;
constexpr jint kSampleRateHzMax = 192000;
constexpr jint kSampleRateHzMin = 4000;

void throwNoTrack(JNIEnv* env, const char* what) {
    jniThrowExceptionFmt(env, "java/lang/IllegalStateException",
                         "Unable to retrieve %s pointer: no audio output", what);
}

// ---- android.media.AudioSystem: capabilities (its static initializer)
jint asMaxChannelCount(JNIEnv*, jclass) {
    return kFccLimit;
}
jint asMaxSampleRate(JNIEnv*, jclass) {
    return kSampleRateHzMax;
}
jint asMinSampleRate(JNIEnv*, jclass) {
    return kSampleRateHzMin;
}

// ---- android.media.AudioSystem: queries and commands
jint asStatusError_s(JNIEnv*, jclass, jstring) {
    return AUDIO_STATUS_ERROR;
}
jstring asGetParameters(JNIEnv* env, jclass, jstring) {
    return env->NewStringUTF("");  // no audio HAL parameters
}
jint asStatusError_z(JNIEnv*, jclass, jboolean) {
    return AUDIO_STATUS_ERROR;
}
jboolean asFalse(JNIEnv*, jclass) {
    return JNI_FALSE;
}
jboolean asFalse_i(JNIEnv*, jclass, jint) {
    return JNI_FALSE;
}
jboolean asFalse_ii(JNIEnv*, jclass, jint, jint) {
    return JNI_FALSE;
}
jint asNewSessionId(JNIEnv*, jclass) {
    return 0;  // AUDIO_UNIQUE_ID_ALLOCATE: no id
}
jint asNewPiid(JNIEnv*, jclass) {
    return PIID_INVALID;
}
jint asDeviceConnectionState(JNIEnv*, jclass, jint, jstring) {
    return 0;  // AUDIO_POLICY_DEVICE_STATE_UNAVAILABLE
}
jint asZero_i(JNIEnv*, jclass, jint) {
    return 0;
}
jint asMinusOne_ii(JNIEnv*, jclass, jint, jint) {
    return -1;  // no volume index
}
jint asMinusOne_i(JNIEnv*, jclass, jint) {
    return -1;
}
jint asIndexForAttributes(JNIEnv*, jclass, jobject, jint) {
    return -1;
}
jint asIndexForAttributes1(JNIEnv*, jclass, jobject) {
    return -1;
}
jint asSetIndexForAttributes(JNIEnv*, jclass, jobject, jint, jboolean, jint) {
    return AUDIO_STATUS_ERROR;
}
jfloat asMasterVolume(JNIEnv*, jclass) {
    return -1.0f;  // the JNI's answer when the volume cannot be read
}
jfloat asMasterBalance(JNIEnv*, jclass) {
    return 0.0f;
}
jint asZero(JNIEnv*, jclass) {
    return 0;  // primary output sampling rate / frame count: none
}
jint asListPorts(JNIEnv* env, jclass, jobject, jintArray generation) {
    // No ports: the list stays empty.
    if (generation != nullptr && env->GetArrayLength(generation) > 0) {
        jint g = GENERATION;
        env->SetIntArrayRegion(generation, 0, 1, &g);
    }
    return AUDIO_JAVA_SUCCESS;
}
jint asSupportedDeviceTypes(JNIEnv*, jclass, jint, jobject) {
    return AUDIO_JAVA_SUCCESS;  // none
}
jint asCreatePatch(JNIEnv*, jclass, jobjectArray, jobjectArray, jobjectArray) {
    return AUDIO_JAVA_NO_INIT;
}
jint asNoInit_o(JNIEnv*, jclass, jobject) {
    return AUDIO_JAVA_NO_INIT;
}
jint asStartAudioSource(JNIEnv*, jclass, jobject, jobject) {
    return AUDIO_JAVA_NO_INIT;
}
jint asNoInit_i(JNIEnv*, jclass, jint) {
    return AUDIO_JAVA_NO_INIT;
}
void asRegisterCallback(JNIEnv*, jclass) {
    // No audio server: no policy, recording, routing or volume range event
    // will be sent.
}
jint asSuccessNone_o(JNIEnv*, jclass, jobject) {
    return AUDIO_JAVA_SUCCESS;  // an empty list: none
}
jint asDevicesForAttributes(JNIEnv*, jclass, jobject, jint, jboolean, jobjectArray) {
    return AUDIO_JAVA_SUCCESS;  // no device: the array stays null-filled
}
jint asStatusNoInitRaw(JNIEnv*, jclass, jint, jint) {
    return STATUS_NO_INIT;
}
jint asNoInit_iz(JNIEnv*, jclass, jint, jboolean) {
    return AUDIO_JAVA_NO_INIT;
}
jint asNoInit_I(JNIEnv*, jclass, jintArray) {
    return AUDIO_JAVA_NO_INIT;
}
jfloat asStreamVolumeDb(JNIEnv*, jclass, jint, jint, jint) {
    return NAN;  // AudioSystem::getStreamVolumeDB without a policy
}
jint asOffloadSupport(JNIEnv*, jclass, jint, jint, jobject, jint) {
    return 0;  // AUDIO_OFFLOAD_NOT_SUPPORTED
}
jint asDirectPlaybackSupport(JNIEnv*, jclass, jobject, jobject, jint) {
    return 0;  // DIRECT_NOT_SUPPORTED
}
jint asDirectProfiles(JNIEnv*, jclass, jobject, jint, jobject) {
    return AUDIO_JAVA_SUCCESS;  // none
}
jint asHwOffloadFormats(JNIEnv*, jclass, jint, jobject) {
    return AUDIO_JAVA_SUCCESS;  // none
}
jint asSupportedMixerAttributes(JNIEnv*, jclass, jint, jobject) {
    return AUDIO_JAVA_SUCCESS;  // none
}
jint asSetPreferredMixer(JNIEnv*, jclass, jobject, jint, jint, jobject) {
    return AUDIO_JAVA_NO_INIT;
}
jint asGetPreferredMixer(JNIEnv*, jclass, jobject, jint, jint, jobject) {
    return AUDIO_JAVA_SUCCESS;  // none
}
jint asClearPreferredMixer(JNIEnv*, jclass, jobject, jint, jint) {
    return AUDIO_JAVA_NO_INIT;
}
jboolean asCanBeSpatialized(JNIEnv*, jclass, jobject, jobject, jobjectArray) {
    return JNI_FALSE;
}
jint asSetSurroundFormatEnabled(JNIEnv*, jclass, jint, jboolean) {
    return AUDIO_JAVA_NO_INIT;
}

// ---- android.media.AudioPortEventHandler
void portEventsSetup(JNIEnv*, jobject, jobject) {
    // No audio server to listen to: no port or patch event will come.
}
void portEventsFinalize(JNIEnv*, jobject) {}

// ---- android.media.audiopolicy.AudioProductStrategy
jint strategiesList(JNIEnv*, jclass, jobject) {
    return AUDIO_JAVA_NO_INIT;
}
jint strategyAttributesForStream(JNIEnv*, jclass, jint, jobject) {
    // The builder is left as it is; AudioAttributes.Builder then takes the
    // usage of the stream from its own table.
    return AUDIO_JAVA_NO_INIT;
}
jint strategyStreamForAttributes(JNIEnv*, jclass, jobject) {
    return STREAM_DEFAULT;
}

// ---- android.media.audiopolicy.AudioVolumeGroup
jint volumeGroupsList(JNIEnv*, jclass, jobject) {
    return AUDIO_JAVA_NO_INIT;
}

// ---- android.media.AudioTrack
jboolean atDirectSupported(JNIEnv*, jclass, jint, jint, jobject, jint, jint, jint) {
    return JNI_FALSE;
}
jint atSetup(JNIEnv*, jobject, jobject, jobject, jintArray, jobject, jint, jint, jint, jintArray,
             jobject, jlong, jboolean, jint, jobject, jstring, jstring) {
    __android_log_print(ANDROID_LOG_WARN, "AudioTrack-JNI",
                        "no audio output on this device: the track is not created");
    return SETUP_NATIVEINITFAILED;
}
void atRelease(JNIEnv*, jobject) {}  // no native track to release
void atVoid(JNIEnv* env, jobject) {
    throwNoTrack(env, "AudioTrack");
}
jint atInt(JNIEnv* env, jobject) {
    throwNoTrack(env, "AudioTrack");
    return AUDIO_JAVA_ERROR;
}
jint atInt_i(JNIEnv* env, jobject, jint) {
    throwNoTrack(env, "AudioTrack");
    return AUDIO_JAVA_ERROR;
}
jint atInt_ii(JNIEnv* env, jobject, jint, jint) {
    throwNoTrack(env, "AudioTrack");
    return AUDIO_JAVA_ERROR;
}
jint atInt_iii(JNIEnv* env, jobject, jint, jint, jint) {
    throwNoTrack(env, "AudioTrack");
    return AUDIO_JAVA_ERROR;
}
jint atInt_f(JNIEnv* env, jobject, jfloat) {
    throwNoTrack(env, "AudioTrack");
    return AUDIO_JAVA_ERROR;
}
jint atInt_F(JNIEnv* env, jobject, jfloatArray) {
    throwNoTrack(env, "AudioTrack");
    return AUDIO_JAVA_ERROR;
}
jint atInt_I(JNIEnv* env, jobject, jintArray) {
    throwNoTrack(env, "AudioTrack");
    return AUDIO_JAVA_ERROR;
}
jint atInt_J(JNIEnv* env, jobject, jlongArray) {
    throwNoTrack(env, "AudioTrack");
    return AUDIO_JAVA_ERROR;
}
jlong atLong(JNIEnv* env, jobject) {
    throwNoTrack(env, "AudioTrack");
    return 0;
}
jlong atLong_ij(JNIEnv* env, jobject, jint, jlong) {
    throwNoTrack(env, "AudioTrack");
    return 0;
}
void atVoid_ff(JNIEnv* env, jobject, jfloat, jfloat) {
    throwNoTrack(env, "AudioTrack");
}
void atVoid_ii(JNIEnv* env, jobject, jint, jint) {
    throwNoTrack(env, "AudioTrack");
}
void atVoid_i(JNIEnv* env, jobject, jint) {
    throwNoTrack(env, "AudioTrack");
}
void atVoid_s(JNIEnv* env, jobject, jstring) {
    throwNoTrack(env, "AudioTrack");
}
void atVoid_o(JNIEnv* env, jobject, jobject) {
    throwNoTrack(env, "AudioTrack");
}
jobject atObject(JNIEnv* env, jobject) {
    throwNoTrack(env, "AudioTrack");
    return nullptr;
}
jobject atObject_i(JNIEnv* env, jobject, jint) {
    throwNoTrack(env, "AudioTrack");
    return nullptr;
}
jintArray atRoutedDevices(JNIEnv* env, jobject) {
    throwNoTrack(env, "AudioTrack");
    return nullptr;
}
jboolean atSetOutputDevice(JNIEnv*, jobject, jint) {
    return JNI_FALSE;  // the JNI's answer without a track
}
jint atWriteBytes(JNIEnv* env, jobject, jbyteArray, jint, jint, jint, jboolean) {
    throwNoTrack(env, "AudioTrack");
    return AUDIO_JAVA_ERROR;
}
jint atWriteShorts(JNIEnv* env, jobject, jshortArray, jint, jint, jint, jboolean) {
    throwNoTrack(env, "AudioTrack");
    return AUDIO_JAVA_ERROR;
}
jint atWriteFloats(JNIEnv* env, jobject, jfloatArray, jint, jint, jint, jboolean) {
    throwNoTrack(env, "AudioTrack");
    return AUDIO_JAVA_ERROR;
}
jint atWriteBuffer(JNIEnv* env, jobject, jobject, jint, jint, jint, jboolean) {
    throwNoTrack(env, "AudioTrack");
    return AUDIO_JAVA_ERROR;
}
jint atApplyVolumeShaper(JNIEnv* env, jobject, jobject, jobject) {
    throwNoTrack(env, "AudioTrack");
    return AUDIO_JAVA_ERROR;
}
jint atOutputSampleRate(JNIEnv*, jclass, jint) {
    return DEFAULT_OUTPUT_SAMPLE_RATE;
}
jint atMinBufferSize(JNIEnv*, jclass, jint, jint, jint) {
    return -1;  // the output cannot be queried: AudioTrack.ERROR
}
jint atFlushFromFrameSupport(JNIEnv*, jclass, jint, jint, jobject, jobject) {
    return 0;  // FlushFromFrameSupport::UNSUPPORTED
}

// ---- android.media.AudioRecord
jint arSetup(JNIEnv*, jobject, jobject, jobject, jintArray, jobject, jint, jint, jintArray,
             jobject, jlong, jint, jint) {
    __android_log_print(ANDROID_LOG_WARN, "AudioRecord-JNI",
                        "no audio input on this device: the record is not created");
    return SETUP_NATIVEINITFAILED;
}
void arRelease(JNIEnv*, jobject) {}
jint arStart(JNIEnv* env, jobject, jint, jint) {
    throwNoTrack(env, "AudioRecord");
    return AUDIO_JAVA_ERROR;
}
void arStop(JNIEnv* env, jobject) {
    throwNoTrack(env, "AudioRecord");
}
jint arReadBytes(JNIEnv* env, jobject, jbyteArray, jint, jint, jboolean) {
    throwNoTrack(env, "AudioRecord");
    return AUDIO_JAVA_ERROR;
}
jint arReadShorts(JNIEnv* env, jobject, jshortArray, jint, jint, jboolean) {
    throwNoTrack(env, "AudioRecord");
    return AUDIO_JAVA_ERROR;
}
jint arReadFloats(JNIEnv* env, jobject, jfloatArray, jint, jint, jboolean) {
    throwNoTrack(env, "AudioRecord");
    return AUDIO_JAVA_ERROR;
}
jint arReadBuffer(JNIEnv* env, jobject, jobject, jint, jboolean) {
    throwNoTrack(env, "AudioRecord");
    return AUDIO_JAVA_ERROR;
}
jint arMinBufferSize(JNIEnv*, jclass, jint, jint, jint) {
    return -1;  // the input cannot be queried: AudioRecord.ERROR
}

// ---- android.media.ToneGenerator
void toneSetup(JNIEnv* env, jobject, jint, jint, jstring) {
    jniThrowException(env, "java/lang/RuntimeException", "Init failed");
}
void toneFinalize(JNIEnv*, jobject) {}
void toneRelease(JNIEnv*, jobject) {}
jboolean toneStart(JNIEnv* env, jobject, jint, jint) {
    jniThrowException(env, "java/lang/RuntimeException", "Method called after release()");
    return JNI_FALSE;
}
void toneStop(JNIEnv* env, jobject) {
    jniThrowException(env, "java/lang/RuntimeException", "Method called after release()");
}
jint toneSession(JNIEnv* env, jobject) {
    jniThrowException(env, "java/lang/RuntimeException", "Method called after release()");
    return 0;
}

#define M(name, sig, fn) MAKE_JNI_NATIVE_METHOD(name, sig, fn)

const JNINativeMethod gAudioSystem[] = {
        M("native_getMaxChannelCount", "()I", asMaxChannelCount),
        M("native_getMaxSampleRate", "()I", asMaxSampleRate),
        M("native_getMinSampleRate", "()I", asMinSampleRate),
        M("setParameters", "(Ljava/lang/String;)I", asStatusError_s),
        M("getParameters", "(Ljava/lang/String;)Ljava/lang/String;", asGetParameters),
        M("muteMicrophone", "(Z)I", asStatusError_z),
        M("isMicrophoneMuted", "()Z", asFalse),
        M("isStreamActive", "(II)Z", asFalse_ii),
        M("isStreamActiveRemotely", "(II)Z", asFalse_ii),
        M("isSourceActive", "(I)Z", asFalse_i),
        M("newAudioSessionId", "()I", asNewSessionId),
        M("newAudioPlayerId", "()I", asNewPiid),
        M("newAudioRecorderId", "()I", asNewPiid),
        M("getDeviceConnectionState", "(ILjava/lang/String;)I", asDeviceConnectionState),
        M("getForceUse", "(I)I", asZero_i),
        M("getStreamVolumeIndex", "(II)I", asMinusOne_ii),
        M("getVolumeIndexForAttributes", "(Landroid/media/AudioAttributes;I)I",
          asIndexForAttributes),
        M("getMinVolumeIndexForAttributes", "(Landroid/media/AudioAttributes;)I",
          asIndexForAttributes1),
        M("getMaxVolumeIndexForAttributes", "(Landroid/media/AudioAttributes;)I",
          asIndexForAttributes1),
        M("setVolumeIndexForAttributes", "(Landroid/media/AudioAttributes;IZI)I",
          asSetIndexForAttributes),
        M("getMinVolumeIndexForGroup", "(I)I", asMinusOne_i),
        M("getMaxVolumeIndexForGroup", "(I)I", asMinusOne_i),
        M("getVolumeIndexForGroup", "(II)I", asMinusOne_ii),
        M("getMasterVolume", "()F", asMasterVolume),
        M("setMasterMute", "(Z)I", asStatusError_z),
        M("getMasterMute", "()Z", asFalse),
        M("getMasterMono", "()Z", asFalse),
        M("getMasterBalance", "()F", asMasterBalance),
        M("getPrimaryOutputSamplingRate", "()I", asZero),
        M("getPrimaryOutputFrameCount", "()I", asZero),
        M("getOutputLatency", "(I)I", asMinusOne_i),
        M("listAudioPorts", "(Ljava/util/ArrayList;[I)I", asListPorts),
        M("listAudioPatches", "(Ljava/util/ArrayList;[I)I", asListPorts),
        M("getSupportedDeviceTypes", "(ILandroid/util/IntArray;)I", asSupportedDeviceTypes),
        M("createAudioPatch",
          "([Landroid/media/AudioPatch;[Landroid/media/AudioPortConfig;"
          "[Landroid/media/AudioPortConfig;)I",
          asCreatePatch),
        M("releaseAudioPatch", "(Landroid/media/AudioPatch;)I", asNoInit_o),
        M("setAudioPortConfig", "(Landroid/media/AudioPortConfig;)I", asNoInit_o),
        M("startAudioSource", "(Landroid/media/AudioPortConfig;Landroid/media/AudioAttributes;)I",
          asStartAudioSource),
        M("stopAudioSource", "(I)I", asNoInit_i),
        M("getAudioHwSyncForSession", "(I)I", asZero_i),  // AUDIO_HW_SYNC_INVALID
        M("native_register_dynamic_policy_callback", "()V", asRegisterCallback),
        M("native_register_recording_callback", "()V", asRegisterCallback),
        M("native_register_routing_callback", "()V", asRegisterCallback),
        M("native_register_vol_range_init_req_callback", "()V", asRegisterCallback),
        M("getRegisteredPolicyMixes", "(Ljava/util/List;)I", asSuccessNone_o),
        M("getDevicesForAttributes",
          "(Landroid/media/AudioAttributes;IZ[Landroid/media/AudioDeviceAttributes;)I",
          asDevicesForAttributes),
        M("setAllowedCapturePolicy", "(II)I", asStatusNoInitRaw),
        M("setRttEnabled", "(Z)I", asStatusError_z),
        M("setSupportedSystemUsages", "([I)I", asNoInit_I),
        M("getStreamVolumeDB", "(III)F", asStreamVolumeDb),
        M("native_get_offload_support", "(IILjava/lang/Object;I)I", asOffloadSupport),
        M("getDirectPlaybackSupport",
          "(Landroid/media/AudioFormat;Landroid/media/AudioAttributes;I)I",
          asDirectPlaybackSupport),
        M("getDirectProfilesForAttributes", "(Landroid/media/AudioAttributes;ILjava/util/List;)I",
          asDirectProfiles),
        M("getMicrophones", "(Ljava/util/ArrayList;)I", asSuccessNone_o),
        M("getSurroundFormats", "(Ljava/util/Map;)I", asSuccessNone_o),
        M("getReportedSurroundFormats", "(Ljava/util/ArrayList;)I", asSuccessNone_o),
        M("getHwOffloadFormatsSupportedForBluetoothMedia", "(ILjava/util/ArrayList;)I",
          asHwOffloadFormats),
        M("setSurroundFormatEnabled", "(IZ)I", asSetSurroundFormatEnabled),
        M("isHapticPlaybackSupported", "()Z", asFalse),
        M("isUltrasoundSupported", "()Z", asFalse),
        M("isCallScreeningModeSupported", "()Z", asFalse),
        M("canBeSpatialized",
          "(Landroid/media/AudioAttributes;Landroid/media/AudioFormat;"
          "[Landroid/media/AudioDeviceAttributes;)Z",
          asCanBeSpatialized),
        M("getSupportedMixerAttributes", "(ILjava/util/List;)I", asSupportedMixerAttributes),
        M("setPreferredMixerAttributes",
          "(Landroid/media/AudioAttributes;IILandroid/media/AudioMixerAttributes;)I",
          asSetPreferredMixer),
        M("getPreferredMixerAttributes", "(Landroid/media/AudioAttributes;IILjava/util/List;)I",
          asGetPreferredMixer),
        M("clearPreferredMixerAttributes", "(Landroid/media/AudioAttributes;II)I",
          asClearPreferredMixer),
        M("supportsBluetoothVariableLatency", "()Z", asFalse),
        M("setBluetoothVariableLatencyEnabled", "(Z)I", asStatusError_z),
        M("isBluetoothVariableLatencyEnabled", "()Z", asFalse),
};

const JNINativeMethod gPortEvents[] = {
        M("native_setup", "(Ljava/lang/Object;)V", portEventsSetup),
        M("native_finalize", "()V", portEventsFinalize),
};

const JNINativeMethod gStrategies[] = {
        M("native_list_audio_product_strategies", "(Ljava/util/ArrayList;)I", strategiesList),
        M("native_get_audio_attributes_for_legacy_stream",
          "(ILandroid/media/AudioAttributes$Builder;)I", strategyAttributesForStream),
        M("native_get_legacy_stream_for_audio_attributes", "(Landroid/media/AudioAttributes;)I",
          strategyStreamForAttributes),
};

const JNINativeMethod gVolumeGroups[] = {
        M("native_list_audio_volume_groups", "(Ljava/util/ArrayList;)I", volumeGroupsList),
};

const JNINativeMethod gAudioTrack[] = {
        M("native_is_direct_output_supported", "(IILjava/lang/Object;III)Z", atDirectSupported),
        M("native_start", "()V", atVoid),
        M("native_stop", "()V", atVoid),
        M("native_pause", "()V", atVoid),
        M("native_flush", "()V", atVoid),
        M("native_setup",
          "(Ljava/lang/Object;Ljava/lang/Object;[ILjava/lang/Object;III[ILandroid/os/Parcel;"
          "JZILjava/lang/Object;Ljava/lang/String;Ljava/lang/String;)I",
          atSetup),
        M("native_finalize", "()V", atRelease),
        M("native_release", "()V", atRelease),
        M("native_write_byte", "([BIIIZ)I", atWriteBytes),
        M("native_write_native_bytes", "(Ljava/nio/ByteBuffer;IIIZ)I", atWriteBuffer),
        M("native_write_short", "([SIIIZ)I", atWriteShorts),
        M("native_write_float", "([FIIIZ)I", atWriteFloats),
        M("native_setVolume", "(FF)V", atVoid_ff),
        M("native_get_buffer_size_frames", "()I", atInt),
        M("native_set_buffer_size_frames", "(I)I", atInt_i),
        M("native_get_buffer_capacity_frames", "()I", atInt),
        M("native_set_playback_rate", "(I)I", atInt_i),
        M("native_get_playback_rate", "()I", atInt),
        M("native_set_playback_params", "(Landroid/media/PlaybackParams;)V", atVoid_o),
        M("native_get_playback_params", "()Landroid/media/PlaybackParams;", atObject),
        M("native_set_marker_pos", "(I)I", atInt_i),
        M("native_get_marker_pos", "()I", atInt),
        M("native_set_pos_update_period", "(I)I", atInt_i),
        M("native_get_pos_update_period", "()I", atInt),
        M("native_get_written_frames_count", "()J", atLong),
        M("native_set_position", "(I)I", atInt_i),
        M("native_get_position", "()I", atInt),
        M("native_get_latency", "()I", atInt),
        M("native_get_underrun_count", "()I", atInt),
        M("native_get_flags", "()I", atInt),
        M("native_get_timestamp", "([J)I", atInt_J),
        M("native_getMetrics", "()Landroid/os/PersistableBundle;", atObject),
        M("native_set_loop", "(III)I", atInt_iii),
        M("native_reload_static", "()I", atInt),
        M("native_get_output_sample_rate", "(I)I", atOutputSampleRate),
        M("native_get_min_buff_size", "(III)I", atMinBufferSize),
        M("native_setAuxEffectSendLevel", "(F)I", atInt_f),
        M("native_attachAuxEffect", "(I)I", atInt_i),
        M("native_setOutputDevice", "(I)Z", atSetOutputDevice),
        M("native_getRoutedDeviceIds", "()[I", atRoutedDevices),
        M("native_enableDeviceCallback", "()V", atVoid),
        M("native_disableDeviceCallback", "()V", atVoid),
        M("native_applyVolumeShaper",
          "(Landroid/media/VolumeShaper$Configuration;Landroid/media/VolumeShaper$Operation;)I",
          atApplyVolumeShaper),
        M("native_getVolumeShaperState", "(I)Landroid/media/VolumeShaper$State;", atObject_i),
        M("native_setPresentation", "(II)I", atInt_ii),
        M("native_getPortId", "()I", atInt),
        M("native_set_delay_padding", "(II)V", atVoid_ii),
        M("native_set_audio_description_mix_level_db", "(F)I", atInt_f),
        M("native_get_audio_description_mix_level_db", "([F)I", atInt_F),
        M("native_set_dual_mono_mode", "(I)I", atInt_i),
        M("native_get_dual_mono_mode", "([I)I", atInt_I),
        M("native_setLogSessionId", "(Ljava/lang/String;)V", atVoid_s),
        M("native_setPlayerIId", "(I)V", atVoid_i),
        M("native_setStartThresholdInFrames", "(I)I", atInt_i),
        M("native_getStartThresholdInFrames", "()I", atInt),
        M("native_flushFromFrame", "(IJ)J", atLong_ij),
        M("native_getFlushWrittenFramesFromPositionSupport",
          "(IILandroid/media/AudioFormat$ChannelMasks;Landroid/media/AudioAttributes;)I",
          atFlushFromFrameSupport),
};

const JNINativeMethod gAudioRecord[] = {
        M("native_start", "(II)I", arStart),
        M("native_stop", "()V", arStop),
        M("native_setup",
          "(Ljava/lang/Object;Ljava/lang/Object;[ILjava/lang/Object;II[ILandroid/os/Parcel;JII)I",
          arSetup),
        M("native_finalize", "()V", arRelease),
        M("native_release", "()V", arRelease),
        M("native_read_in_byte_array", "([BIIZ)I", arReadBytes),
        M("native_read_in_short_array", "([SIIZ)I", arReadShorts),
        M("native_read_in_float_array", "([FIIZ)I", arReadFloats),
        M("native_read_in_direct_buffer", "(Ljava/lang/Object;IZ)I", arReadBuffer),
        M("native_get_min_buff_size", "(III)I", arMinBufferSize),
};

const JNINativeMethod gToneGenerator[] = {
        M("startTone", "(II)Z", toneStart),
        M("stopTone", "()V", toneStop),
        M("getAudioSessionId", "()I", toneSession),
        M("release", "()V", toneRelease),
        M("native_setup", "(IILjava/lang/String;)V", toneSetup),
        M("native_finalize", "()V", toneFinalize),
};

#undef M

struct Table {
    const char* cls;
    const JNINativeMethod* methods;
    int count;
};

#define T(cls, arr) {cls, arr, static_cast<int>(sizeof(arr) / sizeof(arr[0]))}
const Table gTables[] = {
        T("android/media/AudioSystem", gAudioSystem),
        T("android/media/AudioPortEventHandler", gPortEvents),
        T("android/media/audiopolicy/AudioProductStrategy", gStrategies),
        T("android/media/audiopolicy/AudioVolumeGroup", gVolumeGroups),
        T("android/media/AudioTrack", gAudioTrack),
        T("android/media/AudioRecord", gAudioRecord),
        T("android/media/ToneGenerator", gToneGenerator),
};
#undef T

}  // namespace

int register_andruna_audio_none(JNIEnv* env) {
    for (const Table& t : gTables) {
        // One method at a time: a method the framework jar does not have
        // (it changed under the table) is logged and left out, the others
        // stay registered.
        for (int i = 0; i < t.count; i++) {
            andrunaRegisterNatives(env, t.cls, &t.methods[i], 1);
        }
    }
    return 0;
}
