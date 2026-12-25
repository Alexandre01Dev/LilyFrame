// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "LilyFrameEmbed",
    platforms: [.macOS(.v13)],
    products: [.library(name: "LilyFrameEmbed", targets: ["LilyFrameEmbed"])],
    targets: [
        .target(name: "CLilyFrameEmbed"),
        .target(name: "LilyFrameEmbed", dependencies: ["CLilyFrameEmbed"]),
        // The examples, and what lets them run without a person.
        .executableTarget(name: "Hud", dependencies: ["LilyFrameEmbed", "OffScreen"]),
        .executableTarget(name: "Rules", dependencies: ["LilyFrameEmbed"]),
        .executableTarget(name: "Menu", dependencies: ["LilyFrameEmbed", "OffScreen"]),
        .executableTarget(name: "Example", dependencies: ["LilyFrameEmbed", "OffScreen"]),
        .executableTarget(name: "Site", dependencies: ["LilyFrameEmbed", "OffScreen"]),
        .executableTarget(name: "Bound", dependencies: ["LilyFrameEmbed", "OffScreen"]),
        .target(name: "OffScreen", dependencies: ["LilyFrameEmbed"]),
        .executableTarget(name: "Check", dependencies: ["LilyFrameEmbed"]),
    ]
)
