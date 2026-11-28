import java.io.ByteArrayOutputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.net.URI;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;
import javax.tools.FileObject;
import javax.tools.ForwardingJavaFileManager;
import javax.tools.JavaCompiler;
import javax.tools.JavaFileManager;
import javax.tools.JavaFileObject;
import javax.tools.SimpleJavaFileObject;
import javax.tools.StandardJavaFileManager;
import javax.tools.StandardLocation;
import javax.tools.ToolProvider;

/**
 * javac writing its class files into a jar instead of a directory.
 *
 * The framework has classes whose names differ only in case (for example
 * android.media.AudioAttributes and the proto constants class
 * android.media.Audioattributes); in a directory on a case-insensitive file
 * system one would overwrite the other. Used by aosp/framework/build.py.
 *
 * Usage: java JarJavac.java <out.jar> <javac arguments or @argfile>...
 * (no -d: the classes go to the jar)
 */
public class JarJavac {
    public static void main(String[] args) throws Exception {
        Path jar = Path.of(args[0]);
        List<String> options = new ArrayList<>();
        List<String> files = new ArrayList<>();
        List<String> raw = new ArrayList<>();
        for (int i = 1; i < args.length; i++) {
            if (args[i].startsWith("@")) {
                for (String line : Files.readAllLines(Path.of(args[i].substring(1)))) {
                    line = line.strip();
                    if (line.isEmpty()) continue;
                    if (line.startsWith("\"") && line.endsWith("\"")) {
                        line = line.substring(1, line.length() - 1);
                    }
                    raw.add(line);
                }
            } else {
                raw.add(args[i]);
            }
        }
        for (String a : raw) {
            if (a.endsWith(".java") && !a.startsWith("-")) files.add(a);
            else options.add(a);
        }
        JavaCompiler javac = ToolProvider.getSystemJavaCompiler();
        StandardJavaFileManager std = javac.getStandardFileManager(null, null, null);
        Map<String, byte[]> classes = new TreeMap<>();
        JavaFileManager fm = new ForwardingJavaFileManager<JavaFileManager>(std) {
            @Override
            public JavaFileObject getJavaFileForOutput(Location location, String className,
                    JavaFileObject.Kind kind, FileObject sibling) {
                String entry = className.replace('.', '/') + kind.extension;
                return new SimpleJavaFileObject(URI.create("mem:///" + entry), kind) {
                    @Override
                    public OutputStream openOutputStream() {
                        return new ByteArrayOutputStream() {
                            @Override
                            public void close() throws IOException {
                                super.close();
                                synchronized (classes) {
                                    classes.put(entry, toByteArray());
                                }
                            }
                        };
                    }
                };
            }
        };
        boolean ok = javac.getTask(null, fm, null, options, null,
                std.getJavaFileObjectsFromStrings(files)).call();
        try (ZipOutputStream z = new ZipOutputStream(new FileOutputStream(jar.toFile()))) {
            for (Map.Entry<String, byte[]> e : classes.entrySet()) {
                ZipEntry ze = new ZipEntry(e.getKey());
                ze.setTime(1199145600000L); // 2008-01-01, reproducible
                z.putNextEntry(ze);
                z.write(e.getValue());
                z.closeEntry();
            }
        }
        System.exit(ok ? 0 : 1);
    }
}
