// swift-tools-version: 6.2
import PackageDescription

// The core is Rust: scripts/build-core.sh makes build/lib/libmsx.a first
// (scripts/build-app.sh does everything).
let package = Package(
    name: "MacMSX",
    platforms: [.macOS(.v26)],
    products: [
        .executable(name: "macmsx-mcp", targets: ["macmsx-mcp"]),
        .executable(name: "MacMSX", targets: ["MacMSX"]),
    ],
    dependencies: [
        .package(url: "https://github.com/sparkle-project/Sparkle", from: "2.6.0"),
    ],
    targets: [
        .systemLibrary(name: "CMsx", path: "ffi/include"),
        .target(name: "MsxKit", dependencies: ["CMsx"], path: "Apps/MsxKit",
                linkerSettings: [.unsafeFlags(["-L\(Context.packageDirectory)/build/lib"])]),
        .target(name: "MsxAgent", dependencies: ["MsxKit"], path: "Tools/MsxAgent"),
        .executableTarget(name: "macmsx-mcp", dependencies: ["MsxAgent"], path: "Tools/macmsx-mcp"),
        .executableTarget(
            name: "MacMSX",
            dependencies: ["MsxKit", "MsxAgent", .product(name: "Sparkle", package: "Sparkle")],
            path: "Apps/MacMSX",
            exclude: ["Info.plist", "Resources"],
            // Sparkle.framework is embedded in Contents/Frameworks.
            linkerSettings: [.unsafeFlags(["-Xlinker", "-rpath", "-Xlinker", "@executable_path/../Frameworks"])]
        ),
        .testTarget(name: "MsxAgentTests", dependencies: ["MsxAgent"], path: "Tests/MsxAgentTests"),
    ],
    swiftLanguageModes: [.v5]
)
