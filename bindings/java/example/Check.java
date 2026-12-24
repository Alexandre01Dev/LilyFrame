import com.sun.net.httpserver.HttpServer;
import java.awt.Color;
import java.awt.Container;
import java.awt.EventQueue;
import java.awt.Graphics2D;
import java.awt.SecondaryLoop;
import java.awt.Toolkit;
import java.awt.datatransfer.Clipboard;
import java.awt.datatransfer.DataFlavor;
import java.awt.datatransfer.StringSelection;
import java.awt.event.InputEvent;
import java.awt.event.InputMethodEvent;
import java.awt.event.KeyEvent;
import java.awt.event.MouseEvent;
import java.awt.event.MouseWheelEvent;
import java.awt.font.TextHitInfo;
import java.awt.image.BufferedImage;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.PrintStream;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.text.AttributedString;
import java.time.Duration;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.Callable;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.FutureTask;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;
import java.util.function.Function;
import javax.swing.JButton;
import javax.swing.JLabel;
import javax.swing.JTextField;
import javax.swing.Timer;
import lilyframe.Event;
import lilyframe.Json;
import lilyframe.LilyFrameException;
import lilyframe.LilyFrameException.Status;
import lilyframe.LilyFramePanel;
import lilyframe.Page;
import lilyframe.Picture;
import lilyframe.Script;
import lilyframe.View;

/** Uses the binding as an application does, without a screen, and says what is wrong: {@code bash bindings/java/check.sh}. */
public final class Check {
    private static final int MENU = System.getProperty("os.name").startsWith("Mac") ? InputEvent.META_DOWN_MASK : InputEvent.CTRL_DOWN_MASK;
    private static final Duration LONG = Duration.ofSeconds(60);
    private static int checks, failures;

    public static void main(String[] arguments) throws Exception {
        System.setProperty("java.awt.headless", "true");
        // (Without a window, AWT ends its event thread after a silent second, and a panel's page lives on that one.)
        new Timer(200, tick -> {}).start();
        Path site = Show.bindings().resolve("page");
        Path pages = Show.copy();
        try {
            json();
            view(site);
            bound(false);
            bound(true);
            panel(site);
            boundPanel(pages);
            web(site);
            froglet(pages);
        } finally {
            Show.delete(pages);
        }
        System.out.println(checks + " checks, " + failures + " failed");
        System.exit(failures == 0 ? 0 : 1);
    }

    private static void check(boolean ok, String what) {
        checks++;
        if (ok) return;
        failures++;
        System.out.println("  failed: " + what);
    }

    private static void fails(Status status, String what, Runnable call, String... words) {
        try {
            call.run();
            check(false, what + " is an error");
        } catch (LilyFrameException e) {
            check(e.status() == status && Arrays.stream(words).allMatch(e.getMessage()::contains), what + " is " + status + ", not " + e.getMessage());
        }
    }

    /** What is written on System.err meanwhile. */
    private static String errors(Runnable run) {
        PrintStream before = System.err;
        ByteArrayOutputStream written = new ByteArrayOutputStream();
        System.setErr(new PrintStream(written, true, StandardCharsets.UTF_8));
        try {
            run.run();
        } finally {
            System.setErr(before);
        }
        return written.toString(StandardCharsets.UTF_8);
    }

    // ---- JSON. ----

    enum Rank { common, rare, epic }

    record Item(String name, int count, Rank rank) {}

    record Bag(List<Item> items, Map<String, Double> prices, String owner) {}

    private static void json() {
        System.out.println("records and JSON");
        Bag bag = new Bag(List.of(new Item("é\"\n\u0001\\", 1, Rank.epic)), Map.of("gold", 3.0), null);
        check(Json.read(Json.write(bag), Bag.class).equals(bag), "a record comes back as it went: " + Json.write(bag));
        check(Json.read("{\"items\": [], \"prices\": {\"a\": 3}, \"more\": 1}", Bag.class).prices().get("a") == 3.0, "a whole number is a Double too");
        check(Json.write(new Object[] {1, 2.5, 'x', null, true, new int[] {3}, Rank.rare}).equals("[1,2.5,\"x\",null,true,[3],\"rare\"]"), "an array");
        check(Json.parse(" [9007199254740993, -9223372036854775808, 1e3] ").equals(List.of(9007199254740993L, Long.MIN_VALUE, 1000.0)), "64 bits are exact");
        check(Json.parse("\"\\ud83d\\ude00\\/\"").equals("\ud83d\ude00/"), "an escaped text");
        for (String wrong : new String[] {"", "[1,", "[1,]", "{\"a\" 1}", "1 2", "\"\\u12", "\"a", "nul", "-", "[".repeat(5000)}) refused(() -> Json.parse(wrong), "not JSON");
        refused(() -> Json.read("[1.5]", int[].class), "[0]", "int", "1.5");
        refused(() -> Json.read("[{\"name\": \"Sword\"}]", Item[].class), "[0].count", "null");
        refused(() -> Json.read("{\"name\": \"Sword\", \"count\": 1, \"rank\": \"gold\"}", Item.class), "rank", "gold", "epic");
        refused(() -> Json.write(Double.NaN), "NaN");
        refused(() -> Json.write(new Object()), "java.lang.Object");
    }

    private static void refused(Runnable call, String... words) {
        try {
            call.run();
            check(false, "not refused: " + Arrays.toString(words));
        } catch (IllegalArgumentException e) {
            check(Arrays.stream(words).allMatch(e.getMessage()::contains), "why it is refused: " + e.getMessage());
        }
    }

    // ---- A page updated by the application. ----

    private static void view(Path site) {
        System.out.println("a view");
        View view = new View(new View.Options(480, 400));
        view.load(site, "index.html");
        view.post("{\"host\": \"a check\"}");
        check(says(view, "\"ready\""), "the page says it is ready");
        long first;
        try (Picture picture = view.picture(0)) {
            check(picture.width() == 480 && picture.height() == 400 && picture.dirty().getFirst().width() == 480, "the first picture");
            first = picture.number();
        }
        check(view.picture(first) == null, "the same picture is not given twice");

        click(view, 100, 130);
        check(says(view, "\"count\":1"), "the button counts");
        click(view, 200, 180);
        view.key(View.Key.DOWN, "KeyZ", View.SHIFT, "Z");
        view.key(View.Key.UP, "KeyZ", View.SHIFT, null);
        view.text("oë");
        check(says(view, "\"name\":\"Zoë\""), "a name is typed");

        view.resize(480, 400, 2);
        view.await(View.Until.IDLE, LONG);
        Picture large = view.picture(first);
        check(large.width() == 960 && large.height() == 800 && large.scale() == 2 && large.dirty().getFirst().width() == 960,
            "the size asked for");
        int[] pixels = new int[960 * 800];
        large.copyTo(pixels, 960);
        check(pixels[282 * 960 + 114] == 0xFF2F6FDE, "the button is #2f6fde, not " + Integer.toHexString(pixels[282 * 960 + 114]));
        check(view.alphaAt(57, 141) == 255, "the button is opaque");
        large.close();
        large.close();
        try {
            large.pixels().get(java.lang.foreign.ValueLayout.JAVA_BYTE, 0);
            check(false, "a picture given back is not read");
        } catch (IllegalStateException e) {
            check(true, "");
        }

        view.load(Path.of("/no/such/folder"), "index.html");
        fails(Status.LOAD_FAILED, "a folder that does not exist", () -> view.await(View.Until.LOADED, LONG));
        FutureTask<Void> elsewhere = new FutureTask<>(() -> fails(Status.WRONG_THREAD, "a close from another thread", view::close), null);
        new Thread(elsewhere).start();
        done(elsewhere);
        view.close();
        view.close();
        fails(Status.INVALID_VIEW, "a call after the end", () -> view.text("a"));
        fails(Status.INVALID_ARGUMENT, "a view without a size", () -> new View(new View.Options(0, 0)).close());
    }

    private static void done(FutureTask<?> task) {
        try {
            task.get();
        } catch (Exception e) {
            throw new IllegalStateException(e);
        }
    }

    private static void click(View view, int x, int y) {
        for (View.Pointer kind : new View.Pointer[] {View.Pointer.MOVE, View.Pointer.DOWN, View.Pointer.UP}) {
            view.pointer(kind, x, y, View.Button.LEFT, 0);
        }
    }

    /** Whether the page posts something with {@code part} in it by the time it is idle. */
    private static boolean says(View view, String part) {
        view.await(View.Until.IDLE, LONG);
        boolean said = false;
        for (Event event; (event = view.poll()) != null;) said |= event.kind() == Event.Kind.MESSAGE && event.text().contains(part);
        return said;
    }

    /** The colour at a point of the page, once it is still. */
    private static String colour(Page page, int x, int y) {
        page.await(View.Until.IDLE, LONG);
        try (Picture picture = page.picture(0)) {
            int[] pixels = new int[picture.width() * picture.height()];
            picture.copyTo(pixels, picture.width());
            return String.format("#%06x", pixels[y * picture.width() + x] & 0xFFFFFF);
        }
    }

    // ---- A page bound to the program. ----

    private static final Page.Source BOUND = new Page.Source("menu.html", """
        <!doctype html><style>:root{--accent:#f00} body{margin:0} b{display:block;height:20px;background:var(--accent)}
        button{position:absolute;left:0;top:60px}</style>
        <b data-value="health"></b><i data-show="alive">alive</i><button data-call="use" data-with='["Sword"]'>Use</button>
        <script>
        lilyframe.values.level = 3;
        lilyframe.provide({
            heal(amount) { return lilyframe.values.health += amount; },
            async cost(item) { return (await lilyframe.app.price(item)).gold; },
            give() { return lilyframe.app.take([{ name: 'Bow', count: 2, rank: 'rare' }], 3); },
            fail() { throw new Error('no luck'); },
        });
        </script>""");

    private static void bound(boolean threaded) {
        System.out.println("an HTML page bound to the program" + (threaded ? ", on a thread of the library's" : ""));
        View.Options options = new View.Options(300, 200);
        try (Page page = Page.open(threaded ? options.threaded() : options, BOUND)) {
            List<Long> healths = new ArrayList<>();
            page.onChange("health", Long.class, healths::add);
            page.set("health", 10);
            check(page.call("heal", Integer.class, 5) == 15 && page.get("health", int.class) == 15, "a function of the page's, and the value it changed");
            page.await(View.Until.IDLE, LONG);
            check(healths.equals(List.of(15L)), "the page's change is told, the program's own is not: " + healths);
            check(page.get("level", Object.class).equals(3L), "a value the page gave");
            fails(Status.NOTHING, "a value nobody gave", () -> page.get("nobody", Object.class), "nobody");

            page.define("price", (String item) -> Map.of("gold", item.length()));
            System.gc();
            check(page.call("cost", Long.class, "Sword") == 5, "a function of the program's");
            page.define("take", (Item[] items, Double price) -> items[0].count() * price);
            check(page.call("give", Double.class) == 6.0, "it is given records, and a whole number as a Double");
            page.define("price", (String item) -> CompletableFuture.supplyAsync(() -> Map.of("gold", 7), CompletableFuture.delayedExecutor(30, TimeUnit.MILLISECONDS)));
            check(page.call("cost", Long.class, "Sword") == 7, "one that answers later");
            String said = errors(() -> {
                page.define("price", (String item) -> {
                    throw new IOException("sold out");
                });
                fails(Status.CALL_FAILED, "a function that fails", () -> page.call("cost", Long.class, "Sword"), "IOException: sold out");
                page.define("price", (String item) -> CompletableFuture.failedFuture(new IOException("lost")));
                fails(Status.CALL_FAILED, "one that fails later", () -> page.call("cost", Long.class, "Sword"), "IOException: lost");
                page.define("price", (Integer item) -> item);
                fails(Status.CALL_FAILED, "one that takes something else", () -> page.call("cost", Long.class, "Sword"), "price's argument 1", "Integer");
                page.define("price", (String item) -> page.await(View.Until.IDLE, LONG));
                fails(Status.CALL_FAILED, "one that waits for the page that waits for it", () -> page.call("cost", Long.class, "Sword"), "BUSY");
            });
            check(said.contains("java.io.IOException: sold out") && said.contains("Check.java:"), "the program's own error says where: " + said);
            fails(Status.CALL_FAILED, "a function of the page's that throws", () -> page.call("fail", Void.class), "no luck");
            fails(Status.CALL_FAILED, "a function the page does not have", () -> page.call("nothing", Void.class), "nothing");
            page.defineJson("price", arguments -> "{\"gold\":" + arguments.length() + "}");
            check(page.callJson("cost", "[\"Bow\"]").equals("7"), "the same in JSON");

            List<String> used = new CopyOnWriteArrayList<>();
            page.define("use", (String item) -> used.add(item));
            click(page, 10, 70);
            page.await(View.Until.IDLE, LONG);
            check(used.equals(List.of("Sword")), "an attribute calls the program: " + used);
            page.define("use", (String item) -> CompletableFuture.runAsync(() -> used.add("later"), CompletableFuture.delayedExecutor(30, TimeUnit.MILLISECONDS)));
            click(page, 10, 70);
            page.await(View.Until.IDLE, LONG);
            check(events(page).stream().noneMatch(e -> e.kind() == Event.Kind.CONSOLE), "it may take its time when no answer is wanted");
            page.undefine("use");
            click(page, 10, 70);
            page.await(View.Until.IDLE, LONG);
            check(events(page).stream().anyMatch(e -> e.kind() == Event.Kind.CALL && e.text().equals("use=[\"Sword\"]")), "a function taken back is an event");

            check(colour(page, 150, 5).equals("#ff0000"), "a custom property");
            page.setStyle("--accent", "#0000ff");
            check(colour(page, 150, 5).equals("#0000ff"), "set by the program");
            page.setStyle("--accent", "");
            check(colour(page, 150, 5).equals("#ff0000"), "given back");
            check(page.describe() == null, "it has no types");
            page.set("name", "x".repeat(100_000));
            check(page.get("name", String.class).length() == 100_000, "a long value");
        }
        fails(Status.LOAD_FAILED, "a page that is not there", () -> Page.open(Path.of("/no/such/hud.fletx"), new View.Options()), "hud.fletx");
        fails(Status.INVALID_ARGUMENT, "a page above its folder", () -> Page.open(new View.Options(), new Page.Source("../a.html", "")));
    }

    private static List<Event> events(View view) {
        List<Event> events = new ArrayList<>();
        for (Event event; (event = view.poll()) != null;) events.add(event);
        return events;
    }

    // ---- Froglet. ----

    private static boolean frog() {
        String told = System.getenv("LILYFRAME_FROG");
        // (An empty one says that there is none.)
        if (told != null) return !told.isEmpty();
        return Arrays.stream(System.getenv("PATH").split(File.pathSeparator)).anyMatch(folder -> new File(folder, "frog").isFile());
    }

    private static void froglet(Path pages) throws Exception {
        if (!frog()) {
            System.out.println("the pages and scripts in Froglet: not checked, there is no frog here ($LILYFRAME_FROG, or on the PATH)");
            return;
        }
        System.out.println("a page in Froglet");
        List<Integer> changed = new ArrayList<>();
        List<String> used = new ArrayList<>();
        try (Page hud = Page.open(pages.resolve("hud.fletx"), new View.Options(300, 260).transparent())) {
            check(hud.get("health", int.class) == 100 && hud.get("items", Item[].class).length == 0, "its values as it starts");
            hud.define("price", (String item) -> item.length());
            hud.define("use", (String item) -> used.add(item));
            hud.onChange("health", Integer.class, changed::add);
            hud.set("health", 25);
            hud.set("items", List.of(new Item("Sword", 1, Rank.epic), Map.of("name", "Potion", "count", 5, "rank", "common")));
            check(colour(hud, 20, 49).equals("#f5a524"), "the bar is low: " + colour(hud, 20, 49));
            hud.setStyle("color.low", "#00ff00");
            check(colour(hud, 20, 49).equals("#00ff00"), "a MOSS token set by the program");
            check(hud.call("heal", Integer.class, 50) == 75 && hud.get("health", int.class) == 75, "a function of the page's");
            check(colour(hud, 20, 49).equals("#e5484d"), "the bar is not low any more: " + colour(hud, 20, 49));
            check(changed.equals(List.of(75)), "the page's change is told: " + changed);
            click(hud, 40, 80);
            hud.await(View.Until.IDLE, LONG);
            check(used.equals(List.of("Sword")), "the page calls the program: " + used);
            check(hud.get("items", Item[].class)[0].equals(new Item("Sword", 1, Rank.epic)), "a list of records comes back");
            check(hud.describe() instanceof Map<?, ?> about && "hud".equals(about.get("name")), "it says its types");
            fails(Status.INVALID_ARGUMENT, "a wrong name", () -> hud.set("helth", 1), "helth", "health?");
            fails(Status.INVALID_ARGUMENT, "a wrong type", () -> hud.set("health", "x"), "health", "Int");
            fails(Status.INVALID_ARGUMENT, "a wrong rank", () -> hud.set("items", List.of(Map.of("name", "a", "count", 1, "rank", "gold"))), "items[0].rank", "gold");
            fails(Status.INVALID_ARGUMENT, "too few arguments", () -> hud.call("heal", Long.class), "heal(amount: Int)");
            fails(Status.INVALID_ARGUMENT, "a wrong function", () -> hud.send("hel", 1), "heal?");
            fails(Status.INVALID_ARGUMENT, "a wrong token", () -> hud.setStyle("color.lo", "red"), "color.low");
        }
        firstDrawing();
        script(pages);
        saved(pages);
    }

    private static void firstDrawing() {
        System.out.println("a page that asks the program in its first drawing");
        try (Page shop = new Page(new View.Options(200, 60))) {
            List<String> asked = new ArrayList<>();
            shop.define("price", (String item) -> {
                asked.add(item);
                return 3;
            });
            shop.show(new Page.Source("shop.fletx", """
                include std.dom;
                store { item: String = "Bow" }
                extern "app" fun price(item: String): Int;
                export fun App(): Node { return <p>{price(item())}</p>; }
                """));
            shop.await(View.Until.LOADED, LONG);
            check(asked.equals(List.of("Bow")), "a function defined before the page is shown: " + asked);
            shop.define("price", (String item) -> new CompletableFuture<Integer>());
            String said = errors(() -> {
                shop.set("item", "Axe");
                shop.await(View.Until.IDLE, LONG);
            });
            check(said.contains("the page waits for this answer"), "it wants its answer now, and is not told later: " + said);
        }
    }

    record Hit(int damage, boolean critical) {}

    private static void script(Path pages) throws IOException {
        System.out.println("a script in Froglet");
        try (Script rules = Script.open(pages.resolve("rules.flet"))) {
            rules.define("random", (Integer most) -> 1);
            check(rules.call("strike", Hit.class, 10, 3).equals(new Hit(7, false)), "a script's function");
            check(rules.call("strike", Hit.class, 10).damage() == 10, "an argument that has a default");
            rules.define("random", (Integer most) -> 0);
            rules.set("level", 2);
            check(rules.call("strike", Hit.class, 10, 3).equals(new Hit(34, true)), "with the program's value and function");
            check(rules.call("levelUp", Integer.class) == 3 && rules.get("level", int.class) == 3, "and the script's");
            check(events(rules).stream().anyMatch(e -> e.kind() == Event.Kind.CONSOLE && e.text().equals("level 3")), "what it prints");
        }
        String fight = Rules.fight(pages.resolve("rules.flet"));
        check(fight.matches("level 1 strikes: 7, .*\nlevel 2 strikes: .*\\b17\\b.*\nlevel 3 strikes: .*\\b27\\b.*\n"), "the example: " + fight);
        fails(Status.LOAD_FAILED, "a script that does not compile", () -> Script.open(new View.Options(),
            new Page.Source("broken.flet", "export fun half(of: Int): Int {\n    return off / 2;\n}\n")), "broken.flet:2:12", "off");
        try (Script half = Script.open(new View.Options(), new Page.Source("half.flet", """
                export fun half(of: Int): Int {
                    if (of < 0) { throw Error("Half", "below zero"); }
                    return of / 2;
                }
                """))) {
            fails(Status.CALL_FAILED, "a script that throws", () -> half.call("half", Long.class, -1), "below zero");
            check(half.call("half", Long.class, 4) == 2, "and it goes on");
        }
    }

    private static void saved(Path pages) throws IOException {
        System.out.println("a page whose files are saved");
        Path style = pages.resolve("hud.moss"), page = pages.resolve("hud.fletx");
        String good = Files.readString(page);
        String said = errors(() -> {
            try (Page hud = Page.open(page, new View.Options(300, 260).watch())) {
                hud.set("health", 25);
                hud.await(View.Until.IDLE, LONG);
                events(hud);
                Files.writeString(style, Files.readString(style).replace("#f5a524", "#0000ff"));
                check(heard(hud, Event.Kind.LOADED) != null, "a saved style reloads the page");
                check(colour(hud, 20, 49).equals("#0000ff") && hud.get("health", int.class) == 25, "with its values");
                Files.writeString(page, good.replaceFirst("\\{health\\(\\)\\}", "{helth()}"));
                check(heard(hud, Event.Kind.DIAGNOSTIC) != null, "a mistake is told");
                check(hud.call("heal", Integer.class, 1) == 26, "and the page goes on");
                Files.writeString(page, good);
                check(heard(hud, Event.Kind.LOADED) != null, "until it is mended");
            } catch (IOException e) {
                check(false, e.toString());
            }
        });
        check(said.matches("(?s).*hud\\.fletx:\\d+:\\d+: .*helth.*"), "the mistake is on System.err, with its place: " + said);
    }

    private static Event heard(Page page, Event.Kind kind) {
        return heard(page, kind, "");
    }

    /** The next event of a kind with {@code part} in it, waited for; null when it does not come, and then what came is told. */
    private static Event heard(Page page, Event.Kind kind, String part) {
        List<Event> others = new ArrayList<>();
        for (long end = System.nanoTime() + LONG.toNanos(); System.nanoTime() < end;) {
            page.await(View.Until.IDLE, Duration.ofMillis(50));
            for (Event event; (event = page.poll()) != null; others.add(event)) {
                if (event.kind() == kind && event.text().contains(part)) return event;
            }
        }
        System.out.println("  in place of " + kind + ": " + others);
        return null;
    }

    // ---- The Swing panel, never shown: its events are made here, and it is painted in an image. ----

    /** A panel as on a screen of two pixels a point. */
    private static final class Shown extends LilyFramePanel {
        final BlockingQueue<Event> events = new LinkedBlockingQueue<>();

        Shown(View.Options options) {
            super(options);
            onEvent(events::add);
        }

        @Override
        protected double deviceScale() {
            return 2;
        }

        void mouse(int id, int x, int y, int modifiers, int button) {
            dispatchEvent(new MouseEvent(this, id, System.currentTimeMillis(), modifiers, x, y, 1, false, button));
        }

        void click(int x, int y) {
            mouse(MouseEvent.MOUSE_MOVED, x, y, 0, MouseEvent.NOBUTTON);
            mouse(MouseEvent.MOUSE_PRESSED, x, y, InputEvent.BUTTON1_DOWN_MASK, MouseEvent.BUTTON1);
            mouse(MouseEvent.MOUSE_RELEASED, x, y, 0, MouseEvent.BUTTON1);
        }

        /** Pressed, typed and released, as AWT tells them (a shortcut types nothing). */
        void key(int code, char c, int modifiers) {
            long now = System.currentTimeMillis();
            // (Given to the component itself: AWT gives keys to what has the focus, and nothing has it here.)
            processKeyEvent(new KeyEvent(this, KeyEvent.KEY_PRESSED, now, modifiers, code, c));
            if (modifiers != MENU && c != KeyEvent.CHAR_UNDEFINED) {
                processKeyEvent(new KeyEvent(this, KeyEvent.KEY_TYPED, now, modifiers, KeyEvent.VK_UNDEFINED, c));
            }
            processKeyEvent(new KeyEvent(this, KeyEvent.KEY_RELEASED, now, modifiers, code, c));
        }

        void compose(String text, int committed) {
            dispatchEvent(new InputMethodEvent(this, InputMethodEvent.INPUT_METHOD_TEXT_CHANGED, new AttributedString(text).getIterator(),
                committed, TextHitInfo.beforeOffset(text.length() - committed), null));
        }

        /** Whether the page says this in a few seconds; what it says before is passed over. */
        boolean says(Event.Kind kind, String part) throws InterruptedException {
            for (Event event; (event = events.poll(20, TimeUnit.SECONDS)) != null;) {
                if (event.kind() == kind && event.text().contains(part)) return true;
            }
            return false;
        }

        BufferedImage painted() {
            BufferedImage image = new BufferedImage(getWidth() * 2, getHeight() * 2, BufferedImage.TYPE_INT_RGB);
            Graphics2D graphics = image.createGraphics();
            graphics.scale(2, 2);
            paint(graphics);
            graphics.dispose();
            return image;
        }
    }

    private static <T> T onEventThread(Callable<T> call) throws Exception {
        FutureTask<T> task = new FutureTask<>(call);
        EventQueue.invokeAndWait(task);
        return task.get();
    }

    private static void act(Runnable act) throws Exception {
        onEventThread(() -> {
            act.run();
            return null;
        });
    }

    /** Whether something becomes true on the event thread in a few seconds. */
    private static boolean soon(Callable<Boolean> what) throws Exception {
        for (int i = 0; i < 1000; i++) {
            if (onEventThread(what)) return true;
            Thread.sleep(20);
        }
        return false;
    }

    private static void panel(Path site) throws Exception {
        System.out.println("a Swing panel, its page on a thread of the library's");
        Clipboard clipboard = new Clipboard("of the check alone");
        Shown panel = onEventThread(() -> new Shown(new View.Options(480, 400).threaded()));
        act(() -> {
            panel.setClipboard(clipboard);
            panel.setBackground(Color.BLACK);
            panel.setSize(480, 400);
            panel.page().load(site, "index.html");
        });
        check(panel.says(Event.Kind.LOADED, "LilyFrame anywhere"), "the page is there");
        check(panel.says(Event.Kind.MESSAGE, "\"ready\""), "the page says it is ready");
        act(() -> panel.click(100, 130));
        check(panel.says(Event.Kind.MESSAGE, "\"count\":1"), "the button counts");

        act(() -> panel.click(200, 180));
        check(panel.says(Event.Kind.CARET, ""), "the caret of a field");
        check(onEventThread(() -> panel.getInputMethodRequests() != null), "the field takes input methods");
        act(() -> {
            panel.key(KeyEvent.VK_SHIFT, KeyEvent.CHAR_UNDEFINED, InputEvent.SHIFT_DOWN_MASK);
            panel.key(KeyEvent.VK_Z, 'Z', InputEvent.SHIFT_DOWN_MASK);
            panel.key(KeyEvent.VK_O, 'o', 0);
            panel.key(KeyEvent.VK_X, 'x', 0);
            panel.key(KeyEvent.VK_BACK_SPACE, '\b', 0);
            panel.key(KeyEvent.VK_E, 'ë', 0);
        });
        check(panel.says(Event.Kind.MESSAGE, "\"name\":\"Zoë\""), "a name is typed");
        act(() -> {
            panel.compose("あ", 0);
            panel.compose("亜", 1);
        });
        check(panel.says(Event.Kind.MESSAGE, "\"name\":\"Zoë亜\""), "a composed text");

        act(() -> {
            panel.key(KeyEvent.VK_A, 'a', MENU);
            panel.key(KeyEvent.VK_C, 'c', MENU);
        });
        check(panel.says(Event.Kind.CLIPBOARD, "Zoë亜"), "a copy");
        check("Zoë亜".equals(clipboard.getData(DataFlavor.stringFlavor)), "the copy is in the clipboard");
        act(() -> {
            clipboard.setContents(new StringSelection("Grace"), null);
            panel.key(KeyEvent.VK_V, 'v', MENU);
        });
        check(panel.says(Event.Kind.MESSAGE, "\"name\":\"Grace\""), "a paste");

        act(() -> panel.mouse(MouseEvent.MOUSE_EXITED, 500, 180, 0, MouseEvent.NOBUTTON));
        check(soon(() -> panel.painted().getRGB(114, 282) == 0xFF2F6FDE), "the button is #2f6fde, two pixels a point");
        BufferedImage before = onEventThread(panel::painted);
        act(() -> panel.dispatchEvent(new MouseWheelEvent(panel, MouseEvent.MOUSE_WHEEL, System.currentTimeMillis(), 0, 200, 300,
            0, 0, 0, false, MouseWheelEvent.WHEEL_UNIT_SCROLL, 3, 3, 3.0)));
        check(soon(() -> differ(before, panel.painted())), "the wheel turns the list");

        act(() -> panel.setSize(600, 300));
        check(soon(() -> panel.painted().getRGB(1100, 20) != 0xFF000000), "the page fills the panel's new size");
        act(() -> panel.page().load(Path.of("/no/such/folder"), "index.html"));
        check(panel.says(Event.Kind.LOAD_FAILED, ""), "a folder that does not exist");
        act(() -> {
            panel.close();
            panel.close();
            panel.click(100, 130);
            panel.setSize(100, 100);
        });
        check(onEventThread(() -> panel.painted().getWidth() == 200), "a closed panel keeps its last picture");
        fails(Status.INVALID_VIEW, "a call after the end", () -> panel.page().text("a"));
    }

    /** The event thread runs the page, and calls what the program gave it. */
    private static void boundPanel(Path pages) throws Exception {
        System.out.println("a Swing panel bound to the program");
        Shown panel = onEventThread(() -> new Shown(new View.Options(294, 230).transparent()));
        List<String> said = new CopyOnWriteArrayList<>();
        act(() -> {
            panel.setSize(294, 230);
            Page menu = panel.page();
            menu.show(pages.resolve("menu.html"));
            menu.set("volume", 40);
            menu.onChange("volume", Integer.class, volume -> said.add(volume + (EventQueue.isDispatchThread() ? " here" : " elsewhere")));
            // As a dialog does, it lets the event thread go on in the middle of the page's turn.
            menu.define("save", () -> {
                SecondaryLoop dialog = Toolkit.getDefaultToolkit().getSystemEventQueue().createSecondaryLoop();
                Timer closing = new Timer(300, close -> {
                    panel.click(264, 105);
                    dialog.exit();
                });
                closing.setRepeats(false);
                closing.start();
                dialog.enter();
                said.add("saved" + (EventQueue.isDispatchThread() ? " here" : " elsewhere"));
            });
            menu.define("quit", panel::close);
        });
        check(panel.says(Event.Kind.LOADED, "Settings"), "the page is there");
        check(onEventThread(() -> panel.page().call("change", Integer.class, 10)) == 50, "its function is called from the event thread");
        check(soon(() -> said.contains("50 here")), "a listener is called there: " + said);
        check(soon(() -> count(panel.painted(), 0xFF2F6FDE) > 200), "it is painted");
        check(onEventThread(() -> panel.contains(150, 40) && !panel.contains(293, 229)), "the mouse is the page's where it paints, and there alone");
        int[] save = onEventThread(() -> place(panel, 0xFF2F6FDE));
        act(() -> panel.click(save[0], save[1]));
        check(soon(() -> said.contains("saved here")), "a function that shows a dialog: " + said);
        check(soon(() -> said.contains("60 here")), "a click made while the dialog was there: " + said);
        act(() -> panel.click(save[0] - 60, save[1]));
        check(soon(() -> panel.page().isClosed()), "a function that closes the page");
        turns();

        for (Map.Entry<String, Function<Path, Container>> example : Map.<String, Function<Path, Container>>of("Menu", Menu::menu, "Hud", Hud::scene).entrySet()) {
            if (example.getKey().equals("Hud") && !frog()) continue;
            BufferedImage picture = Show.picture(example.getValue(), pages);
            int colour = example.getKey().equals("Hud") ? 0xFFF5A524 : 0xFF2F9E44;
            check(count(picture, colour) > 200, "the example " + example.getKey());
        }
    }

    /** The library asks once for a page's next turn: none may be lost. */
    private static void turns() throws Exception {
        Shown slow = onEventThread(() -> new Shown(new View.Options(100, 100)));
        Shown other = onEventThread(() -> new Shown(new View.Options(100, 100)));
        act(() -> {
            // Each of its turns lasts longer than the time between two.
            slow.page().show(new Page.Source("slow.html", """
                <script>
                lilyframe.values.turns = 0;
                requestAnimationFrame(function again() {
                    for (const end = performance.now() + 30; performance.now() < end;);
                    lilyframe.values.turns++;
                    requestAnimationFrame(again);
                });
                </script>"""));
            other.page().show(new Page.Source("other.html", """
                <button data-call="ask" style="position:absolute;left:0;top:0;width:90px;height:90px">Ask</button>"""));
        });
        check(slow.says(Event.Kind.LOADED, "") && other.says(Event.Kind.LOADED, ""), "two pages");
        check(soon(() -> slow.page().get("turns", Integer.class) > 20), "a slow page goes on by itself");
        List<Integer> before = new CopyOnWriteArrayList<>();
        act(() -> {
            other.page().define("ask", () -> {
                SecondaryLoop dialog = Toolkit.getDefaultToolkit().getSystemEventQueue().createSecondaryLoop();
                Timer closing = new Timer(300, close -> dialog.exit());
                closing.setRepeats(false);
                closing.start();
                dialog.enter();
                before.add(slow.page().get("turns", Integer.class));
            });
            other.click(40, 40);
        });
        check(soon(() -> !before.isEmpty()) && soon(() -> slow.page().get("turns", Integer.class) > before.getFirst() + 5),
            "it goes on once another page's dialog is closed");
        act(slow::close);
        act(other::close);
    }

    // ---- Pages of the web, from small servers of the check's own. ----

    /** The same page at every address; {@code asked} is told each path. */
    private static HttpServer serve(String page, List<String> asked) throws IOException {
        HttpServer server = HttpServer.create(new InetSocketAddress(InetAddress.getByName("127.0.0.1"), 0), 0);
        byte[] bytes = page.getBytes(StandardCharsets.UTF_8);
        server.createContext("/", exchange -> {
            asked.add(exchange.getRequestURI().getPath());
            exchange.getResponseHeaders().set("Content-Type", "text/html; charset=utf-8");
            exchange.sendResponseHeaders(200, bytes.length);
            exchange.getResponseBody().write(bytes);
            exchange.close();
        });
        server.start();
        return server;
    }

    private static String origin(HttpServer server) {
        return "http://127.0.0.1:" + server.getAddress().getPort();
    }

    private static final String SHOP = """
        <!doctype html><title>Shop</title><body style="margin:0;background:#c80000" onclick="
        document.body.style.background = '#00c800'; fetch('/clicked')"><script>window.lilyframe && fetch('/given')</script>
        """;

    private static void web(Path site) throws Exception {
        List<String> asked = new CopyOnWriteArrayList<>();
        HttpServer server = serve(SHOP, asked);
        String shown = origin(server) + "/shop?q=%C3%A9#top", address = "HTTP" + shown.substring(4);
        try (Page page = new Page(new View.Options(480, 400))) {
            try {
                page.show(address);
            } catch (LilyFrameException e) {
                check(e.status() == Status.UNSUPPORTED, "why there is none: " + e.getMessage());
                System.out.println("a page of the web: not checked further, " + e.getMessage());
                return;
            }
            System.out.println("a page of the web");
            page.await(View.Until.LOADED, LONG);
            List<Event> said = events(page);
            check(told(said, Event.Kind.ADDRESS, shown) && told(said, Event.Kind.LOADED, "Shop"), "its address and its title: " + said);
            check(page.address().equals(shown), "whose page it is: " + page.address());
            check(colour(page, 150, 100).equals("#c80000"), "its colour: " + colour(page, 150, 100));
            page.set("secret", 1);
            click(page, 150, 100);
            for (int i = 0; i < 1000 && !(colour(page, 150, 100).equals("#00c800") && asked.contains("/clicked")); i++) Thread.sleep(20);
            check(colour(page, 150, 100).equals("#00c800"), "it answers a click: " + colour(page, 150, 100));
            said = events(page);
            check(said.stream().anyMatch(e -> e.kind() == Event.Kind.CONSOLE && e.text().contains("nothing of the application's"))
                && asked.contains("/clicked") && !asked.contains("/given"), "nothing of the program's reaches it: " + asked + said);
            page.show(site.resolve("index.html").toString());
            page.await(View.Until.LOADED, LONG);
            check(colour(page, 57, 141).equals("#2f6fde") && page.address().isEmpty(), "a page of the program's after it, not " + page.address());
            page.show("http://127.0.0.1:1/");
            fails(Status.LOAD_FAILED, "an address where nobody answers", () -> page.await(View.Until.LOADED, LONG), "127.0.0.1");
            check(events(page).stream().anyMatch(e -> e.kind() == Event.Kind.LOAD_FAILED), "which is told too");
            webPanel(site, address, shown);
        } finally {
            server.stop(0);
        }
        boundSites(site);
        endless();
    }

    private static boolean told(List<Event> events, Event.Kind kind, String text) {
        return events.stream().anyMatch(e -> e.kind() == kind && e.text().equals(text));
    }

    private static void webPanel(Path site, String address, String shown) throws Exception {
        List<Object> addresses = new CopyOnWriteArrayList<>(), ways = new CopyOnWriteArrayList<>();
        Shown panel = onEventThread(() -> new Shown(new View.Options(480, 400)));
        act(() -> {
            panel.addPropertyChangeListener("address", change -> addresses.add(change.getNewValue()));
            for (String way : List.of("canGoBack", "canGoForward")) {
                panel.addPropertyChangeListener(way, change -> ways.add(way + " " + change.getNewValue()));
            }
            panel.setSize(480, 400);
            panel.page().show(address);
        });
        check(panel.says(Event.Kind.LOADED, "Shop"), "a page of the web in a panel");
        check(soon(() -> panel.painted().getRGB(300, 200) == 0xFFC80000), "its colour");
        act(() -> panel.click(150, 100));
        check(soon(() -> panel.painted().getRGB(300, 200) == 0xFF00C800), "its click");
        act(() -> panel.page().run("location.href = '/next'", Void.class));
        check(soon(panel::getCanGoBack), "a way back");
        act(() -> panel.page().go(View.Go.BACK));
        check(soon(panel::getCanGoForward) && ways.equals(List.of("canGoBack true", "canGoBack false", "canGoForward true")), "the properties say it: " + ways);
        act(() -> panel.page().show(site.resolve("index.html")));
        check(panel.says(Event.Kind.LOADED, "LilyFrame anywhere"), "a page of the program's after it");
        check(addresses.equals(List.of(shown, shown.replaceFirst("/shop.*", "/next"), shown, "")) && panel.getAddress().isEmpty(),
            "the property says whose page it is: " + addresses);
        String why = errors(() -> {
            try {
                act(() -> panel.page().show("http://127.0.0.1:1/"));
                check(panel.says(Event.Kind.LOAD_FAILED, "127.0.0.1"), "an address where nobody answers");
                act(panel::close);
            } catch (Exception e) {
                check(false, e.toString());
            }
        });
        check(why.contains("127.0.0.1"), "it is on System.err: " + why);

        Container[] content = new Container[1];
        BufferedImage picture = Show.picture(pages -> content[0] = Site.browser(address), null);
        check(count(picture, 0xFFC80000) > 900 * 500, "the example Site");
        check(((JTextField) content[0].getComponent(0)).getText().equals(shown), "its address bar");
    }

    private static final String BOUND_SITE = """
        <!doctype html><title>Bound</title><body style="margin:0">
        <button style="position:absolute;left:0;top:0;width:100px;height:100px">Buy</button>
        <a href="AWAY" style="position:absolute;left:0;top:200px;width:100px;height:100px">Away</a>
        <script>
        const L = globalThis.lilyframe;
        fetch(L ? '/bound' : '/free');
        if (L) {
            L.provide({ twice: (n) => n * 2 });
            L.onmessage = (m) => L.postMessage({ echo: m });
            document.querySelector('button').onclick = () => L.app.buy('Sword', 2).then((v) => L.postMessage(v));
        }
        </script>""";

    /** Two servers are two sites. */
    private static void boundSites(Path site) throws Exception {
        List<String> asked = new CopyOnWriteArrayList<>();
        HttpServer other = serve(BOUND_SITE, asked);
        String away = origin(other) + "/away";
        HttpServer server = serve(BOUND_SITE.replace("AWAY", away), new CopyOnWriteArrayList<>());
        HttpServer shop = serve(Files.readString(Show.bindings().resolve("site/shop.html")), new CopyOnWriteArrayList<>());
        try {
            for (boolean threaded : new boolean[] {false, true}) {
                System.out.println("a site bound to the program" + (threaded ? ", on a thread of the library's" : ""));
                asked.clear();
                View.Options options = new View.Options(480, 400);
                try (Page page = new Page(threaded ? options.threaded() : options)) {
                    boundSite(page, origin(server), away, asked);
                    page.show(site.resolve("index.html"));
                    check(heard(page, Event.Kind.ADDRESS).text().isEmpty() && page.address().isEmpty() && !page.canGoBack(), "a page of the program's after it");
                }
            }
            boundExample(origin(shop) + "/shop.html");
        } finally {
            for (HttpServer one : List.of(other, server, shop)) one.stop(0);
        }
    }

    private static void boundSite(Page page, String origin, String away, List<String> askedAway) throws Exception {
        List<String> bought = new CopyOnWriteArrayList<>();
        List<Long> golds = new ArrayList<>();
        page.define("buy", (String item, Integer count) -> {
            bought.add(count + " " + item);
            return Map.of("left", 3);
        });
        page.define("fail", () -> {
            throw new IOException("/a/file");
        });
        page.define("own", () -> bought.add("own"));
        page.onChange("gold", Long.class, golds::add);
        page.allow(origin, List.of("buy", "fail"), List.of("gold"));
        page.show(origin + "/shop");
        page.set("gold", 40);
        page.set("secret", 1);
        check(heard(page, Event.Kind.LOADED) != null, "the site is there");
        check(page.call("twice", Integer.class, 21) == 42, "a function the site gives");
        click(page, 50, 50);
        check(heard(page, Event.Kind.MESSAGE).text().equals("{\"left\":3}") && bought.equals(List.of("2 Sword")), "the site calls the program: " + bought);
        page.post("[\"a\",1]");
        check(heard(page, Event.Kind.MESSAGE).text().equals("{\"echo\":[\"a\",1]}"), "a message, there and back");
        Object seen = page.run("[lilyframe.values.gold, 'secret' in lilyframe.values, location.pathname]", origin, Object.class);
        check(seen.equals(List.of(40L, false, "/shop")), "the values that are named, and no other: " + seen);
        page.run("lilyframe.values.gold = 7", Void.class);
        page.await(View.Until.IDLE, LONG);
        check(golds.equals(List.of(7L)) && page.get("gold", Long.class) == 7, "a value the site writes: " + golds);
        fails(Status.CALL_FAILED, "a function that is not named", () -> page.run("lilyframe.app.own()", Void.class), "own");
        String[] told = new String[1];
        String printed = errors(() -> told[0] = page.run("lilyframe.app.fail().catch((e) => e.message)", String.class));
        check("fail failed".equals(told[0]) && printed.contains("/a/file"), "a site is told that it failed, and no more: " + told[0]);
        Event why = heard(page, Event.Kind.CONSOLE, "/a/file");
        check(why != null && why.value() == 2, "the program is told why: " + why);
        fails(Status.NOTHING, "a script for another site", () -> page.run("1", away.substring(0, away.lastIndexOf('/')), Void.class));
        check(!page.canGoBack() && !page.go(View.Go.BACK), "nowhere to go back to");

        // The user follows a link: what the program says before it has polled where to is not for that page.
        click(page, 50, 250);
        for (int i = 0; i < 1000 && askedAway.size() < 2; i++) page.await(View.Until.IDLE, Duration.ofMillis(20));
        page.await(View.Until.IDLE, LONG);
        check(page.address().equals(origin + "/shop"), "the program is not told by the way: " + page.address());
        fails(Status.CALL_FAILED, "a call for the page that was there", () -> page.call("twice", Integer.class, 1), "replaced");
        check(heard(page, Event.Kind.ADDRESS).text().equals(away) && page.address().equals(away) && page.canGoBack() && !page.canGoForward(), "then it is");
        check(askedAway.equals(List.of("/away", "/free")), "the other site has nothing: " + askedAway);
        fails(Status.NOTHING, "a script for the site that was there", () -> page.run("1", origin, Void.class));
        check(page.go(View.Go.BACK) && heard(page, Event.Kind.ADDRESS).text().equals(origin + "/shop") && page.canGoForward(), "back");
        check(page.call("twice", Integer.class, 4) == 8, "and bound again");

        // What a site writes is as it wants: that is no error of the program's loop.
        printed = errors(() -> {
            page.run("lilyframe.values.gold = 'much'", Void.class);
            page.await(View.Until.IDLE, LONG);
        });
        check(golds.equals(List.of(7L)) && printed.contains("gold"), "a value of another type: " + golds + " " + printed);
        fails(Status.INVALID_ARGUMENT, "a function's name that would be two", () -> page.allow(origin, List.of("buy own"), List.of()));
        fails(Status.INVALID_ARGUMENT, "a value's name that would be two", () -> page.allow(origin, List.of(), List.of("gold secret")));
        page.run("lilyframe.values.gold = 8; lilyframe.postMessage('still')", Void.class);
        page.await(View.Until.IDLE, LONG);
        page.allow(origin.replace("http://127.0.0.1", "HTTP://127.1"), List.of("buy"), List.of());
        List<String> words = events(page).stream().filter(e -> e.kind() == Event.Kind.VALUE || e.kind() == Event.Kind.MESSAGE).map(Event::text).toList();
        check(words.equals(List.of("\"still\"")), "a value the site is not given any more is not heard, and its messages are: " + words);

        page.allow(origin, List.of("nobody"), List.of());
        page.run("window.why = ''; lilyframe.app.nobody().catch((e) => { why = e.message; }); 0", Void.class);
        page.await(View.Until.IDLE, LONG);
        check(heard(page, Event.Kind.CALL).text().equals("nobody=[]") && page.run("why", String.class).equals("nobody failed"), "one that nobody defined fails");

        page.run("lilyframe.postMessage('late')", Void.class);
        page.await(View.Until.IDLE, LONG);
        page.disallow(origin);
        check(events(page).stream().noneMatch(e -> e.kind() == Event.Kind.MESSAGE), "a site that has nothing any more is not heard");
        fails(Status.CALL_FAILED, "nor called", () -> page.call("twice", Integer.class, 4));
        fails(Status.INVALID_ARGUMENT, "what is no origin", () -> page.allow(origin + "/shop", List.of(), List.of()));
    }

    /** A site that talks without end, faster than it is listened to: the program goes on. */
    private static void endless() throws Exception {
        System.out.println("a site that talks without end");
        HttpServer server = serve("<script>let i = 0; setInterval(() => { try { for (;; i++) lilyframe.postMessage(i); } catch {} }, 0)</script>",
            new CopyOnWriteArrayList<>());
        try {
            // Two threads take what it says: the older message first all the same.
            try (Page page = new Page(new View.Options(100, 100).threaded())) {
                page.allow(origin(server), List.of(), List.of());
                page.show(origin(server));
                boolean[] ends = new boolean[1];
                FutureTask<Void> other = new FutureTask<>(() -> {
                    while (!ends[0]) page.await(View.Until.IDLE, Duration.ofMillis(1));
                    return null;
                });
                new Thread(other).start();
                int count = 0, last = -1, late = 0;
                for (long end = System.nanoTime() + LONG.toNanos(); count < 10_000 && System.nanoTime() < end;) {
                    Event event = page.poll();
                    if (event == null || event.kind() != Event.Kind.MESSAGE) continue;
                    count++;
                    int number = Integer.parseInt(event.text());
                    if (number < last) late++;
                    last = number;
                }
                ends[0] = true;
                done(other);
                check(count == 10_000 && late == 0, late + " of " + count + " messages after a younger one");
            }
            // In a panel, the user's own events come between.
            LilyFramePanel panel = onEventThread(() -> new LilyFramePanel(new View.Options(100, 100).threaded()));
            int[] heard = new int[1];
            act(() -> {
                panel.onEvent(event -> {
                    if (event.kind() != Event.Kind.MESSAGE) return;
                    for (long end = System.nanoTime() + 200_000; System.nanoTime() < end;) Thread.onSpinWait();
                    if (++heard[0] == 30_000) panel.close();
                });
                panel.page().allow(origin(server), List.of(), List.of());
                panel.page().show(origin(server));
            });
            check(soon(() -> heard[0] > 0), "it is heard");
            for (int i = 0; i < 3; i++) act(() -> {});
            check(heard[0] < 30_000, "it holds the event thread");
            act(panel::close);
        } finally {
            server.stop(0);
        }
    }

    private static void boundExample(String address) throws Exception {
        System.out.println("the example Bound");
        Container shop = onEventThread(() -> {
            Container made = Bound.shop(address);
            made.setSize(made.getPreferredSize());
            Show.layOut(made);
            return made;
        });
        LilyFramePanel panel = Show.page(shop);
        Container bar = (Container) shop.getComponent(1);
        JLabel bought = (JLabel) bar.getComponent(0);
        JButton sale = (JButton) bar.getComponent(1);
        check(soon(() -> panel.getAddress().equals(address)), "the shop is there");
        Callable<Void> buy = () -> {
            Integer[] at = panel.page().run("{ const b = document.querySelector('button').getBoundingClientRect(); [b.x + 50, b.y + 20] }", Integer[].class);
            click(panel.page(), at[0], at[1]);
            return null;
        };
        onEventThread(buy);
        check(soon(() -> bought.getText().equals("Potion bought for 12, 88 gold left")), "a potion: " + bought.getText());
        act(sale::doClick);
        onEventThread(buy);
        check(soon(() -> bought.getText().equals("Potion bought for 9, 79 gold left")), "another, cheaper: " + bought.getText());
        String seen = "document.querySelector('button b').textContent + document.getElementById('gold').textContent + document.getElementById('said').textContent";
        check(soon(() -> panel.page().run(seen, String.class).equals("979Sold: Potion")), "what the site shows");
        errors(() -> {
            try {
                check(onEventThread(() -> panel.page().run("lilyframe.app.buy('Crown').catch((e) => e.message)", String.class)).equals("buy failed"), "what is not sold");
            } catch (Exception e) {
                check(false, e.toString());
            }
        });
        act(panel::close);
    }

    /** A point of the panel in the middle of what has this colour. */
    private static int[] place(Shown panel, int colour) {
        BufferedImage image = panel.painted();
        int left = Integer.MAX_VALUE, right = 0, top = Integer.MAX_VALUE, bottom = 0;
        for (int y = 0; y < image.getHeight(); y++) {
            for (int x = 0; x < image.getWidth(); x++) {
                if (image.getRGB(x, y) != colour) continue;
                left = Math.min(left, x);
                right = Math.max(right, x);
                top = Math.min(top, y);
                bottom = Math.max(bottom, y);
            }
        }
        return new int[] {(left + right) / 4, (top + bottom) / 4};
    }

    private static int count(BufferedImage image, int colour) {
        int count = 0;
        for (int y = 0; y < image.getHeight(); y++) {
            for (int x = 0; x < image.getWidth(); x++) if (image.getRGB(x, y) == colour) count++;
        }
        return count;
    }

    private static boolean differ(BufferedImage a, BufferedImage b) {
        for (int y = 0; y < a.getHeight(); y++) {
            for (int x = 0; x < a.getWidth(); x++) {
                if (a.getRGB(x, y) != b.getRGB(x, y)) return true;
            }
        }
        return false;
    }
}
