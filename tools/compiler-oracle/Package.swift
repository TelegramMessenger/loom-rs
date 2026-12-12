// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "CompilerOracle",
    platforms: [.macOS(.v10_15)],
    dependencies: [.package(name: "Loom", path: "../loom")],
    targets: [
        .executableTarget(name: "compiler-oracle", dependencies: [
            .product(name: "LoomCompiler", package: "Loom"),
            .product(name: "LoomCore", package: "Loom"),
        ]),
    ]
)
