// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "TonusCore",
    platforms: [
        .macOS(.v15),
        .iOS(.v18)
    ],
    products: [
        .library(name: "TonusCore", targets: ["TonusCore"])
    ],
    targets: [
        .binaryTarget(
            name: "CTonusCore",
            path: "Artifacts/TonusCore.xcframework"
        ),
        .target(
            name: "TonusObjCExceptionCatcher",
            path: "Sources/TonusObjCExceptionCatcher",
            publicHeadersPath: "include"
        ),
        .target(
            name: "TonusCore",
            dependencies: ["CTonusCore", "TonusObjCExceptionCatcher"],
            swiftSettings: [.swiftLanguageMode(.v6)]
        ),
        .testTarget(
            name: "TonusCoreTests",
            dependencies: ["TonusCore"],
            swiftSettings: [.swiftLanguageMode(.v6)]
        )
    ]
)
