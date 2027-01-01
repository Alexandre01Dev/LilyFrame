import LilyFrameEmbed
import SwiftUI

/// A page with a button that calls this program.
struct Counter: View {
    @State private var count = 0

    var body: some View {
        LilyFramePage(file: Bundle.module.url(forResource: "counter", withExtension: "html")!) { page in
            try page.set("count", count)
        } bind: { page in
            try page.define("add") { await MainActor.run { count += 1 } } // what <button data-call="add"> calls
        }
    }
}

@main
struct CounterApp: App {
    init() { NSApplication.shared.setActivationPolicy(.regular) } // (run from a terminal, a program is no application until it says so)
    var body: some Scene { WindowGroup("Counter") { Counter().frame(minWidth: 320, minHeight: 220) }.defaultSize(width: 320, height: 220) }
}
