package org.andruna.server;

import java.io.IOException;
import java.util.Enumeration;
import java.util.List;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

/**
 * Which ABI's native libraries an app uses, as andruna-pkg chooses at
 * install (ADR 0028, ADR 0112), and the instruction set directory they are
 * extracted to. Framework-free so the host tests can run it.
 */
final class NativeAbi {
    private NativeAbi() {}

    /**
     * The ABIs whose native code an app may ship on a machine of
     * {@code machineAbi}, most preferred first: on x64 x86_64, then
     * arm64-v8a (recorded for translation); otherwise the machine's own.
     */
    static String[] installable(String machineAbi) {
        return "x86_64".equals(machineAbi) ? new String[] {"x86_64", "arm64-v8a"}
                : new String[] {machineAbi};
    }

    /**
     * The first installable ABI with libraries in one of {@code apks} (the
     * base APK and its splits); null without native code. An APK that
     * cannot be read counts as one without libraries; {@code unreadable}
     * is told about it.
     */
    static String primary(List<String> apks, String machineAbi,
            java.util.function.BiConsumer<String, IOException> unreadable) {
        for (String abi : installable(machineAbi)) {
            for (String apk : apks) {
                try {
                    if (hasLibraries(apk, abi)) {
                        return abi;
                    }
                } catch (IOException e) {
                    unreadable.accept(apk, e);
                }
            }
        }
        return null;
    }

    /**
     * Whether {@code apk} has {@code lib/<abi>/*.so} directly in the ABI's
     * directory (compressed or stored), as the package manager extracts.
     */
    static boolean hasLibraries(String apk, String abi) throws IOException {
        String prefix = "lib/" + abi + "/";
        try (ZipFile z = new ZipFile(apk)) {
            Enumeration<? extends ZipEntry> e = z.entries();
            while (e.hasMoreElements()) {
                String n = e.nextElement().getName();
                if (n.startsWith(prefix) && n.endsWith(".so")
                        && n.indexOf('/', prefix.length()) < 0) {
                    return true;
                }
            }
        }
        return false;
    }

    /**
     * The instruction set directory of {@code abi} under the app's
     * {@code lib/}, as VMRuntime.getInstructionSet and andruna-pkg name it.
     */
    static String instructionSet(String abi) {
        switch (abi) {
            case "arm64-v8a":
                return "arm64";
            case "armeabi-v7a":
            case "armeabi":
                return "arm";
            default:
                return abi;
        }
    }
}
