import java.awt.Color;
import java.awt.Container;
import java.awt.Dimension;
import java.awt.FlowLayout;
import java.awt.GradientPaint;
import java.awt.Graphics;
import java.awt.Graphics2D;
import java.awt.RenderingHints;
import java.awt.geom.QuadCurve2D;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import javax.swing.JPanel;
import lilyframe.LilyFramePanel;
import lilyframe.Page;

/**
 * Une barre de santé et un sac, en Froglet et MOSS (bindings/examples/hud.fletx), sur une scène que Swing dessine. Le sac
 * est à ce programme : un clic sur une case utilise l'objet. {@code bash bindings/java/run.sh Hud}
 */
public final class Hud {
    enum Rank { common, rare, epic }

    record Item(String name, int count, Rank rank) {}

    /** Les données du programme, qui ignorent tout de la page. */
    static final class Bag {
        private static final Map<String, Integer> PRICES = Map.of("Sword", 250, "Potion", 12);
        final List<Item> items = new ArrayList<>(List.of(new Item("Sword", 1, Rank.epic), new Item("Potion", 5, Rank.common)));

        int price(String name) {
            return PRICES.get(name);
        }

        void take(String name) {
            items.replaceAll(item -> item.name().equals(name) ? new Item(name, item.count() - 1, item.rank()) : item);
            items.removeIf(item -> item.count() == 0);
        }
    }

    static Container scene(Path pages) {
        LilyFramePanel panel = new LilyFramePanel(pages.resolve("hud.fletx"), new Page.Options(292, 260).transparent().watch());
        Page hud = panel.page();
        Bag bag = new Bag();
        hud.define("price", bag::price);
        hud.define("use", (String name) -> {
            bag.take(name);
            hud.set("items", bag.items);
            hud.set("health", Math.min(100, hud.get("health", Integer.class) + 20));
        });
        hud.set("items", bag.items);
        hud.set("health", 25);

        JPanel scene = new Evening();
        scene.add(panel);
        return scene;
    }

    private static final class Evening extends JPanel {
        Evening() {
            super(new FlowLayout(FlowLayout.LEFT, 24, 24));
            setPreferredSize(new Dimension(640, 360));
        }

        @Override
        protected void paintComponent(Graphics graphics) {
            Graphics2D g = (Graphics2D) graphics;
            g.setRenderingHint(RenderingHints.KEY_ANTIALIASING, RenderingHints.VALUE_ANTIALIAS_ON);
            int w = getWidth(), h = getHeight();
            g.setPaint(new GradientPaint(0, 0, new Color(0x27345C), 0, h, new Color(0xF3A683)));
            g.fillRect(0, 0, w, h);
            g.setColor(new Color(0xFFE3B0));
            g.fillOval(w * 3 / 4, h / 3, 56, 56);
            g.setColor(new Color(0x5B4B73));
            g.fill(new QuadCurve2D.Double(-40, h, w * 0.4, h * 0.2, w + 40, h));
            g.setColor(new Color(0x2E2A44));
            g.fill(new QuadCurve2D.Double(w * 0.2, h, w * 0.8, h * 0.4, w * 1.4, h));
        }
    }

    public static void main(String[] arguments) throws Exception {
        Show.window("Froglet in Swing", Hud::scene, arguments);
    }
}
