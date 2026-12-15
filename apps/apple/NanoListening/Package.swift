// swift-tools-version: 6.2
import PackageDescription

// Only speech recognition. FluidAudio's default text normalizer brings a second Rust runtime.
let package = Package(
    name: "NanoListening",
    platforms: [.macOS(.v15), .iOS(.v18)],
    products: [.library(name: "NanoListening", targets: ["NanoListening"])],
    dependencies: [
        .package(url: "https://github.com/FluidInference/FluidAudio", exact: "0.18.6", traits: [])
    ],
    targets: [
        .target(name: "NanoListening", dependencies: [.product(name: "FluidAudio", package: "FluidAudio")]),
        .testTarget(name: "NanoListeningTests", dependencies: ["NanoListening"])
    ]
)
