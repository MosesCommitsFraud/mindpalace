import SwiftUI

struct MoreView: View {
    @Environment(PalaceStore.self) private var store
    @AppStorage(Appearance.key) private var appearance = Appearance.system

    var body: some View {
        @Bindable var store = store
        List {
            if let problem = store.sync.saveError {
                Label { Text(verbatim: problem) } icon: { Image(systemName: "exclamationmark.triangle") }
                    .foregroundStyle(.danger)
                    .plateRow()
            }
            Section {
                MoreLink(route: .people, title: "Personen", icon: "person.2", count: store.people.count)
                MoreLink(route: .tidy, title: "Aufräumen", icon: "square.on.square")
                MoreLink(route: .archive, title: "Archiv", icon: "archivebox", count: store.entries.count(where: \.archived))
                MoreLink(route: .trash, title: "Papierkorb", icon: "trash", count: store.trash.count)
                if store.canUndo {
                    Button(action: store.undoLast) {
                        Label { Text("Letzten Schritt zurücknehmen") } icon: { Image(systemName: "arrow.uturn.backward") }
                    }
                    .plateRow()
                }
            }
            Section {
                MoreLink(route: .ai, title: "KI", icon: "sparkles")
                MoreLink(route: .devices, title: "Geräte", icon: "iphone.and.arrow.forward", status: SyncText(sync: store.sync).short)
                MoreLink(route: .data, title: "Export und Import", icon: "square.and.arrow.up.on.square")
                DatePicker(selection: $store.reminderTime, displayedComponents: .hourAndMinute) {
                    Label("Erinnern um", systemImage: "bell")
                }
                .plateRow()
                Picker(selection: $appearance) {
                    ForEach(Appearance.allCases) { Text($0.label).tag($0) }
                } label: {
                    Label("Darstellung", systemImage: "circle.lefthalf.filled")
                }
                .plateRow()
                MoreLink(route: .about, title: "Über Mindpalace", icon: "info.circle")
            } header: {
                GroupHeader(title: "Einstellungen")
            } footer: {
                GroupFooter(text: "Die Uhrzeit gilt für neue Erinnerungen ohne eigene Zeit, etwa bei Wiederholungen.")
            }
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
    var status: LocalizedStringResource?

    var body: some View {
        NavigationLink(value: route) {
            HStack {
                Label { Text(title) } icon: { Image(systemName: icon) }
                Spacer()
                if let status {
                    Text(status)
                        .font(.ui(.subheadline))
                        .foregroundStyle(.inkMuted)
                }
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
