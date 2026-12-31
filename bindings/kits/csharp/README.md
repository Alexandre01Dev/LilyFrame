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

**A page in Froglet**, instead of HTML: `frog embed hud.fletx --for csharp` puts this kit in place, and the page ready in its folder `page`: a
native library, which needs clang (`xcode-select --install`) on the machine that makes it and nothing on the one that runs it. Open
`Page.Open("page/hud.html", …)`. Its `extern "app" fun` are what your program defines.

**Where to take the kit.** `frog embed --for csharp` brings these same files and checks them. Downloaded with a browser, macOS may refuse
the libraries: they are not signed with an Apple certificate yet. Compare the archive's SHA-256 with the one its page gives
(`shasum -a 256 <the .zip>`), then `xattr -dr com.apple.quarantine .` in this folder takes off the browser's mark.
`LILYFRAME_LOG=1` says which libraries a program took.
