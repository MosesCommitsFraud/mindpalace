import SwiftUI

/// Light or dark, the colours, and the language.
struct LookView: View {
    @AppStorage(Appearance.key) private var appearance = Appearance.system
    @Environment(\.openURL) private var openURL

    var body: some View {
        List {
            Section {
                Picker("Hell oder dunkel", selection: $appearance) {
                    ForEach(Appearance.allCases) { Text($0.label).tag($0) }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .bareRow()
            }
            Section {
                ForEach(ColorTheme.allCases) { theme in
                    ThemeRow(theme: theme, selected: Theme.shared.current == theme) { Theme.shared.current = theme }
                }
            } header: {
                GroupHeader(title: "Farben")
            }
            .plateRow()
            Section {
                Button {
                    if let url = URL(string: UIApplication.openSettingsURLString) { openURL(url) }
                } label: {
                    PropertyRow(label: "Sprache", value: Locale.current.localizedString(forLanguageCode: Bundle.main.preferredLocalizations.first ?? "de") ?? "")
                }
            } footer: {
                GroupFooter(text: "Deutsch oder Englisch. iOS stellt die Sprache für jede App einzeln ein, der Knopf führt dorthin.")
            }
            .plateRow()
        }
        .palaceList()
        .navigationTitle("Darstellung")
        .navigationBarTitleDisplayMode(.inline)
    }
}

private struct ThemeRow: View {
    let theme: ColorTheme
    let selected: Bool
    let choose: () -> Void

    var body: some View {
        let p = theme.palette
        Button(action: choose) {
            HStack(spacing: 14) {
                // the scheme itself, as a small page
                VStack(alignment: .leading, spacing: 4) {
                    Capsule().fill(p.ink).frame(width: 26, height: 5)
                    Capsule().fill(p.inkFaint).frame(width: 18, height: 4)
                }
                .padding(8)
                .frame(width: 48, alignment: .leading)
                .background(p.card, in: .rect(cornerRadius: 7))
                .padding(5)
                .background(p.canvas, in: .rect(cornerRadius: 12))
                .overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(p.line) }
                .accessibilityHidden(true)
                Text(theme.label)
                Spacer()
                Image(systemName: "checkmark")
                    .fontWeight(.semibold)
                    .opacity(selected ? 1 : 0)
                    .accessibilityHidden(true)
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
