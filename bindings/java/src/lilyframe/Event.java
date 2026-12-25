package lilyframe;

/**
 * What a page says.
 *
 * @param text what each kind says; a message's and a diagnostic's is JSON, a value's {@code health=83}. CALL: a
 *     function the program has not defined, {@code use=["Sword"]}, which is an error in the page. ADDRESS: where the page of the web
 *     in the picture is, to be shown to the user; "": a page of the program's own took its place
 * @param value FRAME: 1 while the page moves on its own. LOADED: 1 when the page is there again, its files saved. CARET: 1 while
 *     a field is typed in. CONSOLE: 0 log, 1 warning, 2 error. DIAGNOSTIC: 1 warning, 2 error. ADDRESS: 1 when {@link View#go} can
 *     go back, plus 2 when it can go forward
 * @param x CARET: where it is, in the page's points; {@code y}, {@code width} and {@code height} likewise
 */
public record Event(Kind kind, String text, int value, float x, float y, float width, float height) {
    /** In the order of {@code lilyframe_embed.h}, which numbers them from 1. */
    public enum Kind {
        FRAME, LOADED, LOAD_FAILED, TITLE, CURSOR, MESSAGE, NAVIGATE, OPEN, CLIPBOARD, CARET, CONSOLE, DEAD, VALUE, CALL, RETURN,
        DIAGNOSTIC, ADDRESS
    }
}
