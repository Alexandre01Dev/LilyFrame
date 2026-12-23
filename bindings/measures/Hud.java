// The hud of ../examples/hud.fletx in Swing, and what it costs, drawn in memory: java Hud.java [picture.png]

import java.awt.*;
import java.awt.event.*;
import java.awt.geom.RoundRectangle2D;
import java.awt.image.BufferedImage;
import java.io.File;
import java.util.*;
import java.util.List;
import java.util.function.*;
import javax.imageio.ImageIO;
import javax.swing.*;

// What the program would write -------------------------------------------------------------------------------------------

enum Rank { common, rare, epic }

record Item(String name, int count, Rank rank) {}

class HudPanel extends JPanel {
    private static final Color TEXT = new Color(0xf4f4f5), MUTED = new Color(0xa1a1aa), SLOT = new Color(255, 255, 255, 18);
    private static final Map<Rank, Color> NAMES = Map.of(Rank.common, TEXT, Rank.rare, new Color(0x52a9ff), Rank.epic, new Color(0xbf7af0));

    private final JLabel number = label("100", TEXT, Font.BOLD);
    private final Bar bar = new Bar();
    private final JPanel slots = clear(new JPanel(new GridLayout(0, 1, 0, 6)));
    private final ToIntFunction<String> price;
    private final Consumer<String> use;
    private int health = 100;

    HudPanel(ToIntFunction<String> price, Consumer<String> use) {
        super(new BorderLayout(0, 12));
        this.price = price;
        this.use = use;
        clear(this).setBorder(BorderFactory.createEmptyBorder(16, 16, 16, 16));
        JPanel head = clear(new JPanel(new BorderLayout()));
        head.add(label("Health", TEXT, Font.BOLD), BorderLayout.WEST);
        head.add(number, BorderLayout.EAST);
        JPanel top = clear(new JPanel(new BorderLayout(0, 12)));
        top.add(head, BorderLayout.NORTH);
        top.add(bar, BorderLayout.SOUTH);
        add(top, BorderLayout.NORTH);
        add(slots, BorderLayout.CENTER);
        setItems(List.of());
    }

    void setHealth(int value) {
        health = Math.clamp(value, 0, 100);
        number.setText(Integer.toString(health));
        bar.repaint();
    }

    int heal(int amount) {
        setHealth(health + amount);
        return health;
    }

    void setItems(List<Item> items) {
        slots.removeAll();
        for (Item item : items) slots.add(slot(item));
        if (items.isEmpty()) slots.add(label("Nothing in the bag", MUTED, Font.PLAIN));
        slots.revalidate();
        slots.repaint();
    }

    private JPanel slot(Item item) {
        JPanel slot = clear(new JPanel(new BorderLayout()) {
            @Override protected void paintComponent(Graphics g) { fill(g, SLOT, getWidth(), getHeight(), 8); }
        });
        slot.setBorder(BorderFactory.createEmptyBorder(8, 10, 8, 10));
        slot.add(label(item.name(), NAMES.get(item.rank()), Font.PLAIN), BorderLayout.WEST);
        slot.add(label(Integer.toString(item.count()), MUTED, Font.PLAIN), BorderLayout.EAST);
        slot.setToolTipText(price.applyAsInt(item.name()) + " coins");
        slot.setCursor(Cursor.getPredefinedCursor(Cursor.HAND_CURSOR));
        slot.addMouseListener(new MouseAdapter() {
            @Override public void mouseClicked(MouseEvent e) { use.accept(item.name()); }
        });
        return slot;
    }

    @Override protected void paintComponent(Graphics g) { fill(g, new Color(17, 17, 20, 219), getWidth(), getHeight(), 14); }

    private class Bar extends JComponent {
        Bar() { setPreferredSize(new Dimension(0, 8)); }

        @Override protected void paintComponent(Graphics g) {
            fill(g, SLOT, getWidth(), 8, 4);
            fill(g, new Color(health < 30 ? 0xf5a524 : 0xe5484d), getWidth() * health / 100.0, 8, 4);
        }
    }

    private static void fill(Graphics g, Color color, double width, double height, double radius) {
        Graphics2D g2 = (Graphics2D) g.create();
        g2.setRenderingHint(RenderingHints.KEY_ANTIALIASING, RenderingHints.VALUE_ANTIALIAS_ON);
        g2.setColor(color);
        g2.fill(new RoundRectangle2D.Double(0, 0, width, height, radius * 2, radius * 2));
        g2.dispose();
    }

    private static JLabel label(String text, Color color, int style) {
        JLabel label = new JLabel(text);
        label.setForeground(color);
        label.setFont(new Font(Font.SANS_SERIF, style, 14));
        return label;
    }

    private static <T extends JComponent> T clear(T component) {
        component.setOpaque(false);
        return component;
    }
}

// The measure ------------------------------------------------------------------------------------------------------------

public class Hud {
    static final int TIMES = 300;

    public static void main(String[] arguments) throws Exception {
        long start = ProcessHandle.current().info().startInstant().get().toEpochMilli();
        System.setProperty("java.awt.headless", "true");
        SwingUtilities.invokeAndWait(() -> {
            HudPanel hud = new HudPanel(item -> 250, item -> {});
            hud.setItems(List.of(new Item("Sword", 1, Rank.epic), new Item("Potion", 5, Rank.common)));
            BufferedImage picture = new BufferedImage(600, 520, BufferedImage.TYPE_INT_ARGB_PRE);
            hud.setSize(292, hud.getPreferredSize().height);
            draw(hud, picture);
            long opened = System.currentTimeMillis() - start;
            double[] change = new double[TIMES];
            for (int i = 0; i < TIMES; i++) {
                long from = System.nanoTime();
                hud.setHealth(i % 100);
                draw(hud, picture);
                change[i] = (System.nanoTime() - from) / 1e6;
            }
            Arrays.sort(change);
            System.out.printf(Locale.ROOT, "open %d ms (with Java's own start), change %.2f ms (95%% under %.2f)%n", opened, change[TIMES / 2], change[TIMES * 95 / 100]);
            try {
                if (arguments.length > 0) {
                    hud.setHealth(73);
                    draw(hud, picture);
                    ImageIO.write(picture, "png", new File(arguments[0]));
                }
            } catch (java.io.IOException e) {
                throw new java.io.UncheckedIOException(e);
            }
        });
        new ProcessBuilder("footprint", Long.toString(ProcessHandle.current().pid())).inheritIO().start().waitFor();
    }

    /** All of it: a Swing window repaints what changed alone; a picture in memory has no such list. */
    static void draw(JPanel hud, BufferedImage picture) {
        layout(hud);
        Graphics2D g = picture.createGraphics();
        g.setBackground(new Color(0, true));
        g.clearRect(0, 0, 600, 520);
        g.scale(2, 2);
        g.setRenderingHint(RenderingHints.KEY_TEXT_ANTIALIASING, RenderingHints.VALUE_TEXT_ANTIALIAS_ON);
        hud.paint(g);
        g.dispose();
    }

    static void layout(Container container) {
        container.doLayout();
        for (Component child : container.getComponents()) if (child instanceof Container inner) layout(inner);
    }
}
