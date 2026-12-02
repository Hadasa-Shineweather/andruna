package org.andruna.keystore;

import android.app.Activity;
import android.os.Bundle;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Log;

import java.nio.charset.StandardCharsets;
import java.security.KeyPair;
import java.security.KeyPairGenerator;
import java.security.KeyStore;
import java.security.Signature;
import java.security.spec.ECGenParameterSpec;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;

import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

/**
 * The keystore test app (crates/andruna-sysd/tests/keystore_app.rs), built as
 * two packages (tests/keystore-app/build.py). It uses the Android Keystore
 * through the framework's AndroidKeyStore provider, as apps do, and reports
 * each step in its log at warning level (which sysd keeps), prefixed "ks: ".
 *
 * <p>The ".a" package: an AES-256-GCM key encrypts and decrypts, an EC P-256
 * key signs and the signature verifies (also with the public key outside
 * the keystore), its aliases are listed, the AES key is deleted, the EC key
 * stays. The ".b" package: lists its own aliases (which must not include
 * a's), and cannot load a's key. A run of ".a" that finds its EC key already
 * there (a later run of the test, or one that stopped early) deletes its
 * keys instead and reports "cleaned".
 *
 * <p>{@code javax.crypto} (the AES half) needs libcore's http URL handler,
 * which comes from okhttp.jar on the boot class path (ADR 0111); without
 * it the app reports "aes skipped" and does the rest.
 */
public class MainActivity extends Activity {
    private static final String TAG = "Keystore";

    private static void report(String s) {
        Log.w(TAG, "ks: " + s);
    }

    private static List<String> aliases(KeyStore ks) throws Exception {
        List<String> a = Collections.list(ks.aliases());
        Collections.sort(a);
        return a;
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        try {
            KeyStore ks = KeyStore.getInstance("AndroidKeyStore");
            ks.load(null);
            if (getPackageName().endsWith(".b")) {
                other(ks);
            } else if (!aliases(ks).isEmpty()) {
                for (String a : aliases(ks)) {
                    ks.deleteEntry(a);
                }
                report("cleaned " + aliases(ks));
            } else {
                owner(ks);
            }
            report("done");
        } catch (Throwable e) {
            Log.w(TAG, "ks: failed " + e, e);
        }
        // Theme.NoDisplay: an activity with no window finishes before onResume.
        finish();
    }

    /** Whether javax.crypto can start here (JceSecurity builds an http URL). */
    private static boolean haveJce() {
        try {
            Class.forName("com.android.okhttp.HttpHandler");
            return true;
        } catch (ClassNotFoundException e) {
            return false;
        }
    }

    private void owner(KeyStore ks) throws Exception {
        report("aliases at start " + aliases(ks));
        if (haveJce()) {
            aes(ks);
        } else {
            report("aes skipped (no okhttp on the boot class path)");
        }
        ec(ks, "ec");
        // Without AES a second EC key is the one deleted: "ec" stays for
        // the other app to look for.
        String gone = ks.containsAlias("aes") ? "aes" : "ec2";
        if (gone.equals("ec2")) {
            ec(ks, "ec2");
        }
        report("aliases " + aliases(ks));
        ks.deleteEntry(gone);
        report("aliases after delete " + aliases(ks));
    }

    private void aes(KeyStore ks) throws Exception {
        // AES-256-GCM: encrypt, then decrypt with the IV the encryption chose.
        KeyGenerator kg = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES,
                "AndroidKeyStore");
        kg.init(new KeyGenParameterSpec.Builder("aes",
                KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build());
        SecretKey aes = kg.generateKey();
        byte[] plain = "שלום from Andruna's keystore".getBytes(StandardCharsets.UTF_8);
        Cipher enc = Cipher.getInstance("AES/GCM/NoPadding");
        enc.init(Cipher.ENCRYPT_MODE, aes);
        enc.updateAAD("header".getBytes(StandardCharsets.UTF_8));
        byte[] sealed = enc.doFinal(plain);
        byte[] iv = enc.getIV();
        Cipher dec = Cipher.getInstance("AES/GCM/NoPadding");
        dec.init(Cipher.DECRYPT_MODE, ks.getKey("aes", null), new GCMParameterSpec(128, iv));
        dec.updateAAD("header".getBytes(StandardCharsets.UTF_8));
        byte[] opened = dec.doFinal(sealed);
        report("aes " + (Arrays.equals(opened, plain) && sealed.length == plain.length + 16
                ? "ok" : "mismatch") + " iv " + iv.length);
        // A changed ciphertext must not decrypt.
        sealed[0] ^= 1;
        Cipher bad = Cipher.getInstance("AES/GCM/NoPadding");
        bad.init(Cipher.DECRYPT_MODE, ks.getKey("aes", null), new GCMParameterSpec(128, iv));
        bad.updateAAD("header".getBytes(StandardCharsets.UTF_8));
        try {
            bad.doFinal(sealed);
            report("aes tamper accepted");
        } catch (javax.crypto.AEADBadTagException e) {
            report("aes tamper rejected");
        }
    }

    private void ec(KeyStore ks, String alias) throws Exception {
        // EC P-256: sign with the keystore key, verify with its public key
        // (in the keystore and with the platform's software provider).
        KeyPairGenerator kpg = KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC,
                "AndroidKeyStore");
        kpg.initialize(new KeyGenParameterSpec.Builder(alias,
                KeyProperties.PURPOSE_SIGN | KeyProperties.PURPOSE_VERIFY)
                .setAlgorithmParameterSpec(new ECGenParameterSpec("secp256r1"))
                .setDigests(KeyProperties.DIGEST_SHA256)
                .build());
        KeyPair kp = kpg.generateKeyPair();
        byte[] msg = "sign me".getBytes(StandardCharsets.UTF_8);
        Signature s = Signature.getInstance("SHA256withECDSA");
        s.initSign(kp.getPrivate());
        s.update(msg);
        byte[] sig = s.sign();
        Signature v = Signature.getInstance("SHA256withECDSA");
        v.initVerify(ks.getCertificate(alias).getPublicKey());
        v.update(msg);
        boolean ok = v.verify(sig);
        Signature other = Signature.getInstance("SHA256withECDSA");
        other.initVerify(kp.getPublic());
        other.update("not signed".getBytes(StandardCharsets.UTF_8));
        report(alias + " " + (ok ? "ok" : "bad signature") + " wrong message "
                + (other.verify(sig) ? "accepted" : "rejected"));
    }

    private void other(KeyStore ks) throws Exception {
        List<String> a = aliases(ks);
        report("other aliases " + a);
        report("other sees ec " + (ks.containsAlias("ec") || ks.getEntry("ec", null) != null));
    }
}
