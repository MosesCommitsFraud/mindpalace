import SwiftUI
import UIKit

/// The icon of a topic. The PC names them after Lucide; here Apple's symbol for the same thing is shown, and Lucide's
/// outline only where Apple has none.
struct TopicIcon: View {
    let name: String?
    var size: CGFloat = 18
    @ScaledMetric(relativeTo: .body) private var scale = 1

    var body: some View {
        let name = name ?? IconLibrary.fallback
        ZStack {
            if let symbol = IconLibrary.symbols[name] {
                Image(systemName: symbol).resizable().scaledToFit().fontWeight(.medium)
            } else {
                IconOutline(name: name)
                    .stroke(style: StrokeStyle(lineWidth: size * scale / 12, lineCap: .round, lineJoin: .round))
            }
        }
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

    static let symbols: [String: String] = [
        "accessibility": "accessibility", "activity": "waveform.path.ecg", "alarm-clock": "alarm",
        "archive": "archivebox", "at-sign": "at", "atom": "atom", "award": "rosette", "baby": "stroller",
        "bandage": "bandage", "banknote": "banknote", "bath": "bathtub", "battery": "battery.100percent",
        "bed": "bed.double", "beer": "mug", "bell": "bell", "bike": "bicycle", "bird": "bird", "book": "book.closed",
        "book-open": "book", "bookmark": "bookmark", "bot": "cpu", "box": "shippingbox", "brain": "brain",
        "briefcase": "briefcase", "briefcase-business": "briefcase", "brush": "paintbrush", "bug": "ladybug",
        "building": "building", "building-2": "building.2", "bus": "bus", "cake": "birthday.cake",
        "calculator": "plus.forwardslash.minus", "calendar": "calendar", "calendar-check": "calendar.badge.checkmark",
        "calendar-clock": "calendar.badge.clock", "calendar-days": "calendar", "camera": "camera", "car": "car",
        "car-front": "car", "carrot": "carrot", "cat": "cat", "chart-bar": "chart.bar", "chart-column": "chart.bar",
        "chart-line": "chart.line.uptrend.xyaxis", "chart-pie": "chart.pie", "check": "checkmark",
        "chef-hat": "frying.pan", "church": "building.columns", "circle-check": "checkmark.circle",
        "circle-question-mark": "questionmark.circle", "circle-user": "person.crop.circle",
        "circle-user-round": "person.crop.circle", "clapperboard": "movieclapper", "clipboard": "clipboard",
        "clipboard-list": "list.bullet.clipboard", "clock": "clock", "cloud": "cloud", "cloud-rain": "cloud.rain",
        "code": "chevron.left.forwardslash.chevron.right", "code-xml": "chevron.left.forwardslash.chevron.right",
        "coffee": "cup.and.saucer", "cog": "gearshape", "coins": "eurosign.circle", "compass": "safari",
        "construction": "cone", "contact": "person.crop.rectangle", "cooking-pot": "frying.pan", "cpu": "cpu",
        "credit-card": "creditcard", "crown": "crown", "database": "cylinder.split.1x2", "dices": "dice",
        "dna": "allergens", "dog": "dog", "download": "arrow.down.circle", "drill": "wrench.adjustable",
        "droplet": "drop", "droplets": "drop", "dumbbell": "dumbbell", "ear": "ear", "earth": "globe.europe.africa",
        "euro": "eurosign", "eye": "eye", "factory": "building.2", "file": "document", "file-text": "text.document",
        "files": "document.on.document", "film": "film", "fish": "fish", "flag": "flag", "flame": "flame",
        "flask-conical": "flask", "flower": "camera.macro", "folder": "folder", "folder-open": "folder",
        "footprints": "shoeprints.fill", "fuel": "fuelpump", "gamepad": "gamecontroller",
        "gamepad-2": "gamecontroller", "gauge": "gauge.with.needle", "gift": "gift",
        "git-branch": "arrow.triangle.branch", "glasses": "eyeglasses", "globe": "globe", "goal": "target",
        "graduation-cap": "graduationcap", "guitar": "guitars", "hammer": "hammer",
        "handshake": "person.line.dotted.person", "hard-drive": "internaldrive", "hash": "number",
        "headphones": "headphones", "headset": "headset", "heart": "heart", "heart-pulse": "heart.text.clipboard",
        "hospital": "cross", "hotel": "bed.double", "hourglass": "hourglass", "house": "house",
        "id-card": "person.text.rectangle", "image": "photo", "images": "photo.on.rectangle", "inbox": "tray",
        "infinity": "infinity", "info": "info.circle", "kanban": "rectangle.split.3x1", "key": "key",
        "key-round": "key", "keyboard": "keyboard", "lamp": "lamp.desk", "landmark": "building.columns",
        "languages": "character.bubble", "laptop": "laptopcomputer", "layers": "square.3.layers.3d",
        "layout-dashboard": "rectangle.3.group", "layout-grid": "square.grid.2x2", "leaf": "leaf",
        "library": "books.vertical", "lightbulb": "lightbulb", "link": "link", "list": "list.bullet",
        "list-checks": "checklist", "list-todo": "checklist", "lock": "lock", "luggage": "suitcase",
        "mail": "envelope", "map": "map", "map-pin": "mappin.and.ellipse", "medal": "medal", "megaphone": "megaphone",
        "message-circle": "bubble.left", "message-square": "bubble.left",
        "messages-square": "bubble.left.and.bubble.right", "mic": "microphone", "monitor": "display", "moon": "moon",
        "mountain": "mountain.2", "mouse": "computermouse", "music": "music.note", "navigation": "location",
        "network": "network", "newspaper": "newspaper", "notebook": "book.closed", "notebook-text": "book.closed",
        "package": "shippingbox", "package-2": "shippingbox", "paintbrush": "paintbrush", "palette": "paintpalette",
        "paperclip": "paperclip", "party-popper": "party.popper", "paw-print": "pawprint", "pen": "pencil",
        "pen-tool": "pencil.and.outline", "pencil": "pencil", "percent": "percent", "phone": "phone",
        "piano": "pianokeys", "piggy-bank": "banknote", "pill": "pills", "pin": "pin", "plane": "airplane",
        "plane-takeoff": "airplane.departure", "plug": "powerplug", "presentation": "chart.bar.doc.horizontal",
        "printer": "printer", "puzzle": "puzzlepiece", "qr-code": "qrcode", "rabbit": "hare", "radio": "radio",
        "receipt": "receipt", "receipt-euro": "receipt", "receipt-text": "receipt", "recycle": "arrow.3.trianglepath",
        "refresh-cw": "arrow.clockwise", "repeat": "repeat", "rocket": "paperplane",
        "route": "point.topleft.down.to.point.bottomright.curvepath", "rss": "dot.radiowaves.up.forward",
        "ruler": "ruler", "sailboat": "sailboat", "scale": "scalemass", "school": "graduationcap",
        "scissors": "scissors", "search": "magnifyingglass", "send": "paperplane", "server": "server.rack",
        "settings": "gearshape", "share-2": "square.and.arrow.up", "shield": "shield",
        "shield-check": "checkmark.shield", "ship": "ferry", "shirt": "tshirt", "shopping-bag": "bag",
        "shopping-basket": "basket", "shopping-cart": "cart", "shower-head": "shower", "signpost": "signpost.right",
        "sliders-horizontal": "slider.horizontal.3", "smartphone": "iphone", "snowflake": "snowflake", "sofa": "sofa",
        "sparkles": "sparkles", "sprout": "leaf", "star": "star", "stethoscope": "stethoscope",
        "sticky-note": "note.text", "store": "storefront", "sun": "sun.max", "syringe": "syringe", "tablet": "ipad",
        "tag": "tag", "tags": "tag", "target": "target", "tent": "tent", "terminal": "apple.terminal",
        "test-tube": "testtube.2", "theater": "theatermasks", "thermometer": "thermometer.medium", "ticket": "ticket",
        "timer": "timer", "toolbox": "wrench.and.screwdriver", "train-front": "tram", "trash": "trash",
        "tree-deciduous": "tree", "tree-pine": "tree", "trees": "tree", "trending-up": "chart.line.uptrend.xyaxis",
        "triangle-alert": "exclamationmark.triangle", "trophy": "trophy", "truck": "truck.box", "turtle": "tortoise",
        "tv": "tv", "umbrella": "umbrella", "university": "building.columns", "upload": "arrow.up.circle",
        "user": "person", "user-round": "person", "users": "person.2", "users-round": "person.2",
        "utensils": "fork.knife", "utensils-crossed": "fork.knife", "video": "video", "volleyball": "volleyball",
        "wallet": "wallet.bifold", "wand-sparkles": "wand.and.sparkles", "warehouse": "shippingbox",
        "washing-machine": "washer", "waves-ladder": "figure.pool.swim", "wifi": "wifi", "wine": "wineglass",
        "workflow": "flowchart", "wrench": "wrench.and.screwdriver", "zap": "bolt",
    ]

    /// Drawn the same, whatever they are called.
    static func same(_ a: String, _ b: String) -> Bool { a == b || symbols[a] != nil && symbols[a] == symbols[b] }

    /// Apple's symbols first, each only once.
    static func tidied(_ names: [String]) -> [String] {
        var seen: Set<String> = []
        let known = names.filter { symbols[$0].map { seen.insert($0).inserted } ?? false }
        return known + names.filter { symbols[$0] == nil }
    }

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
        let name = name ?? fallback
        if let symbol = symbols[name] { return Image(systemName: symbol) }
        let side = 22.0
        let drawn = UIGraphicsImageRenderer(size: CGSize(width: side, height: side)).image { context in
            context.cgContext.scaleBy(x: side / 24, y: side / 24)
            context.cgContext.addPath(path(name).cgPath)
            context.cgContext.setLineWidth(2)
            context.cgContext.setLineCap(.round)
            context.cgContext.setLineJoin(.round)
            context.cgContext.strokePath()
        }
        return Image(uiImage: drawn.withRenderingMode(.alwaysTemplate))
    }
}
