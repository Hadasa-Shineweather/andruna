package org.andruna.pdf;

import android.app.Activity;
import android.graphics.Bitmap;
import android.graphics.Matrix;
import android.graphics.Rect;
import android.graphics.pdf.PdfRenderer;
import android.os.Bundle;
import android.os.ParcelFileDescriptor;
import android.util.Log;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

/**
 * android.graphics.pdf.PdfRenderer (ADR 0168) on assets/pages.pdf, written
 * by build.py: page 1 is 200 x 100 points, its left half red, its top right
 * quarter blue and its bottom right quarter unpainted; page 2 is 300 x 400
 * points with a green 100 point square at (100, 150)-(200, 250) in PDF
 * coordinates. On start it reports:
 *
 * <ol>
 *   <li>the page count and each page's size;</li>
 *   <li>page 1 rendered for display into a 200 x 100 bitmap filled with
 *       gray first, without clip or matrix: the pixels at the center of
 *       the red half, the blue quarter and the unpainted quarter (which
 *       keeps the gray, as PDFium does not paint a background);</li>
 *   <li>the same with a clip of the right half, without a matrix: the
 *       page is stretched into the clip and the left half keeps the
 *       gray;</li>
 *   <li>the same with a matrix that scales by 2, into a 400 x 200
 *       bitmap;</li>
 *   <li>page 2 rendered for print, with a matrix that scales by 0.5 and
 *       moves the page 10 pixels right, into a 160 x 200 bitmap;</li>
 *   <li>what the renderer does after close and for a page index out of
 *       range, and for a file that is not a PDF.</li>
 * </ol>
 *
 * Each report is logged at warning level (which sysd keeps), prefixed
 * "pdf: "; crates/andruna-sysd/tests/pdf_app.rs reads them.
 */
public class MainActivity extends Activity {
    static final String TAG = "PdfApp";
    static final int GRAY = 0xff808080;

    static void report(String s) {
        Log.w(TAG, "pdf: " + s);
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        new Thread(() -> {
            try {
                run();
                report("done");
            } catch (Throwable t) {
                Log.e(TAG, "failed", t);
                report("failed " + t);
            }
        }).start();
    }

    static String hex(int c) {
        return String.format("%08x", c);
    }

    static Bitmap gray(int w, int h) {
        Bitmap b = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
        b.eraseColor(GRAY);
        return b;
    }

    /** "x,y=aarrggbb" for each point. */
    static String pixels(Bitmap b, int... xy) {
        StringBuilder s = new StringBuilder();
        for (int i = 0; i < xy.length; i += 2) {
            if (s.length() > 0) {
                s.append(' ');
            }
            s.append(xy[i]).append(',').append(xy[i + 1]).append('=')
                    .append(hex(b.getPixel(xy[i], xy[i + 1])));
        }
        return s.toString();
    }

    File copyAsset(String name) throws IOException {
        File f = new File(getCacheDir(), name);
        try (InputStream in = getAssets().open(name);
                OutputStream out = new FileOutputStream(f)) {
            byte[] buf = new byte[8192];
            int n;
            while ((n = in.read(buf)) > 0) {
                out.write(buf, 0, n);
            }
        }
        return f;
    }

    void run() throws Exception {
        File file = copyAsset("pages.pdf");
        ParcelFileDescriptor fd =
                ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY);
        PdfRenderer renderer = new PdfRenderer(fd);
        int count = renderer.getPageCount();
        StringBuilder sizes = new StringBuilder("pages " + count);
        for (int i = 0; i < count; i++) {
            try (PdfRenderer.Page p = renderer.openPage(i)) {
                sizes.append(" ").append(p.getIndex()).append(":")
                        .append(p.getWidth()).append("x").append(p.getHeight());
            }
        }
        report(sizes.toString());

        try (PdfRenderer.Page p = renderer.openPage(0)) {
            Bitmap b = gray(200, 100);
            p.render(b, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY);
            report("display " + pixels(b, 50, 50, 150, 25, 150, 75));

            b = gray(200, 100);
            p.render(b, new Rect(100, 0, 200, 100), null,
                    PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY);
            // Without a matrix the page is stretched into the clip: the
            // red half at x 100..150, the blue quarter at 150..200.
            report("clip " + pixels(b, 50, 50, 125, 50, 175, 25, 175, 75));

            b = gray(400, 200);
            Matrix m = new Matrix();
            m.setScale(2, 2);
            p.render(b, null, m, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY);
            report("matrix " + pixels(b, 100, 100, 199, 10, 201, 10, 300, 50, 300, 150));
        }

        try (PdfRenderer.Page p = renderer.openPage(1)) {
            // 300 x 400 points to 150 x 200 pixels, 10 pixels right. The
            // green square spans x 60..110 and y 75..125 (y down).
            Bitmap b = gray(160, 200);
            Matrix m = new Matrix();
            m.setScale(0.5f, 0.5f);
            m.postTranslate(10, 0);
            p.render(b, null, m, PdfRenderer.Page.RENDER_MODE_FOR_PRINT);
            report("print " + pixels(b, 85, 100, 5, 100, 30, 100, 85, 60));
        }

        try {
            renderer.openPage(2);
            report("page 2 opened");
        } catch (IllegalArgumentException e) {
            report("page 2 IllegalArgumentException");
        }

        renderer.close();
        try {
            renderer.getPageCount();
            report("after close allowed");
        } catch (IllegalStateException e) {
            report("after close IllegalStateException");
        }

        File junk = new File(getCacheDir(), "junk.pdf");
        try (OutputStream out = new FileOutputStream(junk)) {
            out.write("this is not a PDF document".getBytes("UTF-8"));
        }
        try {
            new PdfRenderer(
                    ParcelFileDescriptor.open(junk, ParcelFileDescriptor.MODE_READ_ONLY));
            report("junk opened");
        } catch (IOException e) {
            report("junk IOException");
        }
    }
}
