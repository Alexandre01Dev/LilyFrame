import CLilyFrameEmbed
import Foundation

/// What the library may call of the application's: its wake and its functions. The library's context, alive until the view is
/// destroyed.
final class Kept: @unchecked Sendable {
    /// Takes the arguments, a JSON array.
    typealias Function = @Sendable (String, Reply) -> Void

    let f: lilyframe_functions
    let wake: (@Sendable () -> Void)?
    private let lock = NSLock()
    private var functions: [String: Function] = [:]

    init(_ f: lilyframe_functions, _ wake: (@Sendable () -> Void)?) { (self.f, self.wake) = (f, wake) }

    /// Puts a function in the place of the one before, which goes outside the lock: what it lets go of is the application's.
    func put(_ name: String, _ function: Function?) {
        let before = lock.withLock { () -> Function? in
            defer { functions[name] = function }
            return functions[name]
        }
        withExtendedLifetime(before) {}
    }

    func forget() {
        let before = lock.withLock { () -> [String: Function] in
            defer { functions = [:] }
            return functions
        }
        withExtendedLifetime(before) {}
    }

    func call(_ name: String, _ arguments: String, _ reply: Reply) {
        // (Taken back just now: the page gets null.)
        lock.withLock { functions[name] }?(arguments, reply)
    }
}

/// The library's own, for the time of one call.
struct Reply {
    let f: lilyframe_functions
    let raw: OpaquePointer

    func give(_ answer: Result<String, Error>) {
        switch answer {
        case .success(let json):
            // (Refused when it is too long: the page is told so.)
            do { try LilyFrame.check(f.reply_json(raw, json, UInt32(clamping: json.utf8.count)), f) } catch { give(.failure(error)) }
        case .failure(let error): _ = f.reply_error(raw, sentence(error))
        }
    }

    /// The number of the answer that will come; nil: the page waits for it now, or wants none.
    func later() -> UInt32? {
        var ask: UInt32 = 0
        return f.reply_later(raw, &ask) == LFE_OK && ask != 0 ? ask : nil
    }
}

/// An error for the page, no longer than the library takes.
func sentence(_ error: Error) -> String {
    String(((error as? LocalizedError)?.errorDescription ?? "\(error)").unicodeScalars.prefix(4000)).replacingOccurrences(of: "\0", with: " ")
}

let callKept: lfe_function = { context, name, arguments, length, reply in
    guard let context, let name, let reply else { return }
    let kept = Unmanaged<Kept>.fromOpaque(context).takeUnretainedValue()
    let bytes = UnsafeRawBufferPointer(start: arguments, count: arguments == nil ? 0 : Int(length))
    kept.call(String(cString: name), String(decoding: bytes, as: UTF8.self), Reply(f: kept.f, raw: reply))
}

/// What the page said and nobody took, and who waits to be told.
///
/// What the application says goes to the page whose address it took last. So once it takes events itself, where the user went stays
/// in the library until the application has taken all that was said before, and is then given to it alone.
final class Heard: @unchecked Sendable {
    /// An event, and its number.
    typealias Said = (event: LilyFrame.Event, value: Int32)
    /// The oldest event; nil also, given true, where it is the address of another page.
    typealias Poll = (Bool) throws -> Said?
    /// What `allow` gives a site, by its names.
    struct Given { let functions, values: Set<String> }

    /// The most events kept, and taken in one go: a page may talk without end.
    private static let most = 4096

    private let lock = NSLock()
    /// Each with the origin of the page of the web that said it, empty for one of the application's own.
    private var events: [(said: LilyFrame.Event, from: String)] = []
    private var sites: [String: Given] = [:]
    private var listeners: [String: [(String) -> Void]] = [:]
    private var calls: [UInt32: CheckedContinuation<Void, Error>] = [:]
    /// A thread takes events; another one wanted some meanwhile.
    private var telling = false, missed = false
    /// The application takes events itself; it asked for a page, which has not come yet.
    private var takes = false, asks = false
    private var isMistaken = false
    private var place: (address: String, ways: Int32) = ("", 0)
    var watch = false
    var wake: (@Sendable () -> Void)?

    /// The address of the page of the web in the picture; empty: the page is the application's own.
    var address: String { lock.withLock { place.address } }
    var canGoBack: Bool { lock.withLock { place.ways & 1 != 0 } }
    var canGoForward: Bool { lock.withLock { place.ways & 2 != 0 } }

    /// The application asks for another page. (What a site said and nobody took would pass for the word of the page that comes.)
    func ask(_ open: () throws -> Void) throws {
        let before = lock.withLock { () -> Bool in
            defer { asks = true }
            return asks
        }
        do { try open() } catch {
            lock.withLock { asks = before }
            throw error
        }
        lock.withLock { events.removeAll { !$0.from.isEmpty && !$0.said.isGiven(by: nil) } }
    }

    /// A site has this from now on, nil for nothing: what it said of the rest, and nobody took, does not come any more. The numbers
    /// of the calls among it, for the application to refuse.
    func give(_ origin: String, _ given: Given?) -> [UInt32] {
        lock.withLock {
            sites[originOf(origin)] = given
            var calls: [UInt32] = []
            events.removeAll {
                if $0.from.isEmpty || $0.said.isGiven(by: has($0.from)) { return false }
                if case .call(_, _, let ask?) = $0.said { calls.append(ask) }
                return true
            }
            return calls
        }
    }

    /// What an origin has: by its own name, else by the longest it is under ("https://*.example.com"). Under the lock.
    private func has(_ origin: String) -> Given? {
        if let own = sites[origin] { return own }
        let under = sites.keys.filter {
            $0.hasPrefix("https://*.") && origin.hasPrefix("https://") && origin.hasSuffix($0.dropFirst(9))
        }
        return under.max { $0.count < $1.count }.flatMap { sites[$0] }
    }

    func listen(_ name: String, _ listener: @escaping (String) -> Void) {
        lock.withLock { listeners[name, default: []].append(listener) }
    }

    /// Waits for the answer to the call that `start` makes. (It is made under the lock: its answer cannot come before.)
    func wait(for start: () throws -> UInt32) async throws -> UInt32 {
        var call: UInt32 = 0
        try await withCheckedThrowingContinuation { (waiting: CheckedContinuation<Void, Error>) in
            let failed = lock.withLock { () -> Error? in
                do {
                    call = try start()
                    calls[call] = waiting
                    return nil
                } catch { return error }
            }
            if let failed { waiting.resume(throwing: failed) }
        }
        return call
    }

    /// The page is closed: nothing more comes of it.
    func close() {
        lock.withLock { events = [] }
        end(LilyFrameError(status: .invalidView, message: "the page was closed"))
    }

    /// Nothing more will be answered.
    func end(_ why: Error) {
        let waiting = lock.withLock { () -> [CheckedContinuation<Void, Error>] in
            defer { calls = [:] }
            return Array(calls.values)
        }
        waiting.forEach { $0.resume(throwing: why) }
    }

    /// Takes what the page says, one event after the other, and tells it on this thread.
    func hear(_ poll: Poll) throws {
        guard begin(wanted: false) else { return }
        defer { end() }
        for _ in 0..<Heard.most {
            guard let said = try poll(lock.withLock { takes && !asks }) else { return }
            tell(said)
        }
        // (The rest is for the next time.)
        lock.withLock { missed = true }
    }

    /// The oldest event, for the application.
    func next(_ poll: Poll) throws -> LilyFrame.Event? {
        lock.withLock { takes = true }
        while true {
            if let first = lock.withLock({ events.isEmpty ? nil : events.removeFirst().said }) { return first }
            guard begin(wanted: true) else { return nil }
            defer { end() }
            guard let said = try poll(false) else { return nil }
            tell(said)
        }
    }

    /// (A listener that asks something of the page comes back here: whoever tells it goes on with what is new.)
    private func begin(wanted: Bool) -> Bool {
        lock.withLock {
            if telling { missed = missed || wanted }
            defer { telling = true }
            return !telling
        }
    }

    private func end() {
        let isWanted = lock.withLock { () -> Bool in
            defer { (telling, missed) = (false, false) }
            return missed
        }
        if isWanted { wake?() }
    }

    private func tell(_ said: Said) {
        let event = said.event
        lock.withLock {
            // (An application that takes no events keeps the last ones.)
            if events.count == Heard.most { events.removeFirst() }
            switch event {
            case .address(let address): (place, asks) = ((address, said.value), false)
            case .loadFailed: asks = false
            default: break
            }
            events.append((event, place.address.isEmpty ? "" : originOf(place.address)))
        }
        switch event {
        case .value(let name, let json): lock.withLock { listeners[name] ?? [] }.forEach { $0(json) }
        case .returned(let call): lock.withLock { calls.removeValue(forKey: call) }?.resume()
        case .dead(let why): end(LilyFrameError(status: .panic, message: why))
        case .loaded: isMistaken = false
        case .diagnostic(let said) where watch:
            if said.severity == "error" { isMistaken = true }
            warn("\(said)")
        // (A build that fails is told by its mistakes, then as a whole.)
        case .loadFailed(let why) where watch:
            if !isMistaken { warn(why) }
            isMistaken = false
        case .console(.error, let why) where watch: warn(why)
        default: break
        }
    }
}

private extension LilyFrame.Event {
    /// Whether a site that has this may say it.
    func isGiven(by given: Heard.Given?) -> Bool {
        switch self {
        case .message: given != nil
        case .value(let name, _): given?.values.contains(name) ?? false
        case .call(let name, _, _): given?.functions.contains(name) ?? false
        default: true
        }
    }
}

/// An origin, or that of an address, written in one way: "HTTPS://Docs.example.com.:443" is https://docs.example.com.
private func originOf(_ address: String) -> String {
    guard let parts = URLComponents(string: address), let scheme = parts.scheme?.lowercased(),
          var host = parts.encodedHost?.lowercased() else { return address }
    if host.hasSuffix(".") { host.removeLast() }
    var number = in_addr()
    // (127.1 is 127.0.0.1.)
    if inet_aton(host, &number) != 0 { host = String(cString: inet_ntoa(number)) }
    let port = parts.port.flatMap { $0 == (scheme == "https" ? 443 : 80) ? nil : ":\($0)" }
    return "\(scheme)://\(host)\(port ?? "")"
}

func warn(_ text: String) { FileHandle.standardError.write(Data("\(text)\n".utf8)) }
