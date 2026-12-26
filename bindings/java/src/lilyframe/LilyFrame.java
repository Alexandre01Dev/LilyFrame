package lilyframe;

import static java.lang.foreign.ValueLayout.ADDRESS;
import static java.lang.foreign.ValueLayout.JAVA_FLOAT;
import static java.lang.foreign.ValueLayout.JAVA_INT;
import static java.lang.foreign.ValueLayout.JAVA_LONG;

import java.lang.foreign.Arena;
import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.Linker;
import java.lang.foreign.MemoryLayout;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.SymbolLookup;
import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodType;
import java.net.URI;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.EnumMap;
import java.util.List;
import java.util.Map;
import java.util.stream.Collectors;
import lilyframe.LilyFrameException.Status;

/**
 * The native library: found, compared with the interface this binding knows, and called. It is loaded once, by the first
 * view or by {@link #open}, and stays until the process ends.
 */
public final class LilyFrame {
    static final int ABI = 1;

    /** Its functions, with what they take; all of them answer a 32-bit number. */
    enum Function {
        ABI_VERSION("lfe_abi_version"),
        LAST_ERROR("lfe_last_error", ADDRESS, JAVA_INT, ADDRESS),
        INIT("lfe_init", JAVA_INT, ADDRESS),
        CREATE("lfe_view_create", JAVA_INT, ADDRESS, ADDRESS),
        DESTROY("lfe_view_destroy", JAVA_LONG),
        LOAD_FOLDER("lfe_view_load_folder", JAVA_LONG, ADDRESS, ADDRESS),
        LOAD_FILE("lfe_view_load_file", JAVA_LONG, ADDRESS),
        LOAD_HTML("lfe_view_load_html", JAVA_LONG, ADDRESS, JAVA_INT),
        UPDATE("lfe_view_update", JAVA_LONG, ADDRESS),
        WAIT("lfe_view_wait", JAVA_LONG, JAVA_INT, JAVA_INT),
        RESIZE("lfe_view_resize", JAVA_LONG, JAVA_INT, JAVA_INT, JAVA_FLOAT),
        FOCUS("lfe_view_focus", JAVA_LONG, JAVA_INT),
        VISIBLE("lfe_view_visible", JAVA_LONG, JAVA_INT),
        COLOR_SCHEME("lfe_view_color_scheme", JAVA_LONG, JAVA_INT),
        ACQUIRE("lfe_view_acquire", JAVA_LONG, ADDRESS),
        RELEASE("lfe_view_release", JAVA_LONG),
        ALPHA_AT("lfe_view_alpha_at", JAVA_LONG, JAVA_FLOAT, JAVA_FLOAT, ADDRESS),
        POLL("lfe_view_poll", JAVA_LONG, ADDRESS, ADDRESS, JAVA_INT),
        POINTER("lfe_view_pointer", JAVA_LONG, JAVA_INT, JAVA_FLOAT, JAVA_FLOAT, JAVA_INT, JAVA_INT),
        WHEEL("lfe_view_wheel", JAVA_LONG, JAVA_FLOAT, JAVA_FLOAT, JAVA_FLOAT, JAVA_FLOAT, JAVA_INT, JAVA_INT),
        KEY("lfe_view_key", JAVA_LONG, JAVA_INT, JAVA_INT, JAVA_INT, ADDRESS),
        TEXT("lfe_view_text", JAVA_LONG, ADDRESS, JAVA_INT),
        COMPOSE("lfe_view_compose", JAVA_LONG, ADDRESS, JAVA_INT, JAVA_INT, JAVA_INT),
        CLIPBOARD("lfe_view_clipboard", JAVA_LONG, ADDRESS, JAVA_INT),
        POST("lfe_view_post", JAVA_LONG, ADDRESS, JAVA_INT),
        OPEN("lfe_view_open", JAVA_LONG, ADDRESS),
        OPEN_SOURCES("lfe_view_open_sources", JAVA_LONG, ADDRESS, JAVA_INT),
        SET("lfe_view_set", JAVA_LONG, ADDRESS, ADDRESS, JAVA_INT),
        GET("lfe_view_get", JAVA_LONG, ADDRESS, ADDRESS, JAVA_INT, ADDRESS),
        CALL("lfe_view_call", JAVA_LONG, ADDRESS, ADDRESS, JAVA_INT, ADDRESS),
        RESULT("lfe_view_result", JAVA_LONG, JAVA_INT, JAVA_INT, ADDRESS, JAVA_INT, ADDRESS),
        DEFINE("lfe_view_define", JAVA_LONG, ADDRESS, ADDRESS, ADDRESS),
        REPLY_JSON("lfe_reply_json", ADDRESS, ADDRESS, JAVA_INT),
        REPLY_ERROR("lfe_reply_error", ADDRESS, ADDRESS),
        REPLY_LATER("lfe_reply_later", ADDRESS, ADDRESS),
        ANSWER("lfe_view_answer", JAVA_LONG, JAVA_INT, ADDRESS, JAVA_INT, ADDRESS),
        STYLE("lfe_view_style", JAVA_LONG, ADDRESS, ADDRESS),
        ALLOW("lfe_view_allow", JAVA_LONG, ADDRESS, ADDRESS, ADDRESS),
        RUN("lfe_view_run", JAVA_LONG, ADDRESS, ADDRESS, JAVA_INT, ADDRESS),
        GO("lfe_view_go", JAVA_LONG, JAVA_INT),
        DESCRIBE("lfe_view_describe", JAVA_LONG, ADDRESS, JAVA_INT, ADDRESS),
        KEY_FROM_NAME("lfe_key_from_name", ADDRESS);

        private final String symbol;
        private final MemoryLayout[] takes;

        Function(String symbol, MemoryLayout... takes) {
            this.symbol = symbol;
            this.takes = takes;
        }
    }

    private static LilyFrame loaded;

    private final Map<Function, MethodHandle> handles = new EnumMap<>(Function.class);

    private LilyFrame(Path file) {
        SymbolLookup symbols;
        try {
            // (Never unloaded: its threads may outlive the last view.)
            symbols = SymbolLookup.libraryLookup(file, Arena.global());
        } catch (IllegalArgumentException e) {
            throw new UnsatisfiedLinkError(file + " could not be loaded: " + e.getMessage());
        }
        bind(symbols, Function.ABI_VERSION);
        int abi = status(Function.ABI_VERSION);
        if (abi != ABI) {
            throw new LilyFrameException(Status.ABI_MISMATCH, file + " is of the ABI " + abi + ", and this binding of " + ABI);
        }
        for (Function function : Function.values()) bind(symbols, function);
    }

    private void bind(SymbolLookup symbols, Function function) {
        MemorySegment address = symbols.find(function.symbol)
            .orElseThrow(() -> new UnsatisfiedLinkError(function.symbol + " is not in the library"));
        MethodHandle handle = Linker.nativeLinker().downcallHandle(address, FunctionDescriptor.of(JAVA_INT, function.takes));
        handles.put(function, handle.asSpreader(Object[].class, function.takes.length)
            .asType(MethodType.methodType(int.class, Object[].class)));
    }

    /**
     * Optional, once, before the first view.
     *
     * @param library the library's file; null: {@code $LILYFRAME_EMBED}, then beside this binding, then {@code bindings/lib}
     * @param data the folder where pages granted {@link View.Grant#STORAGE} keep it; null: in memory
     * @param frog Froglet's compiler, which builds the pages that changed; null: {@code $LILYFRAME_FROG}, then the
     *     {@code PATH}'s; "": none, as in a program that is shipped
     */
    public static void open(Path library, Path data, String frog) {
        open(library, data, frog, null);
    }

    /**
     * The same.
     *
     * @param pageHost the folder of the program that shows pages of the web; null: {@code web}, beside the library
     */
    public static synchronized void open(Path library, Path data, String frog, Path pageHost) {
        if (loaded != null) throw new IllegalStateException("LilyFrame is open already: call open before the first view");
        loaded = new LilyFrame(library != null ? library.toAbsolutePath() : find());
        if (data == null && frog == null && pageHost == null) return;
        try (Arena arena = Arena.ofConfined()) {
            MemorySegment options = arena.allocate(64, 8);
            options.set(JAVA_INT, 0, 64);
            if (data != null) options.set(ADDRESS, 16, name(arena, data.toAbsolutePath().toString()));
            if (frog != null) options.set(ADDRESS, 24, name(arena, frog.isEmpty() ? "" : Path.of(frog).toAbsolutePath().toString()));
            if (pageHost != null) options.set(ADDRESS, 32, name(arena, pageHost.toAbsolutePath().toString()));
            loaded.call(Function.INIT, ABI, options);
        }
    }

    static synchronized LilyFrame get() {
        if (loaded == null) loaded = new LilyFrame(find());
        return loaded;
    }

    private static Path find() {
        String file = System.mapLibraryName("lilyframe_embed");
        List<Path> places = new ArrayList<>();
        String told = System.getenv("LILYFRAME_EMBED");
        if (told != null && !told.isEmpty()) places.add(Path.of(told).toAbsolutePath());
        Path beside = folder();
        if (beside != null) {
            places.add(beside.resolve(file));
            // (In LilyFrame's repository: from bindings/java/build to bindings/lib.)
            places.add(beside.resolve("../../lib").normalize().resolve(file));
        }
        return places.stream().filter(Files::isRegularFile).findFirst().orElseThrow(() -> new UnsatisfiedLinkError(
            "LilyFrame's library was not found" + (told == null ? " ($LILYFRAME_EMBED is not set)" : "") + "; looked for "
                + places.stream().map(Path::toString).collect(Collectors.joining(", "))));
    }

    /** Where this class is: the folder of its jar, or of its classes. Null when it is in neither. */
    private static Path folder() {
        try {
            URI from = LilyFrame.class.getProtectionDomain().getCodeSource().getLocation().toURI();
            Path path = Path.of(from).toAbsolutePath();
            return Files.isDirectory(path) ? path : path.getParent();
        } catch (Exception e) {
            return null;
        }
    }

    /** Calls a function and gives its status back. The arguments have the exact types of {@link Function}. */
    int status(Function function, Object... arguments) {
        try {
            return (int) handles.get(function).invokeExact(arguments);
        } catch (RuntimeException | Error e) {
            throw e;
        } catch (Throwable e) {
            throw new AssertionError(e);
        }
    }

    /** Calls a function whose answer other than OK is an error. */
    void call(Function function, Object... arguments) {
        int status = status(function, arguments);
        if (status != 0) throw failure(status);
    }

    /** The error of the call this thread has just made. */
    LilyFrameException failure(int status) {
        try (Arena arena = Arena.ofConfined()) {
            // (A build that fails tells all its mistakes: they may be long.)
            MemorySegment text = arena.allocate(16 << 10);
            status(Function.LAST_ERROR, text, (int) text.byteSize(), MemorySegment.NULL);
            return new LilyFrameException(Status.of(status), text.getString(0));
        }
    }

    /** A text that ends with a NUL, for the functions that take no length: they would stop at one inside it. */
    static MemorySegment name(Arena arena, String text) {
        if (text.indexOf('\0') >= 0) throw new IllegalArgumentException("a path or a name holds no NUL");
        return arena.allocateFrom(text);
    }

    static byte[] utf8(String text) {
        return text.getBytes(StandardCharsets.UTF_8);
    }
}
