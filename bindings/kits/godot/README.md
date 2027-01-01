# LilyFrame for Godot

An HTML and CSS page as a node of a scene. For a Mac with Apple silicon, macOS 13 or later, Godot 4.8 in its .NET edition, .NET 10.
Tried on 31 December 2026 on an M1 Pro with macOS 27, in Godot 4.8 (.NET) without a window: the game heard the button. Not tried: the picture
on a screen, an exported game, an older macOS or Godot.

In this folder:

    dotnet build && godot --path .

(`godot` is the program inside Godot's application; opening the folder in the editor and pressing Play does the same.)
`counter.tscn` shows `counter.html` and `counter.gd` answers its button. In your own game: copy `addons/lilyframe`, turn it on in
Project Settings, Plugins, and import `addons/lilyframe/LilyFrame.props` in the game's `.csproj`, as `Counter.csproj` does.

The guide: https://github.com/Alexandre01Dev/LilyFrame/tree/main/bindings/godot. Licences: `LICENSE` (LilyFrame) and
`THIRD-PARTY-NOTICES.txt` (what the libraries hold of others).

**A page in Froglet**, instead of HTML: `frog embed hud.fletx --for godot` puts this kit in place, and the page ready in its folder `page`: a
native library, which needs clang (`xcode-select --install`) on the machine that makes it and nothing on the one that runs it. Open
`File = "res://page/hud.html"`. Its `extern "app" fun` are what your program defines.

**See it as you edit.** While you write the page, open its source instead: `File = "res://hud.fletx"`, run from the editor,.
Each save is there in the running program, its values kept. `frog` is on the PATH, or named by `$LILYFRAME_FROG`. A save takes the seconds
clang needs, or half a second with a frog that comes with `libfletvm_dom`.

**Where to take the kit.** `frog embed --for godot` brings these same files and checks them. Downloaded with a browser, macOS may refuse
the libraries: they are not signed with an Apple certificate yet. Compare the archive's SHA-256 with the one its page gives
(`shasum -a 256 <the .zip>`), then `xattr -dr com.apple.quarantine .` in this folder takes off the browser's mark.
`LILYFRAME_LOG=1` says which libraries a program took.
