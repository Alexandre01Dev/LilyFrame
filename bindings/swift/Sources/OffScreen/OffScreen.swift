import LilyFrameEmbed
import SwiftUI

/// An interface in a window that is never shown: how the examples run without a person.
@MainActor
public final class OffScreen {
    private let window = NSWindow(contentRect: .zero, styleMask: .borderless, backing: .buffered, defer: true)
    private var page: LilyFrameView?

    /// Shows an interface and waits for its page.
    public func show(_ interface: some View, width: CGFloat, height: CGFloat) throws {
        let host = NSHostingView(rootView: interface.frame(width: width, height: height))
        window.isReleasedWhenClosed = false
        window.contentView = host
        window.setContentSize(NSSize(width: width, height: height))
        host.layoutSubtreeIfNeeded()
        page = OffScreen.page(in: host)
        guard let page else { throw Failure(description: "there is no page here") }
        try page.page.wait(until: .idle, timeout: 60)
        try wait(for: "the page's picture") { page.layer?.contents != nil }
    }

    /// A click at a point of the page.
    public func click(_ x: CGFloat, _ y: CGFloat) throws {
        for what in [LilyFrame.Pointer.moved, .down(.left), .up(.left)] { try page?.page.pointer(what, at: CGPoint(x: x, y: y)) }
    }

    /// Runs the main loop until `isDone`.
    public func wait(for what: String, _ isDone: () -> Bool) throws {
        let end = Date() + 20
        while !isDone() {
            guard Date() < end else { throw Failure(description: "waited in vain for \(what)") }
            RunLoop.main.run(until: Date() + 0.005)
        }
    }

    /// Writes the interface in a PNG file, two pixels a point.
    func save(_ file: String) throws {
        // (What the last change did to the page is shown first.)
        RunLoop.main.run(until: Date() + 0.2)
        try page?.page.wait(until: .idle, timeout: 20)
        RunLoop.main.run(until: Date() + 0.2)
        guard let host = window.contentView, let bitmap = NSBitmapImageRep(
            bitmapDataPlanes: nil, pixelsWide: Int(host.bounds.width) * 2, pixelsHigh: Int(host.bounds.height) * 2,
            bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0,
            bitsPerPixel: 0)?.retagging(with: .sRGB) else { return }
        bitmap.size = host.bounds.size
        host.cacheDisplay(in: host.bounds, to: bitmap)
        try bitmap.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: file))
    }

    private static func page(in view: NSView) -> LilyFrameView? {
        view as? LilyFrameView ?? view.subviews.lazy.compactMap(page).first
    }
}

struct Failure: Error, CustomStringConvertible { let description: String }

/// Runs an example in its window; or, with `--check` on the command line, plays it without one, writes its picture in the file
/// named after it, and ends the program: 0, all went well.
@MainActor
public func run<Example: App>(_ example: Example.Type, check play: (OffScreen) throws -> Void) {
    guard let at = CommandLine.arguments.firstIndex(of: "--check") else {
        // (Run from a terminal, a program is no application until it says so.)
        NSApplication.shared.setActivationPolicy(.regular)
        return example.main()
    }
    // (No icon in the Dock, no menu, and never the keyboard.)
    NSApplication.shared.setActivationPolicy(.prohibited)
    do {
        let shown = OffScreen()
        try play(shown)
        if let file = CommandLine.arguments.dropFirst(at + 1).first { try shown.save(file) }
        print("all is well")
        exit(0)
    } catch {
        print("\(error)")
        exit(1)
    }
}
