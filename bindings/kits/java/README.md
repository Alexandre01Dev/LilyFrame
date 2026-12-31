# LilyFrame for Java

An HTML and CSS page as a Swing component, or as pixels in memory. For a Mac with Apple silicon, macOS 13 or later, Java 22 or
later; no JNI, no other jar. In this folder:

    java --enable-native-access=ALL-UNNAMED -cp lib/lilyframe.jar Counter.java

`Counter.java` opens `counter.html` in a window and answers its button. The two libraries stay beside `lilyframe.jar`, wherever you
put it.

The guide: https://github.com/Alexandre01Dev/LilyFrame/tree/main/bindings/java. Licences: `LICENSE` (LilyFrame) and
`THIRD-PARTY-NOTICES.txt` (what the libraries hold of others).
