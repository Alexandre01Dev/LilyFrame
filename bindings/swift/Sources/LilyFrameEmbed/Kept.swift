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
final class Heard: @unchecked Sendable {
    private let lock = NSLock()
    private var events: [LilyFrame.Event] = []
    private var listeners: [String: [(String) -> Void]] = [:]
    private var calls: [UInt32: CheckedContinuation<Void, Error>] = [:]
    private var telling = false
    var watch = false

    func next() -> LilyFrame.Event? { lock.withLock { events.isEmpty ? nil : events.removeFirst() } }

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

    /// Nothing more will be answered.
    func end(_ why: Error) {
        let waiting = lock.withLock { () -> [CheckedContinuation<Void, Error>] in
            defer { calls = [:] }
            return Array(calls.values)
        }
        waiting.forEach { $0.resume(throwing: why) }
    }

    /// Takes what the page says, one event after the other, and tells it on this thread.
    func hear(_ poll: () throws -> LilyFrame.Event?) throws {
        // (A listener that asks something of the page comes back here: whoever tells it goes on with what is new.)
        guard lock.withLock({ telling ? false : { telling = true; return true }() }) else { return }
        defer { lock.withLock { telling = false } }
        var isMistaken = false
        while let event = try poll() {
            lock.withLock {
                // (An application that takes no events keeps the last ones.)
                if events.count == 4096 { events.removeFirst() }
                events.append(event)
            }
            switch event {
            case .value(let name, let json): lock.withLock { listeners[name] ?? [] }.forEach { $0(json) }
            case .returned(let call): lock.withLock { calls.removeValue(forKey: call) }?.resume()
            case .dead(let why): end(LilyFrameError(status: .panic, message: why))
            case .diagnostic(let said) where watch:
                if said.severity == "error" { isMistaken = true }
                warn("\(said)")
            // (A build that fails is told by its mistakes, then as a whole.)
            case .loadFailed(let why) where watch && !isMistaken, .console(.error, let why) where watch: warn(why)
            default: break
            }
        }
    }
}

func warn(_ text: String) { FileHandle.standardError.write(Data("\(text)\n".utf8)) }
