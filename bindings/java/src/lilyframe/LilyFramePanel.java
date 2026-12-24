package lilyframe;

import java.awt.AWTEvent;
import java.awt.Cursor;
import java.awt.Dimension;
import java.awt.EventQueue;
import java.awt.Graphics;
import java.awt.Graphics2D;
import java.awt.GraphicsConfiguration;
import java.awt.Point;
import java.awt.Rectangle;
import java.awt.Toolkit;
import java.awt.datatransfer.Clipboard;
import java.awt.datatransfer.DataFlavor;
import java.awt.datatransfer.StringSelection;
import java.awt.datatransfer.UnsupportedFlavorException;
import java.awt.event.ComponentEvent;
import java.awt.event.FocusEvent;
import java.awt.event.HierarchyEvent;
import java.awt.event.InputEvent;
import java.awt.event.InputMethodEvent;
import java.awt.event.KeyEvent;
import java.awt.event.MouseEvent;
import java.awt.event.MouseWheelEvent;
import java.awt.font.TextHitInfo;
import java.awt.geom.AffineTransform;
import java.awt.im.InputMethodRequests;
import java.awt.image.BufferedImage;
import java.awt.image.DataBufferInt;
import java.io.IOException;
import java.nio.file.Path;
import java.text.AttributedCharacterIterator;
import java.text.AttributedCharacterIterator.Attribute;
import java.text.AttributedString;
import java.text.CharacterIterator;
import java.util.HashSet;
import java.util.Set;
import java.util.function.Consumer;
import javax.swing.JPanel;
import javax.swing.Timer;
import lilyframe.LilyFrameException.Status;

/**
 * A page in a Swing window: its size, its picture, the mouse, the keys, input methods and the clipboard are the panel's work.
 *
 * <pre>{@code
 * LilyFramePanel panel = new LilyFramePanel(Path.of("ui/hud.fletx"), new Page.Options(300, 260).transparent());
 * panel.page().define("use", (String item) -> bag.use(item));
 * panel.page().set("health", 73);
 * }</pre>
 *
 * <p>The event thread runs the page, as it does every component: the functions and the listeners given to it are called
 * there. A page whose scripts are heavy is made with {@link View.Options#threaded}: a thread of the library's runs it, and
 * calls the functions. Where a transparent page paints nothing, the mouse is that of the components behind. Close the panel
 * with its window.
 *
 * <p>An address, {@code "https://example.com"}, is shown as a path is. The bound property {@code address} says whose page is in the
 * picture: show it to the user. {@code canGoBack} and {@code canGoForward} change with it, for the buttons that call
 * {@link View#go}.
 */
public class LilyFramePanel extends JPanel implements AutoCloseable {
    private static final long serialVersionUID = 1;
    private static final boolean MAC = System.getProperty("os.name").startsWith("Mac");
    private static final int BUTTONS = InputEvent.BUTTON1_DOWN_MASK | InputEvent.BUTTON2_DOWN_MASK | InputEvent.BUTTON3_DOWN_MASK;
    /** What AWT makes of a trackpad's points on macOS: a tenth of a line each. */
    private static final double MAC_POINTS = 10;
    /** The events taken in one go. */
    private static final int MOST = 1000;
    /** Milliseconds between two turns of the page, at least. */
    private static final int TURN = 16;

    private final transient Page page;
    private final boolean threaded;
    private final boolean watched;
    private final Timer turn = new Timer(0, now -> turn());
    private long lastTurn;
    /** The rest of the events is taken by a call of its own, soon. */
    private boolean rests;
    private transient Consumer<Event> handler = event -> {};
    private transient Clipboard clipboard;
    private transient BufferedImage image;
    private transient int[] pixels;
    private transient float imageScale;
    /** The number of the picture that {@code image} holds. */
    private long number;
    private String address = "";
    private boolean canGoBack, canGoForward;
    private Rectangle caret = new Rectangle();
    /** A key that is down, until the event that follows says what it types. */
    private transient KeyEvent pressed;
    private char highSurrogate;
    private final transient Set<String> held = new HashSet<>();

    /**
     * A panel that shows this page. The options' size is the panel's preferred one; the page then has the size the layout
     * gives, at the screen's scale.
     */
    public LilyFramePanel(Path path, View.Options options) {
        this(options);
        page.show(path);
    }

    /** The same by its path as a text, or by an address, "https://example.com": a page of the web. */
    public LilyFramePanel(String pathOrAddress, View.Options options) {
        this(options);
        page.show(pathOrAddress);
    }

    /** A panel without a page yet. */
    public LilyFramePanel(View.Options options) {
        threaded = options.threaded;
        watched = options.watched;
        page = new Page(options.wake(EventQueue::invokeLater, woken -> {
            if (threaded) take();
            else turnIn(0);
        }));
        turn.setRepeats(false);
        // (Else a turn that is asked for while another runs is dropped, and the library does not ask twice.)
        turn.setCoalesce(false);
        setPreferredSize(new Dimension(options.width, options.height));
        setOpaque(!options.transparent);
        setFocusable(true);
        // (The Tab key goes from field to field of the page.)
        setFocusTraversalKeysEnabled(false);
        enableInputMethods(false);
        enableEvents(AWTEvent.MOUSE_EVENT_MASK | AWTEvent.MOUSE_MOTION_EVENT_MASK | AWTEvent.MOUSE_WHEEL_EVENT_MASK | AWTEvent.KEY_EVENT_MASK
            | AWTEvent.INPUT_METHOD_EVENT_MASK | AWTEvent.FOCUS_EVENT_MASK | AWTEvent.COMPONENT_EVENT_MASK | AWTEvent.HIERARCHY_EVENT_MASK);
        addPropertyChangeListener("graphicsConfiguration", change -> tell(this::fit));
    }

    public Page page() {
        return page;
    }

    /**
     * The address of the page of the web in the picture, "" for a page of the program's own. Its changes are told to the
     * listeners of the property {@code address}, on the event thread.
     */
    public String getAddress() {
        return address;
    }

    /** Whether there is a page to go back to: a property bound as {@code address} is. */
    public boolean getCanGoBack() {
        return canGoBack;
    }

    public boolean getCanGoForward() {
        return canGoForward;
    }

    /** Given each of the page's events, on the event thread, once the panel has done its own part. */
    public void onEvent(Consumer<Event> handler) {
        this.handler = handler;
    }

    /** Another clipboard than the system's, for the page's copies and pastes. */
    public void setClipboard(Clipboard clipboard) {
        this.clipboard = clipboard;
    }

    /** Ends the page. From inside a function the page is calling, it ends once that has returned. */
    @Override
    public void close() {
        try {
            page.close();
            turn.stop();
        } catch (LilyFrameException e) {
            if (e.status() != Status.BUSY) throw e;
            EventQueue.invokeLater(this::close);
        }
    }

    /** The device's pixels for each point of this panel: the scale its page is drawn at. */
    protected double deviceScale() {
        GraphicsConfiguration device = getGraphicsConfiguration();
        return device == null ? 1 : device.getDefaultTransform().getScaleX();
    }

    private void fit() {
        if (getWidth() > 0 && getHeight() > 0) page.resize(getWidth(), getHeight(), deviceScale());
    }

    // ---- The page's turns, on the event thread. ----

    private void turnIn(double seconds) {
        long rest = lastTurn + TURN - System.nanoTime() / 1_000_000;
        turn.setInitialDelay((int) Math.max(Math.min(seconds * 1000, Integer.MAX_VALUE), Math.max(rest, 0)));
        turn.restart();
    }

    private void turn() {
        if (page.isClosed()) return;
        lastTurn = System.nanoTime() / 1_000_000;
        double wanted = 0;
        try {
            wanted = page.update();
        } catch (LilyFrameException e) {
            switch (e.status()) {
                // In the middle of a turn, this page's or another's: that of a function which shows a dialog.
                case BUSY -> wanted = 0.05;
                // The page has ended, which DEAD says.
                case PANIC -> wanted = -1;
                case UNSUPPORTED -> {
                    wanted = -1;
                    throw e;
                }
                default -> throw e;
            }
        } finally {
            // (Also when a listener has thrown.)
            if (wanted >= 0 && !page.isClosed()) turnIn(wanted);
            take();
        }
    }

    // ---- What the page says. ----

    private void take() {
        if (rests) return;
        // (The handler may close the panel.)
        for (int left = MOST; !page.isClosed(); left--) {
            // (A page may talk without end: the rest waits behind the user's own events.)
            if (left == 0) {
                rests = true;
                EventQueue.invokeLater(() -> {
                    rests = false;
                    take();
                });
                return;
            }
            Event event = page.poll();
            if (event == null) return;
            switch (event.kind()) {
                case FRAME -> takePicture();
                case CURSOR -> setCursor(cursor(event.text()));
                case CLIPBOARD -> clipboard().setContents(new StringSelection(event.text()), null);
                case CARET -> {
                    caret = new Rectangle(Math.round(event.x()), Math.round(event.y()),
                        Math.round(event.width()), Math.round(event.height()));
                    enableInputMethods(event.value() == 1);
                }
                // (A build's mistakes are told already when its files are watched.)
                case LOAD_FAILED -> {
                    if (!watched) System.err.println(event.text());
                }
                default -> {}
            }
            try {
                tellAddress();
                handler.accept(event);
            } catch (RuntimeException e) {
                // The events after this one are not lost with it.
                EventQueue.invokeLater(this::take);
                throw e;
            }
        }
    }

    private void tellAddress() {
        String before = address;
        boolean back = canGoBack, forward = canGoForward;
        address = page.address();
        canGoBack = page.canGoBack();
        canGoForward = page.canGoForward();
        firePropertyChange("address", before, address);
        firePropertyChange("canGoBack", back, canGoBack);
        firePropertyChange("canGoForward", forward, canGoForward);
    }

    private void takePicture() {
        try (Picture picture = page.picture(number)) {
            if (picture == null) return;
            if (image == null || image.getWidth() != picture.width() || image.getHeight() != picture.height()) {
                image = new BufferedImage(picture.width(), picture.height(), BufferedImage.TYPE_INT_ARGB_PRE);
                pixels = ((DataBufferInt) image.getRaster().getDataBuffer()).getData();
            }
            picture.copyTo(pixels, picture.width());
            number = picture.number();
            imageScale = picture.scale();
            for (Picture.Rect r : picture.dirty()) {
                int x = (int) Math.floor(r.x() / imageScale), y = (int) Math.floor(r.y() / imageScale);
                repaint(x, y, (int) Math.ceil((r.x() + r.width()) / imageScale) - x, (int) Math.ceil((r.y() + r.height()) / imageScale) - y);
            }
        }
    }

    @Override
    protected void paintComponent(Graphics graphics) {
        super.paintComponent(graphics);
        if (image != null) ((Graphics2D) graphics).drawImage(image, AffineTransform.getScaleInstance(1 / imageScale, 1 / imageScale), null);
    }

    private static Cursor cursor(String name) {
        return new Cursor(switch (name) {
            case "pointer" -> Cursor.HAND_CURSOR;
            case "text", "vertical-text" -> Cursor.TEXT_CURSOR;
            case "crosshair", "cell" -> Cursor.CROSSHAIR_CURSOR;
            case "wait", "progress" -> Cursor.WAIT_CURSOR;
            case "move", "all-scroll", "grab", "grabbing" -> Cursor.MOVE_CURSOR;
            case "n-resize", "ns-resize", "row-resize" -> Cursor.N_RESIZE_CURSOR;
            case "s-resize" -> Cursor.S_RESIZE_CURSOR;
            case "e-resize", "ew-resize", "col-resize" -> Cursor.E_RESIZE_CURSOR;
            case "w-resize" -> Cursor.W_RESIZE_CURSOR;
            case "ne-resize", "nesw-resize" -> Cursor.NE_RESIZE_CURSOR;
            case "nw-resize", "nwse-resize" -> Cursor.NW_RESIZE_CURSOR;
            case "se-resize" -> Cursor.SE_RESIZE_CURSOR;
            case "sw-resize" -> Cursor.SW_RESIZE_CURSOR;
            default -> Cursor.DEFAULT_CURSOR;
        });
    }

    private Clipboard clipboard() {
        return clipboard != null ? clipboard : Toolkit.getDefaultToolkit().getSystemClipboard();
    }

    // ---- What the user does. ----

    @Override
    public boolean contains(int x, int y) {
        return super.contains(x, y) && (isOpaque() || page.isClosed() || page.alphaAt(x, y) > 0);
    }

    /** Tells the page something, unless it has ended, or does not answer: DEAD, or its next pictures, say so already. */
    private void tell(Runnable call) {
        if (page.isClosed()) return;
        try {
            call.run();
        } catch (LilyFrameException e) {
            if (e.status() != Status.PANIC && e.status() != Status.TOO_MANY) throw e;
        }
    }

    /** The application's listeners hear each event before the page. */
    @Override
    protected void processEvent(AWTEvent event) {
        super.processEvent(event);
        tell(() -> {
            switch (event) {
                case MouseWheelEvent e when !e.isConsumed() -> wheel(e);
                case MouseEvent e when !e.isConsumed() -> mouse(e);
                case InputMethodEvent e when !e.isConsumed() -> compose(e);
                case FocusEvent e -> {
                    type(null);
                    held.clear();
                    page.focus(e.getID() == FocusEvent.FOCUS_GAINED);
                }
                case HierarchyEvent e when (e.getChangeFlags() & HierarchyEvent.SHOWING_CHANGED) != 0 -> page.visible(isShowing());
                case ComponentEvent e when e.getID() == ComponentEvent.COMPONENT_RESIZED -> fit();
                default -> {}
            }
        });
    }

    private static int modifiers(InputEvent e) {
        return (e.isShiftDown() ? View.SHIFT : 0) | (e.isControlDown() ? View.CONTROL : 0) | (e.isAltDown() ? View.ALT : 0)
            | (e.isMetaDown() ? View.SUPER : 0);
    }

    private void mouse(MouseEvent e) {
        boolean dragged = (e.getModifiersEx() & BUTTONS) != 0;
        switch (e.getID()) {
            case MouseEvent.MOUSE_PRESSED -> {
                requestFocusInWindow();
                button(View.Pointer.DOWN, e);
            }
            case MouseEvent.MOUSE_RELEASED -> {
                button(View.Pointer.UP, e);
                if (!dragged && !contains(e.getPoint())) pointer(View.Pointer.LEAVE, e, View.Button.LEFT);
            }
            case MouseEvent.MOUSE_ENTERED, MouseEvent.MOUSE_MOVED, MouseEvent.MOUSE_DRAGGED ->
                pointer(View.Pointer.MOVE, e, View.Button.LEFT);
            case MouseEvent.MOUSE_EXITED -> {
                if (!dragged) pointer(View.Pointer.LEAVE, e, View.Button.LEFT);
            }
            default -> {}
        }
    }

    private void button(View.Pointer kind, MouseEvent e) {
        switch (e.getButton()) {
            case MouseEvent.BUTTON1 -> pointer(kind, e, View.Button.LEFT);
            case MouseEvent.BUTTON2 -> pointer(kind, e, View.Button.MIDDLE);
            case MouseEvent.BUTTON3 -> pointer(kind, e, View.Button.RIGHT);
            default -> {}
        }
    }

    private void pointer(View.Pointer kind, MouseEvent e, View.Button button) {
        page.pointer(kind, e.getX(), e.getY(), button, modifiers(e));
    }

    private void wheel(MouseWheelEvent e) {
        double turned = e.getPreciseWheelRotation() * (MAC ? MAC_POINTS : 1);
        View.Wheel unit = MAC ? View.Wheel.PIXELS : View.Wheel.NOTCHES;
        // (AWT says a sideways turn with Shift, whether the user holds that key or not.)
        if (e.isShiftDown()) page.wheel(e.getX(), e.getY(), turned, 0, unit, modifiers(e) & ~View.SHIFT);
        else page.wheel(e.getX(), e.getY(), 0, turned, unit, modifiers(e));
    }

    // ---- Keys and text. ----

    /**
     * After the application's listeners, before Swing's own key bindings. AWT says a key that is pressed, then what it
     * types: they are told together, so that the page's {@code KeyboardEvent.key} is what the user's keyboard types.
     */
    @Override
    protected void processComponentKeyEvent(KeyEvent e) {
        tell(() -> {
            switch (e.getID()) {
                case KeyEvent.KEY_PRESSED -> {
                    type(null);
                    pressed = e;
                    if (pastes(e)) givePaste();
                    if (isShortcut(e)) type(letter(e));
                    else if (e.getKeyChar() == KeyEvent.CHAR_UNDEFINED) type(null);
                }
                case KeyEvent.KEY_TYPED -> typed(e);
                case KeyEvent.KEY_RELEASED -> {
                    type(null);
                    String place = place(e);
                    held.remove(place);
                    page.key(View.Key.UP, place, modifiers(e), null);
                }
                default -> {}
            }
        });
        // A shortcut goes on to the menus of the application, which may have it too.
        if (!isShortcut(e)) e.consume();
    }

    private void typed(KeyEvent e) {
        char c = e.getKeyChar();
        if (Character.isHighSurrogate(c)) {
            highSurrogate = c;
            return;
        }
        String text = Character.isLowSurrogate(c) ? new String(new char[] {highSurrogate, c}) : String.valueOf(c);
        if (pressed != null) type(text);
        else if (!isShortcut(e) && !Character.isISOControl(c)) page.text(text);
    }

    /** The key pressed last goes to the page, with what it types. */
    private void type(String text) {
        if (pressed == null) return;
        KeyEvent e = pressed;
        pressed = null;
        String place = place(e);
        page.key(place == null || held.add(place) ? View.Key.DOWN : View.Key.REPEAT, place, modifiers(e), text);
    }

    /** (Control and Alt together are the AltGr key of Windows, which types.) */
    private static boolean isShortcut(KeyEvent e) {
        return e.isMetaDown() || e.isControlDown() && !e.isAltDown();
    }

    private static String letter(KeyEvent e) {
        int code = e.getKeyCode();
        if (code >= KeyEvent.VK_A && code <= KeyEvent.VK_Z) return String.valueOf((char) (code + ('a' - 'A')));
        char c = e.getKeyChar();
        return c == KeyEvent.CHAR_UNDEFINED || Character.isISOControl(c) ? null : String.valueOf(c);
    }

    private static boolean pastes(KeyEvent e) {
        return e.getKeyCode() == KeyEvent.VK_V && (MAC ? e.isMetaDown() : e.isControlDown())
            || e.getKeyCode() == KeyEvent.VK_INSERT && e.isShiftDown() && !MAC;
    }

    private void givePaste() {
        try {
            if (clipboard().isDataFlavorAvailable(DataFlavor.stringFlavor)) {
                page.clipboard((String) clipboard().getData(DataFlavor.stringFlavor));
            }
        } catch (UnsupportedFlavorException | IOException | IllegalStateException e) {
            // Another application holds the clipboard, or has just changed it: there is nothing to paste.
            page.clipboard("");
        }
    }

    /** A key's name on the web. (AWT names a letter by what it types, not by its place: they differ on some keyboards.) */
    private static String place(KeyEvent e) {
        int code = e.getKeyCode();
        boolean right = e.getKeyLocation() == KeyEvent.KEY_LOCATION_RIGHT;
        boolean pad = e.getKeyLocation() == KeyEvent.KEY_LOCATION_NUMPAD;
        if (code >= KeyEvent.VK_A && code <= KeyEvent.VK_Z) return "Key" + (char) code;
        if (code >= KeyEvent.VK_0 && code <= KeyEvent.VK_9) return "Digit" + (char) code;
        if (code >= KeyEvent.VK_NUMPAD0 && code <= KeyEvent.VK_NUMPAD9) return "Numpad" + (code - KeyEvent.VK_NUMPAD0);
        if (code >= KeyEvent.VK_F1 && code <= KeyEvent.VK_F12) return "F" + (code - KeyEvent.VK_F1 + 1);
        if (code >= KeyEvent.VK_F13 && code <= KeyEvent.VK_F24) return "F" + (code - KeyEvent.VK_F13 + 13);
        return switch (code) {
            case KeyEvent.VK_ENTER -> pad ? "NumpadEnter" : "Enter";
            case KeyEvent.VK_TAB -> "Tab";
            case KeyEvent.VK_SPACE -> "Space";
            case KeyEvent.VK_ESCAPE -> "Escape";
            case KeyEvent.VK_BACK_SPACE -> "Backspace";
            case KeyEvent.VK_DELETE -> "Delete";
            case KeyEvent.VK_INSERT -> "Insert";
            case KeyEvent.VK_LEFT, KeyEvent.VK_KP_LEFT -> "ArrowLeft";
            case KeyEvent.VK_RIGHT, KeyEvent.VK_KP_RIGHT -> "ArrowRight";
            case KeyEvent.VK_UP, KeyEvent.VK_KP_UP -> "ArrowUp";
            case KeyEvent.VK_DOWN, KeyEvent.VK_KP_DOWN -> "ArrowDown";
            case KeyEvent.VK_HOME -> "Home";
            case KeyEvent.VK_END -> "End";
            case KeyEvent.VK_PAGE_UP -> "PageUp";
            case KeyEvent.VK_PAGE_DOWN -> "PageDown";
            case KeyEvent.VK_SHIFT -> right ? "ShiftRight" : "ShiftLeft";
            case KeyEvent.VK_CONTROL -> right ? "ControlRight" : "ControlLeft";
            case KeyEvent.VK_ALT -> right ? "AltRight" : "AltLeft";
            case KeyEvent.VK_ALT_GRAPH -> "AltRight";
            case KeyEvent.VK_META, KeyEvent.VK_WINDOWS -> right ? "MetaRight" : "MetaLeft";
            case KeyEvent.VK_CONTEXT_MENU -> "ContextMenu";
            case KeyEvent.VK_CAPS_LOCK -> "CapsLock";
            case KeyEvent.VK_NUM_LOCK, KeyEvent.VK_CLEAR -> "NumLock";
            case KeyEvent.VK_SCROLL_LOCK -> "ScrollLock";
            case KeyEvent.VK_PRINTSCREEN -> "PrintScreen";
            case KeyEvent.VK_PAUSE -> "Pause";
            case KeyEvent.VK_MINUS -> "Minus";
            case KeyEvent.VK_EQUALS -> pad ? "NumpadEqual" : "Equal";
            case KeyEvent.VK_OPEN_BRACKET -> "BracketLeft";
            case KeyEvent.VK_CLOSE_BRACKET -> "BracketRight";
            case KeyEvent.VK_BACK_SLASH -> "Backslash";
            case KeyEvent.VK_SEMICOLON -> "Semicolon";
            case KeyEvent.VK_QUOTE -> "Quote";
            case KeyEvent.VK_BACK_QUOTE -> "Backquote";
            case KeyEvent.VK_COMMA -> "Comma";
            case KeyEvent.VK_PERIOD -> "Period";
            case KeyEvent.VK_SLASH -> "Slash";
            case KeyEvent.VK_ADD -> "NumpadAdd";
            case KeyEvent.VK_SUBTRACT -> "NumpadSubtract";
            case KeyEvent.VK_MULTIPLY -> "NumpadMultiply";
            case KeyEvent.VK_DIVIDE -> "NumpadDivide";
            case KeyEvent.VK_DECIMAL -> "NumpadDecimal";
            default -> null;
        };
    }

    // ---- Input methods. ----

    private void compose(InputMethodEvent e) {
        if (e.getID() != InputMethodEvent.INPUT_METHOD_TEXT_CHANGED) return;
        type(null);
        StringBuilder text = new StringBuilder();
        AttributedCharacterIterator characters = e.getText();
        if (characters != null) {
            for (char c = characters.first(); c != CharacterIterator.DONE; c = characters.next()) text.append(c);
        }
        int committed = Math.min(e.getCommittedCharacterCount(), text.length());
        String composed = text.substring(committed);
        if (committed > 0) page.text(text.substring(0, committed));
        if (committed == 0 || !composed.isEmpty()) {
            int at = e.getCaret() == null ? composed.length() : Math.clamp(e.getCaret().getInsertionIndex(), 0, composed.length());
            page.compose(composed, at, at);
        }
        e.consume();
    }

    /** Where the input method shows its window: under the caret the page tells. */
    @Override
    public InputMethodRequests getInputMethodRequests() {
        return new InputMethodRequests() {
            @Override
            public Rectangle getTextLocation(TextHitInfo offset) {
                Point panel = getLocationOnScreen();
                return new Rectangle(panel.x + caret.x, panel.y + caret.y, caret.width, caret.height);
            }

            @Override
            public TextHitInfo getLocationOffset(int x, int y) {
                return null;
            }

            @Override
            public int getInsertPositionOffset() {
                return 0;
            }

            @Override
            public AttributedCharacterIterator getCommittedText(int begin, int end, Attribute[] attributes) {
                return new AttributedString("").getIterator();
            }

            @Override
            public int getCommittedTextLength() {
                return 0;
            }

            @Override
            public AttributedCharacterIterator cancelLatestCommittedText(Attribute[] attributes) {
                return null;
            }

            @Override
            public AttributedCharacterIterator getSelectedText(Attribute[] attributes) {
                return null;
            }
        };
    }
}
