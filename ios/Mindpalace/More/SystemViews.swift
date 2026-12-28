import SwiftUI

struct DevicesView: View {
    var body: some View {
        List {
            EmptyPlace(title: "Mehrere Geräte", text: "Dieses iPhone funktioniert für sich allein. Mit einem eigenen Gateway gleicht es sich verschlüsselt mit deinen anderen Geräten ab.") {
                Button("Einladung einlösen") {}
                    .buttonStyle(PlateButton(filled: true))
                    .disabled(true)
                    .opacity(0.4)
                Text("Kommt in einer späteren Version.")
                    .font(.ui(.footnote))
                    .foregroundStyle(.inkMuted)
            }
            .bareRow()
        }
        .palaceList()
        .navigationTitle("Geräte koppeln")
        .navigationBarTitleDisplayMode(.inline)
    }
}

struct DataView: View {
    var body: some View {
        List {
            Section {
                Button("Alles exportieren", systemImage: "square.and.arrow.up") {}
                Button("Aus Datei importieren", systemImage: "square.and.arrow.down") {}
            } footer: {
                GroupFooter(text: "Eine Datei im selben Format wie am PC. In dieser Klick-Version noch ohne Funktion.")
            }
            .disabled(true)
            .plateRow()
        }
        .palaceList()
        .navigationTitle("Export und Import")
        .navigationBarTitleDisplayMode(.inline)
    }
}

struct AboutView: View {
    private var version: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? ""
    }

    var body: some View {
        List {
            Section {
                LabeledContent("Version") { Text(version).font(.mono(.subheadline)) }
            } footer: {
                GroupFooter(text: "Deine Daten liegen auf diesem iPhone. Kein Konto, keine Werbung, keine Auswertung.")
            }
            .plateRow()
            Section {
                LicenseLink(name: "Funnel Sans", file: "OFL-FunnelSans")
                LicenseLink(name: "Geist Mono", file: "OFL-GeistMono")
                LicenseLink(name: "Lucide", file: "LICENSE-LUCIDE")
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
    @State private var text = ""

    var body: some View {
        ScrollView {
            Text(verbatim: text)
                .font(.mono(.caption))
                .padding(20)
        }
        .background(Color.canvas)
        .navigationTitle(Text(verbatim: name))
        .navigationBarTitleDisplayMode(.inline)
        .task {
            guard let url = Bundle.main.url(forResource: file, withExtension: "txt") else { return }
            text = (try? String(contentsOf: url, encoding: .utf8)) ?? ""
        }
    }
}
