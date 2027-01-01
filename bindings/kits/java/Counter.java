import java.awt.EventQueue;
import java.nio.file.Path;
import javax.swing.JFrame;
import lilyframe.*;

/** A page with a button that calls this program, in a Swing window. */
public class Counter {
    static int count;

    static LilyFramePanel panel() {
        LilyFramePanel panel = new LilyFramePanel(Path.of("counter.html"), new View.Options(320, 220));
        Page page = panel.page();
        page.define("add", () -> page.set("count", ++count)); // what <button data-call="add"> calls
        return panel;
    }

    public static void main(String[] arguments) {
        EventQueue.invokeLater(() -> {
            JFrame window = new JFrame("Counter");
            window.setDefaultCloseOperation(JFrame.EXIT_ON_CLOSE);
            window.add(panel());
            window.pack();
            window.setVisible(true);
        });
    }
}
