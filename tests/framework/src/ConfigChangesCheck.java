// build-with: java/services/src/org/andruna/server/ConfigChanges.java
// build-with: java/services/src/org/andruna/server/TaskConfig.java

import android.content.pm.ActivityInfo;
import android.content.pm.ApplicationInfo;
import android.content.res.Configuration;
import android.window.SizeConfigurationBuckets;

import org.andruna.server.ConfigChanges;
import org.andruna.server.TaskConfig;

/**
 * The system server's decisions for task window configuration changes
 * (ADR 0088) on the framework's own Configuration, ActivityInfo and
 * SizeConfigurationBuckets: relaunch or onConfigurationChanged for resizes,
 * window moves, monitor changes, android:configChanges and size buckets.
 * Run by crates/andruna-app/tests/run.rs with the services' sources
 * compiled in (tests/framework/build.py, "build-with").
 *
 * <p>Prints {@code PASS <check>} or {@code FAIL <check>: ...} and
 * {@code ALL PASSED} when every check passed.
 */
public class ConfigChangesCheck {
    private static int failures;

    static void check(String name, boolean ok, String detail) {
        if (ok) {
            System.out.println("PASS " + name);
        } else {
            failures++;
            System.out.println("FAIL " + name + ": " + detail);
        }
    }

    /** The global configuration of a 2880 x 1800 monitor at 150% (240 dpi). */
    static Configuration global(int density) {
        Configuration c = new Configuration();
        c.setToDefaults();
        c.densityDpi = density;
        c.screenWidthDp = 2880 * 160 / density;
        c.screenHeightDp = 1800 * 160 / density;
        c.smallestScreenWidthDp = Math.min(c.screenWidthDp, c.screenHeightDp);
        c.orientation = Configuration.ORIENTATION_LANDSCAPE;
        c.screenLayout = Configuration.SCREENLAYOUT_SIZE_XLARGE | Configuration.SCREENLAYOUT_LONG_NO
                | Configuration.SCREENLAYOUT_LAYOUTDIR_LTR;
        c.keyboard = Configuration.KEYBOARD_QWERTY;
        return c;
    }

    /**
     * A task-config line as sysd writes it (crates/andruna-sysd/src/
     * framework.rs task_config_line), for a window at (x, y) with a
     * content area of w x h pixels at {@code density}.
     */
    static TaskConfig task(int x, int y, int w, int h, int density) {
        int wdp = (w * 160 + density / 2) / density;
        int hdp = (h * 160 + density / 2) / density;
        int orientation = w > h ? Configuration.ORIENTATION_LANDSCAPE
                : Configuration.ORIENTATION_PORTRAIT;
        int size = Math.min(wdp, hdp) >= 720 ? Configuration.SCREENLAYOUT_SIZE_XLARGE
                : Math.min(wdp, hdp) >= 600 ? Configuration.SCREENLAYOUT_SIZE_LARGE
                : Configuration.SCREENLAYOUT_SIZE_NORMAL;
        int layout = size | Configuration.SCREENLAYOUT_LONG_NO
                | Configuration.SCREENLAYOUT_LAYOUTDIR_LTR;
        String line = "task-config com.example 0 " + density + " " + wdp + " " + hdp + " "
                + Math.min(wdp, hdp) + " " + orientation + " " + layout + " 17 1 2 1 1 1 2 1.0 "
                + x + "," + y + "," + (x + w) + "," + (y + h) + " "
                + x + "," + y + "," + (x + w) + "," + (y + h) + " 0,0,2880,1800 5";
        return TaskConfig.parse(line.split(" "), 2);
    }

    static ActivityInfo activity(int configChanges) {
        ActivityInfo a = new ActivityInfo();
        a.applicationInfo = new ApplicationInfo();
        a.applicationInfo.targetSdkVersion = 36;
        a.configChanges = configChanges;
        a.resizeMode = ActivityInfo.RESIZE_MODE_RESIZEABLE;
        return a;
    }

    static int decide(TaskConfig from, Configuration g1, TaskConfig to, Configuration g2,
            ActivityInfo info, SizeConfigurationBuckets b) {
        return ConfigChanges.decide(from.merged(g1), to.merged(g2), info, b);
    }

    public static void main(String[] args) {
        Configuration g = global(240);
        TaskConfig landscape = task(100, 100, 1200, 900, 240);
        TaskConfig portrait = task(100, 100, 900, 1200, 240);
        TaskConfig moved = task(400, 300, 1200, 900, 240);
        TaskConfig wider = task(100, 100, 1230, 900, 240);
        TaskConfig wide = task(100, 100, 1500, 900, 240);

        Configuration m = landscape.merged(g);
        check("task configuration over the display's", m.screenWidthDp == 800
                && m.screenHeightDp == 600 && m.smallestScreenWidthDp == 600
                && m.densityDpi == 240 && m.orientation == Configuration.ORIENTATION_LANDSCAPE
                && m.windowConfiguration.getBounds().width() == 1200
                && m.windowConfiguration.getWindowingMode() == 5
                && m.keyboard == Configuration.KEYBOARD_QWERTY
                && m.touchscreen == Configuration.TOUCHSCREEN_NOTOUCH,
                m.toString());

        ActivityInfo plain = activity(0);
        // The layout direction is the global configuration's, which
        // follows the system locales (ADR 0139): Hebrew stays right to left
        // under a task window whose line says LTR.
        Configuration he = global(240);
        he.setLocales(android.os.LocaleList.forLanguageTags("he-IL,en-US"));
        Configuration hm = landscape.merged(he);
        check("layout direction from the system locales",
                hm.getLayoutDirection() == android.view.View.LAYOUT_DIRECTION_RTL
                        && hm.getLocales().toLanguageTags().equals("he-IL,en-US")
                        && hm.screenWidthDp == 800,
                hm.toString());

        int d = decide(landscape, g, landscape, g, plain, null);
        check("same configuration: nothing", d == ConfigChanges.NONE, ConfigChanges.name(d));

        d = decide(landscape, g, moved, g, plain, null);
        int c = ConfigChanges.changes(landscape.merged(g), moved.merged(g), null);
        check("window moved: new configuration, no relaunch",
                d == ConfigChanges.CONFIGURATION_CHANGED && c == 0,
                ConfigChanges.name(d) + " " + Configuration.configurationDiffToString(c));

        d = decide(landscape, g, portrait, g, plain, null);
        c = ConfigChanges.changes(landscape.merged(g), portrait.merged(g), null);
        int want = ActivityInfo.CONFIG_ORIENTATION | ActivityInfo.CONFIG_SCREEN_SIZE;
        check("resized to portrait without configChanges: relaunch",
                d == ConfigChanges.RELAUNCH && (c & want) == want,
                ConfigChanges.name(d) + " " + Configuration.configurationDiffToString(c));

        ActivityInfo handles = activity(ActivityInfo.CONFIG_ORIENTATION
                | ActivityInfo.CONFIG_SCREEN_SIZE | ActivityInfo.CONFIG_SMALLEST_SCREEN_SIZE
                | ActivityInfo.CONFIG_SCREEN_LAYOUT);
        d = decide(landscape, g, portrait, g, handles, null);
        check("resized to portrait with configChanges: onConfigurationChanged",
                d == ConfigChanges.CONFIGURATION_CHANGED, ConfigChanges.name(d));

        ActivityInfo unused = activity(ActivityInfo.CONFIG_RESOURCES_UNUSED);
        d = decide(landscape, g, portrait, g, unused, null);
        check("resources unused: onConfigurationChanged",
                d == ConfigChanges.CONFIGURATION_CHANGED, ConfigChanges.name(d));

        // Resources for w900dp: a resize from 800 to 820 dp stays below it,
        // 800 to 1000 dp crosses it.
        Configuration q = new Configuration();
        q.unset();
        q.screenWidthDp = 900;
        SizeConfigurationBuckets buckets = new SizeConfigurationBuckets(new Configuration[] {q});
        d = decide(landscape, g, wider, g, plain, buckets);
        check("size change within the app's buckets: no relaunch",
                d == ConfigChanges.CONFIGURATION_CHANGED, ConfigChanges.name(d));
        d = decide(landscape, g, wide, g, plain, buckets);
        check("size change across the app's buckets: relaunch", d == ConfigChanges.RELAUNCH,
                ConfigChanges.name(d));
        d = decide(landscape, g, wide, g, plain, null);
        check("size change without buckets: relaunch", d == ConfigChanges.RELAUNCH,
                ConfigChanges.name(d));

        // The window moved to a 200% monitor: 320 dpi, same dp size.
        Configuration g320 = global(320);
        TaskConfig hidpi = task(100, 100, 1600, 1200, 320);
        c = ConfigChanges.changes(landscape.merged(g), hidpi.merged(g320), null);
        d = decide(landscape, g, hidpi, g320, plain, null);
        check("monitor with another density: relaunch for density",
                d == ConfigChanges.RELAUNCH && (c & ActivityInfo.CONFIG_DENSITY) != 0
                        && (c & ActivityInfo.CONFIG_SCREEN_SIZE) == 0,
                ConfigChanges.name(d) + " " + Configuration.configurationDiffToString(c));
        ActivityInfo density = activity(ActivityInfo.CONFIG_DENSITY
                | ActivityInfo.CONFIG_SCREEN_SIZE | ActivityInfo.CONFIG_SMALLEST_SCREEN_SIZE
                | ActivityInfo.CONFIG_SCREEN_LAYOUT);
        d = decide(landscape, g, hidpi, g320, density, null);
        check("monitor with another density, configChanges density: onConfigurationChanged",
                d == ConfigChanges.CONFIGURATION_CHANGED, ConfigChanges.name(d));

        // A non-resizable activity: the compositor keeps its dp size
        // (size compatibility), only its bounds move.
        ActivityInfo fixed = activity(0);
        fixed.resizeMode = ActivityInfo.RESIZE_MODE_UNRESIZEABLE;
        TaskConfig fixedMoved = task(300, 50, 1200, 900, 240);
        d = decide(landscape, g, fixedMoved, g, fixed, null);
        check("non-resizable activity in its fixed size: no relaunch",
                d == ConfigChanges.CONFIGURATION_CHANGED, ConfigChanges.name(d));

        boolean bad = false;
        try {
            TaskConfig.parse("task-config a 1 2 3".split(" "), 2);
        } catch (NumberFormatException e) {
            bad = true;
        }
        check("malformed task-config refused", bad, "parsed");

        if (failures == 0) {
            System.out.println("ALL PASSED");
        }
        System.exit(failures == 0 ? 0 : 1);
    }
}
