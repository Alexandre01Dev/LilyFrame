import OffScreen
import SwiftUI

struct MenuApp: App {
    @StateObject private var settings = Settings()

    var body: some Scene {
        WindowGroup("Settings") { Menu(settings: settings).frame(width: 294, height: 230) }.windowResizability(.contentSize)
    }
}

/// `swift run Menu` opens the menu in a window; `swift run Menu --check menu.png` uses it without one, and keeps the picture.
@main
@MainActor
enum Main {
    static func main() {
        run(MenuApp.self) { shown in
            let settings = Settings()
            try shown.show(Menu(settings: settings), width: 294, height: 230)
            // Its "+".
            try shown.click(260, 118)
            try shown.wait(for: "the volume") { settings.volume == 50 }
        }
    }
}
