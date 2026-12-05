package org.andruna.server;

import java.io.BufferedReader;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStreamWriter;
import java.io.Writer;
import java.nio.charset.StandardCharsets;
import java.util.Collection;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.regex.Pattern;

/**
 * The installer of record the user set (ADR 0173): per package, whether
 * the app is reported as installed from Google Play. Kept in a file of the
 * system server's data, so it survives restarts, and forgotten when the
 * package is uninstalled.
 *
 * <pre>
 * andruna-installer-sources 1
 * &lt;package&gt; on|off
 * </pre>
 *
 * <p>A package without a line follows Andruna's curated list
 * ({@code installer-allowlist.json}, given by sysd): it is set when the
 * list names it with the signing certificate it is signed with. The user's
 * {@code on} or {@code off} wins over the list. Plain Java, so the host
 * tests run it.
 */
public final class InstallerSources {
    /** The package reported as the installer when the setting applies. */
    public static final String PLAY_STORE = "com.android.vending";

    /** No choice of the user: the list decides. */
    public static final int FOLLOW_LIST = 0;
    /** The user set the app as installed from Google Play. */
    public static final int ON = 1;
    /** The user turned the setting off (also for an app on the list). */
    public static final int OFF = 2;

    private static final String HEADER = "andruna-installer-sources 1";
    private static final Pattern PACKAGE =
            Pattern.compile("[A-Za-z][A-Za-z0-9_]*(\\.[A-Za-z][A-Za-z0-9_]*)+");
    private static final Pattern SHA256 = Pattern.compile("[0-9a-f]{64}");

    private final File mFile;
    private final Map<String, Integer> mChoices = new HashMap<>();
    /** Package to the certificate digests the list names for it. */
    private final Map<String, Set<String>> mList = new HashMap<>();

    /** Choices kept in {@code file} (null: in memory only), read from it now. */
    public InstallerSources(File file) {
        mFile = file;
        load();
    }

    /** Whether {@code name} is a package name this store keeps. */
    public static boolean validPackage(String name) {
        return name != null && name.length() <= 255 && PACKAGE.matcher(name).matches();
    }

    /** The lowercase digest, or null when {@code sha256} is not 64 hex digits. */
    public static String digest(String sha256) {
        if (sha256 == null) {
            return null;
        }
        String d = sha256.toLowerCase(Locale.ROOT);
        return SHA256.matcher(d).matches() ? d : null;
    }

    /**
     * Adds an entry of the curated list. Returns false (and adds nothing)
     * for a malformed package name or digest.
     */
    public synchronized boolean addListEntry(String pkg, String sha256) {
        String d = digest(sha256);
        if (!validPackage(pkg) || d == null) {
            return false;
        }
        mList.computeIfAbsent(pkg, k -> new HashSet<>()).add(d);
        return true;
    }

    /** Whether the list names {@code pkg} with one of {@code certs} (SHA-256 digests). */
    public synchronized boolean listed(String pkg, Collection<String> certs) {
        Set<String> named = mList.get(pkg);
        if (named == null || certs == null) {
            return false;
        }
        for (String c : certs) {
            String d = digest(c);
            if (d != null && named.contains(d)) {
                return true;
            }
        }
        return false;
    }

    /** Whether the list has an entry for {@code pkg}, whatever its certificate. */
    public synchronized boolean hasListEntry(String pkg) {
        return mList.containsKey(pkg);
    }

    /** Adds the list entries of {@code other} to this one's. */
    public void copyListFrom(InstallerSources other) {
        Map<String, Set<String>> copy = new HashMap<>();
        synchronized (other) {
            other.mList.forEach((k, v) -> copy.put(k, new HashSet<>(v)));
        }
        synchronized (this) {
            copy.forEach((k, v) -> mList.computeIfAbsent(k, x -> new HashSet<>()).addAll(v));
        }
    }

    /** The user's choice for {@code pkg}: {@link #FOLLOW_LIST}, {@link #ON} or {@link #OFF}. */
    public synchronized int choice(String pkg) {
        Integer c = mChoices.get(pkg);
        return c != null ? c : FOLLOW_LIST;
    }

    /**
     * Whether {@code pkg}, signed with {@code certs}, is reported as
     * installed from Google Play: the user's choice, else the list.
     */
    public synchronized boolean applies(String pkg, Collection<String> certs) {
        int c = choice(pkg);
        if (c == ON) {
            return true;
        }
        if (c == OFF) {
            return false;
        }
        return listed(pkg, certs);
    }

    /**
     * Sets the user's choice; {@link #FOLLOW_LIST} removes it. True when it
     * changed (then it is written to the file).
     */
    public boolean set(String pkg, int choice) throws IOException {
        if (choice != FOLLOW_LIST && choice != ON && choice != OFF) {
            throw new IllegalArgumentException("not an installer choice: " + choice);
        }
        if (!validPackage(pkg)) {
            throw new IllegalArgumentException("not a package name: " + pkg);
        }
        synchronized (this) {
            if (choice(pkg) == choice) {
                return false;
            }
            if (choice == FOLLOW_LIST) {
                mChoices.remove(pkg);
            } else {
                mChoices.put(pkg, choice);
            }
            save();
            return true;
        }
    }

    /** Forgets the user's choice for an uninstalled package. True when it had one. */
    public boolean forgetPackage(String pkg) {
        synchronized (this) {
            if (mChoices.remove(pkg) == null) {
                return false;
            }
            try {
                save();
            } catch (IOException e) {
                // The file keeps the old line until the next change; the
                // package is not installed, so nothing reads it.
            }
            return true;
        }
    }

    private void load() {
        if (mFile == null || !mFile.isFile()) {
            return;
        }
        try (BufferedReader r = new BufferedReader(new InputStreamReader(
                new FileInputStream(mFile), StandardCharsets.UTF_8))) {
            String line = r.readLine();
            if (!HEADER.equals(line)) {
                return;
            }
            while ((line = r.readLine()) != null) {
                String[] f = line.trim().split(" ");
                if (f.length != 2 || !validPackage(f[0])) {
                    continue;
                }
                if (f[1].equals("on")) {
                    mChoices.put(f[0], ON);
                } else if (f[1].equals("off")) {
                    mChoices.put(f[0], OFF);
                }
            }
        } catch (IOException e) {
            mChoices.clear();
        }
    }

    private void save() throws IOException {
        if (mFile == null) {
            return;
        }
        File dir = mFile.getParentFile();
        if (dir != null && !dir.isDirectory() && !dir.mkdirs()) {
            throw new IOException("cannot create " + dir);
        }
        File tmp = new File(mFile.getPath() + ".new");
        try (Writer w = new OutputStreamWriter(new FileOutputStream(tmp),
                StandardCharsets.UTF_8)) {
            w.write(HEADER + "\n");
            for (Map.Entry<String, Integer> e : new TreeMap<>(mChoices).entrySet()) {
                w.write(e.getKey() + (e.getValue() == ON ? " on\n" : " off\n"));
            }
        }
        if (!tmp.renameTo(mFile)) {
            mFile.delete();
            if (!tmp.renameTo(mFile)) {
                throw new IOException("cannot replace " + mFile);
            }
        }
    }
}
