package org.andruna.server;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * Reads Andruna's curated list {@code installer-allowlist.json} (ADR 0173):
 *
 * <pre>
 * {"version": 1, "entries": [
 *   {"package": "...", "cert_sha256": "...", "date": "YYYY-MM-DD", "issue": 123}
 * ]}
 * </pre>
 *
 * <p>The maintainer adds entries by hand; the file ships inside each signed
 * release. An entry whose package or digest is malformed is skipped. A
 * small JSON reader of its own, so the host tests run it without the
 * framework.
 */
public final class InstallerAllowlist {
    private InstallerAllowlist() {
    }

    /**
     * Adds the well-formed entries of {@code json} to {@code into}.
     * Returns how many were added, or -1 when the text is not the list.
     */
    public static int parse(String json, InstallerSources into) {
        Object root;
        try {
            Reader r = new Reader(json);
            root = r.value();
            r.skipSpace();
            if (r.pos != json.length()) {
                return -1;
            }
        } catch (IllegalArgumentException | IndexOutOfBoundsException e) {
            return -1;
        }
        if (!(root instanceof Map)) {
            return -1;
        }
        Object entries = ((Map<?, ?>) root).get("entries");
        if (!(entries instanceof List)) {
            return -1;
        }
        int added = 0;
        for (Object e : (List<?>) entries) {
            if (!(e instanceof Map)) {
                continue;
            }
            Object pkg = ((Map<?, ?>) e).get("package");
            Object cert = ((Map<?, ?>) e).get("cert_sha256");
            if (pkg instanceof String && cert instanceof String
                    && into.addListEntry((String) pkg, (String) cert)) {
                added++;
            }
        }
        return added;
    }

    /** Objects, arrays, strings, numbers (as Double), true, false and null. */
    private static final class Reader {
        private final String mText;
        int pos;

        Reader(String text) {
            mText = text;
        }

        void skipSpace() {
            while (pos < mText.length() && Character.isWhitespace(mText.charAt(pos))) {
                pos++;
            }
        }

        private void expect(char c) {
            skipSpace();
            if (mText.charAt(pos) != c) {
                throw new IllegalArgumentException("expected " + c + " at " + pos);
            }
            pos++;
        }

        Object value() {
            skipSpace();
            char c = mText.charAt(pos);
            if (c == '{') {
                pos++;
                Map<String, Object> m = new LinkedHashMap<>();
                skipSpace();
                if (mText.charAt(pos) == '}') {
                    pos++;
                    return m;
                }
                while (true) {
                    skipSpace();
                    String k = string();
                    expect(':');
                    m.put(k, value());
                    skipSpace();
                    char n = mText.charAt(pos++);
                    if (n == '}') {
                        return m;
                    }
                    if (n != ',') {
                        throw new IllegalArgumentException("bad object at " + pos);
                    }
                }
            }
            if (c == '[') {
                pos++;
                List<Object> l = new ArrayList<>();
                skipSpace();
                if (mText.charAt(pos) == ']') {
                    pos++;
                    return l;
                }
                while (true) {
                    l.add(value());
                    skipSpace();
                    char n = mText.charAt(pos++);
                    if (n == ']') {
                        return l;
                    }
                    if (n != ',') {
                        throw new IllegalArgumentException("bad array at " + pos);
                    }
                }
            }
            if (c == '"') {
                return string();
            }
            if (mText.startsWith("true", pos)) {
                pos += 4;
                return Boolean.TRUE;
            }
            if (mText.startsWith("false", pos)) {
                pos += 5;
                return Boolean.FALSE;
            }
            if (mText.startsWith("null", pos)) {
                pos += 4;
                return null;
            }
            int start = pos;
            while (pos < mText.length() && "+-0123456789.eE".indexOf(mText.charAt(pos)) >= 0) {
                pos++;
            }
            if (start == pos) {
                throw new IllegalArgumentException("bad value at " + pos);
            }
            return Double.valueOf(mText.substring(start, pos));
        }

        String string() {
            if (mText.charAt(pos) != '"') {
                throw new IllegalArgumentException("expected a string at " + pos);
            }
            pos++;
            StringBuilder b = new StringBuilder();
            while (true) {
                char c = mText.charAt(pos++);
                if (c == '"') {
                    return b.toString();
                }
                if (c == '\\') {
                    char e = mText.charAt(pos++);
                    switch (e) {
                        case 'n': b.append('\n'); break;
                        case 't': b.append('\t'); break;
                        case 'r': b.append('\r'); break;
                        case 'b': b.append('\b'); break;
                        case 'f': b.append('\f'); break;
                        case 'u':
                            b.append((char) Integer.parseInt(mText.substring(pos, pos + 4), 16));
                            pos += 4;
                            break;
                        default: b.append(e);
                    }
                } else {
                    b.append(c);
                }
            }
        }
    }
}
