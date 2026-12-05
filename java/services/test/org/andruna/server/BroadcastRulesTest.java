package org.andruna.server;

import java.util.List;

/** Host test of BroadcastRules: implicit broadcasts, protected and sticky senders. */
public final class BroadcastRulesTest {
    private static void check(boolean ok, String what) {
        if (!ok) {
            throw new AssertionError(what);
        }
    }

    public static void main(String[] args) {
        final String custom = "org.example.action.SYNC";
        final String boot = "android.intent.action.BOOT_COMPLETED";
        final int include = BroadcastRules.FLAG_RECEIVER_INCLUDE_BACKGROUND;
        final int exclude = BroadcastRules.FLAG_RECEIVER_EXCLUDE_BACKGROUND;

        // A running process gets every implicit broadcast its receivers match.
        check(BroadcastRules.implicitReachesManifest(custom, 0, 34, true), "running");
        check(BroadcastRules.implicitReachesManifest(custom, exclude, 34, true),
                "running, exclude flag");
        // Not running, API 26 or higher: only exceptions and the include flag.
        check(!BroadcastRules.implicitReachesManifest(custom, 0, 34, false), "custom, API 34");
        check(!BroadcastRules.implicitReachesManifest(custom, 0, 26, false), "custom, API 26");
        check(BroadcastRules.implicitReachesManifest(boot, 0, 34, false), "boot, API 34");
        check(BroadcastRules.implicitReachesManifest("android.intent.action.LOCALE_CHANGED", 0,
                34, false), "locale");
        check(BroadcastRules.implicitReachesManifest(custom, include, 34, false), "include flag");
        check(!BroadcastRules.implicitReachesManifest(boot, exclude, 34, false), "exclude flag");
        check(!BroadcastRules.implicitReachesManifest(null, 0, 34, false), "no action");
        // Below API 26: every implicit broadcast.
        check(BroadcastRules.implicitReachesManifest(custom, 0, 25, false), "API 25");
        check(!BroadcastRules.implicitReachesManifest(custom, exclude, 25, false),
                "API 25, exclude flag");
        // Android's own actions only; no action of an app is exempt.
        for (String a : BroadcastRules.EXEMPT) {
            check(a.startsWith("android."), "exempt " + a);
        }

        // Protected broadcasts: the system may, apps may not.
        List<String> prot = List.of("android.intent.action.BOOT_COMPLETED",
                "android.intent.action.SCREEN_ON");
        check(BroadcastRules.maySend(boot, 1000, prot), "system sends a protected one");
        check(BroadcastRules.maySend(boot, 0, prot), "root sends a protected one");
        check(!BroadcastRules.maySend(boot, 10_001, prot), "app sends a protected one");
        check(BroadcastRules.maySend(custom, 10_001, prot), "app sends its own");
        check(BroadcastRules.maySend(null, 10_001, prot), "no action");
        check(BroadcastRules.maySend(boot, 10_001, null), "no list");

        // Sticky broadcasts: the system, or BROADCAST_STICKY.
        check(BroadcastRules.maySendSticky(1000, false), "system sticky");
        check(BroadcastRules.maySendSticky(10_001, true), "app with BROADCAST_STICKY");
        check(!BroadcastRules.maySendSticky(10_001, false), "app without BROADCAST_STICKY");
        System.out.println("BroadcastRulesTest: ok");
    }
}
