import java.awt.BorderLayout;
import java.awt.Container;
import java.net.URI;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import javax.swing.JButton;
import javax.swing.JLabel;
import javax.swing.JPanel;
import lilyframe.LilyFramePanel;
import lilyframe.Page;

/**
 * A site bound to the program: its buttons spend the program's gold, and a button of the program's makes its prices fall.
 * {@code bash bindings/java/run.sh Bound http://127.0.0.1:8123/shop.html} shows bindings/site, which
 * {@code python3 bindings/site/serve.py} serves.
 */
public final class Bound {
    static Container shop(String address) {
        // What counts is here, not in the site: what a thing costs, and the purse.
        Map<String, Integer> prices = new HashMap<>(Map.of("Potion", 12, "Sword", 90));
        int[] gold = {100};
        JLabel bought = new JLabel("Nothing bought yet");
        LilyFramePanel panel = new LilyFramePanel(new Page.Options(420, 270));
        Page page = panel.page();

        page.define("buy", (String item) -> {
            // (The site may send anything: a name is looked up.)
            Integer price = prices.get(item);
            if (price == null) throw new IllegalArgumentException("nothing here is called " + item);
            if (price > gold[0]) return "Not enough gold";
            gold[0] -= price;
            page.set("gold", gold[0]);
            bought.setText(item + " bought for " + price + ", " + gold[0] + " gold left");
            return "Sold: " + item;
        });
        URI site = URI.create(address);
        page.allow(site.getScheme() + "://" + site.getAuthority(), List.of("buy"), List.of("gold"));
        page.show(address);
        page.set("gold", gold[0]);

        JButton sale = new JButton("25% off");
        sale.addActionListener(click -> {
            prices.replaceAll((item, price) -> Math.round(price * 0.75f));
            page.send("discount", 25);
        });
        JPanel bar = new JPanel();
        bar.add(bought);
        bar.add(sale);
        JPanel content = new JPanel(new BorderLayout());
        content.add(panel, BorderLayout.CENTER);
        content.add(bar, BorderLayout.SOUTH);
        return content;
    }

    public static void main(String[] arguments) throws Exception {
        boolean told = arguments.length > 0 && !arguments[0].startsWith("--");
        String address = told ? arguments[0] : "http://127.0.0.1:8123/shop.html";
        Show.window("A shop", pages -> shop(address), told ? Arrays.copyOfRange(arguments, 1, arguments.length) : arguments);
    }
}
