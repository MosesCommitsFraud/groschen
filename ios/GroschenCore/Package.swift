// swift-tools-version: 6.0
import PackageDescription

// The Rust core for the app. `ios/build-core.sh` creates the XCFramework and Sources/GroschenCore; neither is checked in.
let package = Package(
    name: "GroschenCore",
    platforms: [.iOS("26.0")],
    products: [.library(name: "GroschenCore", targets: ["GroschenCore"])],
    targets: [
        .binaryTarget(name: "GroschenCoreFFI", path: "GroschenCoreFFI.xcframework"),
        .target(
            name: "GroschenCore",
            dependencies: ["GroschenCoreFFI"],
            swiftSettings: [.swiftLanguageMode(.v5)],
            linkerSettings: [.linkedLibrary("resolv"), .linkedFramework("SystemConfiguration"), .linkedFramework("Network"), .linkedFramework("Security")]
        ),
    ]
)
