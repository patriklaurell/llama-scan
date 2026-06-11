// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "TextRecognizer",
    products: [
        .library(
            name: "TextRecognizer",
            type: .static,
            targets: ["TextRecognizer"]
        ),
    ],
    dependencies: [
        .package(url: "https://github.com/Brendonovich/swift-rs.git", from: "1.0.7")
    ],
    targets: [
        .target(
            name: "TextRecognizer",
            dependencies: [
                .product(name: "SwiftRs", package: "swift-rs")
            ],
            path: "Sources"
        ),
    ]
)
