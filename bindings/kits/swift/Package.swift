// swift-tools-version:5.9
import PackageDescription

// In your own package: .package(path: "…/this folder"), then .product(name: "LilyFrameEmbed", package: "LilyFrame").
let package = Package(
    name: "LilyFrame",
    platforms: [.macOS(.v13)],
    products: [.library(name: "LilyFrameEmbed", targets: ["LilyFrameEmbed", "liblilyframe_embed", "liblilyframe_jsbridge"])],
    targets: [
        .binaryTarget(name: "liblilyframe_embed", path: "lib/liblilyframe_embed.xcframework"),
        .binaryTarget(name: "liblilyframe_jsbridge", path: "lib/liblilyframe_jsbridge.xcframework"),
        .target(name: "CLilyFrameEmbed"),
        .target(name: "LilyFrameEmbed", dependencies: ["CLilyFrameEmbed", "liblilyframe_embed", "liblilyframe_jsbridge"]),
        .executableTarget(name: "Counter", dependencies: ["LilyFrameEmbed"], resources: [.copy("counter.html")]),
    ]
)
