# LilyFrame in Java, Swing and Kotlin

An interface in Froglet (`.fletx`) and MOSS (`.moss`), or in HTML, CSS and JavaScript, in a Java program: as a Swing component, or
as pixels in memory. Java 22 or later, by `java.lang.foreign`: no JNI, no dependency, no build tool.

```java
import java.awt.EventQueue;
import java.nio.file.Path;
import java.util.List;
import javax.swing.JFrame;
import lilyframe.*;

public class Game {
    record Item(String name, int count, String rank) {}

    public static void main(String[] arguments) {
        EventQueue.invokeLater(() -> {
            LilyFramePanel panel = new LilyFramePanel(Path.of("ui/hud.fletx"), new View.Options(292, 260));  // "ui/menu.html" too
            Page hud = panel.page();
            hud.define("price", (String item) -> 250);                         // its `extern "app" fun price(item: String): Int`
            hud.define("use", (String item) -> System.out.println("used: " + item));
            hud.onChange("health", Integer.class, System.out::println);        // when the page changes it
            hud.set("health", 73);                                             // the `store` of the page
            hud.set("items", List.of(new Item("Sword", 1, "epic")));           // records, maps, lists, arrays, enums
            int now = hud.call("heal", Integer.class, 10);                     // its `export fun heal(amount: Int): Int`
            hud.setStyle("color.accent", "#2f9e44");                           // a MOSS token

            JFrame window = new JFrame("Health: " + now);
            window.setDefaultCloseOperation(JFrame.EXIT_ON_CLOSE);             // else, panel.close() when it has closed
            window.add(panel);
            window.pack();
            window.setVisible(true);
        });
    }
}
```

A wrong name or type is an error at the call: `the page has no value helth: health?`. The page is
[`../examples/hud.fletx`](../examples/hud.fletx) and [`hud.moss`](../examples/hud.moss), 54 lines and 78. A click on a slot calls
`use`: the panel passes on the mouse, the keys, input methods, the clipboard, its size and the screen's scale.

**Froglet without a page**, for rules, tools and mods ([`example/Rules.java`](example/Rules.java)):

```java
record Hit(int damage, boolean critical) {}

try (Script rules = Script.open(Path.of("mods/rules.flet"))) {
    rules.define("random", (Integer most) -> random.nextInt(most));
    Hit hit = rules.call("strike", Hit.class, 10, 3);
}
```

**Edit and see**: with `new View.Options(292, 260).watch()` the page is loaded again when one of its files is saved, with the values
it had. A mistake goes to `System.err` with its file, line and column, and the page stays.

**An HTML page** opens with the same call and is bound the same way: `lilyframe.values`, `lilyframe.provide({ heal })` and
`await lilyframe.app.price("Sword")` in its scripts, or `data-value="health"` and `data-call="use"` without a script
([`example/Menu.java`](example/Menu.java)).

**A page of the web** opens with the same call, by its address:

```java
LilyFramePanel panel = new LilyFramePanel("https://example.com", new View.Options(900, 600));
panel.addPropertyChangeListener("address", change -> bar.setText(panel.getAddress()));   // whose page it is: show it
panel.page().show("https://example.org");                                                // another one, or a file's path
```

Without Swing, `Page.open("https://example.com", options)`, `page.address()` and the event `ADDRESS`. Where no page of the web
can be shown, the error says what is missing (status `UNSUPPORTED`): for now they are shown on macOS on Apple silicon only, and
need the folder `web` beside the library. [`example/Site.java`](example/Site.java) is a window with an address bar.

It runs in a process of its own and has nothing of the program's but what `allow` gives its site:

```java
page.define("open", (String sample) -> editor.open(samples.get(sample)));              // as for a page of your own
page.allow("https://docs.example.com", List.of("open"), List.of("theme"));             // there: await lilyframe.app.open("Ball")
page.show("https://docs.example.com/start");
page.set("theme", "dark");                                                             // there: lilyframe.values.theme
page.send("highlight", 12);                                                            // what the site gives to lilyframe.provide
String title = page.run("document.title", "https://docs.example.com", String.class);   // a script, for that site alone
page.go(View.Go.BACK);                                                                 // false: nowhere to go
page.disallow("https://docs.example.com");                                             // all is taken back
```

Any script the site loads speaks for it: give it small functions, and check what they are given. A value it writes is as true as it
wants: what counts stays in the program ([`example/Bound.java`](example/Bound.java)). The panel's properties `canGoBack` and
`canGoForward` change with `address`, for the buttons. What the program says goes to the page whose `ADDRESS` it polled last: one
that polls does it at each turn (a panel sees to it).

**Functions of the program's** take up to three arguments, whose types the lambda says: `(Item[] items, Double price) -> ...`. What
one throws is the page's error, and goes to `System.err` with its trace (a site hears only `open failed`). One that returns a `CompletableFuture` answers later; a
Froglet function that returns a value, as `price` does, is the exception: the page waits for it on the spot. In a panel they are
called on the event thread, so they may touch Swing, and open a dialog.

**Without Swing** (a game's loop, a server, a test) the program runs the page:

```java
try (Page hud = Page.open(Path.of("ui/hud.fletx"), new View.Options(300, 260))) {   // built, loaded and drawn; or an error
    hud.set("health", 25);
    for (long last = 0; playing(); ) {
        hud.update();                                      // its turn: your functions are called from here
        try (Picture picture = hud.picture(last)) {        // null when nothing changed since `last`
            if (picture == null) continue;
            upload(picture.pixels(), picture.dirty());     // the library's own memory, until it is closed
            last = picture.number();
        }
    }
}
```

**Input** goes in by `pointer`, `wheel`, `key`, `text` and `compose`. All of this stays on one platform thread, with 2 MB of stack
or more. With `new View.Options(...).threaded()` a thread of the library runs the page, and calls your functions there: none may
then wait for a thread that is itself waiting for the page. `View` is a page without the bindings: `load`, `post` and the events
([`example/Example.java`](example/Example.java)).

**Kotlin** calls the same classes; a function given to the page names its interface, `Answer1` when it returns a value and `Action1`
when it does not. Not compiled: there is no Kotlin compiler on the machine this was written on.

```kotlin
data class Item(val name: String, val count: Int)                  // from the page; to it, a map: a data class is not a record

Page.open(Path.of("ui/hud.fletx"), View.Options(300, 260)).use { hud ->
    hud.define("price", Page.Answer1 { item: String -> 250 })
    hud.define("use", Page.Action1 { item: String -> println(item) })
    hud.set("health", 73)
    hud.set("items", listOf(mapOf("name" to "Sword", "count" to 1, "rank" to "epic")))
    val now = hud.call("heal", Int::class.javaObjectType, 10)
}
```

## Run

From the repository's root, after `bash bindings/build.sh`. `run.sh` compiles the binding into `bindings/java/build` first:

```bash
bash bindings/java/run.sh Hud        # Froglet over a scene that Swing draws: a click on a slot uses the item
bash bindings/java/run.sh Menu       # HTML, bound to the program
bash bindings/java/run.sh Rules      # a Froglet script, without a window
bash bindings/java/run.sh Example    # a site that knows nothing of its program
bash bindings/java/run.sh Site https://example.com    # a page of the web, under an address bar
bash bindings/java/run.sh Bound http://127.0.0.1:8123/shop.html    # a site bound to the program (python3 bindings/site/serve.py)
bash bindings/java/run.sh Hud --check hud.png    # the same picture in a file, without a window (the others with a window too)
bash bindings/java/check.sh          # 0 when all is right, without a window
```

Froglet's compiler `frog` is needed to open a `.fletx` or a `.flet` that changed: from `$LILYFRAME_FROG`, the `PATH`, or
`LilyFrame.open(library, data, frog)`. Everything else works without it.

**What you ship**: `build/`, as it is or in a jar (`jar --create --file lilyframe.jar -C bindings/java/build .`), the libraries
`lilyframe_embed` and `lilyframe_jsbridge` from `bindings/lib`, and your pages. For pages in Froglet, that is the folder that
`frog embed --release ui` leaves; no compiler goes with it. For pages of the web, the folder `web` of `bindings/lib` as well,
whole, beside the library or where `LilyFrame.open(library, data, frog, pageHost)` says. The library is looked for where
`LilyFrame.open` says, in `$LILYFRAME_EMBED` (the file), beside the jar or the classes, then in `bindings/lib`. Java asks for
`--enable-native-access=ALL-UNNAMED`; on the module path, `--enable-native-access=lilyframe`, and a module whose records go to a
page says `opens its.package to lilyframe`.

## What was run

On 2026-12-24, on a Mac (Apple silicon, macOS 27), with a development build of Froglet's compiler: `check.sh` with Java 25.0.2,
compiled for Java 22: 225 checks, none failed; 192 without a `frog`, 145 with a library that shows no page of the web. The sites
of these checks are on the machine itself: no page of the internet was opened. The panel is checked without a screen: the check
makes its events, and paints it in an image. On 2026-12-23, before pages of the web: Java 26.0.2 as well. The pictures of `Hud`,
`Menu`, `Example`, `Site` and `Bound` were looked at. The first listing above was compiled as it is, and run without its window.
Not run: a real window (its focus, a real input method, a real trackpad, a change of screen), Java 22 to 24, Windows, Linux,
Kotlin, a page built with `--release`.

## Limits

- `Page.call` holds its thread until the page answers, ten seconds at most (`View.Options.timeout`): in a panel, the event thread.
- From inside a function that the page calls, the page can be told things (`set`, `send`), not updated or closed; `panel.close()` is
  then done a moment later.
- AWT names a letter's key by what it types, not by its place: on a keyboard that is not QWERTY, a page's `KeyboardEvent.code` is
  the letter's. It does not say either whether a wheel is a mouse's or a trackpad's: on macOS a turn is taken for a trackpad's
  points (a mouse's notch scrolls little), elsewhere for notches. A sideways turn comes as one with Shift.
- An error thrown by a Froglet script that is not built ahead does not say its file and line yet; a mistake of the build does.
- Only the picture in memory is given: no texture, no surface.
