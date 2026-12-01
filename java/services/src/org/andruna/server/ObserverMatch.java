package org.andruna.server;

import java.util.List;

/**
 * Which content observers a change reaches ({@link ContentService}), as
 * Android's ContentService decides it with its observer tree; URIs are
 * given as their authority followed by their path segments.
 */
final class ObserverMatch {
    private ObserverMatch() {}

    static boolean prefix(List<String> a, List<String> b) {
        if (a.size() > b.size()) {
            return false;
        }
        for (int i = 0; i < a.size(); i++) {
            if (!a.get(i).equals(b.get(i))) {
                return false;
            }
        }
        return true;
    }

    /**
     * Whether an observer of {@code observed} (with {@code descendants}) is
     * told about a change of {@code changed}: an observer of the changed
     * URI or of a URI below it always (unless the sender asked to skip
     * observers of descendants and this is one), an observer of a URI above
     * it only when it asked for descendants.
     */
    static boolean matches(List<String> observed, boolean descendants, List<String> changed,
            boolean skipDescendants) {
        if (prefix(changed, observed)) {
            return !(skipDescendants && descendants);
        }
        if (prefix(observed, changed)) {
            return descendants;
        }
        return false;
    }
}
