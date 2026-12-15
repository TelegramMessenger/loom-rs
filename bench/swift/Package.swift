// swift-tools-version:5.9
import PackageDescription

let loom = Context.environment["LOOM_SWIFT"] ?? "../../../loom"

let package = Package(
    name: "LoomBenchSwift",
    platforms: [.macOS(.v13)],
    dependencies: [.package(name: "Loom", path: loom)],
    targets: [
        .target(name: "LoomBenchShared", dependencies: [.product(name: "LoomCore", package: "Loom")]),
        .executableTarget(name: "loom-bench-swift", dependencies: [
            "LoomBenchShared",
            .product(name: "LoomCompiler", package: "Loom"),
            .product(name: "LoomCore", package: "Loom"),
        ]),
        .executableTarget(name: "loom-runtime-bench", dependencies: [
            "LoomBenchShared",
            .product(name: "LoomCompiler", package: "Loom"),
            .product(name: "LoomCore", package: "Loom"),
        ]),
        .executableTarget(name: "loom-runtime", dependencies: [
            "LoomBenchShared",
            .product(name: "LoomCompiler", package: "Loom"),
            .product(name: "LoomCore", package: "Loom"),
        ]),
        .executableTarget(name: "loom-motion", dependencies: [
            "LoomBenchShared",
            .product(name: "LoomCompiler", package: "Loom"),
            .product(name: "LoomCore", package: "Loom"),
            .product(name: "LoomUI", package: "Loom"),
        ]),
        .executableTarget(name: "loom-access", dependencies: [
            "LoomBenchShared",
            .product(name: "LoomCompiler", package: "Loom"),
            .product(name: "LoomCore", package: "Loom"),
            .product(name: "LoomUI", package: "Loom"),
        ]),
        .executableTarget(name: "loom-answers", dependencies: [
            "LoomBenchShared",
            .product(name: "LoomCompiler", package: "Loom"),
            .product(name: "LoomCore", package: "Loom"),
        ]),
    ]
)
