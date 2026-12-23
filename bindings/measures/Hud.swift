// The hud of ../examples/hud.fletx in SwiftUI, and what it costs, drawn in memory in a window that is never shown.

import AppKit
import SwiftUI

// What the program would write -------------------------------------------------------------------------------------------

enum Rank { case common, rare, epic }

struct Item: Identifiable {
    let name: String
    let count: Int
    let rank: Rank
    var id: String { name }
}

@Observable
final class Player {
    var health = 100
    var items: [Item] = []

    func heal(_ amount: Int) -> Int {
        health = min(max(health + amount, 0), 100)
        return health
    }
}

extension Color {
    init(_ hex: Int) {
        self.init(.sRGB, red: Double(hex >> 16) / 255, green: Double(hex >> 8 & 255) / 255, blue: Double(hex & 255) / 255)
    }
}

struct Hud: View {
    let player: Player
    let price: (String) -> Int
    let use: (String) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text("Health")
                Spacer()
                Text("\(player.health)").bold()
            }
            .fontWeight(.semibold)
            Bar(value: player.health)
            VStack(spacing: 6) {
                ForEach(player.items) { item in
                    Slot(item: item)
                        .help("\(price(item.name)) coins")
                        .onTapGesture { use(item.name) }
                }
            }
            if player.items.isEmpty {
                Text("Nothing in the bag").foregroundStyle(Color(0xa1a1aa))
            }
        }
        .font(.system(size: 14))
        .foregroundStyle(Color(0xf4f4f5))
        .padding(16)
        .frame(width: 292)
        .background(Color(0x111114).opacity(0.86), in: .rect(cornerRadius: 14))
    }
}

struct Bar: View {
    let value: Int

    var body: some View {
        ZStack(alignment: .leading) {
            Color.white.opacity(0.07)
            Color(value < 30 ? 0xf5a524 : 0xe5484d)
                .frame(width: 260 * Double(value) / 100)
                .clipShape(.rect(cornerRadius: 4))
        }
        .frame(height: 8)
        .clipShape(.rect(cornerRadius: 4))
    }
}

struct Slot: View {
    let item: Item

    var body: some View {
        HStack {
            Text(item.name).foregroundStyle(item.rank == .epic ? Color(0xbf7af0) : Color(item.rank == .rare ? 0x52a9ff : 0xf4f4f5))
            Spacer()
            Text("\(item.count)").foregroundStyle(Color(0xa1a1aa))
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .background(Color.white.opacity(0.07), in: .rect(cornerRadius: 8))
    }
}

// The measure ------------------------------------------------------------------------------------------------------------

@main
@MainActor
struct Measure {
    static func main() throws {
        let start = now(), before = footprint()
        NSApplication.shared.setActivationPolicy(.prohibited)
        let player = Player()
        player.items = [Item(name: "Sword", count: 1, rank: .epic), Item(name: "Potion", count: 5, rank: .common)]
        let view = NSHostingView(rootView: Hud(player: player, price: { _ in 250 }, use: { _ in }).frame(width: 300, height: 260, alignment: .topLeading))
        view.frame = NSRect(x: 0, y: 0, width: 300, height: 260)
        let window = NSWindow(contentRect: view.frame, styleMask: .borderless, backing: .buffered, defer: true)
        window.contentView = view
        let bitmap = NSBitmapImageRep(
            bitmapDataPlanes: nil, pixelsWide: 600, pixelsHigh: 520, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true,
            isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        bitmap.size = view.frame.size

        // The window's own turn: SwiftUI answers a change of its model there.
        func draw() {
            RunLoop.main.run(mode: .default, before: .distantPast)
            view.layoutSubtreeIfNeeded()
            memset(bitmap.bitmapData!, 0, bitmap.bytesPerRow * bitmap.pixelsHigh)
            view.cacheDisplay(in: view.bounds, to: bitmap)
        }
        draw()
        let opened = now() - start

        var change: [Double] = [], still: [Double] = []
        for i in 0..<300 {
            var from = now()
            player.health = i % 100
            draw()
            change.append(now() - from)
            from = now()
            RunLoop.main.run(mode: .default, before: .distantPast)
            view.layoutSubtreeIfNeeded()
            still.append(now() - from)
        }
        report(opened, &change, &still, 300, footprint() - before, footprint())
        if CommandLine.arguments.count > 1 {
            player.health = 73
            draw()
            try bitmap.representation(using: .png, properties: [:])!.write(to: URL(filePath: CommandLine.arguments[1]))
        }
    }
}
