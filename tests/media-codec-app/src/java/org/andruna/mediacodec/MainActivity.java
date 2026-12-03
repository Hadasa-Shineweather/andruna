package org.andruna.mediacodec;

import android.app.Activity;
import android.content.res.AssetFileDescriptor;
import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaCodecList;
import android.media.MediaExtractor;
import android.media.MediaFormat;
import android.media.MediaPlayer;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.SystemClock;
import android.util.Log;

import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/**
 * MediaCodec, MediaExtractor, MediaCodecList and MediaPlayer (ADR 0150) on
 * assets/clip.mp4: 30 H.264 frames at 30 fps, 160x120, frame i a flat gray
 * whose luma is 16 + (30 + 6 i) * 219 / 255, and an AAC 1000 Hz tone, made
 * by `andruna-audio clip` with Windows' encoders. On start it reports:
 *
 * <ol>
 *   <li>the decoders MediaCodecList lists;</li>
 *   <li>the extractor's tracks;</li>
 *   <li>the video track decoded in synchronous mode to ByteBuffers: the
 *       frames, their times and how far each frame's luma is from its
 *       level;</li>
 *   <li>the audio track decoded in callback mode: the samples, the rate and
 *       the tone's frequency;</li>
 *   <li>createDecoderByType for a type no decoder has;</li>
 *   <li>the clip on a MediaPlayer (no Surface): duration, video size and
 *       the time to completion.</li>
 * </ol>
 *
 * Each report is logged at warning level (which sysd keeps), prefixed
 * "mc: "; crates/andruna-sysd/tests/media_codec_app.rs reads them.
 */
public class MainActivity extends Activity {
    static final String TAG = "MediaCodecApp";
    static final long TIMEOUT_US = 10000;

    static void report(String s) {
        Log.w(TAG, "mc: " + s);
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        new Thread(() -> {
            try {
                run();
                report("done");
            } catch (Throwable e) {
                Log.w(TAG, "mc: failed " + e, e);
            }
            finish();
        }, "media-test").start();
    }

    void run() throws Exception {
        listCodecs();
        MediaExtractor ex = open();
        int video = -1, audio = -1;
        StringBuilder tracks = new StringBuilder();
        for (int i = 0; i < ex.getTrackCount(); i++) {
            String mime = ex.getTrackFormat(i).getString(MediaFormat.KEY_MIME);
            tracks.append(' ').append(mime);
            if (mime.startsWith("video/") && video < 0) video = i;
            if (mime.startsWith("audio/") && audio < 0) audio = i;
        }
        report("tracks " + ex.getTrackCount() + tracks);
        ex.release();
        decodeVideo(video);
        decodeAudio(audio);
        unknownType();
        player();
    }

    MediaExtractor open() throws IOException {
        MediaExtractor ex = new MediaExtractor();
        try (AssetFileDescriptor fd = getAssets().openFd("clip.mp4")) {
            ex.setDataSource(fd.getFileDescriptor(), fd.getStartOffset(), fd.getLength());
        }
        return ex;
    }

    void listCodecs() {
        MediaCodecList list = new MediaCodecList(MediaCodecList.REGULAR_CODECS);
        List<String> types = new ArrayList<>();
        int encoders = 0;
        for (MediaCodecInfo info : list.getCodecInfos()) {
            if (info.isEncoder()) {
                encoders++;
                continue;
            }
            for (String t : info.getSupportedTypes()) types.add(t);
        }
        report("decoders " + types.size() + " encoders " + encoders + " avc "
                + types.contains("video/avc") + " aac " + types.contains("audio/mp4a-latm"));
        MediaFormat f = MediaFormat.createVideoFormat("video/avc", 160, 120);
        report("find avc " + (list.findDecoderForFormat(f) != null));
    }

    /** Synchronous mode, ByteBuffer output. */
    void decodeVideo(int track) throws Exception {
        MediaExtractor ex = open();
        ex.selectTrack(track);
        MediaFormat format = ex.getTrackFormat(track);
        MediaCodec c = MediaCodec.createDecoderByType(format.getString(MediaFormat.KEY_MIME));
        c.configure(format, null, null, 0);
        c.start();
        MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
        boolean inputDone = false;
        int frames = 0, formatChanges = 0;
        long first = -1, last = -1;
        boolean timesOk = true;
        double worst = 0;
        int stride = 160, sliceHeight = 120, width = 160, height = 120;
        long end = SystemClock.uptimeMillis() + 20000;
        while (SystemClock.uptimeMillis() < end) {
            if (!inputDone) {
                int in = c.dequeueInputBuffer(TIMEOUT_US);
                if (in >= 0) {
                    ByteBuffer b = c.getInputBuffer(in);
                    int n = ex.readSampleData(b, 0);
                    if (n < 0) {
                        c.queueInputBuffer(in, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM);
                        inputDone = true;
                    } else {
                        c.queueInputBuffer(in, 0, n, ex.getSampleTime(), 0);
                        ex.advance();
                    }
                }
            }
            int out = c.dequeueOutputBuffer(info, TIMEOUT_US);
            if (out == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                MediaFormat f = c.getOutputFormat();
                formatChanges++;
                width = f.getInteger(MediaFormat.KEY_WIDTH);
                height = f.getInteger(MediaFormat.KEY_HEIGHT);
                stride = f.containsKey(MediaFormat.KEY_STRIDE) ? f.getInteger(MediaFormat.KEY_STRIDE) : width;
                sliceHeight = f.containsKey(MediaFormat.KEY_SLICE_HEIGHT)
                        ? f.getInteger(MediaFormat.KEY_SLICE_HEIGHT) : height;
                report("video format " + width + "x" + height + " stride " + stride + " slice "
                        + sliceHeight + " color " + f.getInteger(MediaFormat.KEY_COLOR_FORMAT));
            } else if (out >= 0) {
                if (info.size > 0) {
                    ByteBuffer b = c.getOutputBuffer(out);
                    long expected = frames * 1000000L / 30;
                    if (Math.abs(info.presentationTimeUs - expected) > 1000) timesOk = false;
                    if (first < 0) first = info.presentationTimeUs;
                    last = info.presentationTimeUs;
                    int y = b.get(info.offset + (height / 2) * stride + width / 2) & 0xff;
                    double want = 16.0 + (30 + (frames % 30) * 6) * 219.0 / 255.0;
                    worst = Math.max(worst, Math.abs(y - want));
                    frames++;
                }
                c.releaseOutputBuffer(out, false);
                if ((info.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) break;
            }
        }
        c.stop();
        c.release();
        ex.release();
        report("video frames " + frames + " first " + first + " last " + last + " times "
                + (timesOk ? "ok" : "wrong") + " luma error " + Math.round(worst) + " format changes "
                + formatChanges);
    }

    /** Callback mode on a handler thread. */
    void decodeAudio(int track) throws Exception {
        MediaExtractor ex = open();
        ex.selectTrack(track);
        MediaFormat format = ex.getTrackFormat(track);
        MediaCodec c = MediaCodec.createDecoderByType(format.getString(MediaFormat.KEY_MIME));
        HandlerThread ht = new HandlerThread("codec-callbacks");
        ht.start();
        CountDownLatch done = new CountDownLatch(1);
        final int[] rate = {0}, channels = {0};
        final long[] samples = {0}, crossings = {0}, lastTime = {-1};
        final short[] prev = {0};
        final boolean[] timesOk = {true};
        c.setCallback(new MediaCodec.Callback() {
            @Override
            public void onInputBufferAvailable(MediaCodec codec, int index) {
                if (done.getCount() == 0) return;
                ByteBuffer b = codec.getInputBuffer(index);
                int n = ex.readSampleData(b, 0);
                if (n < 0) {
                    codec.queueInputBuffer(index, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM);
                } else {
                    codec.queueInputBuffer(index, 0, n, ex.getSampleTime(), 0);
                    ex.advance();
                }
            }

            @Override
            public void onOutputBufferAvailable(MediaCodec codec, int index, MediaCodec.BufferInfo info) {
                ByteBuffer b = codec.getOutputBuffer(index);
                if (info.size > 0 && channels[0] > 0) {
                    if (info.presentationTimeUs <= lastTime[0]) timesOk[0] = false;
                    lastTime[0] = info.presentationTimeUs;
                    b.order(ByteOrder.LITTLE_ENDIAN);
                    int n = info.size / 2 / channels[0];
                    for (int i = 0; i < n; i++) {
                        short s = b.getShort(info.offset + i * 2 * channels[0]);
                        if (prev[0] < 0 && s >= 0) crossings[0]++;
                        prev[0] = s;
                    }
                    samples[0] += n;
                }
                codec.releaseOutputBuffer(index, false);
                if ((info.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) done.countDown();
            }

            @Override
            public void onError(MediaCodec codec, MediaCodec.CodecException e) {
                report("audio error " + e);
                done.countDown();
            }

            @Override
            public void onOutputFormatChanged(MediaCodec codec, MediaFormat f) {
                rate[0] = f.getInteger(MediaFormat.KEY_SAMPLE_RATE);
                channels[0] = f.getInteger(MediaFormat.KEY_CHANNEL_COUNT);
            }
        }, new Handler(ht.getLooper()));
        c.configure(format, null, null, 0);
        c.start();
        boolean finished = done.await(20, TimeUnit.SECONDS);
        // Stopped on the callbacks' thread, so no callback runs meanwhile.
        CountDownLatch released = new CountDownLatch(1);
        new Handler(ht.getLooper()).post(() -> {
            c.stop();
            c.release();
            released.countDown();
        });
        released.await(10, TimeUnit.SECONDS);
        ht.quitSafely();
        ex.release();
        long hz = rate[0] > 0 && samples[0] > 0 ? crossings[0] * rate[0] / samples[0] : 0;
        report("audio " + (finished ? "ended" : "timed out") + " rate " + rate[0] + " channels "
                + channels[0] + " samples " + samples[0] + " hz " + hz + " times "
                + (timesOk[0] ? "ok" : "wrong"));
    }

    void unknownType() {
        try {
            MediaCodec c = MediaCodec.createDecoderByType("video/x-andruna-none");
            c.release();
            report("unknown type created");
        } catch (IllegalArgumentException e) {
            report("unknown type IllegalArgumentException");
        } catch (IOException e) {
            report("unknown type IOException");
        }
    }

    void player() throws Exception {
        HandlerThread ht = new HandlerThread("player-events");
        ht.start();
        CountDownLatch prepared = new CountDownLatch(1), completed = new CountDownLatch(1);
        final int[] size = {-1, -1};
        final String[] error = {null};
        MediaPlayer[] holder = new MediaPlayer[1];
        new Handler(ht.getLooper()).post(() -> {
            MediaPlayer p = new MediaPlayer();
            holder[0] = p;
            p.setOnPreparedListener(mp -> prepared.countDown());
            p.setOnCompletionListener(mp -> completed.countDown());
            p.setOnVideoSizeChangedListener((mp, w, h) -> {
                size[0] = w;
                size[1] = h;
            });
            p.setOnErrorListener((mp, what, extra) -> {
                error[0] = what + "/" + extra;
                prepared.countDown();
                completed.countDown();
                return true;
            });
            try (AssetFileDescriptor fd = getAssets().openFd("clip.mp4")) {
                p.setDataSource(fd.getFileDescriptor(), fd.getStartOffset(), fd.getLength());
                p.prepareAsync();
            } catch (IOException e) {
                error[0] = e.toString();
                prepared.countDown();
                completed.countDown();
            }
        });
        prepared.await(20, TimeUnit.SECONDS);
        MediaPlayer p = holder[0];
        if (error[0] != null) {
            report("player error " + error[0]);
            ht.quitSafely();
            return;
        }
        report("player duration " + p.getDuration() + " size " + size[0] + "x" + size[1]);
        long t0 = SystemClock.uptimeMillis();
        p.start();
        Thread.sleep(300);
        int mid = p.getCurrentPosition();
        boolean done = completed.await(20, TimeUnit.SECONDS);
        long ms = SystemClock.uptimeMillis() - t0;
        report("player " + (done && error[0] == null ? "completed" : "not completed " + error[0])
                + " after " + ms + " position at 300 ms " + mid + " end " + p.getCurrentPosition());
        p.release();
        ht.quitSafely();
    }
}
