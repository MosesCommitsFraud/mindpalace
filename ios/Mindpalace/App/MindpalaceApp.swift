import SwiftUI

@main
struct MindpalaceApp: App {
    @State private var store = PalaceStore.launch()
    @AppStorage(Appearance.key) private var appearance = Appearance.system

    init() {
        Typeface.installNavigationFonts()
    }

    var body: some Scene {
        WindowGroup {
            RootView()
                .environment(store)
                .font(.ui(.body))
                .tint(.ink)
                .preferredColorScheme(appearance.scheme)
        }
    }
}

enum Appearance: String, CaseIterable, Identifiable {
    case system, light, dark

    static let key = "appearance"
    var id: Self { self }

    var label: LocalizedStringResource {
        switch self {
        case .system: "Wie das iPhone"
        case .light: "Hell"
        case .dark: "Dunkel"
        }
    }

    var scheme: ColorScheme? {
        switch self {
        case .system: nil
        case .light: .light
        case .dark: .dark
        }
    }
}
