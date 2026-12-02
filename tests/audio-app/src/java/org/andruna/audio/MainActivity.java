package org.andruna.audio;

import android.app.Activity;
import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioDeviceInfo;
import android.media.AudioFocusRequest;
import android.media.AudioFormat;
import android.media.AudioManager;
import android.media.AudioTimestamp;
import android.media.AudioTrack;
import android.media.ToneGenerator;
import android.os.Bundle;
import android.os.SystemClock;
import android.util.Log;

/**
 * Audio output through the platform's APIs (ADR 0114). On start it reports
 * AudioManager's output facts and devices, requests audio focus, then
 * plays, with silence between them:
 *
 * <ol>
 *   <li>a 440 Hz tone on a streaming AudioTrack (16-bit stereo, 48 kHz,
 *       blocking writes), reporting its position, underruns and the
 *       latency its timestamps give;</li>
 *   <li>an 880 Hz tone on a static AudioTrack;</li>
 *   <li>a 660 Hz tone on a low-latency AAudio stream with a data callback
 *       (libaudiotest.so), reporting its burst, buffer, xruns and the
 *       latency its timestamps give;</li>
 *   <li>DTMF 5 on a ToneGenerator.</li>
 * </ol>
 *
 * Each event is logged as a warning ("audio-app: ..."), which sysd's log
 * keeps; crates/andruna-sysd/tests/audio_app.rs reads it and checks the
 * tones in a loopback capture of the default output.
 */
public class MainActivity extends Activity {
    static final String TAG = "AudioApp";
    static final int RATE = 48000;

    static {
        System.loadLibrary("audiotest");
    }

    /** Plays `hz` for `ms` on AAudio; returns a summary line. */
    static native String aaudioTone(int hz, int ms);

    static void report(String what) {
        Log.w(TAG, "audio-app: " + what + " at " + SystemClock.elapsedRealtime() + " ms");
    }

    static short[] sine(int hz, int frames, int channels, float amplitude) {
        short[] s = new short[frames * channels];
        for (int n = 0; n < frames; n++) {
            short v = (short) Math.round(
                    Math.sin(2 * Math.PI * hz * n / (double) RATE) * amplitude * 32767);
            for (int c = 0; c < channels; c++) s[n * channels + c] = v;
        }
        return s;
    }

    static void sleep(int ms) {
        try {
            Thread.sleep(ms);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        AudioManager am = (AudioManager) getSystemService(Context.AUDIO_SERVICE);
        new Thread(() -> {
            try {
                run(am);
            } catch (Throwable t) {
                report("failed " + t);
                Log.e(TAG, "audio test failed", t);
            }
        }, "audio-test").start();
        finish();
    }

    void run(AudioManager am) {
        report("output rate " + am.getProperty(AudioManager.PROPERTY_OUTPUT_SAMPLE_RATE)
                + " frames " + am.getProperty(AudioManager.PROPERTY_OUTPUT_FRAMES_PER_BUFFER));
        for (AudioDeviceInfo d : am.getDevices(AudioManager.GET_DEVICES_OUTPUTS)) {
            report("output device type " + d.getType() + " id " + d.getId()
                    + " name " + d.getProductName());
        }
        for (AudioDeviceInfo d : am.getDevices(AudioManager.GET_DEVICES_INPUTS)) {
            report("input device type " + d.getType() + " id " + d.getId());
        }
        report("music volume " + am.getStreamVolume(AudioManager.STREAM_MUSIC) + " of "
                + am.getStreamMaxVolume(AudioManager.STREAM_MUSIC));
        AudioAttributes media = new AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                .build();
        AudioFocusRequest request = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                .setAudioAttributes(media)
                .setOnAudioFocusChangeListener(c -> report("focus change " + c))
                .build();
        int focus = am.requestAudioFocus(request);
        report("focus " + focus);
        sleep(300);

        // 1. Streaming.
        AudioFormat fmt = new AudioFormat.Builder()
                .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                .setSampleRate(RATE)
                .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO)
                .build();
        int min = AudioTrack.getMinBufferSize(RATE, AudioFormat.CHANNEL_OUT_STEREO,
                AudioFormat.ENCODING_PCM_16BIT);
        AudioTrack t = new AudioTrack.Builder()
                .setAudioAttributes(media)
                .setAudioFormat(fmt)
                .setBufferSizeInBytes(4 * min)
                .setTransferMode(AudioTrack.MODE_STREAM)
                .build();
        report("track state " + t.getState() + " min buffer " + min + " buffer frames "
                + t.getBufferSizeInFrames());
        int frames = RATE * 800 / 1000;
        short[] pcm = sine(440, frames, 2, 0.05f);
        t.play();
        report("track playing");
        int half = pcm.length / 2;
        int w1 = t.write(pcm, 0, half);
        AudioTimestamp ts = new AudioTimestamp();
        long latencyMs = -1;
        if (t.getTimestamp(ts)) {
            long now = System.nanoTime();
            long queued = half / 2 - ts.framePosition;
            latencyMs = (queued * 1000L / RATE) - (now - ts.nanoTime) / 1000000L;
        }
        int w2 = t.write(pcm, half, pcm.length - half);
        t.stop();
        long until = SystemClock.elapsedRealtime() + 3000;
        while (t.getPlaybackHeadPosition() < frames && SystemClock.elapsedRealtime() < until) {
            sleep(10);
        }
        report("track done wrote " + (w1 + w2) + " position " + t.getPlaybackHeadPosition()
                + " underruns " + t.getUnderrunCount() + " timestamp latency " + latencyMs + " ms");
        t.release();
        sleep(400);

        // 2. Static.
        int sframes = RATE * 400 / 1000;
        short[] beep = sine(880, sframes, 1, 0.05f);
        AudioTrack s = new AudioTrack.Builder()
                .setAudioAttributes(media)
                .setAudioFormat(new AudioFormat.Builder()
                        .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                        .setSampleRate(RATE)
                        .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
                        .build())
                .setBufferSizeInBytes(sframes * 2)
                .setTransferMode(AudioTrack.MODE_STATIC)
                .build();
        int sw = s.write(beep, 0, beep.length);
        s.play();
        until = SystemClock.elapsedRealtime() + 3000;
        while (s.getPlaybackHeadPosition() < sframes && SystemClock.elapsedRealtime() < until) {
            sleep(10);
        }
        report("static done wrote " + sw + " position " + s.getPlaybackHeadPosition());
        s.stop();
        s.release();
        sleep(400);

        // 3. AAudio.
        report("aaudio " + aaudioTone(660, 800));
        sleep(400);

        // 4. ToneGenerator.
        ToneGenerator g = new ToneGenerator(AudioManager.STREAM_MUSIC, 10);
        boolean started = g.startTone(ToneGenerator.TONE_DTMF_5, 300);
        sleep(500);
        g.release();
        report("tone " + started);
        report("abandon " + am.abandonAudioFocusRequest(request));
        report("done");
    }
}
