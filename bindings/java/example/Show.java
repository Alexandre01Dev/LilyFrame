import java.awt.Component;
import java.awt.Container;
import java.awt.EventQueue;
import java.awt.Graphics;
import java.awt.image.BufferedImage;
import java.io.File;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Duration;
import java.util.Comparator;
import java.util.List;
import java.util.function.Function;
import java.util.stream.Stream;
import javax.imageio.ImageIO;
import javax.swing.JFrame;
import lilyframe.LilyFramePanel;
import lilyframe.View;

/** What the examples share: a window, or with {@code --check picture.png} the same picture in a file, and no window. */
final class Show {
    /** {@code made} is given the folder of the pages, on the event thread, and gives what the window holds: a page in it. */
    static void window(String title, Function<Path, Container> made, String... arguments) throws Exception {
        if (arguments.length == 2 && arguments[0].equals("--check")) {
            System.setProperty("java.awt.headless", "true");
            Path pages = copy();
            BufferedImage picture = picture(made, pages);
            delete(pages);
            ImageIO.write(picture, "png", new File(arguments[1]));
            System.exit(0);
        }
        EventQueue.invokeLater(() -> {
            JFrame window = new JFrame(title);
            window.setDefaultCloseOperation(JFrame.EXIT_ON_CLOSE);
            Container content = made.apply(bindings().resolve("examples"));
            window.setContentPane(content);
            window.pack();
            window.setLocationRelativeTo(null);
            window.setVisible(true);
            page(content).requestFocusInWindow();
        });
    }

    /** The folder {@code bindings}: the classes of the binding are in {@code bindings/java/build}. */
    static Path bindings() {
        return Path.of(View.class.getProtectionDomain().getCodeSource().getLocation().getPath()).resolve("../..").normalize();
    }

    /** A copy of the pages, for a check: a page in Froglet is built beside its files. */
    static Path copy() throws IOException {
        Path folder = Files.createTempDirectory("lilyframe-pages");
        for (String name : List.of("hud.fletx", "hud.moss", "rules.flet", "menu.html", "menu.css", "menu.js")) {
            Files.copy(bindings().resolve("examples").resolve(name), folder.resolve(name));
        }
        return folder;
    }

    static void delete(Path folder) throws IOException {
        try (Stream<Path> all = Files.walk(folder)) {
            all.sorted(Comparator.reverseOrder()).map(Path::toFile).forEach(File::delete);
        }
    }

    /** What the window would show, painted in an image once the page is still. */
    static BufferedImage picture(Function<Path, Container> made, Path pages) throws Exception {
        Container[] content = new Container[1];
        EventQueue.invokeAndWait(() -> {
            content[0] = made.apply(pages);
            content[0].setSize(content[0].getPreferredSize());
            layOut(content[0]);
            page(content[0]).page().await(View.Until.IDLE, Duration.ofSeconds(60));
        });
        // (The panel takes the picture at its next turn.)
        Thread.sleep(200);
        BufferedImage image = new BufferedImage(content[0].getWidth(), content[0].getHeight(), BufferedImage.TYPE_INT_RGB);
        EventQueue.invokeAndWait(() -> {
            Graphics graphics = image.createGraphics();
            content[0].paint(graphics);
            graphics.dispose();
            page(content[0]).close();
        });
        return image;
    }

    /** (AWT lays out what is on a screen alone.) */
    private static void layOut(Container container) {
        container.doLayout();
        for (Component c : container.getComponents()) {
            if (c instanceof Container inside) layOut(inside);
        }
    }

    static LilyFramePanel page(Container content) {
        if (content instanceof LilyFramePanel panel) return panel;
        for (Component c : content.getComponents()) {
            if (c instanceof LilyFramePanel panel) return panel;
        }
        throw new IllegalStateException("there is no page here");
    }
}
