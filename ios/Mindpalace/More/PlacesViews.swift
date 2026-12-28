import SwiftUI

struct PeopleView: View {
    @Environment(PalaceStore.self) private var store

    var body: some View {
        List {
            if store.people.isEmpty {
                EmptyPlace(title: "Noch keine Personen", text: "Mit einem Kürzel wie @EM weist du Aufgaben jemandem zu.")
                    .bareRow()
            }
            ForEach(store.people) { person in
                HStack(spacing: 12) {
                    Text(person.id)
                        .font(.mono(.footnote, weight: .medium))
                        .frame(minWidth: 38, minHeight: 30)
                        .background(Color.fill, in: .rect(cornerRadius: 8))
                    Text(person.name)
                    Spacer()
                    Text(store.live.count { $0.isOpenTask && $0.assignees.contains(person.id) }, format: .number)
                        .font(.mono(.footnote))
                        .foregroundStyle(.inkMuted)
                        .accessibilityLabel("Offene Aufgaben")
                }
                .accessibilityElement(children: .combine)
                .plateRow()
            }
        }
        .palaceList()
        .navigationTitle("Personen")
    }
}

struct ArchiveView: View {
    @Environment(PalaceStore.self) private var store

    var body: some View {
        let archived = store.entries.filter(\.archived)
        List {
            if archived.isEmpty {
                EmptyPlace(title: "Archiv ist leer", text: "Archivierte Einträge stören nicht mehr, bleiben aber erhalten.")
                    .bareRow()
            }
            ForEach(archived) { entry in
                StoredRow(title: entry.title, topic: store.path(entry.topicID)) { store.setArchived(entry.id, false) }
            }
        }
        .palaceList()
        .navigationTitle("Archiv")
    }
}

struct TrashView: View {
    @Environment(PalaceStore.self) private var store
    @State private var confirming = false

    var body: some View {
        List {
            if store.trash.isEmpty {
                EmptyPlace(title: "Papierkorb ist leer", text: "Gelöschte Einträge liegen hier, bis du sie endgültig entfernst.")
                    .bareRow()
            }
            ForEach(store.trash) { entry in
                StoredRow(title: entry.title, topic: store.path(entry.topicID)) { store.restore(entry.id) }
            }
        }
        .palaceList()
        .navigationTitle("Papierkorb")
        .toolbar {
            if !store.trash.isEmpty {
                Button("Leeren", role: .destructive) { confirming = true }
                    .confirmationDialog("Papierkorb leeren?", isPresented: $confirming, titleVisibility: .visible) {
                        Button("Endgültig löschen", role: .destructive, action: store.emptyTrash)
                    } message: {
                        Text("Das lässt sich nicht rückgängig machen.")
                    }
            }
        }
    }
}

private struct StoredRow: View {
    let title: String
    let topic: String
    let restore: () -> Void

    var body: some View {
        HStack {
            VStack(alignment: .leading, spacing: 4) {
                Text(title)
                if !topic.isEmpty {
                    Text(topic)
                        .font(.ui(.footnote))
                        .foregroundStyle(.inkMuted)
                }
            }
            Spacer()
            Button("Zurückholen", systemImage: "arrow.uturn.left", action: restore)
                .labelStyle(.iconOnly)
                .buttonStyle(.borderless)
        }
        .plateRow()
    }
}
