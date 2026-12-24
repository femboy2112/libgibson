package org.libgibson.probe;

import java.nio.ByteBuffer;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/** Experimental stateless JNI proof; not a supported Android SDK API. */
public final class GibsonProbe {
    static {
        System.loadLibrary("gibson");
        System.loadLibrary("gibson_android_probe");
    }

    private GibsonProbe() {}
    private static native byte[] nativeFrame(int cols, int rows, int key);

    /** Call off Android's UI thread. Key 0, A or B only for this fixture. */
    public static Frame frame(int cols, int rows, int key) {
        return decode(nativeFrame(cols, rows, key));
    }

    public static final class Cell {
        public final int width, flags, fgType, fgRgb, bgType, bgRgb, styles;
        public final String glyph;

        private Cell(int w, int f, int ft, int fc, int bt, int bc, int st, String g) {
            width = w; flags = f; fgType = ft; fgRgb = fc;
            bgType = bt; bgRgb = bc; styles = st; glyph = g;
        }

        public boolean continuation() { return (flags & 1) != 0; }
    }

    public static final class Frame {
        public final int cols, rows, acceptedKey;
        public final List<Cell> cells;
        private Frame(int c, int r, int key, List<Cell> values) {
            cols = c; rows = r; acceptedKey = key;
            cells = Collections.unmodifiableList(values);
        }
    }

    private static int u8(byte[] b, int at) { return b[at] & 255; }
    private static int u16(byte[] b, int at) { return u8(b, at) | (u8(b, at + 1) << 8); }
    private static int rgb(byte[] b, int at) {
        return (u8(b, at) << 16) | (u8(b, at + 1) << 8) | u8(b, at + 2);
    }
    private static void require(boolean ok) {
        if (!ok) throw new IllegalArgumentException("Invalid GBP1 packet");
    }

    /** Decode the explicitly serialized little-endian demonstration packet. */
    static Frame decode(byte[] bytes) {
        require(bytes != null && bytes.length >= 9 && bytes.length <= 9 + 80 * 40 * 141);
        require(bytes[0] == 'G' && bytes[1] == 'B' && bytes[2] == 'P' && bytes[3] == '1');
        int cols = u16(bytes, 4), rows = u16(bytes, 6), key = u8(bytes, 8), at = 9;
        require(cols >= 1 && cols <= 80 && rows >= 1 && rows <= 40);
        require(key == 0 || key == 'A' || key == 'B');
        List<Cell> cells = new ArrayList<>(cols * rows);
        for (int i = 0; i < cols * rows; i++) {
            require(bytes.length - at >= 13);
            int width = u8(bytes, at), flags = u8(bytes, at + 1);
            int fgType = u8(bytes, at + 2), bgType = u8(bytes, at + 6);
            int styles = u8(bytes, at + 10), len = u16(bytes, at + 11);
            require(width <= 2 && flags <= 3 && fgType <= 18 && bgType <= 18 && styles <= 31);
            require(len <= 128 && bytes.length - at - 13 >= len);
            String glyph;
            try {
                glyph = StandardCharsets.UTF_8.newDecoder()
                    .onMalformedInput(CodingErrorAction.REPORT)
                    .onUnmappableCharacter(CodingErrorAction.REPORT)
                    .decode(ByteBuffer.wrap(bytes, at + 13, len)).toString();
            } catch (CharacterCodingException bad) {
                throw new IllegalArgumentException("Invalid glyph UTF-8", bad);
            }
            cells.add(new Cell(width, flags, fgType, rgb(bytes, at + 3),
                bgType, rgb(bytes, at + 7), styles, glyph));
            at += 13 + len;
        }
        require(at == bytes.length);
        return new Frame(cols, rows, key, cells);
    }
}
