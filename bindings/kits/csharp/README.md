# LilyFrame for C#

An HTML and CSS page inside your program, as pixels in memory or in a texture of your engine. For a Mac with Apple silicon, macOS 13
or later, .NET 10.
Tried on 31 December 2026 on an M1 Pro with macOS 27, with .NET 10. Not tried: an older macOS, netstandard2.0, a program in one file, native AOT.

In this folder:

    dotnet run

`Counter.cs` opens `counter.html`, answers its button and keeps its picture in `counter.png`. The package is
`packages/LilyFrame.Embed.0.0.1.nupkg`: nothing is taken from the network. For a window, see the kit of Avalonia.

The guide: https://github.com/Alexandre01Dev/LilyFrame/tree/main/bindings/csharp. Licences: `LICENSE` (LilyFrame) and
`THIRD-PARTY-NOTICES.txt` (what the libraries hold of others).

Downloaded with a browser, macOS may refuse the libraries: they are not signed with an Apple certificate yet. In this folder, before the
line above: `xattr -dr com.apple.quarantine .` takes off the mark the browser put on them. `LILYFRAME_LOG=1` says which libraries are used.
