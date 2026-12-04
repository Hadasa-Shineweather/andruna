package org.andruna.server;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HexFormat;

/**
 * Host test of {@link KeystoreWire} against andruna-keystore's golden
 * messages (crates/andruna-keystore/tests/golden/v1-wire.txt): each request
 * and response is decoded and written again byte for byte, and a few fields
 * are checked. Run by {@code python java/services/build.py --test}; exits 1
 * on a failure.
 */
public final class KeystoreWireTest {
    private static int sFailures;

    private static void check(boolean ok, String what) {
        if (!ok) {
            sFailures++;
            System.out.println("FAIL " + what);
        }
    }

    public static void main(String[] args) throws Exception {
        HexFormat hex = HexFormat.of();
        int n = 0;
        for (String line : Files.readAllLines(Path.of(args[0]), StandardCharsets.UTF_8)) {
            if (line.isBlank() || line.startsWith("#")) {
                continue;
            }
            String[] w = line.trim().split(" ");
            String name = w[0];
            byte[] b = hex.parseHex(w[1]);
            byte[] again;
            if (name.startsWith("req.")) {
                KeystoreWire.Request r = KeystoreWire.decodeRequest(b);
                again = KeystoreWire.encode(r);
                if (name.equals("req.generate")) {
                    check(r.alias.equals("aes") && r.params.size() == 10, name + " fields");
                    check(r.params.get(7).tag == ((7 << 28) | 503), name + " NO_AUTH_REQUIRED (bool)");
                    check(r.params.get(8).longValue == 1_795_000_000_000L, name + " a DATE value");
                    check(r.params.get(9).bytes.length == 3, name + " a BYTES value");
                }
                if (name.equals("req.get_key_entry_id")) {
                    check(r.key.alias == null && r.key.id == -42, name + " key id");
                }
            } else {
                KeystoreWire.Response r = KeystoreWire.decodeResponse(b);
                again = KeystoreWire.encode(r);
                if (name.equals("resp.metadata")) {
                    check(r.id == 7 && r.alias.equals("ec") && r.authorizations.size() == 2
                            && r.cert.length == 3 && r.chain == null, name + " fields");
                }
                if (name.equals("resp.aliases")) {
                    check(r.aliases.get(1).equals("מפתח"), name + " UTF-8 alias");
                }
                if (name.equals("resp.started")) {
                    check(r.op == 11 && r.challenge == null, name + " no challenge");
                }
                if (name.equals("resp.started_challenge")) {
                    check(r.op == 12 && r.challenge == 0x0102030405060708L, name + " challenge");
                }
                if (name.equals("resp.error")) {
                    check(r.code == -38, name + " code");
                }
            }
            check(hex.formatHex(again).equals(w[1]), name + ": written again " + hex.formatHex(again));
            n++;
        }
        check(n >= 20, "the golden file has its messages");
        System.out.println("keystore wire: " + n + " golden messages, " + sFailures + " failures");
        if (sFailures != 0) {
            System.exit(1);
        }
    }
}
