import LilyFrameEmbed
import OffScreen
import SwiftUI

/// What the window says of the page, and the way to another one.
@MainActor
final class Visit: ObservableObject {
    /// What is in the address bar: where the page shown really is, until the user types over it.
    @Published var address: String
    @Published var title = "LilyFrame"
    @Published var said = ""
    let first: URL?
    var page: LilyFrame?

    init(_ address: String) { (self.address, first) = (address, Visit.url(address)) }

    private static func url(_ text: String) -> URL? { URL(string: text.contains("://") ? text : "https://\(text)") }

    func go() {
        guard let url = Visit.url(address) else { return said = "\(address) is not an address" }
        said = ""
        // (Where no page of the web is shown, the error says what is missing.)
        do { try page?.open(url) } catch { said = "\(error)" }
    }

    func hear(_ event: LilyFrame.Event) {
        switch event {
        case .loaded(let title, _):
            self.title = title
            if said.hasPrefix("Going to ") { said = "" }
        case .title(let title): self.title = title
        case .navigate(let address): said = "Going to \(address)"
        case .open(let address): said = "The page asks to open \(address)"
        case .loadFailed(let why):
            said = why
            // The page before stays, if there is one: the bar says where it is.
            if let there = page?.address, !there.isEmpty { address = there }
        default: break
        }
    }
}

/// A page of the web under an address bar.
struct Browser: View {
    @ObservedObject var visit: Visit

    var body: some View {
        VStack(spacing: 0) {
            TextField("Address", text: $visit.address).onSubmit(visit.go).padding(6)
            if let first = visit.first {
                LilyFramePage(
                    file: first, address: $visit.address, bind: { visit.page = $0 }, onEvent: { _, event in visit.hear(event) })
            }
            Text(visit.said).lineLimit(1).padding(4)
        }
        .background(.background)
        .navigationTitle(visit.title)
    }
}

private let start = CommandLine.arguments.dropFirst().first.flatMap { $0.hasPrefix("--") ? nil : $0 } ?? "https://example.com"

struct SiteApp: App {
    @StateObject private var visit = Visit(start)

    var body: some Scene {
        WindowGroup { Browser(visit: visit) }.defaultSize(width: 900, height: 660)
    }
}

/// `swift run Site https://example.com` opens it in a window; `swift run Site https://example.com --check site.png` without one, and
/// keeps the picture.
@main
@MainActor
enum Main {
    static func main() {
        run(SiteApp.self) { shown in try shown.show(Browser(visit: Visit(start)), width: 900, height: 660) }
    }
}
