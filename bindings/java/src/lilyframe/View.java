package lilyframe;

import static java.lang.foreign.ValueLayout.ADDRESS;
import static java.lang.foreign.ValueLayout.JAVA_BYTE;
import static java.lang.foreign.ValueLayout.JAVA_DOUBLE;
import static java.lang.foreign.ValueLayout.JAVA_FLOAT;
import static java.lang.foreign.ValueLayout.JAVA_INT;
import static java.lang.foreign.ValueLayout.JAVA_LONG;

import java.lang.foreign.Arena;
import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.Linker;
import java.lang.foreign.MemorySegment;
import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.time.Duration;
import java.util.concurrent.Executor;
import java.util.function.Consumer;
import lilyframe.LilyFrame.Function;
import lilyframe.LilyFrameException.Status;

/**
 * A page: laid out, run and drawn by the library, shown and given its input by the application. {@link Page} is one that is
 * bound to its program too. Coordinates are the page's points (CSS pixels) from its top left corner.
 *
 * <p>A page lives inside {@link #update} and {@link #await}, always called from one thread, which also closes the view; that
 * is a platform thread with a stack of 1 MiB for a {@link Page}, of 2 MiB for another page with scripts. With
 * {@link Options#threaded}, a thread of the library's runs it. Everything else may be called from any thread, and returns at once.
 *
 * <p>A call the library refuses is a {@link LilyFrameException}, also any call after {@link #close}. A view that is not
 * closed lives as long as the process: no finalizer could end it from the page's thread.
 */
public class View implements AutoCloseable {
    /** Modifier keys, as bits; SUPER is Command, or the Windows key. */
    public static final int SHIFT = 1, CONTROL = 2, ALT = 4, SUPER = 8;

    /** What a page may reach beyond its folder. */
    public enum Grant { NETWORK, CLIPBOARD_WRITE, STORAGE, NATIVE_LOGIC }

    public enum Pointer { MOVE, DOWN, UP, LEAVE }

    public enum Button { LEFT, RIGHT, MIDDLE }

    public enum Wheel { NOTCHES, PIXELS }

    public enum Key { UP, DOWN, REPEAT }

    /** The user's buttons for pages of the web; STOP gives up the page on its way. */
    public enum Go { BACK, FORWARD, RELOAD, STOP }

    /** LOADED: the page is there and drawn once. IDLE: also, all input is answered and nothing is about to change it. */
    public enum Until { LOADED, IDLE }

    /** What a view is made with. */
    public static final class Options {
        final int width;
        final int height;
        boolean transparent;
        private float scale = 1;
        private boolean scripts = true;
        boolean threaded;
        boolean watched;
        Duration timeout = Duration.ofSeconds(10);
        private boolean dark;
        private int maxFps;
        private int grants;
        private Executor executor;
        private Consumer<View> wake;

        /** The page's size, in its points. */
        public Options(int width, int height) {
            this.width = width;
            this.height = height;
        }

        /** For a {@link Script}, which has no picture. */
        public Options() {
            this(1, 1);
        }

        /** The picture's pixels for each of the page's points, 0.25 to 8. */
        public Options scale(double scale) {
            this.scale = (float) scale;
            return this;
        }

        /** What the page does not paint stays transparent, in place of white. */
        public Options transparent() {
            transparent = true;
            return this;
        }

        public Options withoutScripts() {
            scripts = false;
            return this;
        }

        /** A thread of the library's runs the page: no {@link View#update}. */
        public Options threaded() {
            threaded = true;
            return this;
        }

        /**
         * For development: what a {@link Page} shows is loaded again when one of its files is saved, with the values it had. A
         * mistake goes to {@code System.err}, with its file, line and column, and the page stays.
         */
        public Options watch() {
            watched = true;
            return this;
        }

        /** How long {@link Page#call} waits for an answer; 10 seconds by default. */
        public Options timeout(Duration timeout) {
            this.timeout = timeout;
            return this;
        }

        /** Pictures a second at most, for a threaded page that moves; 60 by default. */
        public Options maxFps(int maxFps) {
            this.maxFps = maxFps;
            return this;
        }

        public Options dark() {
            dark = true;
            return this;
        }

        public Options grant(Grant grant) {
            grants |= 1 << grant.ordinal();
            return this;
        }

        /**
         * {@code task} runs on {@code executor} each time there is something to poll, to draw or to update: once until the
         * view is polled or updated. The executor only queues it, on the application's own loop: a task that runs at once
         * would be inside the library, where an update or a close is refused. Close the view on that loop too, or the task
         * may find it closed.
         */
        public Options wake(Executor executor, Consumer<View> task) {
            this.executor = executor;
            wake = task;
            return this;
        }
    }

    final LilyFrame library = LilyFrame.get();
    private final Executor executor;
    private final Consumer<View> wake;
    /** Holds what the library calls. Shared: it does from its threads, and any thread may close a threaded view. */
    final Arena arena = Arena.ofShared();
    final long number;
    private volatile boolean closed;
    /** The last ADDRESS taken. */
    private volatile Event place = new Event(Event.Kind.ADDRESS, "", 0, 0, 0, 0, 0);

    public View(Options options) {
        executor = options.executor;
        wake = options.wake;
        boolean made = false;
        try (Arena call = Arena.ofConfined()) {
            MemorySegment o = call.allocate(88, 8);
            o.set(JAVA_INT, 0, 88);
            o.set(JAVA_INT, 4, (options.transparent ? 1 : 0) | (options.scripts ? 0 : 2) | (options.threaded ? 4 : 0) | (options.watched ? 8 : 0));
            o.set(JAVA_INT, 8, options.width);
            o.set(JAVA_INT, 12, options.height);
            o.set(JAVA_FLOAT, 16, options.scale);
            o.set(JAVA_INT, 24, options.grants);
            o.set(JAVA_INT, 28, options.dark ? 1 : 0);
            o.set(JAVA_INT, 32, options.maxFps);
            if (wake != null) o.set(ADDRESS, 40, callback());
            MemorySegment out = call.allocate(JAVA_LONG);
            library.call(Function.CREATE, LilyFrame.ABI, o, out);
            number = out.get(JAVA_LONG, 0);
            made = true;
        } finally {
            if (!made) arena.close();
        }
    }

    private MemorySegment callback() {
        MethodHandle woken;
        try {
            woken = MethodHandles.lookup().bind(this, "woken", MethodType.methodType(void.class, MemorySegment.class, long.class));
        } catch (ReflectiveOperationException e) {
            throw new AssertionError(e);
        }
        return Linker.nativeLinker().upcallStub(woken, FunctionDescriptor.ofVoid(ADDRESS, JAVA_LONG), arena);
    }

    private void woken(MemorySegment context, long view) {
        try {
            executor.execute(() -> {
                if (!closed) wake.accept(this);
            });
        } catch (Throwable refused) {
            // An exception that left this method would end the process.
            refused.printStackTrace();
        }
    }

    /** Ends the page and its view; a second time is nothing. A page updated by the application is closed by the same thread. */
    @Override
    public void close() {
        int status = library.status(Function.DESTROY, number);
        if (status == Status.OK.ordinal()) {
            closed = true;
            // (The library promises that it calls nothing of this view any more.)
            arena.close();
        } else if (status != Status.INVALID_VIEW.ordinal()) {
            throw library.failure(status);
        }
    }

    public boolean isClosed() {
        return closed;
    }

    /**
     * The address of the page of the web in the picture, as the events polled so far say it; "" for a page of the program's own.
     * Show it to the user: it is whose page they see, whatever the page says of itself.
     */
    public String address() {
        return place.text();
    }

    /** Whether {@link #go} has a page to go back to, as the events polled so far say it. */
    public boolean canGoBack() {
        return (place.value() & 1) != 0;
    }

    public boolean canGoForward() {
        return (place.value() & 2) != 0;
    }

    /** Back, forward, again, or stop, for pages of the web; false: there is nowhere to go. An event tells how it went. */
    public boolean go(Go where) {
        int status = library.status(Function.GO, number, where.ordinal() + 1);
        if (status != Status.OK.ordinal() && status != Status.NOTHING.ordinal()) throw library.failure(status);
        return status == Status.OK.ordinal();
    }

    /** Asks for another page. */
    void ask(Runnable open) {
        open.run();
    }

    /** Shows a page of a site: it reads that folder and nothing else. {@link #await}, or an event, tells how the last one asked for went. */
    public void load(Path folder, String page) {
        String site = folder.toAbsolutePath().toString();
        ask(() -> {
            try (Arena call = Arena.ofConfined()) {
                library.call(Function.LOAD_FOLDER, number, LilyFrame.name(call, site), LilyFrame.name(call, page));
            }
        });
    }

    /** Shows an HTML file, whose folder is its site. */
    public void load(Path file) {
        ask(() -> {
            try (Arena call = Arena.ofConfined()) {
                library.call(Function.LOAD_FILE, number, LilyFrame.name(call, file.toAbsolutePath().toString()));
            }
        });
    }

    /** Shows a page given as text; it has no folder. */
    public void loadHtml(String html) {
        ask(() -> text(Function.LOAD_HTML, html));
    }

    /** The page's turn, now. In how many seconds it wants the next: 0 at once, below 0 when only input or a wake changes it. */
    public double update() {
        try (Arena call = Arena.ofConfined()) {
            MemorySegment wanted = call.allocate(JAVA_DOUBLE);
            int status = library.status(Function.UPDATE, number, wanted);
            if (status != Status.OK.ordinal() && status != Status.NOTHING.ordinal()) throw library.failure(status);
            return wanted.get(JAVA_DOUBLE, 0);
        }
    }

    /** Blocks this thread until the page is there, or idle; false when it is not in the time given. For tests and captures. */
    public boolean await(Until until, Duration time) {
        int status = library.status(Function.WAIT, number, until.ordinal() + 1, Math.clamp(time.toMillis(), 0, Integer.MAX_VALUE));
        if (status != Status.OK.ordinal() && status != Status.TIMEOUT.ordinal()) throw library.failure(status);
        return status == Status.OK.ordinal();
    }

    public void resize(int width, int height, double scale) {
        library.call(Function.RESIZE, number, width, height, (float) scale);
    }

    /** Whether the keyboard is the page's. */
    public void focus(boolean on) {
        library.call(Function.FOCUS, number, on ? 1 : 0);
    }

    /** Hidden, a page draws nothing and its animations wait. */
    public void visible(boolean on) {
        library.call(Function.VISIBLE, number, on ? 1 : 0);
    }

    public void dark(boolean on) {
        library.call(Function.COLOR_SCHEME, number, on ? 1 : 0);
    }

    /** The newest picture, or null when none is newer than the one named: its {@code dirty} is what changed since. 0: none. */
    public Picture picture(long since) {
        try (Arena call = Arena.ofConfined()) {
            MemorySegment frame = call.allocate(Picture.FRAME_SIZE, 8);
            frame.set(JAVA_INT, 0, (int) Picture.FRAME_SIZE);
            frame.set(JAVA_LONG, 8, since);
            int status = library.status(Function.ACQUIRE, number, frame);
            if (status == Status.NOTHING.ordinal()) return null;
            if (status != Status.OK.ordinal()) throw library.failure(status);
            return new Picture(library, frame);
        }
    }

    /** The opacity of the last picture at a point, 0 to 255: over a scene, the pointer is the page's where it is not 0. */
    public int alphaAt(double x, double y) {
        try (Arena call = Arena.ofConfined()) {
            MemorySegment alpha = call.allocate(JAVA_INT);
            library.call(Function.ALPHA_AT, number, (float) x, (float) y, alpha);
            return alpha.get(JAVA_INT, 0);
        }
    }

    /** The oldest thing the page said, or null when there is none. */
    public Event poll() {
        return next(false);
    }

    /** The oldest event; null also, when {@code here}, where it is the address of another page, which stays there. */
    final Event next(boolean here) {
        try (Arena call = Arena.ofConfined()) {
            MemorySegment event = call.allocate(32, 4);
            event.set(JAVA_INT, 0, 32);
            MemorySegment text = call.allocate(4096);
            // (Without room for its text, an event is seen and stays.)
            for (boolean seen = !here;;) {
                int status = library.status(Function.POLL, number, event, text, seen ? (int) text.byteSize() : 0);
                if (status == Status.NOTHING.ordinal()) return null;
                int kind = event.get(JAVA_INT, 4);
                long length = Integer.toUnsignedLong(event.get(JAVA_INT, 28));
                if (status == Status.BUFFER_TOO_SMALL.ordinal()) {
                    if (!seen && kind == Event.Kind.ADDRESS.ordinal() + 1) return null;
                    if (length >= text.byteSize()) text = call.allocate(length + 1);
                    seen = true;
                    continue;
                }
                if (status != Status.OK.ordinal()) throw library.failure(status);
                seen = !here;
                // (A later library may say more than this binding knows.)
                if (kind < 1 || kind > Event.Kind.values().length) continue;
                Event said = new Event(Event.Kind.values()[kind - 1],
                    new String(text.asSlice(0, length).toArray(JAVA_BYTE), StandardCharsets.UTF_8), event.get(JAVA_INT, 8),
                    event.get(JAVA_FLOAT, 12), event.get(JAVA_FLOAT, 16), event.get(JAVA_FLOAT, 20), event.get(JAVA_FLOAT, 24));
                if (said.kind() == Event.Kind.ADDRESS) place = said;
                return said;
            }
        }
    }

    public void pointer(Pointer kind, double x, double y, Button button, int modifiers) {
        library.call(Function.POINTER, number, kind.ordinal() + 1, (float) x, (float) y, button.ordinal(), modifiers);
    }

    /** Positive {@code dy}: towards the page's end. */
    public void wheel(double x, double y, double dx, double dy, Wheel unit, int modifiers) {
        library.call(Function.WHEEL, number, (float) x, (float) y, (float) dx, (float) dy, unit.ordinal(), modifiers);
    }

    /**
     * A key.
     *
     * @param code its place, as the web's {@code KeyboardEvent.code} names it ("KeyA", "Enter"); null: not known
     * @param text what it types, or null; with Control or Command held, its letter
     */
    public void key(Key action, String code, int modifiers, String text) {
        try (Arena call = Arena.ofConfined()) {
            int key = code == null ? 0 : library.status(Function.KEY_FROM_NAME, LilyFrame.name(call, code));
            MemorySegment typed = text == null ? MemorySegment.NULL : LilyFrame.name(call, text);
            library.call(Function.KEY, number, action.ordinal(), key, modifiers, typed);
        }
    }

    /** Text typed, pasted or dictated, without a key. */
    public void text(String text) {
        text(Function.TEXT, text);
    }

    /** An input method's text, shown at the caret until {@link #text} replaces it; its selection is in {@code char}s. */
    public void compose(String text, int start, int end) {
        try (Arena call = Arena.ofConfined()) {
            byte[] bytes = LilyFrame.utf8(text);
            library.call(Function.COMPOSE, number, call.allocateFrom(JAVA_BYTE, bytes), bytes.length,
                LilyFrame.utf8(text.substring(0, start)).length, LilyFrame.utf8(text.substring(0, end)).length);
        }
    }

    /** The text the next paste takes: given when the user asks to paste, before the key that asks it. */
    public void clipboard(String text) {
        text(Function.CLIPBOARD, text);
    }

    /** JSON for the page's {@code lilyframe.onmessage}. */
    public void post(String json) {
        text(Function.POST, json);
    }

    private void text(Function function, String text) {
        try (Arena call = Arena.ofConfined()) {
            byte[] bytes = LilyFrame.utf8(text);
            library.call(function, number, call.allocateFrom(JAVA_BYTE, bytes), bytes.length);
        }
    }
}
