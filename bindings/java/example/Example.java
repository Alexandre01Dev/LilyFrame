import java.awt.Container;
import java.nio.file.Path;
import lilyframe.LilyFramePanel;
import lilyframe.Page;

/**
 * A site that knows nothing of its program (bindings/page), with messages for all they say to each other.
 * {@code bash bindings/java/run.sh Example}
 */
public final class Example {
    static Container site(Path pages) {
        LilyFramePanel panel = new LilyFramePanel(new Page.Options(480, 400).threaded());
        panel.onEvent(event -> {
            switch (event.kind()) {
                case MESSAGE -> System.out.println("the page says " + event.text());
                case OPEN -> System.out.println("the page would open " + event.text());
                case DEAD, CONSOLE -> System.err.println(event.text());
                default -> {}
            }
        });
        panel.page().load(Show.bindings().resolve("page"), "index.html");
        panel.page().post("{\"host\": \"Swing\"}");
        return panel;
    }

    public static void main(String[] arguments) throws Exception {
        Show.window("LilyFrame", Example::site, arguments);
    }
}
