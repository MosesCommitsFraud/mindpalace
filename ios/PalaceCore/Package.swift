// swift-tools-version: 6.0
import PackageDescription

// The Rust core for the app. `ios/build-core.sh` creates the XCFramework and Sources/PalaceCore; neither is checked in.
let package = Package(
    name: "PalaceCore",
    platforms: [.iOS("26.0")],
    products: [.library(name: "PalaceCore", targets: ["PalaceCore"])],
    targets: [
        .binaryTarget(name: "PalaceCoreFFI", path: "PalaceCoreFFI.xcframework"),
        .target(
            name: "PalaceCore",
            dependencies: ["PalaceCoreFFI"],
            swiftSettings: [.swiftLanguageMode(.v5)],
            linkerSettings: [.linkedLibrary("resolv"), .linkedFramework("SystemConfiguration"), .linkedFramework("Network"), .linkedFramework("Security")]
        ),
    ]
)
