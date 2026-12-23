package lilyframe;

import static java.lang.foreign.ValueLayout.ADDRESS;
import static java.lang.foreign.ValueLayout.JAVA_FLOAT;
import static java.lang.foreign.ValueLayout.JAVA_INT;
import static java.lang.foreign.ValueLayout.JAVA_LONG;

import java.lang.foreign.Arena;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.ValueLayout;
import java.nio.ByteOrder;
import java.util.ArrayList;
import java.util.List;

/**
 * A picture of a page, in the library's own memory: it does not change, and it is given back by {@link #close}. Close it
 * soon (a view lends four at most), on the thread that took it; its pixels cannot be read any more after that.
 */
public final class Picture implements AutoCloseable {
    /** A rectangle of the picture's pixels. */
    public record Rect(int x, int y, int width, int height) {}

    static final long FRAME_SIZE = 208;
    private static final int MAX_DIRTY = 8;
    /** Bytes B, G, R, A: the integer 0xAARRGGBB, whatever the order of this machine. */
    private static final ValueLayout.OfInt ARGB = ValueLayout.JAVA_INT_UNALIGNED.withOrder(ByteOrder.LITTLE_ENDIAN);

    private final LilyFrame library;
    private final Arena arena = Arena.ofConfined();
    private final long token;
    private final long number;
    private final int width;
    private final int height;
    private final int stride;
    private final float scale;
    private final List<Rect> dirty = new ArrayList<>();
    private final MemorySegment pixels;

    Picture(LilyFrame library, MemorySegment frame) {
        this.library = library;
        number = frame.get(JAVA_LONG, 24);
        width = frame.get(JAVA_INT, 32);
        height = frame.get(JAVA_INT, 36);
        stride = frame.get(JAVA_INT, 40);
        scale = frame.get(JAVA_FLOAT, 48);
        token = frame.get(JAVA_LONG, 200);
        MemorySegment start = frame.get(ADDRESS, 184);
        int count = frame.get(JAVA_INT, 52);
        boolean whole = start.address() != 0 && width > 0 && height > 0 && stride >= 4L * width && count >= 0 && count <= MAX_DIRTY;
        for (int i = 0; whole && i < count; i++) {
            long at = 56 + 16L * i;
            Rect r = new Rect(frame.get(JAVA_INT, at), frame.get(JAVA_INT, at + 4),
                frame.get(JAVA_INT, at + 8), frame.get(JAVA_INT, at + 12));
            whole = r.x >= 0 && r.y >= 0 && r.width >= 0 && r.height >= 0 && r.x <= width - r.width && r.y <= height - r.height;
            dirty.add(r);
        }
        if (!whole) {
            library.status(LilyFrame.Function.RELEASE, token);
            throw new IllegalStateException("the library gave a picture whose sizes do not agree");
        }
        pixels = start.reinterpret((long) stride * height, arena, null).asReadOnly();
    }

    /** Larger for a later picture. */
    public long number() {
        return number;
    }

    public int width() {
        return width;
    }

    public int height() {
        return height;
    }

    /** Bytes from a row to the next. */
    public int stride() {
        return stride;
    }

    /** Its pixels for each of the page's points. */
    public float scale() {
        return scale;
    }

    /** What changed since the picture it was asked after. */
    public List<Rect> dirty() {
        return List.copyOf(dirty);
    }

    /** Its bytes B, G, R, A, premultiplied by alpha, the top row first. */
    public MemorySegment pixels() {
        return pixels;
    }

    /**
     * Copies what changed into an image of the same size, as {@link java.awt.image.BufferedImage#TYPE_INT_ARGB_PRE} keeps it.
     *
     * @param rowLength how many integers of {@code image} make a row
     */
    public void copyTo(int[] image, int rowLength) {
        for (Rect r : dirty) {
            for (int y = r.y; y < r.y + r.height; y++) {
                MemorySegment.copy(pixels, ARGB, (long) y * stride + 4L * r.x, image, y * rowLength + r.x, r.width);
            }
        }
    }

    @Override
    public void close() {
        if (!arena.scope().isAlive()) return;
        arena.close();
        library.call(LilyFrame.Function.RELEASE, token);
    }
}
