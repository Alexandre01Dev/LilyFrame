import SwiftUI

/// A page in a SwiftUI interface.
///
///     LilyFramePage(file: hud) { page in
///         try page.set("health", player.health)
///     } bind: { page in
///         try page.define("use") { (item: String) in await player.use(item) }
///     }
public struct LilyFramePage: NSViewRepresentable {
    public typealias Work = (LilyFrame) throws -> Void

    fileprivate enum Source: Equatable {
        case file(URL)
        case site(folder: URL, page: String)
    }

    private let source: Source
    private let transparent: Bool
    private let watch: Bool
    private let grants: LilyFrame.Grants
    private let update: Work
    private let bind: Work
    private let onEvent: (LilyFrameView, LilyFrame.Event) -> Void

    /// A page of the application's own (`LilyFrame.open`), opened again when `file` changes. `update` gives it its values,
    /// each time SwiftUI makes this view again: when what the interface around it reads has changed. `bind`, once, gives it
    /// functions and listeners. A mistake in either goes to the standard error. `watch`: the page is loaded again when its
    /// files are saved. `onEvent`: what the page says, on the main thread, with the view to answer by.
    public init(
        file: URL, transparent: Bool = false, watch: Bool = false, grants: LilyFrame.Grants = [],
        update: @escaping Work = { _ in }, bind: @escaping Work = { _ in },
        onEvent: @escaping (LilyFrameView, LilyFrame.Event) -> Void = { _, _ in }
    ) {
        source = .file(file)
        (self.transparent, self.watch, self.grants) = (transparent, watch, grants)
        (self.update, self.bind, self.onEvent) = (update, bind, onEvent)
    }

    /// A page of a site that is not the application's own: `folder` and its `page`, loaded again when they change.
    public init(
        folder: URL, page: String = "index.html", transparent: Bool = false, grants: LilyFrame.Grants = [],
        onEvent: @escaping (LilyFrameView, LilyFrame.Event) -> Void = { _, _ in }
    ) {
        source = .site(folder: folder, page: page)
        (self.transparent, watch, self.grants) = (transparent, false, grants)
        (update, bind, self.onEvent) = ({ _ in }, { _ in }, onEvent)
    }

    public final class Coordinator {
        fileprivate var shown: Source?
    }

    public func makeCoordinator() -> Coordinator { Coordinator() }

    /// The page's view; the reason in its place when there is no library.
    public func makeNSView(context: Context) -> NSView {
        do {
            let view = try LilyFrameView.make(transparent: transparent, watch: watch, grants: grants)
            attempt { try bind(view.page) }
            return view
        } catch {
            return NSTextField(wrappingLabelWithString: "\(error)")
        }
    }

    public func updateNSView(_ view: NSView, context: Context) {
        guard let view = view as? LilyFrameView else { return }
        view.onEvent = { [weak view, onEvent] event in if let view { onEvent(view, event) } }
        attempt {
            if context.coordinator.shown != source {
                context.coordinator.shown = source
                switch source {
                case .file(let file): try view.page.open(file)
                case .site(let folder, let page): try view.page.load(folder: folder, page: page)
                }
            }
            try update(view.page)
        }
    }

    public static func dismantleNSView(_ view: NSView, coordinator: Coordinator) {
        try? (view as? LilyFrameView)?.page.close()
    }

    /// (SwiftUI has nowhere to throw to.)
    private func attempt(_ work: () throws -> Void) {
        do { try work() } catch { warn("\(error)") }
    }
}
