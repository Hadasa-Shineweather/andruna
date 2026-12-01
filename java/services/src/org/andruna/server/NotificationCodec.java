package org.andruna.server;

import java.nio.charset.StandardCharsets;

/**
 * The notification lines the system server writes on sysd's control
 * channel (ADR 0096): plain Java with no framework types, so the host test
 * checks it against crates/andruna-sysd/tests/golden/v1-notify.txt, which
 * sysd's parser (crates/andruna-sysd/src/framework.rs) reads too.
 *
 * <pre>
 * notify &lt;package&gt; &lt;id&gt; &lt;tag&gt; &lt;channel&gt; &lt;importance&gt; &lt;activity&gt; &lt;title&gt; &lt;text&gt; &lt;icon&gt;
 * unnotify &lt;package&gt; &lt;id&gt; &lt;tag&gt;
 * toast &lt;package&gt; &lt;text&gt; &lt;duration ms&gt;
 * </pre>
 *
 * <p>Words are separated by one space. {@code package} is a package name,
 * {@code id} a decimal {@code int}, {@code importance} the channel's
 * importance (0 to 5, Android's {@code NotificationManager.IMPORTANCE_*}),
 * {@code activity} the content intent's activity class or {@code -}. The
 * free-text words ({@code tag}, {@code channel}, {@code title},
 * {@code text}) are their UTF-8 bytes in lower-case hex, {@code -} for an
 * empty one; {@code icon} is a PNG in hex or {@code -}.
 */
public final class NotificationCodec {
    /** Longest title, in UTF-8 bytes; longer ones are cut at a character. */
    public static final int MAX_TITLE = 1024;
    /** Longest text, in UTF-8 bytes. */
    public static final int MAX_TEXT = 4096;
    /** Longest tag and channel id, in UTF-8 bytes (beyond: not sent). */
    public static final int MAX_ID = 1024;
    /** Largest icon PNG sent; a larger one is left out. */
    public static final int MAX_ICON = 64 * 1024;

    private static final char[] HEX = "0123456789abcdef".toCharArray();

    private NotificationCodec() {}

    /** A posted notification, as sysd shows it. */
    public static final class Posted {
        public final String pkg;
        public final int id;
        public final String tag;
        public final String channel;
        public final int importance;
        public final String activity;
        public final String title;
        public final String text;
        public final byte[] iconPng;

        public Posted(String pkg, int id, String tag, String channel, int importance,
                String activity, String title, String text, byte[] iconPng) {
            this.pkg = pkg;
            this.id = id;
            this.tag = tag;
            this.channel = channel;
            this.importance = importance;
            this.activity = activity;
            this.title = title;
            this.text = text;
            this.iconPng = iconPng;
        }
    }

    /** The {@code notify} line (no prefix, no newline). */
    public static String notifyLine(Posted p) {
        StringBuilder b = new StringBuilder("notify ");
        b.append(p.pkg).append(' ').append(p.id).append(' ');
        b.append(word(p.tag, MAX_ID)).append(' ');
        b.append(word(p.channel, MAX_ID)).append(' ');
        b.append(Math.max(0, Math.min(5, p.importance))).append(' ');
        b.append(isClassName(p.activity) ? p.activity : "-").append(' ');
        b.append(word(p.title, MAX_TITLE)).append(' ');
        b.append(word(p.text, MAX_TEXT)).append(' ');
        byte[] icon = p.iconPng;
        b.append(icon != null && icon.length > 0 && icon.length <= MAX_ICON && isPng(icon)
                ? hex(icon) : "-");
        return b.toString();
    }

    /** The {@code unnotify} line. */
    public static String unnotifyLine(String pkg, int id, String tag) {
        return "unnotify " + pkg + " " + id + " " + word(tag, MAX_ID);
    }

    /** The {@code toast} line of a text toast shown for {@code durationMs}. */
    public static String toastLine(String pkg, String text, int durationMs) {
        return "toast " + pkg + " " + word(text, MAX_TEXT) + " " + Math.max(0, durationMs);
    }

    /** Whether a package name can be written as one word. */
    public static boolean isPackageName(String s) {
        if (s == null || s.isEmpty() || s.length() > 255) {
            return false;
        }
        for (String seg : s.split("\\.", -1)) {
            if (seg.isEmpty() || !Character.isLetter(seg.charAt(0)) || seg.charAt(0) > 0x7f) {
                return false;
            }
            for (int i = 1; i < seg.length(); i++) {
                char c = seg.charAt(i);
                if (c > 0x7f || !(Character.isLetterOrDigit(c) || c == '_')) {
                    return false;
                }
            }
        }
        return true;
    }

    /** A fully qualified Java class name (an activity), ASCII. */
    static boolean isClassName(String s) {
        if (s == null || s.isEmpty() || s.length() > 255) {
            return false;
        }
        for (String seg : s.split("\\.", -1)) {
            if (seg.isEmpty()) {
                return false;
            }
            char c0 = seg.charAt(0);
            if (c0 > 0x7f || !(Character.isLetter(c0) || c0 == '_' || c0 == '$')) {
                return false;
            }
            for (int i = 1; i < seg.length(); i++) {
                char c = seg.charAt(i);
                if (c > 0x7f || !(Character.isLetterOrDigit(c) || c == '_' || c == '$')) {
                    return false;
                }
            }
        }
        return true;
    }

    static boolean isPng(byte[] b) {
        return b.length >= 8 && (b[0] & 0xff) == 0x89 && b[1] == 'P' && b[2] == 'N' && b[3] == 'G'
                && b[4] == 0x0d && b[5] == 0x0a && b[6] == 0x1a && b[7] == 0x0a;
    }

    /** A free-text word: UTF-8 hex, cut to {@code max} bytes at a character; "-" when empty. */
    static String word(String s, int max) {
        if (s == null || s.isEmpty()) {
            return "-";
        }
        byte[] u = s.getBytes(StandardCharsets.UTF_8);
        int n = u.length;
        if (n > max) {
            n = max;
            // Do not cut inside a UTF-8 sequence.
            while (n > 0 && (u[n] & 0xc0) == 0x80) {
                n--;
            }
        }
        if (n == 0) {
            return "-";
        }
        return hex(u, n);
    }

    static String hex(byte[] b) {
        return hex(b, b.length);
    }

    private static String hex(byte[] b, int n) {
        char[] out = new char[n * 2];
        for (int i = 0; i < n; i++) {
            out[2 * i] = HEX[(b[i] >> 4) & 0xf];
            out[2 * i + 1] = HEX[b[i] & 0xf];
        }
        return new String(out);
    }
}
