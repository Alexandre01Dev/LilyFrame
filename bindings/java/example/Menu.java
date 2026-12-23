import java.awt.Container;
import java.awt.EventQueue;
import java.nio.file.Path;
import lilyframe.LilyFramePanel;
import lilyframe.Page;

/**
 * A settings menu in HTML, CSS and JavaScript (bindings/examples/menu.html), bound to the program as a page in Froglet is.
 * {@code bash bindings/java/run.sh Menu}
 */
public final class Menu {
    record Settings(String name, int volume) {}

    static Container menu(Path pages) {
        Settings kept = new Settings("Ada", 40);
        LilyFramePanel panel = new LilyFramePanel(pages.resolve("menu.html"), new Page.Options(294, 230).watch());
        Page menu = panel.page();
        menu.set("name", kept.name());
        menu.set("volume", kept.volume());
        menu.onChange("volume", Integer.class, volume -> System.out.println("the volume is now " + volume));
        menu.define("save", () -> {
            Settings chosen = new Settings(menu.get("name", String.class), menu.get("volume", Integer.class));
            System.out.println("saved: " + chosen);
        });
        menu.define("quit", () -> EventQueue.invokeLater(() -> System.exit(0)));
        menu.setStyle("--accent", "#2f9e44");
        return panel;
    }

    public static void main(String[] arguments) throws Exception {
        Show.window("Settings", Menu::menu, arguments);
    }
}
