package lilyframe;

import java.nio.file.Path;

/**
 * A Froglet script without a page ({@code .flet}): rules, tools, mods. What a {@link Page} has, but no picture.
 *
 * <pre>{@code
 * Script rules = Script.open(Path.of("mods/rules.flet"));
 * rules.define("random", (Integer most) -> random.nextInt(most));
 * Hit hit = rules.call("strike", Hit.class, 10, 3);
 * }</pre>
 */
public final class Script extends Page {
    public Script(Options options) {
        super(options);
    }

    public static Script open(Path path) {
        return open(path, new Options());
    }

    public static Script open(Path path, Options options) {
        return opened(new Script(options), script -> script.show(path));
    }

    public static Script open(Options options, Source... sources) {
        return opened(new Script(options), script -> script.show(sources));
    }
}
