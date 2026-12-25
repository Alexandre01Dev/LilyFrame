// The check: `swift run Check` answers 0 or 1. The page of bindings/page is used through `LilyFrame` alone, then through
// `LilyFrameView` in a window that is never shown, by the events AppKit would give it, then through SwiftUI; Bound.swift has
// the pages bound to a program, and Web.swift a page of the web. A page's texts are never compared as pixels: only messages, sizes
// and flat colours are.
import AppKit
import LilyFrameEmbed
import SwiftUI

var checks = 0, failures = 0

func check(_ isRight: Bool, _ what: String, line: Int = #line) {
    checks += 1
    if isRight { return }
    failures += 1
    print("  line \(line): \(what)")
}

func same<T: Equatable>(_ got: T, _ wanted: T, line: Int = #line) {
    check(got == wanted, "\(got) is not \(wanted)", line: line)
}

func fails(_ wanted: LilyFrameError.Status, line: Int = #line, _ call: () throws -> Void) {
    do {
        try call()
        check(false, "no error, where status \(wanted.rawValue) was due", line: line)
    } catch let error as LilyFrameError {
        check(error.status == wanted && !error.message.isEmpty, "\(error), not status \(wanted.rawValue)", line: line)
    } catch {
        check(false, "\(error)", line: line)
    }
}

/// Runs the main loop until `isDone`.
func wait(for what: String, line: Int = #line, _ isDone: () -> Bool) {
    let end = Date() + 20
    while !isDone(), Date() < end { RunLoop.main.run(until: Date() + 0.005) }
    check(isDone(), "waited in vain for \(what)", line: line)
}

let site = URL(fileURLWithPath: #filePath).appendingPathComponent("../../../../page").standardizedFileURL
let button = [0x2f, 0x6f, 0xde, 0xff]
/// In the page's button, left of its text.
let inButton = CGPoint(x: 58, y: 130)

// MARK: - The page alone

/// Red, green, blue and alpha at a point of the page.
func color(_ picture: LilyFrame.Picture, _ point: CGPoint) -> [Int] {
    let frame = picture.frame
    let at = Int(point.y * frame.scale) * frame.stride + Int(point.x * frame.scale) * 4
    return [2, 1, 0, 3].map { Int(picture.pixels[at + $0]) }
}

func messages(_ page: LilyFrame) throws -> [String] {
    try page.wait(until: .idle, timeout: 20)
    var said: [String] = []
    while let event = try page.nextEvent() {
        if case .message(let json) = event { said.append(json) }
    }
    return said
}

func alone(threaded: Bool) throws {
    var options = LilyFrame.Options()
    (options.width, options.height, options.threaded) = (480, 400, threaded)
    let page = try LilyFrame(options)
    try page.load(folder: site)
    try page.post(["host": "a Swift test"])
    same(try messages(page), [#"{"kind":"ready"}"#])

    var picture = LilyFrame.Picture()
    check(try page.refresh(&picture), "a first picture")
    check(try !page.refresh(&picture), "the same picture twice")
    same([picture.frame.width, picture.frame.height, picture.frame.dirty.count], [480, 400, 1])
    same(color(picture, inButton), button)
    let first = picture.frame.number

    let place = CGPoint(x: 100, y: 130)
    try page.pointer(.moved, at: place)
    try page.pointer(.down(.left), at: place)
    try page.pointer(.up(.left), at: place)
    same(try messages(page), [#"{"kind":"count","count":1}"#])
    check(try page.refresh(&picture) && picture.frame.number > first, "a newer picture")

    try page.pointer(.left)
    try page.resize(width: 500, height: 420, scale: 2)
    _ = try messages(page)
    let held = try page.picture()
    try page.refresh(&picture)
    same([picture.frame.width, picture.frame.height], [1000, 840])
    same([held.map { IOSurfaceGetWidth($0.surface) }, held.map { IOSurfaceGetHeight($0.surface) }], [1000, 840])
    same(color(picture, inButton), button)
    same(try page.opacity(at: inButton), 1)
    if !threaded { try page.update() }

    try page.load(folder: URL(fileURLWithPath: "/no/such/folder"))
    fails(.loadFailed) { try page.wait(until: .loaded, timeout: 20) }
    fails(.invalidArgument) { try page.post(json: "{") }
    fails(.invalidArgument) { try page.resize(width: 0, height: 10, scale: 1) }
    fails(threaded ? .unsupported : .wrongThread) {
        var answer: Result<Void, Error> = .success(())
        let done = DispatchSemaphore(value: 0)
        let other = Thread {
            answer = Result { try page.update() }.map { _ in }
            done.signal()
        }
        // (A page looks at the stack it is given first.)
        other.stackSize = 4 << 20
        other.start()
        done.wait()
        try answer.get()
    }
    try page.close()
    try page.close()
    fails(.invalidView) { try page.resize(width: 10, height: 10, scale: 1) }
    fails(.invalidView) { _ = try page.nextEvent() }
    fails(.invalidView) { _ = try page.picture() }
}

/// A page's last reference, let go wherever the test likes.
final class Holder: @unchecked Sendable {
    private let lock = NSLock()
    private var page: LilyFrame?

    func keep(_ page: LilyFrame) { lock.withLock { self.page = page } }
    func letGo() { _ = lock.withLock { () -> LilyFrame? in defer { page = nil }; return page } }
}

/// Kept by a wake: gone once the wake is let go, which is when the view has ended.
final class Witness: @unchecked Sendable {}

func ends() throws {
    // The application's page belongs to this thread, and its last reference goes on another.
    weak var witness: Witness?
    let holder = Holder()
    try autoreleasepool {
        let own = Witness()
        witness = own
        var options = LilyFrame.Options()
        options.wake = { _ = own }
        let page = try LilyFrame(options)
        try page.load(html: "<p>here")
        try page.wait(until: .loaded, timeout: 20)
        try page.update()
        holder.keep(page)
    }
    DispatchQueue.global().async { holder.letGo() }
    wait(for: "a page let go on another thread") { witness == nil }

    // From inside its own wake.
    try autoreleasepool {
        let own = Witness()
        witness = own
        var options = LilyFrame.Options()
        options.threaded = true
        options.wake = { [own] in _ = own; holder.letGo() }
        let page = try LilyFrame(options)
        holder.keep(page)
        try page.load(html: "<p>here")
    }
    wait(for: "a page let go inside its wake") { witness == nil }

    // A view that has shown something, and that nobody keeps.
    weak var gone: LilyFrameView?
    try autoreleasepool {
        let view = try LilyFrameView.make(frame: NSRect(x: 0, y: 0, width: 100, height: 100))
        gone = view
        try view.page.load(html: "<p>here")
        wait(for: "a picture") { view.layer?.contents != nil }
    }
    wait(for: "a view let go") { gone == nil }
}

// MARK: - The view

func window(of view: NSView) -> NSWindow {
    let window = NSWindow(contentRect: view.frame, styleMask: [.titled, .resizable], backing: .buffered, defer: true)
    window.isReleasedWhenClosed = false
    window.contentView = view
    return window
}

/// Red, green, blue and alpha at a point of a view, drawn in a bitmap of one pixel a point.
func color(_ view: NSView, _ point: CGPoint) -> [Int] {
    let bitmap = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: Int(view.bounds.width), pixelsHigh: Int(view.bounds.height), bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)
    var pixel = [0, 0, 0, 0]
    if let bitmap = bitmap?.retagging(with: .sRGB) {
        view.cacheDisplay(in: view.bounds, to: bitmap)
        bitmap.getPixel(&pixel, atX: Int(point.x), y: Int(point.y))
    }
    return pixel
}

func shown() throws {
    let view = try LilyFrameView.make(frame: NSRect(x: 0, y: 0, width: 480, height: 400))
    view.pictureScale = 1
    view.pasteboard = .withUniqueName()
    defer { view.pasteboard.releaseGlobally() }
    let window = window(of: view)
    var said: [String] = [], events: [LilyFrame.Event] = [], caret: CGRect?
    view.onEvent = { event in
        events.append(event)
        if case .message(let json) = event { said.append(json) }
        if case .caret(let place) = event { caret = place }
    }
    func tells(_ json: String, line: Int = #line) {
        wait(for: json, line: line) { said.contains(json) }
        if !said.contains(json) { print("  it said \(said)") }
    }
    func location(_ point: CGPoint) -> CGPoint { CGPoint(x: point.x, y: view.bounds.height - point.y) }
    func mouse(_ type: NSEvent.EventType, _ point: CGPoint, _ flags: NSEvent.ModifierFlags = []) -> NSEvent {
        NSEvent.mouseEvent(
            with: type, location: location(point), modifierFlags: flags, timestamp: ProcessInfo.processInfo.systemUptime,
            windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
    }
    func click(_ point: CGPoint) {
        view.mouseMoved(with: mouse(.mouseMoved, point))
        view.mouseDown(with: mouse(.leftMouseDown, point))
        view.mouseUp(with: mouse(.leftMouseUp, point))
    }
    func press(_ code: UInt16, _ text: String, _ flags: NSEvent.ModifierFlags = []) {
        for type in [NSEvent.EventType.keyDown, .keyUp] {
            let event = NSEvent.keyEvent(
                with: type, location: .zero, modifierFlags: flags, timestamp: ProcessInfo.processInfo.systemUptime,
                windowNumber: window.windowNumber, context: nil, characters: text, charactersIgnoringModifiers: text,
                isARepeat: false, keyCode: code)!
            if type == .keyDown { view.keyDown(with: event) } else { view.keyUp(with: event) }
        }
    }

    try view.page.load(folder: site)
    try view.page.post(["host": "a Swift view"])
    tells(#"{"kind":"ready"}"#)
    wait(for: "the first picture") { view.layer?.contents != nil && color(view, inButton) == button }

    click(CGPoint(x: 100, y: 130))
    tells(#"{"kind":"count","count":1}"#)
    view.mouseMoved(with: mouse(.mouseMoved, inButton))
    wait(for: "the button under the pointer") { color(view, inButton) != button && events.contains(.cursor("pointer")) }

    // The field: a key and its text, then what an input method composes, commits and replaces.
    check(view.inputContext == nil, "an input method without a field")
    click(CGPoint(x: 200, y: 180))
    wait(for: "the caret") { caret != nil }
    check(view.inputContext != nil, "a field without an input method")
    let onScreen = view.firstRect(forCharacterRange: NSRange(location: 0, length: 0), actualRange: nil)
    check(window.frame.contains(onScreen) && onScreen.height > 0, "the caret is at \(onScreen), the window at \(window.frame)")
    press(38, "j")
    tells(#"{"kind":"name","name":"j"}"#)
    let nowhere = NSRange(location: NSNotFound, length: 0)
    view.insertText("oé", replacementRange: nowhere)
    tells(#"{"kind":"name","name":"joé"}"#)
    view.setMarkedText("あい", selectedRange: NSRange(location: 1, length: 1), replacementRange: nowhere)
    check(view.hasMarkedText() && view.markedRange().length == 2, "nothing is marked")
    view.insertText("愛", replacementRange: nowhere)
    check(!view.hasMarkedText(), "still marked")
    tells(#"{"kind":"name","name":"joé愛"}"#)
    // (The menu of accents: a letter typed is taken back.)
    view.insertText("è", replacementRange: NSRange(location: 0, length: 1))
    tells(#"{"kind":"name","name":"joéè"}"#)
    press(51, "\u{7f}")
    tells(#"{"kind":"name","name":"joé"}"#)

    // The clipboard, by the keys and by the Edit menu.
    press(0, "a", .command)
    press(8, "c", .command)
    wait(for: "the copy") { view.pasteboard.string(forType: .string) == "joé" }
    view.pasteboard.clearContents()
    view.pasteboard.setString("Grace", forType: .string)
    view.selectAll(nil)
    view.paste(nil)
    tells(#"{"kind":"name","name":"Grace"}"#)

    // Another size and scale: the layer has the new picture, in its place.
    view.mouseExited(with: mouse(.mouseMoved, .zero))
    view.pictureScale = 2
    window.setContentSize(NSSize(width: 500, height: 420))
    wait(for: "the picture's new size") {
        guard let contents = view.layer?.contents, CFGetTypeID(contents as CFTypeRef) == IOSurfaceGetTypeID() else { return false }
        let surface = contents as! IOSurfaceRef
        return IOSurfaceGetWidth(surface) == 1000 && IOSurfaceGetHeight(surface) == 840
    }
    same(view.layer?.contentsScale, 2)
    wait(for: "the button at the new scale") { color(view, inButton) == button }
    // (The picture's corner is the view's, also while it is larger than the picture.)
    view.pictureScale = 1
    wait(for: "the picture at scale 1") { view.layer?.contentsScale == 1 }
    window.setContentSize(NSSize(width: 700, height: 700))
    same(view.layer?.contents.map { IOSurfaceGetWidth($0 as! IOSurfaceRef) }, 500)
    same(color(view, inButton), button)

    // The wheel, by a trackpad's points and by notches: towards the end of the page is positive.
    let listener = "addEventListener('scroll', () => lilyframe.postMessage(scrollY > 0))"
    try view.page.load(html: "<div style='height:5000px'></div><script>\(listener)</script>")
    wait(for: "the long page") { events.last(where: { if case .loaded = $0 { true } else { false } }) == .loaded(title: "", again: false) }
    for (units, delta, answer) in [(CGScrollEventUnit.pixel, Int32(-60), "true"), (.line, 50, "false")] {
        let event = CGEvent(scrollWheelEvent2Source: nil, units: units, wheelCount: 1, wheel1: delta, wheel2: 0, wheel3: 0)
        event.flatMap(NSEvent.init(cgEvent:)).map(view.scrollWheel)
        tells(answer)
    }

    try view.page.load(folder: URL(fileURLWithPath: "/no/such/folder"))
    wait(for: "the load that fails") {
        events.contains { if case .loadFailed(let why) = $0 { !why.isEmpty } else { false } }
    }
    try view.page.close()
    click(CGPoint(x: 100, y: 130))
    press(38, "j")
    fails(.invalidView) { try view.page.post(json: "1") }
}

func inSwiftUI() {
    var said: [String] = []
    let page = LilyFramePage(folder: site) { view, event in
        if case .loaded = event { try? view.page.post(["count": 41]) }
        if case .message(let json) = event { said.append(json) }
    }
    let host = NSHostingView(rootView: page.frame(width: 480, height: 400))
    host.frame = NSRect(x: 0, y: 0, width: 480, height: 400)
    let window = window(of: host)
    host.layoutSubtreeIfNeeded()
    wait(for: "the page in SwiftUI") { said == [#"{"kind":"ready"}"#] }
    window.contentView = nil
}

// (No icon in the Dock, no menu, and never the keyboard.)
NSApplication.shared.setActivationPolicy(.prohibited)
let parts: [(String, () throws -> Void)] = [
    ("the page, run here", { try alone(threaded: false) }),
    ("the page, on a thread of its own", { try alone(threaded: true) }),
    ("the ends", ends),
    ("the view", shown),
    ("SwiftUI", inSwiftUI),
    ("a page bound to the program", boundPage),
    ("the end of its functions", functionsEnd),
    ("a bound page in a view", boundView),
    ("a page of the web", web),
    ("Froglet", froglet),
]
for (name, part) in parts {
    print(name)
    do { try autoreleasepool(invoking: part) } catch { check(false, "\(error)") }
}
print("\(checks) checks, \(failures) failed")
exit(failures == 0 ? 0 : 1)
