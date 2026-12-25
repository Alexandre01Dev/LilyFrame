import LilyFrameEmbed
import SwiftUI

struct Item: Codable {
    enum Rank: String, Codable { case common, rare, epic }

    var name: String
    var count: Int
    var rank: Rank
}

/// The game's own data. The page shows it and keeps none of it.
@MainActor
final class Player: ObservableObject {
    @Published var health = 25
    @Published var bag = [Item(name: "Sword", count: 1, rank: .epic), Item(name: "Potion", count: 5, rank: .common)]

    func use(_ name: String) {
        guard let at = bag.firstIndex(where: { $0.name == name }) else { return }
        bag[at].count -= 1
        if name == "Potion" { health = min(health + 50, 100) }
        bag.removeAll { $0.count == 0 }
    }
}

let prices = ["Sword": 250, "Potion": 12]

/// A game's scene in SwiftUI, and over it a health bar and a bag written in Froglet and MOSS: ../examples/hud.fletx.
struct Game: View {
    static let page = URL(fileURLWithPath: #filePath).appendingPathComponent("../../../../examples/hud.fletx").standardizedFileURL

    @ObservedObject var player: Player

    var body: some View {
        ZStack(alignment: .bottomTrailing) {
            Evening()
            LilyFramePage(file: Game.page, transparent: true, watch: true) { hud in
                try hud.set("health", player.health)
                try hud.set("items", player.bag)
            } bind: { hud in
                try hud.define("price") { (item: String) in prices[item] ?? 0 }
                try hud.define("use") { (item: String) in await player.use(item) }
            }
            Button("Take a blow") { player.health = max(player.health - 15, 0) }.padding()
        }
    }
}

/// Hills under an evening sky.
struct Evening: View {
    var body: some View {
        LinearGradient(colors: [.indigo, .orange], startPoint: .top, endPoint: .bottom)
        Canvas { context, size in
            var hills = Path()
            hills.move(to: CGPoint(x: 0, y: size.height))
            for x in stride(from: 0, through: size.width, by: 2) {
                hills.addLine(to: CGPoint(x: x, y: size.height * 0.8 + 18 * sin(x / 55) + 7 * sin(x / 18)))
            }
            hills.addLine(to: CGPoint(x: size.width, y: size.height))
            context.fill(hills, with: .color(Color(red: 0.12, green: 0.2, blue: 0.23)))
        }
    }
}
