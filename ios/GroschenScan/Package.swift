// swift-tools-version: 6.2
import PackageDescription

// From a camera picture to a page of a receipt. Without any surface, so that `swift test` can measure it on a Mac.
let package = Package(
    name: "GroschenScan",
    platforms: [.iOS("26.0"), .macOS("26.0")],
    products: [
        .library(name: "GroschenScan", targets: ["GroschenScan"]),
        .library(name: "GroschenStage", targets: ["GroschenStage"]),
    ],
    targets: [
        .target(name: "GroschenScan"),
        // staged shots of the sample receipts, for tests and for the simulator, which has no camera
        .target(name: "GroschenStage", dependencies: ["GroschenScan"]),
        .testTarget(name: "GroschenScanTests", dependencies: ["GroschenScan", "GroschenStage"]),
    ]
)
