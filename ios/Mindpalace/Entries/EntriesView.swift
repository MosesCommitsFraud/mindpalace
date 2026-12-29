import SwiftUI

struct EntriesView: View {
    @Environment(PalaceStore.self) private var store
    @State private var filter = EntryFilter.open
    @State private var person: Person.ID?
    @State private var query = ""
    @State private var searching = false

    var body: some View {
        List {
            if !query.isEmpty {
                SearchResults(entries: store.search(query))
            } else if store.entries.isEmpty {
                EmptyPlace(icon: "square.and.pencil", title: "Noch nichts hier", text: "Tippe unten auf das Plus und schreib deinen ersten Gedanken auf. Sortieren kannst du später.")
                    .bareRow()
            } else {
                EntryGroups(groups: store.groups(filter, person: person))
            }
        }
        .palaceList()
        .contentMargins(.top, 8, for: .scrollContent)
        .animation(.default, value: store.entries)
        .navigationTitle("Einträge")
        .pageHead(search: $query, isSearching: $searching, prompt: "Einträge durchsuchen") {
            PageTitle("Einträge")
        } actions: {
            if !store.people.isEmpty { PersonFilter(people: store.people, selection: $person) }
        } below: {
            if !store.entries.isEmpty { FilterBar(filter: $filter, person: person) }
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
            ZStack {
                if let selection {
                    Text(verbatim: selection)
                        .font(.mono(.subheadline, weight: .medium))
                        .foregroundStyle(.onInk)
                        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
                        .padding(.horizontal, 10)
                        .frame(minWidth: 44, minHeight: 44)
                        .glass(filled: true)
                } else {
                    RoundIcon(icon: "person.2", style: .glass)
                }
            }
            .accessibilityElement(children: .combine)
            .accessibilityLabel("Nach Person filtern")
            .accessibilityValue(Text(verbatim: selection ?? ""))
        }
    }
}

private struct EntryGroups: View {
    let groups: [EntryGroup]

    var body: some View {
        if groups.isEmpty {
            EmptyPlace(icon: "checkmark.circle", title: "Alles erledigt", text: "Für diesen Filter gibt es gerade keine Einträge.")
                .bareRow()
        }
        ForEach(groups) { group in
            Section {
                ForEach(group.entries) { EntryRow(entry: $0) }
            } header: {
                GroupHeader(title: group.label, color: group.id == .overdue ? .danger : .ink, count: group.entries.count)
                    .listRowInsets(EdgeInsets(top: 0, leading: 4, bottom: 6, trailing: 4))
            }
        }
    }
}

struct SearchResults: View {
    let entries: [Entry]

    var body: some View {
        if entries.isEmpty {
            EmptyPlace(icon: "magnifyingglass", title: "Nichts gefunden", text: "Versuch es mit einem anderen Wort oder dem Namen eines Themas.")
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
    let person: Person.ID?

    var body: some View {
        ScrollView(.horizontal) {
            GlassEffectContainer(spacing: 4) {
                HStack(spacing: 8) {
                    ForEach(EntryFilter.allCases) { item in
                        FilterChip(label: item.label, icon: item.icon, count: store.count(item, person: person), selected: item == filter) {
                            withAnimation(.snappy) { filter = item }
                        }
                    }
                }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 4)
        }
        .scrollIndicators(.hidden)
        // the glass swells a little when it is touched
        .scrollClipDisabled()
    }
}

private struct FilterChip: View {
    let label: LocalizedStringResource
    let icon: String
    let count: Int
    let selected: Bool
    let select: () -> Void

    var body: some View {
        Button(action: select) {
            HStack(spacing: 6) {
                Image(systemName: icon)
                    .imageScale(.small)
                    .symbolVariant(selected ? .fill : .none)
                    .accessibilityHidden(true)
                Text(label)
                Text(count, format: .number)
                    .monospacedDigit()
                    .opacity(0.6)
            }
            .font(.ui(.subheadline, weight: .medium))
            .foregroundStyle(selected ? .onInk : .ink)
            .padding(.horizontal, 14)
            .padding(.vertical, 9)
            .contentShape(.capsule)
            .glass(filled: selected)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
