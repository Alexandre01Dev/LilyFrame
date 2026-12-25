// Pages of the web, from small servers of the check's own on 127.0.0.1.
import AppKit
import LilyFrameEmbed
import SwiftUI

private let redPage = """
    <!doctype html><title>Shop</title><body style="margin:0;background:#c80000" onclick="
    document.body.style.background = '#00c800'; fetch('/clicked')"><script>window.lilyframe && fetch('/given')</script>
    """

/// The same page at every address, and what was asked for. Two of them are two sites.
private final class Shop: @unchecked Sendable {
    private let page: String
    private let listening = socket(AF_INET, SOCK_STREAM, 0)
    private let lock = NSLock()
    private var paths: [String] = []
    private(set) var port: UInt16 = 0
    var asked: [String] { lock.withLock { paths } }
    var origin: String { "http://127.0.0.1:\(port)" }

    init(_ page: String) {
        self.page = page
        var place = sockaddr_in()
        (place.sin_family, place.sin_addr.s_addr) = (sa_family_t(AF_INET), inet_addr("127.0.0.1"))
        var size = socklen_t(MemoryLayout<sockaddr_in>.size)
        let isThere = withUnsafeMutablePointer(to: &place) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                bind(listening, $0, size) == 0 && listen(listening, 16) == 0 && getsockname(listening, $0, &size) == 0
            }
        }
        check(isThere, "the check's own server: \(String(cString: strerror(errno)))")
        port = UInt16(bigEndian: place.sin_port)
        Thread.detachNewThread { [self] in serve() }
    }

    func end() {
        shutdown(listening, SHUT_RDWR)
        close(listening)
    }

    private func serve() {
        while true {
            let visitor = accept(listening, nil, nil)
            if visitor < 0 { return }
            defer { close(visitor) }
            var on: Int32 = 1
            setsockopt(visitor, SOL_SOCKET, SO_NOSIGPIPE, &on, socklen_t(MemoryLayout<Int32>.size))
            var (request, bytes) = ("", [UInt8](repeating: 0, count: 4096))
            while !request.contains("\r\n\r\n") {
                let count = read(visitor, &bytes, bytes.count)
                if count <= 0 { break }
                request += String(decoding: bytes[..<count], as: UTF8.self)
            }
            // ("GET /shop?q=1 HTTP/1.1")
            let path = request.split(separator: " ").dropFirst().first.map(String.init) ?? ""
            lock.withLock { paths.append(path) }
            let head = "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: \(page.utf8.count)"
            _ = "\(head)\r\nConnection: close\r\n\r\n\(page)".withCString { write(visitor, $0, strlen($0)) }
        }
    }
}

private let red = [0xc8, 0, 0, 0xff], green = [0, 0xc8, 0, 0xff], place = CGPoint(x: 150, y: 100)

func web() throws {
    let shop = Shop(redPage)
    defer { shop.end() }
    let shown = "\(shop.origin)/shop?q=%C3%A9#top", address = "HTTP\(shown.dropFirst(4))"
    let url = URL(string: address)!, nobody = URL(string: "http://127.0.0.1:1/")!
    let page = try LilyFrame(options(480, 400))
    do { try page.open(url) } catch let error as LilyFrameError {
        check(error.status == .unsupported, "\(error)")
        return print("  not checked further: \(error.message)")
    }
    var events: [LilyFrame.Event] = []
    func hear() throws { while let event = try page.nextEvent() { events.append(event) } }
    var picture = LilyFrame.Picture()
    func seen(_ point: CGPoint) throws -> [Int] {
        try page.wait(until: .idle, timeout: 20)
        try page.refresh(&picture)
        return color(picture, point)
    }
    try page.wait(until: .loaded, timeout: 60)
    try hear()
    check(events.contains(.address(shown)), "its address: \(events)")
    check(events.contains(.loaded(title: "Shop", again: false)), "its title: \(events)")
    same(page.address, shown)
    same(try seen(place), red)
    try page.set("secret", 1)
    for what in [LilyFrame.Pointer.moved, .down(.left), .up(.left)] { try page.pointer(what, at: place) }
    wait(for: "the answer to a click") { (try? seen(place)) == green && shop.asked.contains("/clicked") }
    try hear()
    let isTold = events.contains {
        if case .console(_, let line) = $0 { line.contains("nothing of the application's") } else { false }
    }
    check(isTold && !shop.asked.contains("/given"), "something of the program's reaches it: \(shop.asked) \(events)")
    try page.open(site.appendingPathComponent("index.html"))
    try page.wait(until: .loaded, timeout: 20)
    same(try seen(inButton), button)
    same(page.address, "")
    try page.open(nobody)
    fails(.loadFailed) { try page.wait(until: .loaded, timeout: 60) }
    events = []
    try hear()
    check(events.contains { if case .loadFailed(let why) = $0 { why.contains("127.0.0.1") } else { false } }, "no reason: \(events)")
    try page.close()

    try webView(url, shown)
    webInSwiftUI(url, shown)

    let other = Shop(boundSite), mine = Shop(boundSite.replacingOccurrences(of: "AWAY", with: "\(other.origin)/away"))
    defer { [other, mine].forEach { $0.end() } }
    for threaded in [false, true] {
        print("a site bound to the program" + (threaded ? ", on a thread of the library's" : ""))
        try bound(mine.origin, "\(other.origin)/away", threaded)
        same(other.asked.filter { $0 == "/bound" }, [])
        try leaving("\(mine.origin)/shop", threaded)
    }
    try unlucky(mine.origin)
    print("a site bound to the program, in SwiftUI")
    boundInSwiftUI(mine.origin, "\(other.origin)/away")
}

private let boundSite = """
    <!doctype html><title>Bound</title><body style="margin:0">
    <button style="position:absolute;left:0;top:0;width:100px;height:100px">Buy</button>
    <a href="AWAY" style="position:absolute;left:0;top:200px;width:100px;height:100px">Away</a>
    <script>
    const L = globalThis.lilyframe;
    if (L) {
        fetch('/bound');
        L.provide({ twice: (n) => n * 2 });
        L.onmessage = (m) => L.postMessage({ echo: m });
        document.querySelector('button').onclick = () => L.app.buy('Sword', 2).then((v) => L.postMessage(v));
    }
    </script>
    """

private struct Left: Codable { var left: Int }
private struct Secret: LocalizedError { let errorDescription: String? = "/a/file" }

private func press(_ page: LilyFrame, _ x: CGFloat, _ y: CGFloat) throws {
    for what in [LilyFrame.Pointer.moved, .down(.left), .up(.left)] { try page.pointer(what, at: CGPoint(x: x, y: y)) }
}

private func bound(_ origin: String, _ away: String, _ threaded: Bool) throws {
    var asked = options(480, 400)
    asked.threaded = threaded
    let page = try LilyFrame(asked)
    let bought = Told(), golds = Told()
    /// The next event that is so; the ones before it are passed over.
    func heard(_ what: String, line: Int = #line, _ isIt: (LilyFrame.Event) -> Bool) throws {
        var others: [LilyFrame.Event] = [], isThere = false
        wait(for: what, line: line) {
            try? page.wait(until: .idle, timeout: 0.02)
            while !isThere, let event = try? page.nextEvent() {
                isThere = isIt(event)
                others.append(event)
            }
            return isThere
        }
        if !isThere { print("  in place of \(what): \(others)") }
    }
    try page.define("buy") { (item: String, count: Int) in
        bought.tell("\(count) \(item)")
        return Left(left: 3)
    }
    try page.define("fail") { () throws -> Int in throw Secret() }
    try page.define("own") { bought.tell("own") }
    page.onChange(of: "gold") { (gold: Int) in golds.tell("\(gold)") }
    try page.allow(origin, functions: ["buy", "fail"], values: ["gold"])
    try page.open(URL(string: "\(origin)/shop")!)
    try page.set("gold", 40)
    try page.set("secret", 1)
    try heard("the site") { if case .loaded = $0 { true } else { false } }
    same(try page.call("twice", 21), 42)
    try press(page, 50, 50)
    try heard("the site's purchase") { $0 == .message(#"{"left":3}"#) }
    same(bought.list, ["2 Sword"])
    try page.post(["a", "b"])
    try heard("a message, there and back") { $0 == .message(#"{"echo":["a","b"]}"#) }
    // (The value that is named, and no other.)
    same(try page.run("[lilyframe.values.gold, 'secret' in lilyframe.values, location.pathname].join()", origin: origin), "40,false,/shop")
    try page.run("lilyframe.values.gold = 7")
    try heard("a value the site writes") { $0 == .value(name: "gold", json: "7") }
    same(golds.list, ["7"])
    same(try page.get("gold"), 7)
    says("own") { let _: Int = try page.run("lilyframe.app.own()") }
    same(try page.run("lilyframe.app.fail().catch((e) => e.message)"), "fail failed")
    try heard("why, for the program") { if case .console(.error, let why) = $0 { why.contains("/a/file") } else { false } }
    fails(.nothing) { let _: Int = try page.run("1", origin: away.replacingOccurrences(of: "/away", with: "")) }
    check(try !page.canGoBack && !page.go(.back), "somewhere to go back to")
    if !threaded {
        finish(page) {
            let title: String = try await page.run("Promise.resolve(document.title)", origin: origin)
            same(title, "Bound")
        }
    }

    // The user follows a link: what the program says before it has taken where to is not for that page.
    try press(page, 50, 250)
    var why = ""
    wait(for: "the other page") {
        do { let _: Int = try page.call("twice", 1) } catch { why = "\(error)" }
        return !why.isEmpty
    }
    check(why.contains("replaced"), why)
    same(page.address, "\(origin)/shop")
    try heard("where it is") { $0 == .address(away) }
    check(page.address == away && page.canGoBack && !page.canGoForward, "whose page it is, and a way back")
    fails(.nothing) { let _: Int = try page.run("1", origin: origin) }
    same(try page.run("typeof lilyframe"), "undefined")
    check(try page.go(.back), "nowhere to go back to")
    try heard("the way back") { $0 == .address("\(origin)/shop") }
    check(page.canGoForward, "no way forward")
    same(try page.call("twice", 4), 8)

    // (A name with a space in it would be two, and the site would have what is meant for the application's own pages.)
    fails(.invalidArgument) { try page.allow(origin, functions: ["buy own"]) }
    fails(.invalidArgument) { try page.allow(origin, values: ["gold secret"]) }
    let _: Int = try page.run("lilyframe.values.gold = 8; lilyframe.postMessage('still'); 0")
    try page.wait(until: .idle, timeout: 20)
    try page.allow(origin.replacingOccurrences(of: "http://127.0.0.1", with: "HTTP://127.1"), functions: ["buy", "fail"])
    var words: [LilyFrame.Event] = []
    while let event = try page.nextEvent() { words.append(event) }
    check(words.contains(.message(#""still""#)) && !words.contains(.value(name: "gold", json: "8")),
          "a value the site is not given any more is heard, or its messages are not: \(words)")

    let _: Int = try page.run("lilyframe.postMessage('late'); 0")
    try page.wait(until: .idle, timeout: 20)
    try page.disallow(origin)
    while let event = try page.nextEvent() { check(event != .message(#""late""#), "a site that has nothing any more is heard") }
    fails(.callFailed) { let _: Int = try page.call("twice", 4) }
    fails(.invalidArgument) { try page.allow("\(origin)/shop") }
    try page.open(site.appendingPathComponent("index.html"))
    try heard("the application's page after it") { $0 == .address("") }
    check(page.address.isEmpty && !page.canGoBack, "a page of the application's own has an address")
    try page.close()
}

/// A call that comes as an event, whose page leaves before the answer.
private func leaving(_ shop: String, _ threaded: Bool) throws {
    var asked = options(480, 400)
    asked.threaded = threaded
    let page = try LilyFrame(asked)
    defer { try? page.close() }
    try page.allow(String(shop.dropLast(5)), functions: ["ask"])
    func ask() throws -> UInt32 {
        var number: UInt32?
        wait(for: "a call as an event") {
            try? page.wait(until: .idle, timeout: 0.02)
            while number == nil, let event = try? page.nextEvent() {
                if case .call("ask", _, let ask) = event { number = ask }
            }
            return number != nil
        }
        return number ?? 0
    }
    try page.open(URL(string: shop)!)
    try page.wait(until: .loaded, timeout: 60)
    while try page.nextEvent() != nil {}
    let call = "lilyframe.app.ask().catch(() => 0); 0"
    let _: Int = try page.run(call)
    let waits = try ask()
    fails(.invalidArgument) { try page.answer(waits, .success("no JSON")) }
    let _: Int = try page.run(call)
    let left = try ask()
    check(try page.go(.reload), "it was not loaded again")
    try page.wait(until: .loaded, timeout: 60)
    while try page.nextEvent() != nil {}
    try page.answer(left, .success("1"))

    // One that waits here, for a function the site is not given any more, fails there.
    let _: Int = try page.run("window.why = ''; lilyframe.app.ask().catch((e) => { why = e.message }); 0")
    try page.wait(until: .idle, timeout: 20)
    try page.allow(String(shop.dropLast(5)))
    wait(for: "the end of a call that is taken back") { (try? page.run("why")) == "ask failed" }
}

/// What a site, or two pages at once, may do to the application's thread.
private func unlucky(_ origin: String) throws {
    var asked = options(100, 100)
    asked.threaded = true

    // A site that changes values without end, faster than the application listens.
    let endless = Shop("""
        <script>
        let i = 0;
        setInterval(() => { for (const end = Date.now() + 5; Date.now() < end;) lilyframe.values['v' + i++ % 500] = i; }, 0);
        </script>
        """)
    defer { endless.end() }
    let talks = try LilyFrame(asked)
    let names = (0..<500).map { "v\($0)" }
    var heard = 0
    for name in names {
        talks.onChange(of: name) { (_: Int) in
            heard += 1
            usleep(500)
            if heard == 20_000 { try? talks.close() }
        }
    }
    try talks.allow(endless.origin, values: names)
    try talks.open(URL(string: endless.origin)!)
    try talks.wait(until: .loaded, timeout: 60)
    try? talks.wait(until: .idle, timeout: 0.1)
    check(heard > 0 && heard < 20_000, "a site that talks without end holds the application")
    try talks.close()

    // The same in a view, by messages: the application's own turns come between.
    let chatty = Shop("<script>setInterval(() => { try { for (;;) lilyframe.postMessage(1); } catch {} }, 0)</script>")
    defer { chatty.end() }
    let view = try LilyFrameView.make(frame: NSRect(x: 0, y: 0, width: 100, height: 100))
    var count = 0
    view.onEvent = { event in
        guard case .message = event else { return }
        count += 1
        usleep(200)
        if count == 30_000 { try? view.page.close() }
    }
    try view.page.allow(chatty.origin)
    try view.page.open(URL(string: chatty.origin)!)
    wait(for: "the site that talks without end") { count > 0 }
    for _ in 0..<3 {
        var isTurn = false
        Timer.scheduledTimer(withTimeInterval: 0.01, repeats: false) { _ in isTurn = true }
        wait(for: "a turn of the application's") { isTurn }
    }
    check(count < 30_000, "a site that talks without end holds the main thread")
    try view.page.close()

    // A function given again by another page's, while the one before runs: the last one counts.
    let first = try LilyFrame(asked), second = try LilyFrame(asked)
    let runs = DispatchSemaphore(value: 0), ends = DispatchSemaphore(value: 0), told = Told()
    try first.define("buy") { () -> String in
        runs.signal()
        _ = ends.wait(timeout: .now() + 20)
        return "old"
    }
    try second.define("buy") { () -> String in
        do { try first.define("buy") { "new" } } catch { told.tell("\((error as? LilyFrameError)?.status == .busy)") }
        return ""
    }
    for page in [first, second] {
        try page.allow(origin, functions: ["buy"])
        try page.open(URL(string: "\(origin)/shop")!)
        try page.wait(until: .loaded, timeout: 60)
        while try page.nextEvent() != nil {}
        try page.run("lilyframe.app.buy()")
        if page === first { check(runs.wait(timeout: .now() + 20) == .success, "the function does not run") }
    }
    wait(for: "the function given again") { told.list == ["true"] }
    ends.signal()
    same(try first.run("lilyframe.app.buy()"), "new")
    try first.close()
    try second.close()
}

private func boundInSwiftUI(_ origin: String, _ away: String) {
    var address = "", ways = [false, false], calls: [Int] = [], shown: LilyFrame?
    let bought = Told()
    let interface = LilyFramePage(
        file: URL(string: "\(origin)/shop")!, address: Binding(get: { address }, set: { address = $0 }),
        canGoBack: Binding(get: { ways[0] }, set: { ways[0] = $0 }), canGoForward: Binding(get: { ways[1] }, set: { ways[1] = $0 })
    ) { page in
        try page.set("gold", 40)
    } bind: { page in
        shown = page
        try page.define("buy") { (item: String, count: Int) in
            bought.tell("\(count) \(item)")
            return Left(left: 3)
        }
        try page.allow(origin, functions: ["buy"], values: ["gold"])
    }
    let host = NSHostingView(rootView: interface.frame(width: 480, height: 400))
    host.frame = NSRect(x: 0, y: 0, width: 480, height: 400)
    let around = window(of: host)
    host.layoutSubtreeIfNeeded()
    wait(for: "the address in SwiftUI") { address == "\(origin)/shop" }
    guard let shown else { return check(false, "bind gave no page") }
    _ = Task { @MainActor in calls = [try await shown.call("twice", 21), try await shown.run("lilyframe.values.gold", origin: origin)] }
    wait(for: "the site's function, and a script") { calls == [42, 40] }
    try? press(shown, 50, 50)
    wait(for: "the site's purchase") { bought.list == ["2 Sword"] }
    try? press(shown, 50, 250)
    wait(for: "a way back") { address == away && ways == [true, false] }
    // (Calls made on another thread, while this one takes the page's events.)
    let answers = Told()
    Thread.detachNewThread {
        for _ in 0..<50 { answers.tell((try? shown.run("typeof lilyframe") as String) ?? "nothing") }
    }
    check((try? shown.go(.back)) == true, "nowhere to go back to")
    wait(for: "the way back") { address == "\(origin)/shop" && ways == [false, true] }
    wait(for: "the calls of another thread") { answers.list.count == 50 }
    around.contentView = nil
}

private func webView(_ url: URL, _ shown: String) throws {
    let view = try LilyFrameView.make(frame: NSRect(x: 0, y: 0, width: 480, height: 400))
    view.pictureScale = 1
    var addresses: [String] = []
    let watch = view.observe(\.address, options: .new) { _, change in addresses.append(change.newValue ?? "?") }
    defer { watch.invalidate() }
    try view.page.open(url)
    wait(for: "a page of the web in a view") { view.layer?.contents != nil && color(view, place) == red }
    for what in [LilyFrame.Pointer.moved, .down(.left), .up(.left)] { try view.page.pointer(what, at: place) }
    wait(for: "its answer to a click") { color(view, place) == green }
    try view.page.open(site.appendingPathComponent("index.html"))
    wait(for: "the application's page after it") { color(view, inButton) == button && view.address.isEmpty }
    same(addresses, [shown, ""])
    try view.page.close()
}

private func webInSwiftUI(_ url: URL, _ shown: String) {
    var address = "typed", failures: [String] = []
    let binding = Binding(get: { address }, set: { address = $0 })
    func show(_ url: URL) -> NSWindow {
        let page = LilyFramePage(file: url, address: binding, onEvent: { _, event in
            if case .loadFailed(let why) = event { failures.append(why) }
        })
        let host = NSHostingView(rootView: page.frame(width: 480, height: 400))
        host.frame = NSRect(x: 0, y: 0, width: 480, height: 400)
        let around = window(of: host)
        host.layoutSubtreeIfNeeded()
        return around
    }
    let site = show(url)
    wait(for: "the address in SwiftUI") { address == shown }
    site.contentView = nil
    // (Refused at once: neither an address of the web nor a path.)
    let other = show(URL(string: "ftp://127.0.0.1/")!)
    wait(for: "the reason in SwiftUI") { failures.contains { $0.contains("ftp://127.0.0.1/") } }
    other.contentView = nil
}
