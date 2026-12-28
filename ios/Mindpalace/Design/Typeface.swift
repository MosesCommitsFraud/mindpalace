import SwiftUI
import UIKit

/// Funnel Sans for the interface, Geist Mono for numbers and dates (as on the PC). Both follow Dynamic Type.
enum Typeface {
    static let sans = "Funnel Sans"
    static let mono = "Geist Mono"

    static func size(_ style: Font.TextStyle) -> CGFloat {
        switch style {
        case .largeTitle: 34
        case .title: 28
        case .title2: 22
        case .title3: 20
        case .callout: 16
        case .subheadline: 15
        case .footnote: 13
        case .caption: 12
        case .caption2: 11
        default: 17
        }
    }

    /// Navigation titles are drawn by UIKit. Only the font changes; the bar itself stays the system's glass.
    static func installNavigationFonts() {
        func font(_ size: CGFloat, _ style: UIFont.TextStyle) -> UIFont {
            let descriptor = UIFontDescriptor(fontAttributes: [
                .family: sans, .traits: [UIFontDescriptor.TraitKey.weight: UIFont.Weight.semibold],
            ])
            return UIFontMetrics(forTextStyle: style).scaledFont(for: UIFont(descriptor: descriptor, size: size))
        }
        UINavigationBar.appearance().largeTitleTextAttributes = [.font: font(33, .largeTitle)]
        UINavigationBar.appearance().titleTextAttributes = [.font: font(17, .headline)]
    }
}

extension Font {
    static func ui(_ style: TextStyle, weight: Weight = .regular) -> Font {
        .custom(Typeface.sans, size: Typeface.size(style), relativeTo: style).weight(weight)
    }

    static func mono(_ style: TextStyle, weight: Weight = .regular) -> Font {
        .custom(Typeface.mono, size: Typeface.size(style), relativeTo: style).weight(weight)
    }
}
