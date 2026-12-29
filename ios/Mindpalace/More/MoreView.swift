import SwiftUI

struct MoreView: View {
    @Environment(PalaceStore.self) private var store

    var body: some View {
        @Bindable var store = store
        let info = store.storage
        // what counts is the server; alone, it is this iPhone
        let used = info.server?.used ?? info.entries + info.files
        List {
            if let problem = store.sync.saveError ?? store.sync.filesProblem {
                Label { Text(verbatim: problem) } icon: { Image(systemName: "exclamationmark.triangle") }
                    .foregroundStyle(.danger)
                    .plateRow()
            }
            Section {
                MoreLink(route: .people, title: "Personen", icon: "person.2", count: store.people.count)
                MoreLink(route: .tidy, title: "Aufräumen", icon: "tray.full")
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
                MoreLink(route: .ai, title: "KI", icon: "brain")
                MoreLink(route: .devices, title: "Geräte", icon: "macbook.and.iphone", status: SyncText(sync: store.sync).short)
                MoreLink(route: .storage, title: "Speicher", icon: "internaldrive", status: "\(used.formatted(.byteCount(style: .memory, spellsOutZero: false)))")
                MoreLink(route: .data, title: "Export und Import", icon: "square.and.arrow.up")
                DatePicker(selection: $store.reminderTime, displayedComponents: .hourAndMinute) {
                    Label("Erinnern um", systemImage: "bell")
                }
                .plateRow()
                MoreLink(route: .look, title: "Darstellung", icon: "circle.lefthalf.filled", status: Theme.shared.current == .neutral ? nil : Theme.shared.current.label)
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
                        .font(.ui(.subheadline))
                        .monospacedDigit()
                        .foregroundStyle(.inkMuted)
                }
            }
        }
        .plateRow()
    }
}
