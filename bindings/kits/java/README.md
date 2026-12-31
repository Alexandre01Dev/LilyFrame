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

Downloaded with a browser, macOS may refuse the libraries: they are not signed with an Apple certificate yet. In this folder, before the
line above: `xattr -dr com.apple.quarantine .` takes off the mark the browser put on them. `LILYFRAME_LOG=1` says which libraries are used.
