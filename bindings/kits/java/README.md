# LilyFrame for Java

An HTML and CSS page as a Swing component, or as pixels in memory. For a Mac with Apple silicon, macOS 13 or later, Java 22 or
later; no JNI, no other jar.
Tried on 31 December 2026 on an M1 Pro with macOS 27, with Java 25 (Temurin). Not tried: an older macOS, Java 22 to 24, Kotlin, Maven or Gradle.

In this folder:

    java --enable-native-access=ALL-UNNAMED -cp lib/lilyframe.jar Counter.java

`Counter.java` opens `counter.html` in a window and answers its button. The two libraries stay beside `lilyframe.jar`, wherever you
put it.

The guide: https://github.com/Alexandre01Dev/LilyFrame/tree/main/bindings/java. Licences: `LICENSE` (LilyFrame) and
`THIRD-PARTY-NOTICES.txt` (what the libraries hold of others).

**A page in Froglet**, instead of HTML: `frog embed hud.fletx --for java` puts this kit in place, and the page ready in its folder `page`: a
native library, which needs clang (`xcode-select --install`) on the machine that makes it and nothing on the one that runs it. Open
`new LilyFramePanel(Path.of("page/hud.html"), …)`. Its `extern "app" fun` are what your program defines.

**See it as you edit.** While you write the page, open its source instead: `Path.of("hud.fletx")` with `new View.Options().watch()`.
Each save is there in the running program, its values kept. `frog` is on the PATH, or named by `$LILYFRAME_FROG`. A save takes the seconds
clang needs, or half a second with a frog that comes with `libfletvm_dom`.

**Where to take the kit.** `frog embed --for java` brings these same files and checks them. Downloaded with a browser, macOS may refuse
the libraries: they are not signed with an Apple certificate yet. Compare the archive's SHA-256 with the one its page gives
(`shasum -a 256 <the .zip>`), then `xattr -dr com.apple.quarantine .` in this folder takes off the browser's mark.
`LILYFRAME_LOG=1` says which libraries a program took.
