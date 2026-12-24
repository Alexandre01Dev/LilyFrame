import java.awt.BorderLayout;
import java.awt.Container;
import java.util.Arrays;
import javax.swing.JFrame;
import javax.swing.JLabel;
import javax.swing.JPanel;
import javax.swing.JTextField;
import javax.swing.SwingUtilities;
import lilyframe.Event;
import lilyframe.LilyFrameException;
import lilyframe.LilyFramePanel;
import lilyframe.Page;

/** A page of the web in a window with an address bar: {@code bash bindings/java/run.sh Site https://example.com} */
public final class Site {
    static Container browser(String address) {
        JTextField bar = new JTextField(address);
        LilyFramePanel panel = new LilyFramePanel(new Page.Options(900, 600));
        JLabel said = new JLabel(" ");
        JPanel content = new JPanel(new BorderLayout());
        content.add(bar, BorderLayout.NORTH);
        content.add(panel, BorderLayout.CENTER);
        content.add(said, BorderLayout.SOUTH);
        panel.onEvent(event -> {
            switch (event.kind()) {
                // Where the page shown really is, whatever it says of itself.
                case ADDRESS -> bar.setText(event.text());
                case LOADED, TITLE -> {
                    if (event.kind() == Event.Kind.LOADED && said.getText().startsWith("Going to ")) said.setText(" ");
                    if (SwingUtilities.getWindowAncestor(content) instanceof JFrame window) window.setTitle(event.text());
                }
                case NAVIGATE -> said.setText("Going to " + event.text());
                case OPEN -> said.setText("The page asks to open " + event.text());
                case LOAD_FAILED -> {
                    said.setText(event.text());
                    // The page before stays, if there is one: the bar says where it is.
                    String there = panel.page().address();
                    if (!there.isEmpty()) bar.setText(there);
                }
                default -> {}
            }
        });
        bar.addActionListener(enter -> go(bar, panel, said));
        go(bar, panel, said);
        return content;
    }

    private static void go(JTextField bar, LilyFramePanel panel, JLabel said) {
        String text = bar.getText().strip();
        said.setText(" ");
        try {
            panel.page().show(text.contains("://") ? text : "https://" + text);
        } catch (LilyFrameException e) {
            // (Where no page of the web is shown, it says what is missing.)
            said.setText(e.getMessage());
        }
        panel.requestFocusInWindow();
    }

    public static void main(String[] arguments) throws Exception {
        boolean told = arguments.length > 0 && !arguments[0].startsWith("--");
        String address = told ? arguments[0] : "https://example.com";
        Show.window("LilyFrame", pages -> browser(address), told ? Arrays.copyOfRange(arguments, 1, arguments.length) : arguments);
    }
}
