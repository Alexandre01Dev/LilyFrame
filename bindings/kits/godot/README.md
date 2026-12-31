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

Downloaded with a browser, macOS may refuse the libraries: they are not signed with an Apple certificate yet. In this folder, before the
line above: `xattr -dr com.apple.quarantine .` takes off the mark the browser put on them. `LILYFRAME_LOG=1` says which libraries are used.
