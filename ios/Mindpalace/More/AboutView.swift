import SwiftUI

/// Public pages, the same addresses as in the App Store.
private enum Page {
    private static let folder = "https://github.com/MosesCommitsFraud/mindpalace/blob/master/docs/"
    static let privacy = URL(string: folder + (Bundle.main.preferredLocalizations.first?.hasPrefix("de") == true ? "DATENSCHUTZ.md" : "PRIVACY.md"))!
    static let help = URL(string: folder + "SUPPORT.md")!
}

struct AboutView: View {
    private func info(_ key: String) -> String {
        Bundle.main.object(forInfoDictionaryKey: key) as? String ?? ""
    }

    var body: some View {
        List {
            Section {
                LabeledContent("Version") { Text(verbatim: info("CFBundleShortVersionString")).font(.mono(.subheadline)) }
                LabeledContent("Build") { Text(verbatim: info("CFBundleVersion")).font(.mono(.subheadline)) }
            } footer: {
                GroupFooter(text: "Deine Daten liegen auf diesem iPhone. Sie verlassen es nur, wenn du ein Gerät koppelst oder eine KI einrichtest. Kein Konto, keine Werbung, keine Auswertung.")
            }
            .plateRow()
            Section {
                Link(destination: Page.privacy) { Label("Datenschutzerklärung", systemImage: "hand.raised") }
                Link(destination: Page.help) { Label("Hilfe und Kontakt", systemImage: "questionmark.circle") }
            }
            .plateRow()
            Section {
                LicenseLink(name: "Funnel Sans", file: "OFL-FunnelSans")
                LicenseLink(name: "Geist Mono", file: "OFL-GeistMono")
                LicenseLink(name: "Lucide", file: "LICENSE-LUCIDE")
                LicenseLink(name: "Rust", file: "LICENSES-RUST")
            } header: {
                GroupHeader(title: "Lizenzen")
            }
            .plateRow()
        }
        .palaceList()
        .navigationTitle("Über Mindpalace")
        .navigationBarTitleDisplayMode(.inline)
    }
}

private struct LicenseLink: View {
    let name: String
    let file: String

    var body: some View {
        NavigationLink {
            LicenseView(name: name, file: file)
        } label: {
            Text(verbatim: name)
        }
    }
}

private struct LicenseView: View {
    let name: String
    let file: String
    /// Paragraphs: the Rust libraries bring far too much for a single text.
    @State private var paragraphs: [String] = []

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 12) {
                ForEach(paragraphs.indices, id: \.self) { Text(verbatim: paragraphs[$0]) }
            }
            .font(.mono(.caption))
            .padding(20)
        }
        .background { Backdrop() }
        .navigationTitle(Text(verbatim: name))
        .navigationBarTitleDisplayMode(.inline)
        .task {
            guard let url = Bundle.main.url(forResource: file, withExtension: "txt") else { return }
            paragraphs = ((try? String(contentsOf: url, encoding: .utf8)) ?? "").components(separatedBy: "\n\n")
        }
    }
}
