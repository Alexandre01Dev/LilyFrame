// A page bound to a program: HTML, then Froglet when there is a frog.
import AppKit
import LilyFrameEmbed

private let menu = """
    <!doctype html><style>:root{--accent:#f00} body{margin:0;background:var(--accent)}
    button{position:absolute;left:0;top:60px}</style>
    <b data-value="health"></b><button data-call="use" data-with='["Sword"]'>Use</button>
    <script>
    lilyframe.values.level = 3;
    lilyframe.provide({
        heal(amount) { return lilyframe.values.health += amount; },
        async cost(item, count) { return (await lilyframe.app.price(item, count)).gold; },
        greet(name) { return lilyframe.app.greeting(name); },
        fail() { throw new Error("no luck"); },
    });
    </script>
    """

private struct Price: Codable { var gold: Int }
private struct Item: Codable, Equatable { var name: String, count: Int, rank: String }
private struct Hit: Codable, Equatable { var damage: Int, critical: Bool }
private struct Sold: Error, CustomStringConvertible { let description = "sold out" }

/// What functions running anywhere tell the check.
private final class Told: @unchecked Sendable {
    private let lock = NSLock()
    private var all: [String] = []
    func tell(_ text: String) { lock.withLock { all.append(text) } }
    var list: [String] { lock.withLock { all } }
}

/// The call fails, and its error says all of `words`.
private func says(_ words: String..., line: Int = #line, _ call: () throws -> Void) {
    do {
        try call()
        check(false, "no error, where \(words) was due", line: line)
    } catch {
        check(words.allSatisfy("\(error)".contains), "\(error): it does not say \(words)", line: line)
    }
}

private func options(_ width: Int, _ height: Int) -> LilyFrame.Options {
    var options = LilyFrame.Options()
    (options.width, options.height) = (width, height)
    return options
}

/// Runs an asynchronous part to its end, the page's own turns between.
private func finish(_ page: LilyFrame, line: Int = #line, _ part: @escaping @MainActor () async throws -> Void) {
    var failure: Error?, isDone = false
    Task { @MainActor in
        do { try await part() } catch { failure = error }
        isDone = true
    }
    wait(for: "an asynchronous call", line: line) {
        _ = try? page.update()
        return isDone
    }
    failure.map { check(false, "\($0)", line: line) }
}

func boundPage() throws {
    let page = try Page(sources: ["menu.html": menu], options(300, 200))
    var healths: [Int] = []
    page.onChange(of: "health") { healths.append($0) }
    try page.set("health", 10)
    same(try page.call("heal", 5), 15)
    same([try page.get("health"), try page.get("level")], [15, 3])
    try page.wait(until: .idle, timeout: 20)
    same(healths, [15])
    try page.set("bag", [Item(name: "Bow", count: 1, rank: "rare")])
    same(try page.get("bag"), [Item(name: "Bow", count: 1, rank: "rare")])
    try page.send("heal", 1)
    try page.wait(until: .idle, timeout: 20)
    same(try page.call("heal", json: "[4]"), "20")
    same(healths, [15, 16, 20])
    check(try page.describe() == nil, "a page of HTML has no types")

    fails(.callFailed) { _ = try page.call("fail", as: Int.self) }
    says("no luck") { _ = try page.call("fail", as: Int.self) }
    says("nobody") { _ = try page.call("nobody", as: Int.self) }
    says("health: 20 is no String") { _ = try page.get("health", as: String.self) }
    fails(.invalidArgument) { _ = try page.get("nobody", as: Int.self) }
    fails(.invalidArgument) { try page.set("health", json: "[1,") }

    // The program's functions: values, errors, and answers that come later.
    try page.define("price") { (item: String, count: Int?) in Price(gold: item.count * (count ?? 1)) }
    same([try page.call("cost", "Sword"), try page.call("cost", "Sword", 2)], [5, 10])
    try page.define("price") { (item: String) -> Price in throw Sold() }
    says("sold out") { _ = try page.call("cost", "Sword", as: Int.self) }
    try page.define("price") { (item: Int) in item }
    says("argument 1 is no Int") { _ = try page.call("cost", "Sword", as: Int.self) }
    try page.define("price") { Price(gold: 1) }
    says("too many arguments") { _ = try page.call("cost", "Sword", as: Int.self) }
    try page.define("greeting") { (name: String) in "Hello, \(name)" }
    same(try page.call("greet", "Zo\u{e9}"), "Hello, Zo\u{e9}")
    try page.defineJSON("price") { #"{"gold": \#($0.count)}"# }
    same(try page.call("cost", "Bow"), #"["Bow",null]"#.count)
    try page.define("price") { (item: String) in
        try await Task.sleep(nanoseconds: 20_000_000)
        return Price(gold: item.count)
    }
    same(try page.call("cost", "Potion"), 6)
    finish(page) {
        async let shield: Int = page.call("cost", "Shield")
        async let bow: Int = page.call("cost", "Bow")
        let both = try await [shield, bow]
        same(both, [6, 3])
        do {
            let _: Int = try await page.call("fail")
            check(false, "no error from a call that fails")
        } catch { check("\(error)".contains("no luck"), "\(error)") }
    }
    try page.undefine("price")
    try page.send("cost", "Sword")
    try page.wait(until: .idle, timeout: 20)
    var asks: [UInt32?] = []
    while let event = try page.nextEvent() { if case .call("price", #"["Sword",null]"#, let ask) = event { asks.append(ask) } }
    check(asks.count == 1 && asks[0] != nil, "the call is no event: \(asks)")

    // An attribute of the page's, and a style.
    let told = Told()
    try page.define("use") { (item: String) in told.tell(item) }
    for what in [LilyFrame.Pointer.moved, .down(.left), .up(.left)] { try page.pointer(what, at: CGPoint(x: 10, y: 70)) }
    try page.wait(until: .idle, timeout: 20)
    same(told.list, ["Sword"])
    var picture = LilyFrame.Picture()
    for (value, wanted) in [("#00ff00", [0, 255, 0, 255]), (nil, [255, 0, 0, 255])] as [(String?, [Int])] {
        try page.setStyle("--accent", value)
        try page.wait(until: .idle, timeout: 20)
        try page.refresh(&picture)
        same(color(picture, CGPoint(x: 200, y: 150)), wanted)
    }

    // From inside a function: what cannot be done says so.
    try page.define("price") { [weak page] in
        fails(.busy) { try page?.update() }
        fails(.busy) { try page?.close() }
        try page?.set("health", 1)
        return Price(gold: 1)
    }
    same(try page.call("cost"), 1)
    same(try page.get("health"), 1)
}

/// The functions of a page are let go with it, and not before.
func functionsEnd() throws {
    weak var witness: Witness?
    var page: Page? = try Page(sources: ["menu.html": menu], options(300, 200))
    func give(_ name: String) throws {
        let own = Witness()
        witness = own
        try page?.define(name) { _ = own }
    }
    try give("a")
    check(witness != nil, "a function was let go")
    try page?.undefine("a")
    check(witness == nil, "a function taken back is kept")
    try give("b")
    // (A call that waits when its page ends is told so.)
    var why = ""
    Task { @MainActor [page] in
        do { let _: Int = try await page!.call("heal", 1) } catch { why = "\(error)" }
    }
    RunLoop.main.run(until: Date() + 0.05)
    try page?.close()
    wait(for: "the call's end") { why.contains("closed") }
    page = nil
    wait(for: "the functions' end") { witness == nil }
}

/// Under a view, the page is on a thread of the library's.
func boundView() throws {
    let view = try LilyFrameView.make(frame: NSRect(x: 0, y: 0, width: 300, height: 200))
    let told = Told()
    var healths: [Int] = []
    view.page.onChange(of: "health") { (health: Int) in
        check(Thread.isMainThread, "a listener off the main thread")
        healths.append(health)
    }
    try view.page.define("price") { (item: String) in
        told.tell(Thread.isMainThread ? "main" : "own")
        return Price(gold: item.count)
    }
    try view.page.open(sources: ["menu.html": menu])
    try view.page.set("health", 1)
    finish(view.page) {
        let cost: Int = try await view.page.call("cost", "Sword"), health: Int = try await view.page.call("heal", 2)
        same([cost, health], [5, 3])
    }
    wait(for: "the page's change") { healths == [3] }
    same(told.list, ["own"])
    try view.page.close()
}

// MARK: - Froglet

/// The examples' files in a folder of the check's own; nil: there is no frog to build them.
private func copied() throws -> URL? {
    let environment = ProcessInfo.processInfo.environment
    // (An empty one says that there is none.)
    let isThere = environment["LILYFRAME_FROG"].map { !$0.isEmpty }
        ?? (environment["PATH"] ?? "").split(separator: ":").contains { FileManager.default.isExecutableFile(atPath: "\($0)/frog") }
    guard isThere else { return nil }
    let examples = URL(fileURLWithPath: #filePath).appendingPathComponent("../../../../examples").standardizedFileURL
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent("lilyframe-swift-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    for name in ["hud.fletx", "hud.moss", "rules.flet"] {
        try FileManager.default.copyItem(at: examples.appendingPathComponent(name), to: folder.appendingPathComponent(name))
    }
    return folder
}

func froglet() throws {
    guard let folder = try copied() else { return print("  not checked: no frog here ($LILYFRAME_FROG, or on the PATH)") }
    defer { try? FileManager.default.removeItem(at: folder) }
    var wanted = options(300, 260)
    (wanted.transparent, wanted.watch) = (true, true)
    let hud = try Page(file: folder.appendingPathComponent("hud.fletx"), wanted)
    var picture = LilyFrame.Picture()
    /// The colour of the health bar.
    func bar() throws -> [Int] {
        try hud.wait(until: .idle, timeout: 20)
        try hud.refresh(&picture)
        return color(picture, CGPoint(x: 20, y: 49))
    }

    let told = Told()
    try hud.define("price") { (item: String) in item == "Sword" ? 250 : 12 }
    try hud.define("use") { (item: String) in told.tell(item) }
    var healths: [Int] = []
    hud.onChange(of: "health") { healths.append($0) }
    let bag = [Item(name: "Sword", count: 1, rank: "epic"), Item(name: "Potion", count: 5, rank: "common")]
    try hud.set("health", 25)
    try hud.set("items", bag)
    same(try hud.get("items"), bag)
    same(try bar(), [0xf5, 0xa5, 0x24, 0xff])
    same(try hud.call("heal", 50), 75)
    same(try bar(), [0xe5, 0x48, 0x4d, 0xff])
    same(healths, [75])
    try hud.setStyle("color.accent", "#00ff00")
    same(try bar(), [0, 0xff, 0, 0xff])
    try hud.setStyle("color.accent", nil)
    for y in [80.0, 118] {
        for what in [LilyFrame.Pointer.moved, .down(.left), .up(.left)] { try hud.pointer(what, at: CGPoint(x: 40, y: y)) }
    }
    try hud.wait(until: .idle, timeout: 20)
    same(told.list, ["Sword", "Potion"])
    check(try hud.describe()?.contains("List<Item>") == true, "no description")

    says("the page has no value helth: health?") { try hud.set("helth", 1) }
    says("health", "Int") { try hud.set("health", "x") }
    says("items[1]", "count") { try hud.set("items", json: #"[{"name":"Bow","count":1,"rank":"rare"},{"name":"Bow"}]"#) }
    says("heal(amount: Int)") { _ = try hud.call("heal", as: Int.self) }
    says("color.lo", "color.low") { try hud.setStyle("color.lo", "red") }

    // Saved, the page is loaded again and keeps its values.
    func change(_ name: String, _ before: String, _ after: String) throws {
        let file = folder.appendingPathComponent(name)
        let text = try String(contentsOf: file, encoding: .utf8)
        check(text.contains(before), "\(name) has no \(before)")
        try text.replacingOccurrences(of: before, with: after).write(to: file, atomically: true, encoding: .utf8)
    }
    func event(_ what: String, _ isWanted: (LilyFrame.Event) -> Bool) {
        var isThere = false
        wait(for: what) {
            _ = try? hud.update()
            while !isThere, let event = try? hud.nextEvent() { isThere = isWanted(event) }
            return isThere
        }
    }
    let again = { (event: LilyFrame.Event) in if case .loaded(_, again: true) = event { true } else { false } }
    try hud.set("health", 25)
    try change("hud.moss", "#f5a524", "#0000ff")
    event("the new style", again)
    same(try bar(), [0, 0, 0xff, 0xff])
    same(try hud.get("health"), 25)
    try change("hud.fletx", "{health()}", "{helth()}")
    event("the mistake") {
        guard case .diagnostic(let said) = $0 else { return false }
        return said.file.hasSuffix("hud.fletx") && said.line > 1 && said.column > 1 && "\(said)".contains("hud.fletx:\(said.line):")
    }
    same(try hud.call("heal", 1), 26)
    try change("hud.fletx", "{helth()}", "{health()}")
    event("the page mended", again)

    // A script.
    let rules = try Script(file: folder.appendingPathComponent("rules.flet"))
    try rules.define("random") { (_: Int) in 1 }
    same(try rules.call("strike", 10, 3), Hit(damage: 7, critical: false))
    try rules.define("random") { (_: Int) in 0 }
    try rules.set("level", 2)
    same(try rules.call("strike", 10, 3), Hit(damage: 34, critical: true))
    same([try rules.call("levelUp"), try rules.get("level")], [3, 3])
    // (The script waits for the dice: they cannot come later.)
    try rules.define("random") { (_: Int) async in 1 }
    says("random answers later") { _ = try rules.call("strike", 10, 3, as: Hit.self) }
    says("half.flet:2:12", "off") {
        _ = try Script(sources: ["half.flet": "export fun half(of: Int): Int {\n    return off / 2;\n}\n"])
    }
}
