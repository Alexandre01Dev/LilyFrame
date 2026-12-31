# LilyFrame for Avalonia

An HTML and CSS page as a control of Avalonia. For a Mac with Apple silicon, macOS 13 or later, .NET 10. In this folder:

    dotnet run

`Counter.cs` opens `counter.html` in a window and answers its button. LilyFrame's packages are in `packages`; Avalonia's own come from
nuget.org the first time. In XAML it is `<lf:LilyFrameView Source="counter.html" />`, with `xmlns:lf="using:LilyFrame.Embed"`.

The guide: https://github.com/Alexandre01Dev/LilyFrame/tree/main/bindings/avalonia. Licences: `LICENSE` (LilyFrame) and
`THIRD-PARTY-NOTICES.txt` (what the libraries hold of others).

Downloaded with a browser, macOS may refuse the libraries: they are not signed with an Apple certificate yet. In this folder, before the
line above: `xattr -dr com.apple.quarantine .` takes off the mark the browser put on them. `LILYFRAME_LOG=1` says which libraries are used.
