package org.andruna.server;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.HashMap;
import java.util.HexFormat;
import java.util.Map;

/**
 * Host test of {@link SensorWire} against andruna-sensors' golden messages
 * (crates/andruna-sensors/tests/golden/v1-sensors.txt): the requests Java
 * writes are the bytes Rust wrote, and the responses decode with the
 * fields Rust put in. Run by {@code python java/services/build.py
 * --test}; exits 1 on a failure.
 */
public final class SensorWireTest {
    private static int sFailures;

    private static void check(boolean ok, String what) {
        if (!ok) {
            sFailures++;
            System.out.println("FAIL " + what);
        }
    }

    public static void main(String[] args) throws Exception {
        HexFormat hex = HexFormat.of();
        Map<String, byte[]> g = new HashMap<>();
        for (String line : Files.readAllLines(Path.of(args[0]), StandardCharsets.UTF_8)) {
            if (line.isBlank()) {
                continue;
            }
            String[] w = line.trim().split(" ");
            g.put(w[0], w.length > 1 ? hex.parseHex(w[1]) : new byte[0]);
        }
        check(Arrays.equals(g.get("request.list"), SensorWire.list()), "request.list");
        check(Arrays.equals(g.get("request.open"), SensorWire.open(7)), "request.open");
        check(Arrays.equals(g.get("request.enable"), SensorWire.enable(7, 1, 20_000, 100_000)),
                "request.enable");
        check(Arrays.equals(g.get("request.disable"), SensorWire.disable(7, 1)),
                "request.disable");
        check(Arrays.equals(g.get("request.flush"), SensorWire.flush(7)), "request.flush");
        check(Arrays.equals(g.get("request.close"), SensorWire.close(7)), "request.close");
        check(Arrays.equals(g.get("request.active"), SensorWire.active(7, false)),
                "request.active");

        SensorWire.Response r = SensorWire.decode(SensorWire.OP_LIST, g.get("response.status"));
        check(r.status == SensorWire.ENODEV && r.sensors.isEmpty(), "response.status");
        r = SensorWire.decode(SensorWire.OP_ENABLE, g.get("response.ok"));
        check(r.status == 0, "response.ok");
        r = SensorWire.decode(SensorWire.OP_LIST, g.get("response.sensors"));
        check(r.status == 0 && r.sensors.size() == 2, "response.sensors count");
        if (r.sensors.size() == 2) {
            SensorWire.Info a = r.sensors.get(0);
            check(a.handle == 1 && a.type == 1 && a.name.equals("Accelerometer")
                    && a.vendor.equals("Windows") && a.version == 1
                    && a.maxRange == 78.4532f && a.resolution == 0.0024f && a.powerMa == 0f
                    && a.minDelayUs == 5000 && a.maxDelayUs == 1_000_000 && a.fifoMax == 512
                    && a.flags == 0 && a.permission.isEmpty(), "response.sensors accelerometer");
            SensorWire.Info s = r.sensors.get(1);
            check(s.handle == 19 && s.type == 19 && s.flags == 2 && s.maxRange == 1.0e9f
                    && s.permission.equals("android.permission.ACTIVITY_RECOGNITION"),
                    "response.sensors step counter");
        }
        r = SensorWire.decode(SensorWire.OP_OPEN, g.get("response.opened"));
        check(r.status == 0 && r.handle == 0x1a4, "response.opened");
        boolean threw = false;
        try {
            SensorWire.decode(SensorWire.OP_OPEN, new byte[] {0, 0, 0, 0, 1});
        } catch (SensorWire.MalformedException e) {
            threw = true;
        }
        check(threw, "truncated response");
        if (sFailures > 0) {
            System.exit(1);
        }
        System.out.println("SensorWireTest: ok");
    }
}
