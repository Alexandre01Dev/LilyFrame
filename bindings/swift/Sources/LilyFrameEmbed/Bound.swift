import CLilyFrameEmbed
import Foundation

/// A page of the application's own, there and drawn: `Page(file:)` with a `.fletx` page and its `.moss` styles, or an `.html`
/// one. The error says why it cannot be there, with the file, the line and the column. `file` may be an address of the web too,
/// `URL(string: "https://example.com")`.
public final class Page: LilyFrame, @unchecked Sendable {
    public init(file: URL, _ options: Options = Options()) throws {
        try super.init(options)
        try open(file)
        try start()
    }

    /// The same from texts, the page first: `["hud.fletx": "…", "hud.moss": "…"]`.
    public init(sources: KeyValuePairs<String, String>, _ options: Options = Options()) throws {
        try super.init(options)
        try open(sources: sources)
        try start()
    }
}

/// A Froglet script without a page (`.flet`): rules, tools, mods. What a page has, but no picture. The thread that opens it
/// runs it, inside `call`, `update()` and the waits.
public final class Script: LilyFrame, @unchecked Sendable {
    /// `watch`: it is loaded again, its values kept, when its files are saved.
    public init(file: URL, watch: Bool = false) throws {
        try super.init(Script.options(watch))
        try open(file)
        try start()
    }

    /// The same from texts, the script first.
    public init(sources: KeyValuePairs<String, String>) throws {
        try super.init(Script.options(false))
        try open(sources: sources)
        try start()
    }

    private static func options(_ watch: Bool) -> Options {
        var options = Options()
        (options.width, options.height, options.watch) = (1, 1, watch)
        return options
    }
}

/// What a page and the application share, by its name. What a Froglet page declares is checked at each call, names and types:
/// the error names the nearest one. Values are `Codable`; the methods that say `json` take and give the text itself.
extension LilyFrame {
    // MARK: Values

    /// Gives the page a value. The one it has already costs nothing.
    public func set(_ name: String, _ value: some Encodable) throws { try set(name, json: encode(value)) }

    /// The last value, the application's or the page's.
    public func get<T: Decodable>(_ name: String, as type: T.Type = T.self) throws -> T { try decode(json(name), name) }

    public func set(_ name: String, json: String) throws {
        try check(f.view_set(id, name, json, UInt32(clamping: json.utf8.count)))
    }

    public func json(_ name: String) throws -> String {
        let (status, json) = read { f.view_get(id, name, $0, $1, &$2) }
        guard try check(status) else {
            throw LilyFrameError(status: .invalidArgument, message: "\(name) has no value: the page has not given one")
        }
        return json
    }

    /// Calls `listener` when the page changes a value: from `update()`, `nextEvent()` and the waits, which a view makes on the
    /// main thread. What the application sets itself is not told; a value of another type goes to the standard error.
    public func onChange<T: Decodable>(of name: String, _ listener: @escaping (T) -> Void) {
        heard.listen(name) { json in
            do { listener(try decode(json, name)) } catch { warn("\(error)") }
        }
    }

    // MARK: The page's functions

    /// Calls a function of the page's: `let health: Int = try page.call("heal", 10)`. It waits for the answer, 10 seconds at
    /// most. Not from a function the page is calling: `send`.
    public func call<T: Decodable>(_ function: String, _ arguments: any Encodable..., as type: T.Type = T.self) throws -> T {
        try decode(call(function, json: list(arguments)), function)
    }

    /// The same without holding the thread: the answer comes with the page's events, which a view takes, or the application's
    /// own loop with `update()` or `nextEvent()`.
    public func call<T: Decodable>(
        _ function: String, _ arguments: any Encodable..., as type: T.Type = T.self
    ) async throws -> T {
        let arguments = try list(arguments)
        let call = try await heard.wait { try start(function, arguments) }
        return try decode(result(call, 0), function)
    }

    /// The same without an answer; a failure is told on the page's console.
    public func send(_ function: String, _ arguments: any Encodable...) throws { try send(function, json: list(arguments)) }

    /// `json`: the arguments, an array. The answer, in JSON.
    public func call(_ function: String, json: String) throws -> String { try result(start(function, json), 10) }

    public func send(_ function: String, json: String) throws {
        try check(f.view_call(id, function, json, UInt32(clamping: json.utf8.count), nil))
    }

    private func start(_ function: String, _ arguments: String) throws -> UInt32 {
        var call: UInt32 = 0
        try check(f.view_call(id, function, arguments, UInt32(clamping: arguments.utf8.count), &call))
        return call
    }

    private func result(_ call: UInt32, _ timeout: TimeInterval) throws -> String {
        // (Asked for again with more room, it is there.)
        let (status, json) = read { f.view_result(id, call, milliseconds(timeout), $0, $1, &$2) }
        let answer = Result { try check(status) }
        try hear()
        _ = try answer.get()
        return json
    }

    // MARK: The application's functions

    /// Gives the page a function by its name: `page.define("price") { (item: String) in prices[item] ?? 0 }`. It runs inside
    /// the page's turn, on the thread that runs the page: the library's own under a `LilyFrameView`. An error it throws is
    /// thrown where the page called. The page keeps it, and what it keeps, until the page ends or `undefine`: if it needs
    /// the page itself, `[weak page]`.
    public func define<each A: Decodable, R: Encodable>(
        _ name: String, _ function: @escaping @Sendable (repeat each A) throws -> R
    ) throws {
        try defineJSON(name) { json in
            var given = try Arguments(json)
            let arguments = (repeat try given.next((each A).self))
            try given.end()
            return try encode(function(repeat each arguments))
        }
    }

    /// The same without an answer.
    public func define<each A: Decodable>(_ name: String, _ function: @escaping @Sendable (repeat each A) throws -> Void) throws {
        try defineJSON(name) { json in
            var given = try Arguments(json)
            let arguments = (repeat try given.next((each A).self))
            try given.end()
            try function(repeat each arguments)
            return "null"
        }
    }

    /// The same with an answer that comes later: the page goes on until then. (A Froglet function that is not `async` cannot
    /// wait: the page is told so by an error.)
    public func define<each A: Decodable, R: Encodable>(
        _ name: String, _ function: @escaping @Sendable (repeat each A) async throws -> R
    ) throws {
        try defineLater(name, answers: true) { json in
            var given = try Arguments(json)
            let arguments = (repeat try given.next((each A).self))
            try given.end()
            return { try encode(await function(repeat each arguments)) }
        }
    }

    /// The same without an answer: `{ (item: String) in await bag.use(item) }`.
    public func define<each A: Decodable>(
        _ name: String, _ function: @escaping @Sendable (repeat each A) async throws -> Void
    ) throws {
        try defineLater(name, answers: false) { json in
            var given = try Arguments(json)
            let arguments = (repeat try given.next((each A).self))
            try given.end()
            return {
                try await function(repeat each arguments)
                return "null"
            }
        }
    }

    /// The same with JSON: the arguments, an array, and the answer. (A name of its own: Swift passes over the label of a closure
    /// written after the call, and would take this one for any function from a String to a String.)
    public func defineJSON(_ name: String, _ function: @escaping @Sendable (String) throws -> String) throws {
        try give(name) { arguments, reply in reply.give(Result { try function(arguments) }) }
    }

    /// Takes a function back: it is not called any more.
    public func undefine(_ name: String) throws {
        try check(f.view_define(id, name, nil, nil))
        kept.takeUnretainedValue().put(name, nil)
    }

    /// Answers `Event.call`: in JSON, or by an error. When the page that asked has left since, nobody is told, and that is no error.
    public func answer(_ ask: UInt32, _ answer: Result<String, Error>) throws {
        do { try check(tell(f, id, ask, answer)) } catch let refused as LilyFrameError where refused.status == .invalidArgument {
            // (Refused as it is, or because nobody waits for it: a page that still waits takes this in its place.)
            if tell(f, id, ask, .failure(refused)) == LFE_OK { throw refused }
        }
    }

    private func defineLater(
        _ name: String, answers: Bool, _ prepare: @escaping @Sendable (String) throws -> @Sendable () async throws -> String
    ) throws {
        let (f, id) = (f, id)
        try give(name) { arguments, reply in
            do {
                let run = try prepare(arguments)
                let ask = reply.later()
                if ask == nil, answers {
                    return reply.give(.failure(Failure("\(name) answers later, and the page waits for it or wants no answer")))
                }
                Task {
                    let answer: Result<String, Error>
                    do { answer = .success(try await run()) } catch { answer = .failure(error) }
                    if let ask {
                        // (Refused when it is too long, and when the page is gone: then nobody waits for it any more.)
                        do { try LilyFrame.check(tell(f, id, ask, answer), f) } catch { _ = tell(f, id, ask, .failure(error)) }
                    } else if case .failure(let error) = answer {
                        warn("\(name): \(sentence(error))")
                    }
                }
            } catch {
                reply.give(.failure(error))
            }
        }
    }

    private func give(_ name: String, _ function: @escaping Kept.Function) throws {
        let kept = kept.takeUnretainedValue()
        kept.put(name, function)
        do {
            try check(f.view_define(id, name, callKept, self.kept.toOpaque()))
        } catch {
            // (Busy: the page has it, and the one before still runs.)
            if (error as? LilyFrameError)?.status != .busy { kept.put(name, nil) }
            throw error
        }
    }

    // MARK: A page of the web

    /// Gives a site these functions, by the names `define` gave them, these values, by those of `set`, and messages: its pages
    /// have the `lilyframe` object of an own page for them, and for nothing else. Any other site has nothing.
    ///
    ///     try page.define("open") { (sample: String) in await editor.open(sample) }
    ///     try page.allow("https://docs.example.com", functions: ["open"], values: ["theme"])
    ///
    /// Any script the site loads speaks for it: give it small functions, and check what they are given. A value it writes is
    /// read by `get` while it is there, and is as true as the site wants: keep what counts in the application.
    ///
    /// `origin`: "https://docs.example.com", or "https://*.example.com" for every site under that one; the last call for one
    /// counts.
    public func allow(_ origin: String, functions: [String] = [], values: [String] = []) throws {
        // (A name with a space in it would be two.)
        if let wrong = (functions + values).first(where: { $0.isEmpty || $0.contains(where: \.isWhitespace) }) {
            throw LilyFrameError(status: .invalidArgument, message: "\"\(wrong)\" is not the name of a function or of a value")
        }
        try bind(origin, Heard.Given(functions: Set(functions), values: Set(values)))
    }

    /// Takes back all that `allow` gave: once this returns, no function runs for the site and nothing it said comes.
    public func disallow(_ origin: String) throws {
        try bind(origin, nil)
    }

    private func bind(_ origin: String, _ given: Heard.Given?) throws {
        let names = (given?.functions.joined(separator: " "), given?.values.joined(separator: " "))
        let answer = Result { try check(f.view_allow(id, origin, names.0, names.1)) }
        // (Busy: it is done, and a function that is taken back still runs.)
        if case .failure(let error as LilyFrameError) = answer, error.status != .busy { throw error }
        for ask in heard.give(origin, given) {
            _ = tell(f, id, ask, .failure(Failure("the application does not give it to this site any more")))
        }
        _ = try answer.get()
    }

    /// Runs a script in the page of the web there, and waits for its last value, as untrue as the site wants:
    /// `let title: String = try page.run("document.title")`. It needs no `allow`. With an origin, the script is for that site
    /// alone: when another page is there, it is not run, and the error is `.nothing`.
    public func run<T: Decodable>(_ script: String, origin: String? = nil, as type: T.Type = T.self) throws -> T {
        try decode(result(start(script, for: origin), 10), "the script")
    }

    /// The same without holding the thread, as `call`.
    public func run<T: Decodable>(_ script: String, origin: String? = nil, as type: T.Type = T.self) async throws -> T {
        let call = try await heard.wait { try start(script, for: origin) }
        return try decode(result(call, 0), "the script")
    }

    /// The same without an answer; a failure is told on the page's console.
    public func run(_ script: String, origin: String? = nil) throws { try start(script, for: origin, nil) }

    private func start(_ script: String, for origin: String?) throws -> UInt32 {
        var call: UInt32 = 0
        try start(script, for: origin, &call)
        return call
    }

    private func start(_ script: String, for origin: String?, _ call: UnsafeMutablePointer<UInt32>?) throws {
        let status = f.view_run(id, origin, script, UInt32(clamping: script.utf8.count), call)
        guard try check(status) else {
            let (_, why) = read { f.last_error($0, $1, &$2) }
            throw LilyFrameError(status: .nothing, message: why)
        }
    }

    // MARK: Styles, and what the page is

    /// Changes a MOSS token ("color.accent") or a CSS custom property ("--accent"); nil gives it back its own value.
    public func setStyle(_ name: String, _ value: String?) throws { try check(f.view_style(id, name, value)) }

    /// What a Froglet page shares, with its types and its comments, in JSON; nil for another page.
    public func describe() throws -> String? {
        let (status, json) = read { f.view_describe(id, $0, $1, &$2) }
        return try check(status) ? json : nil
    }

    func hear() throws { try heard.hear(poll) }

    /// Waits for the page just opened. (A mistake is this error alone: `hear` would write it too.)
    func start() throws {
        try check(f.view_wait(id, Milestone.loaded.rawValue, 60_000))
        try hear()
    }
}

private func tell(_ f: lilyframe_functions, _ view: lfe_view, _ ask: UInt32, _ answer: Result<String, Error>) -> UInt32 {
    switch answer {
    case .success(let json): f.view_answer(view, ask, json, UInt32(clamping: json.utf8.count), nil)
    case .failure(let error): f.view_answer(view, ask, nil, 0, sentence(error))
    }
}

// MARK: - JSON

private struct Failure: LocalizedError {
    let errorDescription: String?
    init(_ text: String) { errorDescription = text }
}

private func encode(_ value: some Encodable) throws -> String { String(decoding: try JSONEncoder().encode(value), as: UTF8.self) }

private func decode<T: Decodable>(_ json: String, _ name: String) throws -> T {
    do {
        return try JSONDecoder().decode(T.self, from: Data(json.utf8))
    } catch {
        throw LilyFrameError(status: .invalidArgument, message: "\(name): \(json.prefix(200)) is no \(T.self)")
    }
}

/// The arguments of a call of the application's.
private func list(_ arguments: [any Encodable]) throws -> String {
    struct List: Encodable {
        let items: [any Encodable]
        func encode(to encoder: Encoder) throws {
            var list = encoder.unkeyedContainer()
            for item in items { try list.encode(item) }
        }
    }
    return try encode(List(items: arguments))
}

/// The arguments of a call of the page's, taken one after the other.
private struct Arguments: Decodable {
    private var list: UnkeyedDecodingContainer

    init(from decoder: Decoder) throws { list = try decoder.unkeyedContainer() }
    init(_ json: String) throws { self = try JSONDecoder().decode(Arguments.self, from: Data(json.utf8)) }

    mutating func next<T: Decodable>(_ type: T.Type) throws -> T {
        do {
            // (One left out is null.)
            return try list.isAtEnd ? JSONDecoder().decode(T.self, from: Data("null".utf8)) : list.decode(T.self)
        } catch {
            throw Failure("argument \(list.currentIndex + 1) is no \(T.self)")
        }
    }

    /// (JavaScript gives null for an argument that was left out.)
    mutating func end() throws {
        let count = list.currentIndex
        while !list.isAtEnd {
            guard try list.decodeNil() else { throw Failure("too many arguments for a function of \(count)") }
        }
    }
}
