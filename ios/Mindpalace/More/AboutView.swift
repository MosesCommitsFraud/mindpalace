import SwiftUI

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
        .background { Backdrop() }
        .navigationTitle(Text(verbatim: name))
        .navigationBarTitleDisplayMode(.inline)
        .task {
            guard let url = Bundle.main.url(forResource: file, withExtension: "txt") else { return }
            text = (try? String(contentsOf: url, encoding: .utf8)) ?? ""
        }
    }
}
