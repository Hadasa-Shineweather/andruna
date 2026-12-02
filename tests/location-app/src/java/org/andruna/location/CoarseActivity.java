package org.andruna.location;

import android.Manifest;

/** {@link MainActivity} asking for approximate location only. */
public class CoarseActivity extends MainActivity {
    @Override
    String[] permissions() {
        return new String[] {Manifest.permission.ACCESS_COARSE_LOCATION};
    }
}
