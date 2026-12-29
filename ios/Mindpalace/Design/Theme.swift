import SwiftUI
import UIKit

/// The colours everything is drawn in. Text, buttons and marks share one ink on a canvas; a scheme tints both.
nonisolated struct Palette: Sendable {
    /// Red, green and blue as 0xRRGGBB, for light and dark.
    struct Pair: Sendable {
        let light: UInt32
        let dark: UInt32
    }

    let canvas: Color
    let card: Color
    let fill: Color
    let line: Color
    let ink: Color
    let inkMuted: Color
    let inkFaint: Color
    let onInk: Color

    init(canvas: Pair, card: Pair, ink: Pair) {
        self.canvas = Self.color { Self.rgb($0.isDark ? canvas.dark : canvas.light) }
        self.card = Self.color { Self.rgb($0.isDark ? card.dark : card.light) }
        self.ink = Self.color { Self.rgb($0.isDark ? ink.dark : ink.light) }
        onInk = Self.color { Self.rgb($0.isDark ? canvas.dark : canvas.light) }
        fill = Self.color { Self.rgb($0.isDark ? ink.dark : ink.light, alpha: $0.isDark ? 0.07 : 0.055) }
        line = Self.color { Self.rgb($0.isDark ? ink.dark : ink.light, alpha: $0.wantsContrast ? 0.45 : 0.1) }
        /// The ink, taken back towards the canvas.
        func faded(_ amount: Double, _ strong: Double) -> Color {
            Self.color { t in
                let (from, to) = t.isDark ? (ink.dark, canvas.dark) : (ink.light, canvas.light)
                return Self.rgb(Self.mix(from, to, t.wantsContrast ? strong : amount))
            }
        }
        inkMuted = faded(0.37, 0.22)
        inkFaint = faded(0.55, 0.33)
    }

    static func color(_ choose: @escaping @Sendable (UITraitCollection) -> UIColor) -> Color {
        Color(uiColor: UIColor(dynamicProvider: choose))
    }

    static func rgb(_ c: UInt32, alpha: Double = 1) -> UIColor {
        func part(_ shift: UInt32) -> Double { Double((c >> shift) & 0xFF) / 255 }
        return UIColor(red: part(16), green: part(8), blue: part(0), alpha: alpha)
    }

    private static func mix(_ a: UInt32, _ b: UInt32, _ amount: Double) -> UInt32 {
        [UInt32(16), 8, 0].reduce(0) { sum, shift in
            let (x, y) = (Double((a >> shift) & 0xFF), Double((b >> shift) & 0xFF))
            return sum | UInt32((x + (y - x) * amount).rounded()) << shift
        }
    }

    // the same in every scheme: these colours mean something
    static let danger = color { rgb($0.isDark ? 0xFF6467 : 0xC10007) }
    static let success = color { rgb($0.isDark ? 0x00D492 : 0x007A55) }
    static let warning = color { rgb($0.isDark ? 0xFFB900 : 0x973C00) }
}

private nonisolated extension UITraitCollection {
    var isDark: Bool { userInterfaceStyle == .dark }
    var wantsContrast: Bool { accessibilityContrast == .high }
}

enum ColorTheme: String, CaseIterable, Identifiable {
    case neutral, forest, ocean, clay, plum

    var id: Self { self }

    var label: LocalizedStringResource {
        switch self {
        case .neutral: "Neutral"
        case .forest: "Wald"
        case .ocean: "Ozean"
        case .clay: "Ton"
        case .plum: "Pflaume"
        }
    }

    static let palettes: [ColorTheme: Palette] = [
        .neutral: Palette(canvas: .init(light: 0xF6F6F4, dark: 0x070707), card: .init(light: 0xFFFFFF, dark: 0x0E0E0F), ink: .init(light: 0x0C0D0F, dark: 0xF2F2EF)),
        .forest: Palette(canvas: .init(light: 0xEFF4EE, dark: 0x07100B), card: .init(light: 0xFBFDFA, dark: 0x0D1912), ink: .init(light: 0x0A2A17, dark: 0xD5EFDC)),
        .ocean: Palette(canvas: .init(light: 0xEEF3F9, dark: 0x070C15), card: .init(light: 0xFBFCFF, dark: 0x0D1522), ink: .init(light: 0x0A2140, dark: 0xD8E6F9)),
        .clay: Palette(canvas: .init(light: 0xF9F2EA, dark: 0x120B07), card: .init(light: 0xFFFCF9, dark: 0x1C120C), ink: .init(light: 0x3A190B, dark: 0xF7E2D3)),
        .plum: Palette(canvas: .init(light: 0xF6F1F8, dark: 0x0E0912), card: .init(light: 0xFEFCFF, dark: 0x180F1E), ink: .init(light: 0x2C133C, dark: 0xECDCF6)),
    ]

    var palette: Palette { Self.palettes[self]! }
}

/// The chosen scheme. Every view that uses one of the colours below follows a change.
@Observable
final class Theme {
    static let shared = Theme()
    private static let key = "colors"

    var current: ColorTheme {
        didSet { UserDefaults.standard.set(current.rawValue, forKey: Self.key) }
    }

    private init() {
        // also a launch argument for screenshots: -colors ocean
        current = ColorTheme(rawValue: UserDefaults.standard.string(forKey: Self.key) ?? "") ?? .neutral
    }
}

extension Color {
    static var canvas: Color { Theme.shared.current.palette.canvas }
    static var card: Color { Theme.shared.current.palette.card }
    static var fill: Color { Theme.shared.current.palette.fill }
    static var line: Color { Theme.shared.current.palette.line }
    static var ink: Color { Theme.shared.current.palette.ink }
    static var inkMuted: Color { Theme.shared.current.palette.inkMuted }
    static var inkFaint: Color { Theme.shared.current.palette.inkFaint }
    static var onInk: Color { Theme.shared.current.palette.onInk }
    static var danger: Color { Palette.danger }
    static var success: Color { Palette.success }
    static var warning: Color { Palette.warning }
}

extension ShapeStyle where Self == Color {
    static var canvas: Color { Color.canvas }
    static var card: Color { Color.card }
    static var fill: Color { Color.fill }
    static var line: Color { Color.line }
    static var ink: Color { Color.ink }
    static var inkMuted: Color { Color.inkMuted }
    static var inkFaint: Color { Color.inkFaint }
    static var onInk: Color { Color.onInk }
    static var danger: Color { Color.danger }
    static var success: Color { Color.success }
    static var warning: Color { Color.warning }
}
