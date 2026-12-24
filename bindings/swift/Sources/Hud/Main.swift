import OffScreen
import SwiftUI

struct HudApp: App {
    @StateObject private var player = Player()

    var body: some Scene {
        WindowGroup("A game") { Game(player: player) }.defaultSize(width: 420, height: 260)
    }
}

/// `swift run Hud` opens the game in a window; `swift run Hud --check hud.png` plays it without one, and keeps the picture.
@main
@MainActor
enum Main {
    static func main() {
        run(HudApp.self) { shown in
            let player = Player()
            try shown.show(Game(player: player), width: 420, height: 260)
            // The second slot, the potions: 25 of health become 75.
            try shown.click(40, 118)
            try shown.wait(for: "the potion") { player.health == 75 && player.bag[1].count == 4 }
        }
    }
}
