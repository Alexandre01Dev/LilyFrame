// The rules of a fight, written in Froglet (../examples/rules.flet) and called by a program: `swift run Rules`.
import Foundation
import LilyFrameEmbed

struct Hit: Decodable {
    var damage: Int
    var critical: Bool
}

let file = URL(fileURLWithPath: #filePath).appendingPathComponent("../../../../examples/rules.flet").standardizedFileURL
let rules = try Script(file: file)
try rules.define("random") { (most: Int) in Int.random(in: 0..<most) }

for _ in 0..<3 {
    let hits = try (0..<10).map { _ in try rules.call("strike", 10, 3, as: Hit.self) }
    let level: Int = try rules.get("level")
    print("level \(level):", hits.map { "\($0.damage)\($0.critical ? "!" : "")" }.joined(separator: " "))
    _ = try rules.call("levelUp", as: Int.self)
}
