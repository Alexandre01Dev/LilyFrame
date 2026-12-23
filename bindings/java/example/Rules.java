import java.nio.file.Path;
import java.util.Random;
import java.util.StringJoiner;
import lilyframe.Script;

/**
 * The rules of a fight, written in Froglet (bindings/examples/rules.flet) and called by a program without a window.
 * {@code bash bindings/java/run.sh Rules}
 */
public final class Rules {
    record Hit(int damage, boolean critical) {}

    static String fight(Path file) {
        Random random = new Random(7);
        StringBuilder told = new StringBuilder();
        try (Script rules = Script.open(file)) {
            rules.define("random", (Integer most) -> random.nextInt(most));
            for (int level = 1; level <= 3; level++) {
                StringJoiner strikes = new StringJoiner(", ", "level " + rules.get("level", Integer.class) + " strikes: ", "\n");
                for (int i = 0; i < 8; i++) {
                    Hit hit = rules.call("strike", Hit.class, 10, 3);
                    strikes.add(hit.damage() + (hit.critical() ? "!" : ""));
                }
                told.append(strikes);
                rules.call("levelUp", Void.class);
            }
        }
        return told.toString();
    }

    public static void main(String[] arguments) {
        System.out.print(fight(Show.bindings().resolve("examples/rules.flet")));
    }
}
