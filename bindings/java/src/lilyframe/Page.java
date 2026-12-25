package lilyframe;

import static java.lang.foreign.ValueLayout.ADDRESS;
import static java.lang.foreign.ValueLayout.JAVA_BYTE;
import static java.lang.foreign.ValueLayout.JAVA_INT;

import java.io.Serializable;
import java.lang.foreign.Arena;
import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.Linker;
import java.lang.foreign.MemorySegment;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;
import java.lang.invoke.SerializedLambda;
import java.lang.reflect.Method;
import java.net.InetAddress;
import java.net.UnknownHostException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.time.Duration;
import java.util.Arrays;
import java.util.Comparator;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.CompletionException;
import java.util.concurrent.CompletionStage;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.LinkedBlockingDeque;
import java.util.function.Consumer;
import java.util.function.UnaryOperator;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import lilyframe.LilyFrame.Function;
import lilyframe.LilyFrameException.Status;

/**
 * A page of the application's own, bound to it: a {@code .fletx} file with its {@code .moss} styles, or an {@code .html} one.
 *
 * <pre>{@code
 * Page hud = Page.open(Path.of("ui/hud.fletx"), new Page.Options(300, 260).scale(2));
 * hud.define("price", (String item) -> prices.get(item));      // its `extern "app" fun price(item: String): Int`
 * hud.onChange("health", Long.class, System.out::println);     // told when the page changes it
 * hud.set("health", 73);                                       // a value of its `store`
 * long now = hud.call("heal", Long.class, 10);                 // its `export fun heal(amount: Int): Int`
 * hud.setStyle("color.accent", "#2f9e44");                     // a MOSS token
 * }</pre>
 *
 * <p>An address, {@code "https://example.com"}, opens as a path does: a page of the web, in a process of its own, which has nothing
 * of the program's but what {@link #allow} gives its site. {@link #address} says whose page is in the picture: show it.
 *
 * <pre>{@code
 * page.define("open", (String sample) -> editor.open(samples.get(sample)));
 * page.allow("https://docs.example.com", List.of("open"), List.of("theme"));
 * page.show("https://docs.example.com/start");                 // there: lilyframe.app.open("Ball"), lilyframe.values.theme
 * page.set("theme", "dark");
 * }</pre>
 *
 * <p>Values are as {@link Json} says: a record is one, a {@code List<Item>} is read as {@code Item[]}. A wrong name or type is
 * a {@link LilyFrameException} at the call.
 *
 * <p>The page calls the application's functions during its turn, on the thread that runs it: that of {@link #update},
 * {@link #await} and {@link #call}, or the library's when the page is {@link View.Options#threaded}. What they throw is an
 * error in the page, and is written on {@code System.err}. From inside one, {@link #send} the page something: a call, an update
 * or a close is refused, for the page waits. Listeners are called from {@code update}, {@code await}, {@code call},
 * {@code run} and {@code poll}.
 */
public class Page extends View {
    private static final Duration OPENING = Duration.ofSeconds(60);
    private static final int MAX_NAME = 1024;
    /** The most events kept for {@link #poll}, and taken in one go: a page may talk without end. */
    private static final int MAX_SAID = 4096;

    /** A file given as text; the first one is the page. */
    public record Source(String name, String text) {}

    // What `define` takes: an Answer gives the page a value, an Action gives none.

    public interface Answer0 extends Serializable {
        Object answer() throws Exception;
    }

    public interface Answer1<A> extends Serializable {
        Object answer(A a) throws Exception;
    }

    public interface Answer2<A, B> extends Serializable {
        Object answer(A a, B b) throws Exception;
    }

    public interface Answer3<A, B, C> extends Serializable {
        Object answer(A a, B b, C c) throws Exception;
    }

    public interface Action0 extends Serializable {
        void act() throws Exception;
    }

    public interface Action1<A> extends Serializable {
        void act(A a) throws Exception;
    }

    public interface Action2<A, B> extends Serializable {
        void act(A a, B b) throws Exception;
    }

    public interface Action3<A, B, C> extends Serializable {
        void act(A a, B b, C c) throws Exception;
    }

    /** An event, and the origin of the page of the web that said it, "" for one of the program's own. */
    private record Said(Event event, String from) {}

    /** What {@link #allow} gives a site. */
    private record Given(Set<String> functions, Set<String> values) {}

    private interface Body {
        Object run(Object[] arguments) throws Exception;
    }

    /** From the JSON of the arguments to that of the answer: a String, or a CompletionStage of one. */
    private interface Defined {
        Object answer(String arguments) throws Exception;
    }

    private final boolean threaded;
    private final boolean watched;
    private final Duration timeout;
    /** The one function the library calls, for them all: it lives as long as the view. */
    private final MemorySegment called = stub();
    private final Map<String, Defined> functions = new ConcurrentHashMap<>();
    private final Map<String, List<Consumer<String>>> listeners = new ConcurrentHashMap<>();
    /** Events heard while something else was asked, for {@link #poll}; the oldest are lost when nobody takes them. */
    private final LinkedBlockingDeque<Said> said = new LinkedBlockingDeque<>(MAX_SAID);
    private final Map<String, Given> sites = new ConcurrentHashMap<>();
    /** The program takes events by {@link #poll}. */
    private volatile boolean polls;
    /** The program asked for a page, which has not come yet. */
    private volatile boolean asks;

    /** A page to {@link #show}, for an application that does not wait for it: an event tells how it went. */
    public Page(Options options) {
        super(options);
        threaded = options.threaded;
        watched = options.watched;
        timeout = options.timeout;
    }

    /** The page of a file, or of a folder, there and drawn; Froglet's is built first when it changed. An error says why not. */
    public static Page open(Path path, Options options) {
        return opened(new Page(options), page -> page.show(path));
    }

    /** The same by its path as a text, or by an address, "https://example.com": a page of the web. */
    public static Page open(String pathOrAddress, Options options) {
        return opened(new Page(options), page -> page.show(pathOrAddress));
    }

    /** The same from texts. */
    public static Page open(Options options, Source... sources) {
        return opened(new Page(options), page -> page.show(sources));
    }

    static <P extends Page> P opened(P page, Consumer<P> show) {
        try {
            show.accept(page);
            if (!page.await(Until.LOADED, OPENING)) {
                throw new LilyFrameException(Status.TIMEOUT, "the page was not there after " + OPENING.toSeconds() + " s");
            }
            return page;
        } catch (Throwable e) {
            page.close();
            throw e;
        }
    }

    /** Shows another page in this one's place, at its next turns; functions stay defined. */
    public void show(Path path) {
        open(path.toAbsolutePath().toString());
    }

    /**
     * The same by its path as a text, or by an address, "https://example.com": a page of the web. An error of
     * {@link Status#UNSUPPORTED} says what is missing where none can be shown.
     */
    public void show(String pathOrAddress) {
        boolean web = pathOrAddress.regionMatches(true, 0, "https://", 0, 8) || pathOrAddress.regionMatches(true, 0, "http://", 0, 7);
        if (web) open(pathOrAddress);
        else show(Path.of(pathOrAddress));
    }

    private void open(String place) {
        ask(() -> {
            try (Arena call = Arena.ofConfined()) {
                library.call(Function.OPEN, number, LilyFrame.name(call, place));
            }
        });
    }

    public void show(Source... sources) {
        try (Arena call = Arena.ofConfined()) {
            MemorySegment files = call.allocate(24L * Math.max(sources.length, 1), 8);
            for (int i = 0; i < sources.length; i++) {
                byte[] text = LilyFrame.utf8(sources[i].text);
                files.set(ADDRESS, 24L * i, LilyFrame.name(call, sources[i].name));
                files.set(ADDRESS, 24L * i + 8, call.allocateFrom(JAVA_BYTE, text));
                files.set(JAVA_INT, 24L * i + 16, text.length);
            }
            ask(() -> library.call(Function.OPEN_SOURCES, number, files, sources.length));
        }
    }

    // ---- Values. ----

    public void set(String name, Object value) {
        setJson(name, Json.write(value));
    }

    /** The last value, the application's or the page's: {@code hud.get("health", Long.class)}. */
    public <T> T get(String name, Class<T> type) {
        return Json.read(getJson(name), type);
    }

    /**
     * Calls the listener when the page changes the value; not when the application sets it. A value of another type, as a site may
     * write one, goes to {@code System.err} instead.
     */
    public <T> void onChange(String name, Class<T> type, Consumer<T> listener) {
        listeners.computeIfAbsent(name, any -> new CopyOnWriteArrayList<>()).add(json -> {
            T value;
            try {
                value = Json.read(json, type);
            } catch (IllegalArgumentException e) {
                System.err.println(name + ": " + e.getMessage());
                return;
            }
            listener.accept(value);
        });
    }

    public void setJson(String name, String json) {
        try (Arena call = Arena.ofConfined()) {
            byte[] value = LilyFrame.utf8(json);
            library.call(Function.SET, number, LilyFrame.name(call, name), call.allocateFrom(JAVA_BYTE, value), value.length);
        }
    }

    public String getJson(String name) {
        try (Arena call = Arena.ofConfined()) {
            String json = read(Function.GET, number, LilyFrame.name(call, name));
            if (json == null) throw new LilyFrameException(Status.NOTHING, name + " has no value: the page gave none yet");
            return json;
        }
    }

    // ---- Functions. ----

    /** Calls a function of the page's and waits for its answer; {@code Void.class}: for its end. */
    public <T> T call(String function, Class<T> type, Object... arguments) {
        return Json.read(callJson(function, Json.write(arguments)), type);
    }

    /** Calls a function of the page's without waiting; a failure is told on its console. */
    public void send(String function, Object... arguments) {
        sendJson(function, Json.write(arguments));
    }

    /** {@code arguments} is a JSON array. */
    public String callJson(String function, String arguments) {
        try (Arena call = Arena.ofConfined()) {
            MemorySegment asked = call.allocate(JAVA_INT);
            ask(function, arguments, asked);
            return answer(asked.get(JAVA_INT, 0));
        }
    }

    private String answer(int asked) {
        String answer = read(Function.RESULT, number, asked, Math.clamp(timeout.toMillis(), 0, Integer.MAX_VALUE));
        // (The turns of a threaded page are not this thread's, and neither are its listeners.)
        if (!threaded) hear();
        return answer;
    }

    public void sendJson(String function, String arguments) {
        ask(function, arguments, MemorySegment.NULL);
    }

    private void ask(String function, String arguments, MemorySegment asked) {
        try (Arena call = Arena.ofConfined()) {
            byte[] given = LilyFrame.utf8(arguments);
            library.call(Function.CALL, number, LilyFrame.name(call, function), call.allocateFrom(JAVA_BYTE, given), given.length, asked);
        }
    }

    /**
     * Gives the page a function by its name. A lambda says the types of what it takes: {@code (String item) -> 250},
     * {@code (Item[] items) -> bag.add(items)}. A {@link CompletionStage} it returns answers the page later.
     */
    public void define(String name, Answer0 function) {
        define(name, function, 0, a -> function.answer());
    }

    public <A> void define(String name, Answer1<A> function) {
        define(name, function, 1, a -> function.answer(at(a, 0)));
    }

    public <A, B> void define(String name, Answer2<A, B> function) {
        define(name, function, 2, a -> function.answer(at(a, 0), at(a, 1)));
    }

    public <A, B, C> void define(String name, Answer3<A, B, C> function) {
        define(name, function, 3, a -> function.answer(at(a, 0), at(a, 1), at(a, 2)));
    }

    public void define(String name, Action0 function) {
        define(name, function, 0, a -> {
            function.act();
            return null;
        });
    }

    public <A> void define(String name, Action1<A> function) {
        define(name, function, 1, a -> {
            function.act(at(a, 0));
            return null;
        });
    }

    public <A, B> void define(String name, Action2<A, B> function) {
        define(name, function, 2, a -> {
            function.act(at(a, 0), at(a, 1));
            return null;
        });
    }

    public <A, B, C> void define(String name, Action3<A, B, C> function) {
        define(name, function, 3, a -> {
            function.act(at(a, 0), at(a, 1), at(a, 2));
            return null;
        });
    }

    /** From the JSON array of the arguments to the JSON of the answer. */
    public void defineJson(String name, UnaryOperator<String> function) {
        put(name, function::apply);
    }

    /** Takes a function back: it is not running, nor called again, once this returns. */
    public void undefine(String name) {
        define(name, MemorySegment.NULL);
        functions.remove(name);
    }

    @SuppressWarnings("unchecked")
    private static <T> T at(Object[] arguments, int i) {
        return (T) arguments[i];
    }

    private void define(String name, Serializable function, int count, Body body) {
        Class<?>[] takes = takes(function, count);
        put(name, json -> {
            List<?> given = (List<?>) Json.parse(json);
            if (given.size() != count) {
                throw new IllegalArgumentException(name + " takes " + count + " arguments, and the page gives " + given.size());
            }
            Object[] arguments = new Object[count];
            for (int i = 0; i < count; i++) arguments[i] = Json.to(given.get(i), takes[i], name + "'s argument " + (i + 1));
            Object value = body.run(arguments);
            return value instanceof CompletionStage<?> later ? later.thenApply(Json::write) : Json.write(value);
        });
    }

    /** What a function takes. A lambda does not say it but through what it would be serialized as; a class has its method. */
    private static Class<?>[] takes(Serializable function, int count) {
        Class<?> type = function.getClass();
        try {
            Method written = type.getDeclaredMethod("writeReplace");
            written.setAccessible(true);
            if (written.invoke(function) instanceof SerializedLambda lambda) {
                return MethodType.fromMethodDescriptorString(lambda.getInstantiatedMethodType(), type.getClassLoader()).parameterArray();
            }
        } catch (ReflectiveOperationException notALambda) {
            // Looked for below.
        }
        for (Method method : type.getDeclaredMethods()) {
            boolean named = method.getName().equals("answer") || method.getName().equals("act");
            if (named && !method.isBridge() && method.getParameterCount() == count) return method.getParameterTypes();
        }
        Class<?>[] any = new Class<?>[count];
        Arrays.fill(any, Object.class);
        return any;
    }

    private void put(String name, Defined function) {
        functions.put(name, function);
        define(name, called);
    }

    private void define(String name, MemorySegment function) {
        try (Arena call = Arena.ofConfined()) {
            library.call(Function.DEFINE, number, LilyFrame.name(call, name), function, MemorySegment.NULL);
        }
    }

    private MemorySegment stub() {
        try {
            return Linker.nativeLinker().upcallStub(MethodHandles.lookup().bind(this, "called", MethodType.methodType(void.class,
                    MemorySegment.class, MemorySegment.class, MemorySegment.class, int.class, MemorySegment.class)),
                FunctionDescriptor.ofVoid(ADDRESS, ADDRESS, ADDRESS, JAVA_INT, ADDRESS), arena);
        } catch (ReflectiveOperationException e) {
            throw new AssertionError(e);
        }
    }

    /** The page calls the application. (An exception that left this method would end the process.) */
    private void called(MemorySegment context, MemorySegment name, MemorySegment arguments, int length, MemorySegment reply) {
        if (name.address() == 0 || arguments.address() == 0) return;
        try {
            String function = name.reinterpret(MAX_NAME).getString(0);
            Defined defined = functions.get(function);
            if (defined == null) throw new IllegalStateException("the application has no function " + function);
            Object answer = defined.answer(utf8(arguments.reinterpret(Integer.toUnsignedLong(length))));
            if (answer instanceof CompletionStage<?> later) answerLater(function, later, reply);
            else reply(reply, (String) answer);
        } catch (Throwable e) {
            try (Arena call = Arena.ofConfined()) {
                library.status(Function.REPLY_ERROR, reply, LilyFrame.name(call, failed(e)));
            } catch (Throwable worse) {
                // The page is answered null.
            }
        }
    }

    private void reply(MemorySegment reply, String json) {
        try (Arena call = Arena.ofConfined()) {
            byte[] value = LilyFrame.utf8(json);
            library.call(Function.REPLY_JSON, reply, call.allocateFrom(JAVA_BYTE, value), value.length);
        }
    }

    private void answerLater(String function, CompletionStage<?> stage, MemorySegment reply) throws Exception {
        if (stage.toCompletableFuture().isDone()) {
            reply(reply, (String) stage.toCompletableFuture().get());
            return;
        }
        int ask;
        try (Arena call = Arena.ofConfined()) {
            MemorySegment number = call.allocate(JAVA_INT);
            int status = library.status(Function.REPLY_LATER, reply, number);
            // (The library refuses alike when the page waits for the answer now, and when it wants none.)
            if (status == Status.UNSUPPORTED.ordinal() && !answers(function)) ask = 0;
            else if (status != Status.OK.ordinal()) throw library.failure(status);
            else ask = number.get(JAVA_INT, 0);
        }
        stage.whenComplete((json, error) -> {
            String why = error == null ? null : failed(error);
            if (ask == 0) return;
            try (Arena call = Arena.ofConfined()) {
                byte[] value = LilyFrame.utf8(why == null ? (String) json : "");
                int status = library.status(Function.ANSWER, number, ask, call.allocateFrom(JAVA_BYTE, value), value.length,
                    why == null ? MemorySegment.NULL : LilyFrame.name(call, why));
                // (Refused when it is too long, and when that page, or the view, is gone: then nobody waits for it any more.)
                if (status != Status.OK.ordinal() && why == null) refuse(ask, library.failure(status).getMessage());
            }
        });
    }

    private void refuse(int ask, String why) {
        try (Arena call = Arena.ofConfined()) {
            library.status(Function.ANSWER, number, ask, MemorySegment.NULL, 0, LilyFrame.name(call, why));
        }
    }

    /** Whether a Froglet page wants an answer of this function of the application's. */
    private boolean answers(String function) {
        return describe() instanceof Map<?, ?> about && about.get("application") instanceof List<?> all
            && all.stream().anyMatch(f -> f instanceof Map<?, ?> one && function.equals(one.get("name")) && !"Void".equals(one.get("returns")));
    }

    /** Writes the error for the program's author, and gives the page's: "IllegalStateException: sold out". */
    private static String failed(Throwable error) {
        while ((error instanceof CompletionException || error instanceof ExecutionException) && error.getCause() != null) error = error.getCause();
        error.printStackTrace();
        String why = (error.getClass().getSimpleName() + ": " + error.getMessage()).replace('\0', ' ');
        // (The library refuses a longer one than it takes, and the page would know nothing of it.)
        return why.substring(0, why.offsetByCodePoints(0, Math.min(4000, why.codePointCount(0, why.length()))));
    }

    // ---- A page of the web. ----

    /**
     * Gives a site these functions, by the names {@link #define} gave them, these values, by those of {@link #set}, and messages: its
     * pages have the {@code lilyframe} object of an own page for them, and for nothing else. Any other site has nothing.
     *
     * <p>Any script the site loads speaks for it: give it small functions, and check what they are given. A value it writes is read
     * by {@link #get} while it is there, and is as true as the site wants: keep what counts in the program.
     *
     * @param origin {@code "https://docs.example.com"}, or {@code "https://*.example.com"} for every site under that one; the last
     *     call for one counts
     */
    public void allow(String origin, List<String> functions, List<String> values) {
        give(origin, new Given(names(functions), names(values)));
    }

    /**
     * Takes back all that {@link #allow} gave: once this returns, no function runs for the site and nothing it said comes. (From inside
     * a function that another page calls, one that runs cannot be waited for: an error of status BUSY, and another try later.)
     */
    public void disallow(String origin) {
        give(origin, null);
    }

    private void give(String origin, Given given) {
        LilyFrameException refused = null;
        try (Arena call = Arena.ofConfined()) {
            int status = library.status(Function.ALLOW, number, LilyFrame.name(call, origin),
                given == null ? MemorySegment.NULL : LilyFrame.name(call, String.join(" ", given.functions)),
                given == null ? MemorySegment.NULL : LilyFrame.name(call, String.join(" ", given.values)));
            if (status != Status.OK.ordinal()) refused = library.failure(status);
        }
        // (BUSY: it is done, and a function that is taken back still runs.)
        if (refused != null && refused.status() != Status.BUSY) throw refused;
        if (given == null) sites.remove(originOf(origin));
        else sites.put(originOf(origin), given);
        forget(true);
        if (refused != null) throw refused;
    }

    /** (A name with a space in it would be two.) */
    private static Set<String> names(List<String> names) {
        for (String name : names) {
            if (name.isEmpty() || name.chars().anyMatch(Character::isWhitespace)) {
                throw new LilyFrameException(Status.INVALID_ARGUMENT, "\"" + name + "\" is not the name of a function or of a value");
            }
        }
        return Set.copyOf(names);
    }

    /** An origin, or that of an address, written in one way: "HTTPS://Docs.example.com.:443" is https://docs.example.com. */
    private static String originOf(String address) {
        int end = address.indexOf('/', address.indexOf("//") + 2);
        String origin = address.substring(0, end < 0 ? address.length() : end).toLowerCase(Locale.ROOT);
        origin = origin.replaceFirst("^(https://.*):443$|^(http://.*):80$", "$1$2").replaceFirst("\\.(?=(:\\d+)?$)", "");
        // (127.1 is 127.0.0.1. Digits and dots: no name is looked up.)
        Matcher number = Pattern.compile("(?<=^https?://)[0-9.]+(?=(:\\d+)?$)").matcher(origin);
        return number.replaceFirst(host -> {
            try {
                return InetAddress.getByName(host.group()).getHostAddress();
            } catch (UnknownHostException e) {
                return host.group();
            }
        });
    }

    /** What an origin has: by its own name, else by the longest it is under ("https://*.example.com"); null: nothing. */
    private Given given(String origin) {
        Given own = sites.get(origin);
        if (own != null || !origin.startsWith("https://")) return own;
        return sites.keySet().stream().filter(site -> site.startsWith("https://*.") && origin.endsWith(site.substring(9)))
            .max(Comparator.comparingInt(String::length)).map(sites::get).orElse(null);
    }

    /** What sites said and nobody polled yet goes: all of it, or, when they {@code stay}, what they are not given any more. */
    private void forget(boolean stay) {
        said.removeIf(one -> {
            if (one.from.isEmpty() || !isWord(one.event)) return false;
            Given given = stay ? given(one.from) : null;
            if (given == null) return true;
            String name = one.event.text().split("=", 2)[0];
            return switch (one.event.kind()) {
                case CALL -> !given.functions.contains(name);
                case VALUE -> !given.values.contains(name);
                default -> false;
            };
        });
    }

    /** Runs a script in whatever page of the web is there, which can read it: {@code page.run("document.title", String.class)}. */
    public <T> T run(String script, Class<T> type) {
        return run(script, null, type);
    }

    /**
     * Runs a script in the page of the web there and waits for its last value, as untrue as the site wants; {@code Void.class}: for
     * its end. It needs no {@link #allow}.
     *
     * @param origin the site it is for: when another page is there, it is not run, and that is an error of status NOTHING
     */
    public <T> T run(String script, String origin, Class<T> type) {
        try (Arena call = Arena.ofConfined()) {
            byte[] text = LilyFrame.utf8(script);
            MemorySegment asked = call.allocate(JAVA_INT);
            library.call(Function.RUN, number, origin == null ? MemorySegment.NULL : LilyFrame.name(call, origin),
                call.allocateFrom(JAVA_BYTE, text), text.length, asked);
            return Json.read(answer(asked.get(JAVA_INT, 0)), type);
        }
    }

    // ---- Styles, and what the page is. ----

    /** Changes a MOSS token ("color.accent") or a CSS custom property ("--accent"); "" gives it back its own value. */
    public void setStyle(String name, String value) {
        try (Arena call = Arena.ofConfined()) {
            library.call(Function.STYLE, number, LilyFrame.name(call, name), LilyFrame.name(call, value));
        }
    }

    /** What a Froglet page shares, with its types: values, functions, styles, as maps and lists. Null for another page. */
    public Object describe() {
        String json = read(Function.DESCRIBE, number);
        return json == null ? null : Json.parse(json);
    }

    // ---- Events, heard in passing. ----

    @Override
    public double update() {
        double wanted = super.update();
        hear();
        return wanted;
    }

    @Override
    public boolean await(Until until, Duration time) {
        try {
            return super.await(until, time);
        } finally {
            hear();
        }
    }

    /**
     * The oldest thing the page said, or null when there is none. What the program says next goes to the page whose ADDRESS it was
     * given last. So a program that polls does it at each turn: where the user went waits for that, and all that is said there.
     */
    @Override
    public Event poll() {
        polls = true;
        if (said.isEmpty() && !isClosed()) hear(false);
        Said oldest = said.poll();
        return oldest == null ? null : oldest.event;
    }

    /** Takes what there is, for who listens and for {@link #poll}: but not where the user went, once the program polls. */
    private void hear() {
        // (A listener may close the page.)
        for (int left = MAX_SAID; left > 0 && !isClosed() && hear(polls && !asks); left--) {}
    }

    /** Takes one event; false when there is none, or, when {@code here}, where it is the address of another page. */
    private boolean hear(boolean here) {
        Event event;
        // (Two threads that take events keep their order.)
        synchronized (said) {
            event = next(here);
            if (event == null) return false;
            Said last = new Said(event, address().isEmpty() ? "" : originOf(address()));
            while (!said.offer(last)) said.poll();
        }
        switch (event.kind()) {
            case ADDRESS, LOAD_FAILED -> asks = false;
            case VALUE -> {
                int cut = event.text().indexOf('=');
                for (Consumer<String> listener : listeners.getOrDefault(event.text().substring(0, cut), List.of())) {
                    listener.accept(event.text().substring(cut + 1));
                }
            }
            // (No other answer would come.)
            case CALL -> {
                if (event.value() != 0) refuse(event.value(), "the program has no function " + event.text().split("=", 2)[0]);
            }
            case DIAGNOSTIC -> {
                if (watched && Json.parse(event.text()) instanceof Map<?, ?> d) {
                    System.err.println(d.get("file") + ":" + d.get("line") + ":" + d.get("column") + ": " + d.get("code") + " " + d.get("message"));
                }
            }
            default -> {}
        }
        return true;
    }

    @Override
    void ask(Runnable open) {
        boolean before = asks;
        // (First: another thread may be told of the page before the call returns.)
        asks = true;
        try {
            open.run();
        } catch (LilyFrameException e) {
            asks = before;
            throw e;
        }
        // (What a site said and nobody polled yet would pass for the word of the page that comes.)
        forget(false);
    }

    private static boolean isWord(Event event) {
        return switch (event.kind()) {
            case MESSAGE, VALUE, CALL -> true;
            default -> false;
        };
    }

    // ---- Texts. ----

    private static String utf8(MemorySegment text) {
        return new String(text.toArray(JAVA_BYTE), StandardCharsets.UTF_8);
    }

    /** A text the library writes, after the arguments given here; null when there is none. */
    private String read(Function function, Object... first) {
        try (Arena call = Arena.ofConfined()) {
            Object[] arguments = Arrays.copyOf(first, first.length + 3);
            MemorySegment length = call.allocate(JAVA_INT);
            MemorySegment text = call.allocate(4096);
            for (;;) {
                arguments[first.length] = text;
                arguments[first.length + 1] = (int) text.byteSize();
                arguments[first.length + 2] = length;
                int status = library.status(function, arguments);
                long needed = Integer.toUnsignedLong(length.get(JAVA_INT, 0));
                if (status == Status.OK.ordinal()) return utf8(text.asSlice(0, needed));
                if (status == Status.NOTHING.ordinal()) return null;
                if (status != Status.BUFFER_TOO_SMALL.ordinal() || needed < text.byteSize()) throw library.failure(status);
                text = call.allocate(needed + 1);
            }
        }
    }
}
