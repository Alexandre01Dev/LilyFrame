import LilyFrameEmbed
import OffScreen
import SwiftUI

/// A plain page, of a site that knows nothing of this program: bindings/page. They talk by messages.
struct Site: View {
    private let site = URL(fileURLWithPath: #filePath).appendingPathComponent("../../../../page").standardizedFileURL

    var body: some View {
        LilyFramePage(folder: site) { view, event in
            switch event {
            case .loaded: try? view.page.post(["host": "Swift"])
            case .loadFailed(let why), .dead(let why): print("no page: \(why)")
            case .message(let json): print("the page says \(json)")
            case .open(let address): URL(string: address).map { _ = NSWorkspace.shared.open($0) }
            default: break
            }
        }
    }
}

struct ExampleApp: App {
    var body: some Scene {
        WindowGroup("LilyFrame in Swift") { Site().frame(minWidth: 320, minHeight: 240) }.defaultSize(width: 480, height: 400)
    }
}

/// `swift run Example` opens it in a window, `swift run Example --check page.png` without one, and keeps the picture.
@main
@MainActor
enum Main {
    static func main() {
        run(ExampleApp.self) { shown in
            try shown.show(Site(), width: 480, height: 400)
            try shown.click(100, 130)
        }
    }
}
