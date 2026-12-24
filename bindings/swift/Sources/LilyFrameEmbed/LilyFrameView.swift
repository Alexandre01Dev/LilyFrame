import AppKit

/// A page in a window. The page runs on a thread of the library's, its pictures are the layer's contents without a copy, and
/// the mouse, the trackpad, the keyboard, input methods, the cursor, the clipboard, the size, the screen's scale and the
/// light or dark appearance are seen to here.
public final class LilyFrameView: NSView {
    /// The page: open it, give it values and functions. It calls those on a thread of the library's own.
    public let page: LilyFrame
    /// What the page says, on the main thread, once this view has done its own part. `.open` is left to the application.
    public var onEvent: ((LilyFrame.Event) -> Void)?
    /// The address of the page of the web in the picture, to be shown to the user; empty for a page of the application's own.
    /// It can be observed: `view.observe(\.address)`, `view.publisher(for: \.address)`.
    @objc public private(set) dynamic var address = ""
    /// Whether there is a page to go back to, by `page.go(.back)`: observed as `address` is, and changed with it.
    @objc public private(set) dynamic var canGoBack = false
    @objc public private(set) dynamic var canGoForward = false
    /// Where the user's copies go and pastes come from.
    public var pasteboard = NSPasteboard.general
    /// The picture's pixels per point; nil: the screen's.
    public var pictureScale: CGFloat? { didSet { tellSize() } }

    /// The caret of the field being typed in.
    var caret: CGRect?
    /// The text an input method is composing.
    var marked = ""
    /// What the input method makes of the key being pressed.
    var keystroke: Keystroke?

    private var shown: LilyFrame.Surface?
    private var cursor = NSCursor.arrow
    /// The button held is the left one with Control: a Mac's right click.
    private var controlClick = false
    private var hasKeyboard = false
    /// The rest of the events is taken by a call of its own, soon.
    private var rests = false
    private let transparent: Bool

    private final class Owner { weak var view: LilyFrameView? }

    /// A view and its page. (Not an initializer: AppKit does not survive a view whose initializer throws before its own.)
    public static func make(
        frame: NSRect = .zero, transparent: Bool = false, scripts: Bool = true, watch: Bool = false,
        grants: LilyFrame.Grants = []
    ) throws -> LilyFrameView {
        let owner = Owner()
        var options = LilyFrame.Options()
        (options.threaded, options.watch) = (true, watch)
        (options.transparent, options.scripts, options.grants) = (transparent, scripts, grants)
        options.wake = { DispatchQueue.main.async { owner.view?.takeEvents() } }
        let view = LilyFrameView(frame, try LilyFrame(options), transparent)
        owner.view = view
        return view
    }

    private init(_ frame: NSRect, _ page: LilyFrame, _ transparent: Bool) {
        (self.page, self.transparent) = (page, transparent)
        super.init(frame: frame)
        wantsLayer = true
        layerContentsRedrawPolicy = .never
        // (While the size changes, the last picture stays in place at its own size.)
        layerContentsPlacement = .topLeft
        // (A new page has the keyboard until it is told otherwise.)
        tellFocus()
        viewDidChangeEffectiveAppearance()
        tellSize()
    }

    /// Not made from a nib, which has no error to give when there is no library.
    public required init?(coder: NSCoder) { nil }

    public override var isFlipped: Bool { true }
    public override var isOpaque: Bool { !transparent }
    public override var acceptsFirstResponder: Bool { true }

    // MARK: What the page says

    private func takeEvents() {
        if rests { return }
        // (A page may talk without end: the rest waits behind the user's own events.)
        for _ in 0..<1000 {
            guard let event = try? page.nextEvent() else { return }
            if canGoBack != page.canGoBack { canGoBack = page.canGoBack }
            if canGoForward != page.canGoForward { canGoForward = page.canGoForward }
            if address != page.address { address = page.address }
            switch event {
            case .frame: showPicture()
            case .cursor(let name):
                cursor = .css(name)
                window?.invalidateCursorRects(for: self)
            case .caret(let place): moveCaret(to: place)
            case .clipboard(let text):
                pasteboard.clearContents()
                pasteboard.setString(text, forType: .string)
            default: break
            }
            onEvent?(event)
        }
        rests = true
        DispatchQueue.main.async { [weak self] in
            self?.rests = false
            self?.takeEvents()
        }
    }

    public override func makeBackingLayer() -> CALayer { CALayer() }

    private func showPicture() {
        guard let picture = try? page.picture(newerThan: shown?.frame.number ?? 0) else { return }
        let before = shown
        shown = picture
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        // The window server reads the picture before until this one is on the screen: only then may it be drawn over. What
        // was drawn in the meantime is shown next.
        CATransaction.setCompletionBlock { [weak self] in
            withExtendedLifetime(before) {}
            self?.showPicture()
        }
        layer?.contents = picture.surface
        layer?.contentsScale = picture.frame.scale
        CATransaction.commit()
    }

    // MARK: The view's own state

    public override func setFrameSize(_ size: NSSize) {
        super.setFrameSize(size)
        tellSize()
    }

    public override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        tellSize()
    }

    private func tellSize() {
        guard bounds.width >= 1, bounds.height >= 1 else { return }
        let scale = pictureScale ?? window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2
        try? page.resize(width: Int(bounds.width.rounded()), height: Int(bounds.height.rounded()), scale: scale)
    }

    public override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        try? page.setDark(effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua)
    }

    public override func viewWillMove(toWindow next: NSWindow?) {
        super.viewWillMove(toWindow: next)
        let center = NotificationCenter.default
        let news: [(Notification.Name, Selector)] = [
            (NSWindow.didBecomeKeyNotification, #selector(tellFocus)),
            (NSWindow.didResignKeyNotification, #selector(tellFocus)),
            (NSWindow.didChangeOcclusionStateNotification, #selector(tellVisibility)),
        ]
        for (name, selector) in news {
            if let window { center.removeObserver(self, name: name, object: window) }
            if let next { center.addObserver(self, selector: selector, name: name, object: next) }
        }
    }

    public override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        tellSize()
        tellFocus()
        // (A window says that it is hidden once it has been shown; until then the page draws for it.)
        try? page.setVisible(window != nil && !isHiddenOrHasHiddenAncestor)
    }

    public override func viewDidHide() { tellVisibility() }
    public override func viewDidUnhide() { tellVisibility() }

    @objc private func tellVisibility() {
        try? page.setVisible(!isHiddenOrHasHiddenAncestor && window?.occlusionState.contains(.visible) == true)
    }

    public override func becomeFirstResponder() -> Bool {
        hasKeyboard = true
        tellFocus()
        return true
    }

    public override func resignFirstResponder() -> Bool {
        endComposition()
        hasKeyboard = false
        tellFocus()
        return true
    }

    @objc private func tellFocus() {
        try? page.setFocused(hasKeyboard && window?.isKeyWindow == true)
    }

    // MARK: The pointer

    public override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        let options: NSTrackingArea.Options = [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect]
        addTrackingArea(NSTrackingArea(rect: .zero, options: options, owner: self))
    }

    public override func resetCursorRects() { addCursorRect(visibleRect, cursor: cursor) }

    private func pointer(_ what: LilyFrame.Pointer, _ event: NSEvent) {
        try? page.pointer(what, at: convert(event.locationInWindow, from: nil), modifiers: .init(event.modifierFlags))
    }

    public override func mouseMoved(with event: NSEvent) { pointer(.moved, event) }
    public override func mouseDragged(with event: NSEvent) { pointer(.moved, event) }
    public override func rightMouseDragged(with event: NSEvent) { pointer(.moved, event) }
    public override func otherMouseDragged(with event: NSEvent) { pointer(.moved, event) }
    public override func mouseEntered(with event: NSEvent) { pointer(.moved, event) }
    public override func mouseExited(with event: NSEvent) { try? page.pointer(.left) }

    public override func mouseDown(with event: NSEvent) {
        endComposition()
        controlClick = event.modifierFlags.contains(.control)
        pointer(.down(controlClick ? .right : .left), event)
    }

    public override func mouseUp(with event: NSEvent) { pointer(.up(controlClick ? .right : .left), event) }
    public override func rightMouseDown(with event: NSEvent) { pointer(.down(.right), event) }
    public override func rightMouseUp(with event: NSEvent) { pointer(.up(.right), event) }
    public override func otherMouseDown(with event: NSEvent) { if event.buttonNumber == 2 { pointer(.down(.middle), event) } }
    public override func otherMouseUp(with event: NSEvent) { if event.buttonNumber == 2 { pointer(.up(.middle), event) } }

    public override func scrollWheel(with event: NSEvent) {
        // (AppKit counts the way the content goes, the page the way the user reads.)
        let delta = CGVector(dx: -event.scrollingDeltaX, dy: -event.scrollingDeltaY)
        let point = convert(event.locationInWindow, from: nil)
        try? page.wheel(by: delta, inNotches: !event.hasPreciseScrollingDeltas, at: point, modifiers: .init(event.modifierFlags))
    }
}

extension LilyFrame.Modifiers {
    init(_ flags: NSEvent.ModifierFlags) {
        self = []
        if flags.contains(.shift) { insert(.shift) }
        if flags.contains(.control) { insert(.control) }
        if flags.contains(.option) { insert(.option) }
        if flags.contains(.command) { insert(.command) }
    }
}

private extension NSCursor {
    /// The cursor CSS names; the arrow for those macOS has no public cursor for ("wait", "help", "move").
    static func css(_ name: String) -> NSCursor {
        switch name {
        case "pointer": return .pointingHand
        case "text": return .iBeam
        case "vertical-text": return .iBeamCursorForVerticalLayout
        case "crosshair", "cell": return .crosshair
        case "grab", "all-scroll": return .openHand
        case "grabbing": return .closedHand
        case "not-allowed", "no-drop": return .operationNotAllowed
        case "copy": return .dragCopy
        case "alias": return .dragLink
        case "context-menu": return .contextualMenu
        case "col-resize", "ew-resize", "e-resize", "w-resize": return .resizeLeftRight
        case "row-resize", "ns-resize", "n-resize", "s-resize": return .resizeUpDown
        case "none": return NSCursor(image: NSImage(size: NSSize(width: 1, height: 1)), hotSpot: .zero)
        default: break
        }
        guard #available(macOS 15, *) else { return .arrow }
        switch name {
        case "nwse-resize", "nw-resize": return .frameResize(position: .topLeft, directions: .all)
        case "se-resize": return .frameResize(position: .bottomRight, directions: .all)
        case "nesw-resize", "ne-resize": return .frameResize(position: .topRight, directions: .all)
        case "sw-resize": return .frameResize(position: .bottomLeft, directions: .all)
        case "zoom-in": return .zoomIn
        case "zoom-out": return .zoomOut
        default: return .arrow
        }
    }
}
