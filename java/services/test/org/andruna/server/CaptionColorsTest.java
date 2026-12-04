package org.andruna.server;

import java.util.ArrayList;
import java.util.List;

/** Host test of CaptionColors: the color choice and the coalescing. */
public final class CaptionColorsTest {
    private static void check(boolean ok, String what) {
        if (!ok) {
            throw new AssertionError(what);
        }
    }

    public static void main(String[] args) throws Exception {
        // An opaque status bar color wins.
        check(CaptionColors.pick(0xFF6A1B9A, 0xFF3F51B5) == 0x6A1B9A, "status bar");
        // Transparent or translucent: the primary color.
        check(CaptionColors.pick(0x00000000, 0xFF3F51B5) == 0x3F51B5, "transparent");
        check(CaptionColors.pick(0x80FF0000, 0xFF3F51B5) == 0x3F51B5, "translucent");
        // Neither: the Windows style.
        check(CaptionColors.pick(0, 0) == CaptionColors.NONE, "none");
        check(CaptionColors.pick(0x40FFFFFF, 0x80000000) == CaptionColors.NONE, "no opaque");
        // Black is a color.
        check(CaptionColors.pick(0xFF000000, 0) == 0, "black");
        check(CaptionColors.line("a.b", 0x00897B).equals("caption a.b 00897B"), "line");
        check(CaptionColors.line("a.b", CaptionColors.NONE).equals("caption a.b -"), "line none");

        // Many reports within the delay: one line, the last color.
        List<String> lines = new ArrayList<>();
        CaptionColors c = new CaptionColors(l -> {
            synchronized (lines) {
                lines.add(l);
                lines.notifyAll();
            }
        });
        for (int i = 0; i < 100; i++) {
            c.report("org.example", 0x100000 + i);
        }
        c.report("org.other", CaptionColors.NONE);
        long end = System.currentTimeMillis() + 5000;
        synchronized (lines) {
            while (lines.size() < 2 && System.currentTimeMillis() < end) {
                lines.wait(100);
            }
        }
        Thread.sleep(3 * CaptionColors.DELAY_MS);
        synchronized (lines) {
            check(lines.size() == 2, "coalesced to " + lines);
            check(lines.contains("caption org.example 100063"), "last color: " + lines);
            check(lines.contains("caption org.other -"), "other package: " + lines);
        }
        // A later report is sent again.
        c.report("org.example", 0x123456);
        end = System.currentTimeMillis() + 5000;
        synchronized (lines) {
            while (lines.size() < 3 && System.currentTimeMillis() < end) {
                lines.wait(100);
            }
            check(lines.size() == 3 && lines.get(2).equals("caption org.example 123456"),
                    "later report: " + lines);
        }
        System.out.println("CaptionColorsTest: ok");
    }
}
