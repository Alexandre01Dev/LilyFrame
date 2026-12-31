# LilyFrame for Swift

An HTML and CSS page as a view of SwiftUI or AppKit. For a Mac with Apple silicon, macOS 13 or later. In this folder:

    swift run Counter

`Sources/Counter/Counter.swift` opens `counter.html` in a window and answers its button. In your own package, add
`.package(path: "…/this folder")` and the product `LilyFrameEmbed`; in Xcode, File, Add Package Dependencies, Add Local.

The guide: https://github.com/Alexandre01Dev/LilyFrame/tree/main/bindings/swift. Licences: `LICENSE` (LilyFrame) and
`THIRD-PARTY-NOTICES.txt` (what the libraries hold of others).

Downloaded with a browser, macOS may refuse the libraries: they are not signed with an Apple certificate yet. In this folder, before the
line above: `xattr -dr com.apple.quarantine .` takes off the mark the browser put on them. `LILYFRAME_LOG=1` says which libraries are used.
