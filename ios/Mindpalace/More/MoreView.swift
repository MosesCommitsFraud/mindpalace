import SwiftUI

struct MoreView: View {
    @Environment(PalaceStore.self) private var store
    @AppStorage(Appearance.key) private var appearance = Appearance.system

    var body: some View {
        List {
            Section {
                MoreLink(route: .people, title: "Personen", icon: "person.2", count: store.people.count)
                MoreLink(route: .archive, title: "Archiv", icon: "archivebox", count: store.entries.count(where: \.archived))
                MoreLink(route: .trash, title: "Papierkorb", icon: "trash", count: store.trash.count)
            }
            Section {
                MoreLink(route: .ai, title: "KI", icon: "sparkles")
                MoreLink(route: .devices, title: "Geräte koppeln", icon: "iphone.and.arrow.forward")
                MoreLink(route: .data, title: "Export und Import", icon: "square.and.arrow.up.on.square")
                Picker(selection: $appearance) {
                    ForEach(Appearance.allCases) { Text($0.label).tag($0) }
                } label: {
                    Label("Darstellung", systemImage: "circle.lefthalf.filled")
                }
                .plateRow()
                MoreLink(route: .about, title: "Über Mindpalace", icon: "info.circle")
            } header: {
                GroupHeader(title: "Einstellungen")
            }
            Section {
                Button("Beispieldaten zeigen") { store.showDemo(true) }
                Button("Leeren Palace zeigen") { store.showDemo(false) }
            } header: {
                GroupHeader(title: "Nur in dieser Klick-Version")
            } footer: {
                GroupFooter(text: "Alles ist erfunden und nach dem Beenden der App wieder weg.")
            }
            .plateRow()
        }
        .palaceList()
        .navigationTitle("Mehr")
        .toolbarTitleDisplayMode(.inlineLarge)
    }
}

private struct MoreLink: View {
    let route: Route
    let title: LocalizedStringResource
    let icon: String
    var count = 0

    var body: some View {
        NavigationLink(value: route) {
            HStack {
                Label { Text(title) } icon: { Image(systemName: icon) }
                Spacer()
                if count > 0 {
                    Text(count, format: .number)
                        .font(.mono(.footnote))
                        .foregroundStyle(.inkMuted)
                }
            }
        }
        .plateRow()
    }
}
