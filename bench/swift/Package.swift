// swift-tools-version:5.9
import PackageDescription

let loom = Context.environment["LOOM_SWIFT"] ?? "../../../loom"

let package = Package(
    name: "LoomBenchSwift",
    platforms: [.macOS(.v13)],
    dependencies: [.package(name: "Loom", path: loom)],
    targets: [
        .executableTarget(name: "loom-bench-swift", dependencies: [
            .product(name: "LoomCompiler", package: "Loom"),
            .product(name: "LoomCore", package: "Loom"),
        ]),
    ]
)
