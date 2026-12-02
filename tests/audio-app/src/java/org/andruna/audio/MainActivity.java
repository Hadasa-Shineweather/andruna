package org.andruna.audio;

import android.app.Activity;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.media.AudioAttributes;
import android.media.AudioDeviceInfo;
import android.media.AudioFocusRequest;
import android.media.AudioFormat;
import android.media.AudioManager;
import android.media.AudioTimestamp;
import android.media.AudioTrack;
import android.media.MediaPlayer;
import android.media.SoundPool;
import android.media.ToneGenerator;
import android.os.Bundle;
import android.os.SystemClock;
import android.util.Log;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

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
 *   <li>DTMF 5 on a ToneGenerator;</li>
 *   <li>a 990 Hz tone from a WAV file (written to the cache directory) on a
 *       SoundPool, reporting its load status;</li>
 *   <li>a 1210 Hz tone on an OpenSL ES buffer queue player (libaudiotest.so),
 *       reporting its buffer callbacks and position;</li>
 *   <li>a 1430 Hz WAV file on a MediaPlayer, reporting its duration and
 *       completion;</li>
 *   <li>an MP3 asset (1650 Hz) on a SoundPool and an Ogg Vorbis asset
 *       (1000 Hz) on a MediaPlayer;</li>
 *   <li>the alarm stream at 4 of 7: a VOLUME_CHANGED_ACTION broadcast, then
 *       a 600 Hz alarm tone at amplitude 0.2 on an AudioTrack and a 900 Hz
 *       one on AAudio, which play at that stream's gain;</li>
 *   <li>a 6 s 520 Hz media tone on an AudioTrack and a 760 Hz one on AAudio
 *       while it holds focus, during which the test starts
 *       tests/audio-duck-app (a transient focus request that may duck): both
 *       are ducked, then restored;</li>
 *   <li>a VOLUME_CHANGED_ACTION broadcast for the media stream when the
 *       test changes Windows' output volume.</li>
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

    /** Plays `hz` for `ms` on AAudio with `usage` at `amplitude`; 0 or an error. */
    static native int aaudioPlay(int hz, int ms, int usage, float amplitude);

    /** Plays `hz` for `ms` on an OpenSL ES buffer queue player. */
    static native String openslTone(int hz, int ms);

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

    /** A 16-bit mono WAV file of `ms` of `hz` at 22050 Hz. */
    static File wav(File dir, int hz, int ms) throws IOException {
        return wav(dir, "tone.wav", hz, ms);
    }

    static File wav(File dir, String name, int hz, int ms) throws IOException {
        int rate = 22050;
        int frames = rate * ms / 1000;
        ByteBuffer b = ByteBuffer.allocate(44 + 2 * frames).order(ByteOrder.LITTLE_ENDIAN);
        b.put("RIFF".getBytes()).putInt(36 + 2 * frames).put("WAVEfmt ".getBytes())
                .putInt(16).putShort((short) 1).putShort((short) 1).putInt(rate)
                .putInt(2 * rate).putShort((short) 2).putShort((short) 16)
                .put("data".getBytes()).putInt(2 * frames);
        for (int n = 0; n < frames; n++) {
            b.putShort((short) Math.round(Math.sin(2 * Math.PI * hz * n / rate) * 0.05 * 32767));
        }
        File f = new File(dir, name);
        try (FileOutputStream o = new FileOutputStream(f)) {
            o.write(b.array());
        }
        return f;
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
        sleep(400);

        // 5. SoundPool.
        try {
            File f = wav(getCacheDir(), 990, 400);
            SoundPool pool = new SoundPool.Builder().setMaxStreams(2).setAudioAttributes(media)
                    .build();
            CountDownLatch loaded = new CountDownLatch(1);
            int[] status = {-1};
            pool.setOnLoadCompleteListener((p, id, st) -> {
                status[0] = st;
                loaded.countDown();
            });
            int id = pool.load(f.getPath(), 1);
            boolean done = loaded.await(5, TimeUnit.SECONDS);
            int stream = pool.play(id, 1f, 1f, 1, 0, 1f);
            report("soundpool loaded " + done + " status " + status[0] + " stream " + stream);
            sleep(700);
            pool.release();
        } catch (IOException | InterruptedException e) {
            report("soundpool failed " + e);
        }
        sleep(400);

        // 6. OpenSL ES.
        report("opensl " + openslTone(1210, 600));
        sleep(400);

        // 7. MediaPlayer.
        try {
            File f = wav(getCacheDir(), "media.wav", 1430, 500);
            MediaPlayer mp = new MediaPlayer();
            mp.setAudioAttributes(media);
            mp.setDataSource(f.getPath());
            mp.prepare();
            CountDownLatch completed = new CountDownLatch(1);
            mp.setOnCompletionListener(m -> completed.countDown());
            mp.start();
            boolean done = completed.await(5, TimeUnit.SECONDS);
            report("mediaplayer duration " + mp.getDuration() + " completed " + done
                    + " playing " + mp.isPlaying());
            mp.release();
        } catch (IOException | InterruptedException e) {
            report("mediaplayer failed " + e);
        }
        sleep(400);

        // 8. Compressed assets.
        try {
            SoundPool pool = new SoundPool.Builder().setMaxStreams(1).setAudioAttributes(media)
                    .build();
            CountDownLatch loaded = new CountDownLatch(1);
            int[] status = {-1};
            pool.setOnLoadCompleteListener((p, id, st) -> {
                status[0] = st;
                loaded.countDown();
            });
            int id = pool.load(getAssets().openFd("tone1650.mp3"), 1);
            boolean done = loaded.await(5, TimeUnit.SECONDS);
            int stream = pool.play(id, 1f, 1f, 1, 0, 1f);
            report("mp3 soundpool loaded " + done + " status " + status[0] + " stream " + stream);
            sleep(700);
            pool.release();
        } catch (IOException | InterruptedException e) {
            report("mp3 soundpool failed " + e);
        }
        sleep(300);
        MediaPlayer ogg = new MediaPlayer();
        try {
            android.content.res.AssetFileDescriptor afd = getAssets().openFd("tone.ogg");
            ogg.setDataSource(afd.getFileDescriptor(), afd.getStartOffset(), afd.getLength());
            ogg.prepare();
            CountDownLatch oggDone = new CountDownLatch(1);
            ogg.setOnCompletionListener(m -> oggDone.countDown());
            ogg.start();
            boolean finished = false;
            try {
                finished = oggDone.await(5, TimeUnit.SECONDS);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
            report("ogg played duration " + ogg.getDuration() + " completed " + finished);
        } catch (IOException e) {
            report("ogg failed IOException " + e.getMessage());
        }
        ogg.release();
        sleep(300);

        // 9. The alarm stream's volume: a broadcast (the hidden but widely
        // used VOLUME_CHANGED_ACTION, by its name as apps register it), then
        // its gain.
        CountDownLatch changed = new CountDownLatch(1);
        int[] seen = {-1, -1, -1};
        BroadcastReceiver r = new BroadcastReceiver() {
            @Override
            public void onReceive(Context c, Intent i) {
                int s = i.getIntExtra("android.media.EXTRA_VOLUME_STREAM_TYPE", -1);
                if (s == AudioManager.STREAM_ALARM) {
                    seen[0] = s;
                    seen[1] = i.getIntExtra("android.media.EXTRA_VOLUME_STREAM_VALUE", -1);
                    seen[2] = i.getIntExtra("android.media.EXTRA_PREV_VOLUME_STREAM_VALUE", -1);
                    changed.countDown();
                }
            }
        };
        registerReceiver(r, new IntentFilter("android.media.VOLUME_CHANGED_ACTION"),
                Context.RECEIVER_EXPORTED);
        int before = am.getStreamVolume(AudioManager.STREAM_ALARM);
        am.setStreamVolume(AudioManager.STREAM_ALARM, before == 4 ? 5 : 4, 0);
        am.setStreamVolume(AudioManager.STREAM_ALARM, 4, 0);
        boolean got = false;
        try {
            got = changed.await(5, TimeUnit.SECONDS);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
        report("volume broadcast " + got + " stream " + seen[0] + " value "
                + am.getStreamVolume(AudioManager.STREAM_ALARM));
        unregisterReceiver(r);
        AudioAttributes alarm = new AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_ALARM)
                .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                .build();
        int aframes = RATE * 400 / 1000;
        short[] apcm = sine(600, aframes, 2, 0.2f);
        AudioTrack at = new AudioTrack.Builder().setAudioAttributes(alarm).setAudioFormat(fmt)
                .setBufferSizeInBytes(4 * min).setTransferMode(AudioTrack.MODE_STREAM).build();
        sleep(300);  // the volume multiplier arrives one-way
        at.play();
        at.write(apcm, 0, apcm.length);
        at.stop();
        sleep(600);
        at.release();
        report("alarm tone played");
        sleep(400);
        // The same on AAudio: a native player, scaled by the service too.
        report("aaudio alarm " + aaudioPlay(900, 400, AudioAttributes.USAGE_ALARM, 0.2f));
        sleep(400);

        // 10. Ducking: a long media tone while another app takes focus.
        int lframes = RATE * 6;
        short[] lpcm = sine(520, lframes, 2, 0.05f);
        AudioTrack lt = new AudioTrack.Builder().setAudioAttributes(media).setAudioFormat(fmt)
                .setBufferSizeInBytes(4 * min).setTransferMode(AudioTrack.MODE_STREAM).build();
        am.requestAudioFocus(request);
        // An AAudio media stream of the same app at 760 Hz alongside.
        Thread native760 = new Thread(() ->
                aaudioPlay(760, 6000, AudioAttributes.USAGE_MEDIA, 0.05f), "aaudio-long");
        lt.play();
        native760.start();
        report("long tone started");
        lt.write(lpcm, 0, lpcm.length);
        try {
            native760.join();
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
        lt.stop();
        sleep(400);
        lt.release();
        report("long tone done");

        report("abandon " + am.abandonAudioFocusRequest(request));

        // 11. The media volume changed in Windows (the test changes the
        // output's volume by one step): a VOLUME_CHANGED_ACTION broadcast.
        CountDownLatch music = new CountDownLatch(1);
        int[] mv = {-1, -1};
        BroadcastReceiver mr = new BroadcastReceiver() {
            @Override
            public void onReceive(Context c, Intent i) {
                if (i.getIntExtra("android.media.EXTRA_VOLUME_STREAM_TYPE", -1)
                        == AudioManager.STREAM_MUSIC) {
                    mv[0] = i.getIntExtra("android.media.EXTRA_PREV_VOLUME_STREAM_VALUE", -1);
                    mv[1] = i.getIntExtra("android.media.EXTRA_VOLUME_STREAM_VALUE", -1);
                    music.countDown();
                }
            }
        };
        registerReceiver(mr, new IntentFilter("android.media.VOLUME_CHANGED_ACTION"),
                Context.RECEIVER_EXPORTED);
        report("waiting for the music volume");
        boolean heard = false;
        try {
            heard = music.await(15, TimeUnit.SECONDS);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
        unregisterReceiver(mr);
        report("music volume broadcast " + heard + " from " + mv[0] + " to " + mv[1]);
        report("done");
    }
}
