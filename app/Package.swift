// swift-tools-version: 6.2
import PackageDescription

let package = Package(
    name: "Lastro",
    defaultLocalization: "pt-BR",
    platforms: [.macOS(.v26)],
    targets: [
        // Cabeçalho C gerado pelo UniFFI a partir do núcleo Rust.
        .target(name: "lastro_coreFFI", path: "Sources/lastro_coreFFI"),
        .executableTarget(
            name: "Lastro",
            dependencies: ["lastro_coreFFI"],
            path: "Sources/Lastro",
            // Textos em 10 idiomas, gerados por tools/i18n.py. O build.sh copia os .lproj para o .app.
            resources: [.process("Resources")],
            swiftSettings: [.swiftLanguageMode(.v5)],
            linkerSettings: [
                .unsafeFlags(["-L", "lib"]),
                .linkedLibrary("lastro_core"),
                .linkedFramework("Security"),
                .linkedFramework("CoreFoundation"),
            ]
        ),
    ]
)
