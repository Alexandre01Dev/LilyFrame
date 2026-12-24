import LilyFrameEmbed
import SwiftUI

@MainActor
final class Settings: ObservableObject {
    @Published var name = "Zoé"
    @Published var volume = 40
    @Published var isOpen = true

    func save() { isOpen = false }
}

/// A settings menu in HTML, CSS and JavaScript (../examples/menu.html), bound as a page in Froglet is.
struct Menu: View {
    static let page = URL(fileURLWithPath: #filePath).appendingPathComponent("../../../../examples/menu.html").standardizedFileURL

    @ObservedObject var settings: Settings

    var body: some View {
        if settings.isOpen {
            LilyFramePage(file: Menu.page, transparent: true, watch: true) { menu in
                try menu.set("name", settings.name)
                try menu.set("volume", settings.volume)
            } bind: { menu in
                menu.onChange(of: "name") { settings.name = $0 }
                menu.onChange(of: "volume") { settings.volume = $0 }
                try menu.define("save") { await settings.save() }
                try menu.define("quit") { await NSApplication.shared.terminate(nil) }
            }
        } else {
            VStack(spacing: 12) {
                Text("\(settings.name) plays at volume \(settings.volume)")
                Button("Settings") { settings.isOpen = true }
            }
        }
    }
}
