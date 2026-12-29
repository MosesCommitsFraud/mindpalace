import SwiftUI
import UIKit

/// The icon of a topic: the same Lucide outlines as on the PC.
struct TopicIcon: View {
    let name: String?
    var size: CGFloat = 18
    @ScaledMetric(relativeTo: .body) private var scale = 1

    var body: some View {
        IconOutline(name: name ?? IconLibrary.fallback)
            .stroke(style: StrokeStyle(lineWidth: size * scale / 12, lineCap: .round, lineJoin: .round))
            .frame(width: size * scale, height: size * scale)
            .accessibilityHidden(true)
    }
}

private nonisolated struct IconOutline: Shape {
    let name: String

    func path(in rect: CGRect) -> Path {
        IconLibrary.path(name).applying(CGAffineTransform(scaleX: rect.width / 24, y: rect.height / 24))
    }
}

/// Reads `topic-icons.txt` (written by ios/scripts/topic-icons.py) once and draws outlines when they are needed.
nonisolated enum IconLibrary {
    static let fallback = "folder"

    /// Shown before anything is searched for.
    static let suggestions = [
        "folder", "inbox", "users", "user-round", "building-2", "rocket", "house", "briefcase", "calendar", "book-open", "lightbulb",
        "heart", "star", "flag", "target", "wallet", "receipt", "shopping-cart", "plane", "car", "bike", "map-pin", "camera", "music",
        "palette", "code", "server", "database", "smartphone", "wrench", "flask-conical", "graduation-cap", "megaphone",
        "message-circle", "mail", "phone", "leaf", "dumbbell", "utensils", "gift",
    ]

    private static let outlines: [Substring: Substring] = {
        guard let url = Bundle.main.url(forResource: "topic-icons", withExtension: "txt"),
              let text = try? String(contentsOf: url, encoding: .utf8) else { return [:] }
        return Dictionary(text.split(separator: "\n").compactMap { line in
            line.firstIndex(of: "\t").map { (line[..<$0], line[line.index(after: $0)...]) }
        }, uniquingKeysWith: { a, _ in a })
    }()

    static func has(_ name: String) -> Bool { outlines[Substring(name)] != nil }

    /// On a field of 24 × 24.
    static func path(_ name: String) -> Path {
        guard let text = outlines[Substring(name)] ?? outlines[Substring(fallback)] else { return Path() }
        var path = Path()
        var rest = text
        while let command = rest.popFirst() {
            let end = rest.firstIndex(where: \.isLetter) ?? rest.endIndex
            let n = rest[..<end].split(separator: " ").compactMap { Double($0) }
            rest = rest[end...]
            func point(_ i: Int) -> CGPoint { CGPoint(x: n[i], y: n[i + 1]) }
            switch command {
            case "M" where n.count == 2: path.move(to: point(0))
            case "L" where n.count == 2: path.addLine(to: point(0))
            case "C" where n.count == 6: path.addCurve(to: point(4), control1: point(0), control2: point(2))
            default: path.closeSubpath()
            }
        }
        return path
    }

    /// For menus, which only take images.
    static func image(_ name: String?) -> Image {
        let side = 22.0
        let drawn = UIGraphicsImageRenderer(size: CGSize(width: side, height: side)).image { context in
            context.cgContext.scaleBy(x: side / 24, y: side / 24)
            context.cgContext.addPath(path(name ?? fallback).cgPath)
            context.cgContext.setLineWidth(2)
            context.cgContext.setLineCap(.round)
            context.cgContext.setLineJoin(.round)
            context.cgContext.strokePath()
        }
        return Image(uiImage: drawn.withRenderingMode(.alwaysTemplate))
    }
}
