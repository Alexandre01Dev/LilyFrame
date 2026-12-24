import LilyFrameEmbed
import OffScreen
import SwiftUI

/// What counts is here, not in the site: what a thing costs, and the purse.
@MainActor
final class Shop: ObservableObject {
    @Published var gold = 100
    @Published var said = "Nothing bought yet"
    private var prices = ["Potion": 12, "Sword": 90]
    weak var page: LilyFrame?

    func buy(_ item: String) throws -> String {
        // (The site may send anything: a name is looked up.)
        guard let price = prices[item] else { throw NotSold(item: item) }
        guard price <= gold else { return "Not enough gold" }
        gold -= price
        said = "\(item) bought for \(price), \(gold) gold left"
        return "Sold: \(item)"
    }

    func discount(_ percent: Int) {
        prices = prices.mapValues { ($0 * (100 - percent) + 50) / 100 }
        try? page?.send("discount", percent)
    }
}

struct NotSold: Error { let item: String }

/// A site bound to the program: its buttons spend the program's gold, and a button of the program's makes its prices fall.
struct ShopWindow: View {
    @ObservedObject var shop: Shop
    let address: URL
    private var origin: String { address.absoluteString.components(separatedBy: "/").prefix(3).joined(separator: "/") }

    var body: some View {
        VStack(spacing: 0) {
            LilyFramePage(file: address) { page in
                try page.set("gold", shop.gold)
            } bind: { page in
                shop.page = page
                try page.define("buy") { (item: String) in try await shop.buy(item) }
                try page.allow(origin, functions: ["buy"], values: ["gold"])
            }
            HStack {
                Text(shop.said)
                Button("25% off") { shop.discount(25) }
            }
            .padding(8)
        }
        .background(.background)
    }
}

private let told = CommandLine.arguments.dropFirst().first.flatMap { $0.hasPrefix("--") ? nil : URL(string: $0) }
private let address = told ?? URL(string: "http://127.0.0.1:8123/shop.html")!

struct BoundApp: App {
    @StateObject private var shop = Shop()

    var body: some Scene {
        WindowGroup { ShopWindow(shop: shop, address: address) }.defaultSize(width: 420, height: 310)
    }
}

/// `swift run Bound http://127.0.0.1:8123/shop.html` shows bindings/site in a window, once
/// `python3 bindings/site/serve.py` serves it; with `--check bound.png` after the address, without a window: two potions are
/// bought, the second one cheaper.
@main
@MainActor
enum Main {
    static func main() {
        run(BoundApp.self) { shown in
            let shop = Shop()
            try shown.show(ShopWindow(shop: shop, address: address), width: 420, height: 310)
            try shown.click(100, 105)
            try shown.wait(for: "a potion") { shop.gold == 88 }
            shop.discount(25)
            try shown.click(100, 105)
            try shown.wait(for: "a cheaper one") { shop.gold == 79 }
        }
    }
}
