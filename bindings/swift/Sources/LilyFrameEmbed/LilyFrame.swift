import CLilyFrameEmbed
import CoreGraphics
import Foundation

/// A page inside an application: laid out, run and drawn by the library, given as pictures, and bound to the application by
/// values and functions (Bound.swift). `Page` and `Script` open one in one call; `LilyFrameView` shows one in a window.
///
/// Who runs the page: a thread of the library's with `Options.threaded`, else the application, in `update()`, always on one
/// thread. Every other call returns at once, on any thread. Coordinates are points from the page's top left corner.
public class LilyFrame: @unchecked Sendable {
    public struct Options: Sendable {
        /// Points, at least 1.
        public var width = 800, height = 600
        /// The picture's pixels per point, 0.25 to 8.
        public var scale: CGFloat = 1
        /// What the page does not paint stays transparent; else it is white.
        public var transparent = false
        /// The page's scripts run.
        public var scripts = true
        /// Development: what `open` opened is loaded again when its files are saved, its values kept. What a build says goes
        /// to the standard error, with the file, the line and the column.
        public var watch = false
        /// What the page may reach beyond its folder: nothing by default.
        public var grants: Grants = []
        /// A thread of the library's runs the page, and nobody calls `update()`.
        public var threaded = false
        public var dark = false
        /// A threaded page: the most pictures a second while it moves. 0: 60.
        public var maximumFramesPerSecond = 0
        /// Tells the application's own loop that there is something for it: an event, a picture, a reason to update. Called
        /// from any thread, once until the application polls or updates; it must only post to that loop.
        public var wake: (@Sendable () -> Void)?

        public init() {}
    }

    public struct Grants: OptionSet, Sendable {
        public let rawValue: UInt32
        public init(rawValue: UInt32) { self.rawValue = rawValue }

        /// The web: pictures, fonts, styles, fetch, sockets.
        public static let network = Grants(rawValue: LFE_GRANT_NETWORK)
        /// A script writes the clipboard during the user's gesture (`Event.clipboard`).
        public static let clipboardWrite = Grants(rawValue: LFE_GRANT_CLIPBOARD_WRITE)
        /// IndexedDB is kept in `setUp`'s data folder; without this it is gone with the page.
        public static let storage = Grants(rawValue: LFE_GRANT_STORAGE)
        /// A page whose logic is Froglet, loaded as any other page is, runs it as native code, with the application's own
        /// powers: only for pages the application ships. (What `open` opens needs no grant.)
        public static let nativeLogic = Grants(rawValue: LFE_GRANT_NATIVE_LOGIC)
    }

    let f: lilyframe_functions
    let id: lfe_view
    /// What the library may call, kept until it says that it will not call it again.
    let kept: Unmanaged<Kept>
    let heard = Heard()
    /// The run loop of the thread that a page the application runs belongs to.
    private var home: CFRunLoop?

    /// Froglet's compiler, which builds the pages that changed.
    public enum Frog: Sendable {
        /// `$LILYFRAME_FROG`, else the `PATH`'s.
        case found
        case at(URL)
        /// Pages are opened as they were built: what an application that is shipped does.
        case none
    }

    /// Optional, once, before the first page: where the library is, where the scripts' library is (else beside the first),
    /// where pages granted `.storage` keep it (else in memory), Froglet's compiler, and the folder of the program that shows
    /// pages of the web (else `web`, beside the library).
    public static func setUp(
        library: URL? = nil, scripts: URL? = nil, data: URL? = nil, frog: Frog = .found, pageHost: URL? = nil
    ) throws {
        let f = try Library.functions(from: library)
        var options = lfe_library_options()
        options.size = UInt32(MemoryLayout<lfe_library_options>.size)
        let compiler: String? = switch frog {
        case .found: nil
        case .at(let file): file.path
        case .none: ""
        }
        let status = withOptionalCString(scripts?.path) { scripts in
            withOptionalCString(data?.path) { data in
                withOptionalCString(compiler) { frog in
                    withOptionalCString(pageHost?.path) { host in
                        (options.scripts_library, options.data_folder, options.frog) = (scripts, data, frog)
                        options.page_host = host
                        return f.`init`(LFE_ABI_VERSION, &options)
                    }
                }
            }
        }
        try LilyFrame.check(status, f)
    }

    public init(_ options: Options = Options()) throws {
        let f = try Library.functions()
        var raw = lfe_view_options()
        raw.size = UInt32(MemoryLayout<lfe_view_options>.size)
        raw.flags = (options.transparent ? LFE_VIEW_TRANSPARENT : 0) | (options.scripts ? 0 : LFE_VIEW_NO_SCRIPTS)
            | (options.threaded ? LFE_VIEW_THREADED : 0) | (options.watch ? LFE_VIEW_WATCH : 0)
        (raw.width, raw.height) = (UInt32(clamping: options.width), UInt32(clamping: options.height))
        raw.scale = Float(options.scale)
        raw.grants = options.grants.rawValue
        raw.color_scheme = options.dark ? LFE_SCHEME_DARK : LFE_SCHEME_LIGHT
        raw.max_fps = UInt32(clamping: options.maximumFramesPerSecond)
        let kept = Unmanaged.passRetained(Kept(f, options.wake))
        if options.wake != nil {
            raw.context = kept.toOpaque()
            raw.wake = { context, _ in Unmanaged<Kept>.fromOpaque(context!).takeUnretainedValue().wake?() }
        }
        var id: lfe_view = 0
        do {
            try LilyFrame.check(f.view_create(LFE_ABI_VERSION, &raw, &id), f)
        } catch {
            kept.release()
            throw error
        }
        (self.f, self.id, self.kept) = (f, id, kept)
        (heard.watch, heard.wake) = (options.watch, options.wake)
    }

    deinit {
        let (id, destroy, kept) = (id, f.view_destroy, kept)
        let end = {
            let status = destroy(id)
            guard status == LFE_OK || status == LFE_INVALID_VIEW else { return false }
            kept.release()
            return true
        }
        if end() { return }
        // The last reference went on another thread than the page's, or inside a wake or a function that a page is calling,
        // which the library would wait for.
        if let home {
            CFRunLoopPerformBlock(home, CFRunLoopMode.commonModes.rawValue) { _ = end() }
            CFRunLoopWakeUp(home)
        } else {
            DispatchQueue.global().async { _ = end() }
        }
    }

    /// Ends the page now; letting go of the object does it too. Every later call throws `.invalidView`, but this one.
    public func close() throws {
        let status = f.view_destroy(id)
        if status != LFE_INVALID_VIEW { try check(status) }
        // (What the functions keep may keep this page.)
        kept.takeUnretainedValue().forget()
        heard.close()
    }

    /// Whether the call did something, or had nothing to do; else its error.
    @discardableResult
    static func check(_ status: UInt32, _ f: lilyframe_functions) throws -> Bool {
        if status == LFE_OK { return true }
        if status == LFE_NOTHING { return false }
        // (The sentence of a build may be long.)
        let (_, message) = read { f.last_error($0, $1, &$2) }
        throw LilyFrameError(status: .init(rawValue: status), message: message)
    }

    @discardableResult
    func check(_ status: UInt32) throws -> Bool { try LilyFrame.check(status, f) }

    // MARK: The page

    /// Shows a page or a script of the application's own: a `.fletx` page with its `.moss` styles, a `.flet` script, an
    /// `.html` page, or a folder of one. Froglet's are built when they changed. The event `.loaded` or `.loadFailed` tells
    /// how it went, for the last one asked for; what is set or called right after is this page's, and the functions given stay.
    ///
    /// Or an address, `URL(string: "https://example.com")`: a page of the web, in a process of its own, which has nothing of
    /// the application's but what `allow` gives its site. `address` says whose page is in the picture: show it. The error
    /// `.unsupported` says what is missing where none can be shown.
    public func open(_ file: URL) throws {
        let isPath = file.isFileURL || file.scheme == nil
        try heard.ask { try check(f.view_open(id, isPath ? file.path : file.absoluteString)) }
    }

    /// The address of the page of the web in the picture, as the events heard so far say it; empty for a page of the
    /// application's own.
    public var address: String { heard.address }
    /// Whether `go` has a page to go back to, told with the address.
    public var canGoBack: Bool { heard.canGoBack }
    public var canGoForward: Bool { heard.canGoForward }

    /// The user's buttons for pages of the web; `stop` gives up the page on its way.
    public enum Go: UInt32, Sendable { case back = 1, forward, reload, stop }

    /// False: there is nowhere to go. The events tell how it went.
    @discardableResult
    public func go(_ to: Go) throws -> Bool { try check(f.view_go(id, to.rawValue)) }

    /// The same from texts, the page first.
    public func open(sources: KeyValuePairs<String, String>) throws {
        let texts = sources.map { (strdup($0.key)!, strdup($0.value)!) }
        defer { texts.forEach { free($0.0); free($0.1) } }
        let raw = texts.map { lfe_source(name: $0.0, text: $0.1, length: UInt32(clamping: strlen($0.1)), reserved: 0) }
        try heard.ask { try check(f.view_open_sources(id, raw, UInt32(clamping: raw.count))) }
    }

    /// Shows a page of the site in `folder`: it reads that folder and nothing above it. `page`: "index.html",
    /// "docs/a.html?x=1#y". The event `.loaded` or `.loadFailed` tells how it went, for the last one asked for.
    public func load(folder: URL, page: String = "index.html") throws {
        try heard.ask { try check(f.view_load_folder(id, folder.path, page)) }
    }

    /// Shows an HTML file: its own folder is the site.
    public func load(file: URL) throws {
        try heard.ask { try check(f.view_load_file(id, file.path)) }
    }

    /// Shows a page given as text, which has no folder.
    public func load(html: String) throws {
        try heard.ask { try check(f.view_load_html(id, html, UInt32(clamping: html.utf8.count))) }
    }

    public struct Turn: Equatable, Sendable {
        /// There is a new picture.
        public let drawn: Bool
        /// In how many seconds the page wants its next turn; nil: only input or a wake gives it one.
        public let next: TimeInterval?
    }

    /// The page's turn, now, on this thread: what was asked since the last one, its scripts, its timers, and a picture when
    /// something changed. The thread needs a stack of 1 MiB for the application's own pages (`Page`), of 2 MiB for others.
    @discardableResult
    public func update() throws -> Turn {
        var next = -1.0
        let drawn = try check(f.view_update(id, &next))
        home = CFRunLoopGetCurrent()
        try hear()
        return Turn(drawn: drawn, next: next < 0 ? nil : next)
    }

    public enum Milestone: UInt32, Sendable {
        /// The page asked for last is there and drawn; `.loadFailed` is thrown when it cannot be.
        case loaded = 1
        /// The same, all input is answered and nothing more is about to change the picture.
        case idle = 2
    }

    /// Waits, for scripts, captures and tests. A page the application runs is updated here.
    public func wait(until milestone: Milestone, timeout: TimeInterval) throws {
        let status = f.view_wait(id, milestone.rawValue, milliseconds(timeout))
        // (The error is this thread's last one: it is read before the page is heard.)
        let answer = Result { try check(status) }
        try hear()
        _ = try answer.get()
    }

    /// The view's size in points, and its picture's pixels for each of them.
    public func resize(width: Int, height: Int, scale: CGFloat) throws {
        try check(f.view_resize(id, UInt32(clamping: width), UInt32(clamping: height), Float(scale)))
    }

    /// The keyboard is the page's, or not: its caret blinks, its focus styles show.
    public func setFocused(_ focused: Bool) throws { try check(f.view_focus(id, focused ? 1 : 0)) }

    /// Hidden, a page draws nothing and its animations wait.
    public func setVisible(_ visible: Bool) throws { try check(f.view_visible(id, visible ? 1 : 0)) }

    /// The colours the page is asked for (`prefers-color-scheme`).
    public func setDark(_ dark: Bool) throws { try check(f.view_color_scheme(id, dark ? LFE_SCHEME_DARK : LFE_SCHEME_LIGHT)) }

    // MARK: Messages and events

    /// JSON for the page: its `lilyframe.onmessage` gets the value.
    public func post(json: String) throws {
        try check(f.view_post(id, json, UInt32(clamping: json.utf8.count)))
    }

    /// A value for the page, as JSON: its `lilyframe.onmessage` gets it.
    public func post(_ message: some Encodable) throws {
        try post(json: String(decoding: JSONEncoder().encode(message), as: UTF8.self))
    }

    /// What a page says.
    public enum Event: Equatable, Sendable {
        /// A picture is ready; `moving`: more will come.
        case frame(moving: Bool)
        /// The page is there; `again`: its files were saved (`Options.watch`).
        case loaded(title: String, again: Bool)
        /// Why the page could not be read or compiled, or why a page of the web ended.
        case loadFailed(String)
        case title(String)
        /// The pointer's look, as CSS names it: "default", "pointer", "text"...
        case cursor(String)
        /// The JSON the page posted with `lilyframe.postMessage`.
        case message(String)
        /// The address in its site the page goes to: loaded by itself. For a page of the web, the whole address.
        case navigate(String)
        /// Where the page of the web in the picture is, to be shown to the user; empty: a page of the application's own took
        /// its place.
        case address(String)
        /// A web or mail address the user asked to open: the application decides.
        case open(String)
        /// What the user copied or cut: for the system's clipboard.
        case clipboard(String)
        /// The caret of the field being typed in, in points; nil: there is none.
        case caret(CGRect?)
        /// A line of the page's console.
        case console(Level, String)
        /// The page changed a value: its last one, in JSON. (`onChange` is told too.)
        case value(name: String, json: String)
        /// The page called a function the application has not given, with an array in JSON; `ask`: the number `answer` takes,
        /// nil when the page wants no answer.
        case call(name: String, arguments: String, ask: UInt32?)
        /// The answer to a call of the page's is there.
        case returned(UInt32)
        /// What the build of a page says.
        case diagnostic(Diagnostic)
        /// A fault ended the page: which.
        case dead(String)
        /// An event this package does not know, by its number.
        case other(UInt32)

        public enum Level: Int32, Sendable { case log, warning, error }
    }

    /// What the build of a page says of one of its files. Its description is `file:line:column: code message`.
    public struct Diagnostic: Decodable, Equatable, Sendable, CustomStringConvertible {
        /// "error", "warning" or "note".
        public var severity = "error"
        public var code = "", message = "", file = ""
        /// From 1; 0 when they are not known.
        public var line = 0, column = 0
        /// What may be done about it.
        public var help: String?

        public var description: String {
            let place = file.isEmpty ? "" : "\(file):\(line):\(column): "
            return "\(place)\(code) \(message)" + (help.map { $0.isEmpty ? "" : " (\($0))" } ?? "")
        }
    }

    /// The oldest event not taken yet; nil: there is none. What the application says next goes to the page whose `.address` it
    /// was given last. So one that takes events does it at each turn, until there is none: where the user went waits for that,
    /// and all that is said there.
    public func nextEvent() throws -> Event? { try heard.next(poll) }

    /// `here`: the address of another page is not taken.
    func poll(here: Bool) throws -> Heard.Said? {
        var event = lfe_event()
        event.size = UInt32(MemoryLayout<lfe_event>.size)
        // (Without room for its text, an event is seen and stays.)
        var (capacity, seen) = (1024, !here)
        while true {
            var status = LFE_OK
            let text = String(unsafeUninitializedCapacity: capacity) { buffer in
                status = buffer.withMemoryRebound(to: CChar.self) {
                    f.view_poll(id, &event, $0.baseAddress, seen ? UInt32(clamping: capacity) : 0)
                }
                return status == LFE_OK ? min(Int(event.text_length), capacity - 1) : 0
            }
            if status == LFE_BUFFER_TOO_SMALL {
                if !seen, event.kind == LFE_EVENT_ADDRESS { return nil }
                (capacity, seen) = (max(capacity, Int(event.text_length) + 1), true)
                continue
            }
            return try check(status) ? (Event(event, text), event.value) : nil
        }
    }

    // MARK: Pictures

    /// The newest picture without a copy; nil: none is newer than the one numbered `number` (0: any).
    public func picture(newerThan number: UInt64 = 0) throws -> Surface? {
        var frame = lfe_frame()
        frame.size = UInt32(MemoryLayout<lfe_frame>.size)
        (frame.kind, frame.since) = (LFE_SURFACE_IOSURFACE, number)
        guard try check(f.view_acquire(id, &frame)) else { return nil }
        guard let surface = Surface(frame, release: f.view_release) else {
            throw LilyFrameError(status: .panic, message: "the library gave a picture without its surface")
        }
        return surface
    }

    /// Brings the application's copy up to the newest picture, writing only what changed, which `picture.frame.dirty` then
    /// tells. False: there is none newer.
    @discardableResult
    public func refresh(_ picture: inout Picture) throws -> Bool {
        if picture.view != id { picture = Picture(view: id) }
        var frame = lfe_frame()
        frame.size = UInt32(MemoryLayout<lfe_frame>.size)
        // (More than once: the page may draw a larger picture in between.)
        while true {
            (frame.since, frame.stride) = (picture.frame.number, 0)
            let status = f.view_copy_pixels(id, &frame, &picture.pixels, UInt64(picture.pixels.count))
            let needed = Int(frame.stride) * Int(frame.height)
            if status == LFE_BUFFER_TOO_SMALL, needed > picture.pixels.count {
                picture.pixels += [UInt8](repeating: 0, count: needed - picture.pixels.count)
                continue
            }
            guard try check(status) else { return false }
            picture.frame = Frame(frame)
            return true
        }
    }

    /// The last picture's opacity at a point, 0 to 1 (0 outside). For a page over something else: the pointer is the page's
    /// where it is not 0.
    public func opacity(at point: CGPoint) throws -> CGFloat {
        var alpha: UInt32 = 0
        try check(f.view_alpha_at(id, Float(point.x), Float(point.y), &alpha))
        return CGFloat(alpha) / 255
    }

    // MARK: Input

    public struct Modifiers: OptionSet, Sendable {
        public let rawValue: UInt32
        public init(rawValue: UInt32) { self.rawValue = rawValue }

        public static let shift = Modifiers(rawValue: LFE_MOD_SHIFT)
        public static let control = Modifiers(rawValue: LFE_MOD_CONTROL)
        public static let option = Modifiers(rawValue: LFE_MOD_ALT)
        public static let command = Modifiers(rawValue: LFE_MOD_SUPER)
    }

    public enum Button: UInt32, Sendable { case left, right, middle }

    public enum Pointer: Sendable {
        /// Moved, a button held or not.
        case moved
        case down(Button)
        case up(Button)
        /// Left the view: nothing is hovered.
        case left
    }

    public func pointer(_ what: Pointer, at point: CGPoint = .zero, modifiers: Modifiers = []) throws {
        let (kind, button): (UInt32, Button) = switch what {
        case .moved: (LFE_POINTER_MOVE, .left)
        case .down(let button): (LFE_POINTER_DOWN, button)
        case .up(let button): (LFE_POINTER_UP, button)
        case .left: (LFE_POINTER_LEAVE, .left)
        }
        try check(f.view_pointer(id, kind, Float(point.x), Float(point.y), button.rawValue, modifiers.rawValue))
    }

    /// The wheel turned at a point: positive towards the page's right and end, in points (a trackpad) or in notches.
    public func wheel(by delta: CGVector, inNotches: Bool = false, at point: CGPoint, modifiers: Modifiers = []) throws {
        let unit = inNotches ? LFE_WHEEL_NOTCHES : LFE_WHEEL_PIXELS
        try check(f.view_wheel(id, Float(point.x), Float(point.y), Float(delta.dx), Float(delta.dy), unit, modifiers.rawValue))
    }

    public enum KeyAction: UInt32, Sendable { case up, down, `repeat` }

    /// A key, by its place: a `KeyboardEvent.code` name ("KeyA", "Enter", "ArrowLeft"). `text`: what it types with these
    /// modifiers, typed in the field unless the page takes the key; with Control or Command held, the key's letter ("c").
    public func key(_ action: KeyAction, _ code: String, modifiers: Modifiers = [], text: String? = nil) throws {
        try check(f.view_key(id, action.rawValue, f.key_from_name(code), modifiers.rawValue, text))
    }

    /// Text typed, pasted or dictated, without a key.
    public func insert(_ text: String) throws {
        try check(f.view_text(id, text, UInt32(clamping: text.utf8.count)))
    }

    /// An input method's text being composed, shown underlined at the caret; `selected`: UTF-16 units of it, as AppKit counts.
    /// An empty text takes it away; the final one comes by `insert`, which replaces it.
    public func compose(_ text: String, selected: NSRange) throws {
        // (The library counts bytes, and refuses half a character.)
        let range = Range(selected, in: text) ?? text.endIndex..<text.endIndex
        let bytes = { UInt32(clamping: text.utf8.distance(from: text.startIndex, to: $0)) }
        try check(f.view_compose(id, text, bytes(text.endIndex), bytes(range.lowerBound), bytes(range.upperBound)))
    }

    /// The text the next paste takes. Call it when the user asks to paste, before the paste key is passed on.
    public func offerClipboard(_ text: String) throws {
        try check(f.view_clipboard(id, text, UInt32(clamping: text.utf8.count)))
    }
}

func milliseconds(_ time: TimeInterval) -> UInt32 { UInt32(min(max(time, 0) * 1000, 4e9)) }

private func withOptionalCString<R>(_ text: String?, _ body: (UnsafePointer<CChar>?) -> R) -> R {
    text.map { $0.withCString(body) } ?? body(nil)
}

/// A text the library writes in a buffer, asked for again with more room when it is longer.
func read(_ write: (UnsafeMutablePointer<CChar>, UInt32, inout UInt32) -> UInt32) -> (status: UInt32, text: String) {
    var text = [CChar](repeating: 0, count: 1024)
    while true {
        var length: UInt32 = 0
        let status = write(&text, UInt32(text.count), &length)
        if status == LFE_OK || status == LFE_BUFFER_TOO_SMALL, Int(length) >= text.count {
            text = [CChar](repeating: 0, count: Int(length) + 1)
            continue
        }
        return (status, String(cString: text))
    }
}

private extension LilyFrame.Event {
    init(_ raw: lfe_event, _ text: String) {
        // (The two parts of "health=83".)
        let cut = text.firstIndex(of: "=") ?? text.endIndex
        let (name, rest) = (String(text[..<cut]), String(text[cut...].dropFirst()))
        switch raw.kind {
        case LFE_EVENT_FRAME: self = .frame(moving: raw.value != 0)
        case LFE_EVENT_LOADED: self = .loaded(title: text, again: raw.value != 0)
        case LFE_EVENT_LOAD_FAILED: self = .loadFailed(text)
        case LFE_EVENT_TITLE: self = .title(text)
        case LFE_EVENT_CURSOR: self = .cursor(text)
        case LFE_EVENT_MESSAGE: self = .message(text)
        case LFE_EVENT_NAVIGATE: self = .navigate(text)
        case LFE_EVENT_ADDRESS: self = .address(text)
        case LFE_EVENT_OPEN: self = .open(text)
        case LFE_EVENT_CLIPBOARD: self = .clipboard(text)
        case LFE_EVENT_CARET:
            let place = CGRect(x: CGFloat(raw.x), y: CGFloat(raw.y), width: CGFloat(raw.width), height: CGFloat(raw.height))
            self = .caret(raw.value == 0 ? nil : place)
        case LFE_EVENT_CONSOLE: self = .console(Level(rawValue: raw.value) ?? .error, text)
        case LFE_EVENT_DEAD: self = .dead(text)
        case LFE_EVENT_VALUE: self = .value(name: name, json: rest)
        case LFE_EVENT_CALL: self = .call(name: name, arguments: rest, ask: raw.value > 0 ? UInt32(raw.value) : nil)
        case LFE_EVENT_RETURN: self = .returned(UInt32(bitPattern: raw.value))
        case LFE_EVENT_DIAGNOSTIC:
            let said = try? JSONDecoder().decode(LilyFrame.Diagnostic.self, from: Data(text.utf8))
            self = .diagnostic(said ?? LilyFrame.Diagnostic(message: text))
        default: self = .other(raw.kind)
        }
    }
}
