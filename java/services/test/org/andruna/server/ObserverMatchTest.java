package org.andruna.server;

import java.util.List;

/**
 * Host test of {@link ObserverMatch}: the observer rules of Android's
 * ContentService. Run by {@code python java/services/build.py --test};
 * exits 1 on a failure.
 */
public final class ObserverMatchTest {
    private static int sFailures;

    private static void check(boolean ok, String what) {
        if (!ok) {
            sFailures++;
            System.out.println("FAIL " + what);
        }
    }

    public static void main(String[] args) {
        List<String> settings = List.of("settings");
        List<String> system = List.of("settings", "system");
        List<String> font = List.of("settings", "system", "font_scale");
        List<String> other = List.of("media", "external");

        check(ObserverMatch.matches(system, false, system, false), "the same URI");
        check(ObserverMatch.matches(font, false, system, false),
                "an observer below the changed URI is told");
        check(!ObserverMatch.matches(settings, false, system, false),
                "an observer above, without descendants, is not told");
        check(ObserverMatch.matches(settings, true, font, false),
                "an observer above, with descendants, is told");
        check(!ObserverMatch.matches(system, true, system, true),
                "skip: an observer of descendants at the URI itself is skipped");
        check(ObserverMatch.matches(system, false, system, true),
                "skip: an observer without descendants is still told");
        check(!ObserverMatch.matches(other, true, system, false), "another authority");
        check(!ObserverMatch.matches(List.of("settings", "sys"), true, system, false),
                "segments compare whole, not as string prefixes");
        System.out.println("ObserverMatchTest: " + (sFailures == 0 ? "ok" : sFailures + " failed"));
        System.exit(sFailures == 0 ? 0 : 1);
    }
}
