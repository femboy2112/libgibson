package org.libgibson.probe;

import java.util.Arrays;

/** JVM-host JNI integration proof. Also usable on Android as instrumentation logic. */
public final class ProbeTest {
    private static void check(boolean yes, String msg) {
        if (!yes) throw new AssertionError(msg);
    }
    private static void rejects(Runnable f) {
        try { f.run(); } catch (IllegalArgumentException expected) { return; }
        throw new AssertionError("invalid input accepted");
    }
    public static void main(String[] args) {
        GibsonProbe.Frame a = GibsonProbe.frame(40, 6, 'A');
        check(a.cols == 40 && a.rows == 6 && a.cells.size() == 240, "geometry");
        check(a.acceptedKey == 'A', "injected event receipt");
        check(a.cells.get(0).glyph.equals("G"), "first rendered glyph");
        check(a.cells.get(0).fgType == 18 && a.cells.get(0).fgRgb == 0x46dc8c, "truecolor");
        check(a.cells.get(0).bgRgb == 0x0c1014 && (a.cells.get(0).styles & 1) != 0, "style");
        check(a.cells.get(7).glyph.equals("A"), "event-dependent content");
        boolean wide = false, zwj = false;
        for (int i = 0; i < a.cells.size(); i++) {
            GibsonProbe.Cell c = a.cells.get(i);
            if (c.glyph.equals("界")) {
                check(c.width == 2 && a.cells.get(i + 1).continuation(), "wide continuation");
                wide = true;
            }
            if (c.glyph.equals("👨‍👩‍👧‍👦")) zwj = true;
        }
        check(wide && zwj, "full Unicode clusters");
        GibsonProbe.Frame b = GibsonProbe.frame(40, 6, 'B');
        check(b.acceptedKey == 'B' && b.cells.get(7).glyph.equals("B"), "recreate new context");
        rejects(() -> GibsonProbe.frame(0, 6, 0));
        rejects(() -> GibsonProbe.frame(81, 6, 0));
        rejects(() -> GibsonProbe.frame(40, 41, 0));
        rejects(() -> GibsonProbe.frame(40, 6, 'X'));
        rejects(() -> GibsonProbe.decode(null));
        rejects(() -> GibsonProbe.decode(new byte[9]));
        byte[] malformed = new byte[22];
        malformed[0] = 'G'; malformed[1] = 'B'; malformed[2] = 'P'; malformed[3] = '1';
        malformed[4] = malformed[6] = 1;
        malformed[20] = 1; // claims missing glyph byte
        rejects(() -> GibsonProbe.decode(malformed));
        byte[] invalidUtf8 = Arrays.copyOf(malformed, 23);
        invalidUtf8[22] = (byte)0xff;
        rejects(() -> GibsonProbe.decode(invalidUtf8));
        for (int i = 0; i < 25; i++) {
            GibsonProbe.Frame small = GibsonProbe.frame(1 + i % 8, 1 + i % 5, 0);
            check(small.cells.size() == small.cols * small.rows, "resize/recreate");
        }
        System.out.println("JNI headless frame, Unicode, RGB, injected input, bounds, recreate: PASS");
    }
}
