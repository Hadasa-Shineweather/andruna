// A Java program whose JNI library is arm64 code (xltjni.c, built for
// arm64 only), run by andruna-app on x64 through the arm64 translator
// (tests/xlate_art.rs, ADR 0118): natives registered by JNI_OnLoad, a
// native found by name, a native calling back into Java, strings, and a
// native with many mixed integer and floating-point arguments.
public class XltMain {
    static native int add(int a, int b);

    static native String greet(String name);

    static native int twice(int v);

    static native double mixed(int a, long b, float c, double d, int e, long f, float g,
            double h, int i, long j, float k, double l);

    static native long work(int n);

    static native int viaVaList(int a);

    static native double manyArgs();

    static double weigh(double a, int b, double c, long d, double e, double f, int g, double h,
            double i, int j, double k, double l, long m, double n, float o, int p) {
        return a + 2 * b + 3 * c + 4 * d + 5 * e + 6 * f + 7 * g + 8 * h + 9 * i + 10 * j + 11 * k
                + 12 * l + 13 * m + 14 * n + 15 * o + 16 * p;
    }

    static int scale(int a, int b) {
        return a * b;
    }

    static int mix(int a, long b, float c, double d, boolean e) {
        return (int) (a + b + c * 2 + d * 4) + (e ? 1000 : 0);
    }

    public static void main(String[] args) throws Exception {
        System.load(args[0]);
        System.out.println("xlt add " + add(4, 5));
        System.out.println("xlt greet " + greet("andruna"));
        System.out.println("xlt twice " + twice(21));
        System.out.println("xlt valist " + viaVaList(1));
        System.out.println("xlt many " + manyArgs());
        System.out.println("xlt mixed " + mixed(1, 2L, 3.5f, 4.25, 5, 6L, 7.5f, 8.125, 9, 10L,
                11.5f, 12.75));
        Thread[] t = new Thread[3];
        long[] r = new long[3];
        for (int i = 0; i < 3; i++) {
            final int k = i;
            t[i] = new Thread(() -> r[k] = work(1000 + k));
            t[i].start();
        }
        long sum = 0;
        for (int i = 0; i < 3; i++) {
            t[i].join();
            sum += r[i];
        }
        System.out.println("xlt threads " + sum);
        // The cost of a call from Java into translated code (measured, not
        // checked): every call enters the translator.
        int n = 100000;
        long acc = 0;
        long c0 = System.nanoTime();
        for (int i = 0; i < n; i++) {
            acc += twice(i);
        }
        long c1 = System.nanoTime();
        System.out.println("xlt call cost " + (c1 - c0) / n + " ns per call (" + acc + ")");
        System.out.println("xlt done");
    }
}
