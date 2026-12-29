import SwiftUI

struct EntriesView: View {
    @Environment(PalaceStore.self) private var store
    @State private var filter = EntryFilter.open
    @State private var person: Person.ID?
    @State private var query = ""

    var body: some View {
        List {
            if !query.isEmpty {
                SearchResults(entries: store.search(query))
            } else if store.entries.isEmpty {
                EmptyPlace(title: "Noch nichts hier", text: "Tippe unten auf das Plus und schreib deinen ersten Gedanken auf. Sortieren kannst du später.")
                    .bareRow()
            } else {
                EntryGroups(groups: store.groups(filter, person: person))
            }
        }
        .palaceList()
        .contentMargins(.top, 8, for: .scrollContent)
        .animation(.default, value: store.entries)
        .safeAreaBar(edge: .top) {
            if query.isEmpty && !store.entries.isEmpty { FilterBar(filter: $filter) }
        }
        .navigationTitle("Einträge")
        .toolbarTitleDisplayMode(.inlineLarge)
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: "Einträge durchsuchen")
        .toolbar {
            if !store.people.isEmpty {
                PersonFilter(people: store.people, selection: $person)
            }
        }
        .onChange(of: store.people.map(\.id)) { _, ids in
            if let person, !ids.contains(person) { self.person = nil }
        }
    }
}

private struct PersonFilter: View {
    let people: [Person]
    @Binding var selection: Person.ID?

    var body: some View {
        Menu {
            Picker("Person", selection: $selection) {
                Text("Alle").tag(Person.ID?.none)
                ForEach(people) { person in
                    (person.isMe ? Text("Meine Aufgaben") : Text(verbatim: person.name.isEmpty ? person.id : person.name))
                        .tag(Person.ID?.some(person.id))
                }
            }
        } label: {
            if let selection {
                Text(verbatim: selection).font(.mono(.subheadline, weight: .medium))
            } else {
                Label("Nach Person filtern", systemImage: "person.2")
            }
        }
    }
}

private struct EntryGroups: View {
    let groups: [EntryGroup]

    var body: some View {
        if groups.isEmpty {
            EmptyPlace(title: "Alles erledigt", text: "Für diesen Filter gibt es gerade keine Einträge.")
                .bareRow()
        }
        ForEach(groups) { group in
            Section {
                ForEach(group.entries) { EntryRow(entry: $0) }
            } header: {
                GroupHeader(title: group.label, count: group.entries.count)
            }
        }
    }
}

struct SearchResults: View {
    let entries: [Entry]

    var body: some View {
        if entries.isEmpty {
            EmptyPlace(title: "Nichts gefunden", text: "Versuch es mit einem anderen Wort oder dem Namen eines Themas.")
                .bareRow()
        } else {
            Section {
                ForEach(entries) { EntryRow(entry: $0) }
            }
        }
    }
}

private struct FilterBar: View {
    @Environment(PalaceStore.self) private var store
    @Binding var filter: EntryFilter

    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 8) {
                ForEach(EntryFilter.allCases) { item in
                    FilterChip(label: item.label, count: store.counts[item] ?? 0, selected: item == filter) { filter = item }
                }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 6)
        }
        .scrollIndicators(.hidden)
    }
}

private struct FilterChip: View {
    let label: LocalizedStringResource
    let count: Int
    let selected: Bool
    let select: () -> Void

    var body: some View {
        Button(action: select) {
            HStack(spacing: 6) {
                Text(label)
                    .font(.ui(.subheadline, weight: .medium))
                Text(count, format: .number)
                    .font(.mono(.caption))
                    .opacity(0.65)
            }
            .foregroundStyle(selected ? .onInk : .ink)
            .padding(.horizontal, 13)
            .padding(.vertical, 8)
            .background(selected ? Color.ink : .card, in: .capsule)
            .overlay { Capsule().strokeBorder(selected ? .clear : .line) }
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
