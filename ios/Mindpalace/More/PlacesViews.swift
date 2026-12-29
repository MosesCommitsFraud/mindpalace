import SwiftUI

struct PeopleView: View {
    @Environment(PalaceStore.self) private var store
    @State private var editing: PersonDraft?

    var body: some View {
        List {
            if store.people.isEmpty {
                EmptyPlace(icon: "person.2", title: "Noch keine Personen", text: "Mit einem Kürzel wie @EM weist du Aufgaben jemandem zu.") {
                    Button("Person anlegen") { editing = PersonDraft() }
                        .buttonStyle(PlateButton(filled: true))
                }
                .bareRow()
            }
            ForEach(store.people) { person in
                Button { editing = PersonDraft(person) } label: { PersonRow(person: person) }
                    .plateRow()
                    .swipeActions {
                        Button("Entfernen", systemImage: "trash", role: .destructive) { store.deletePerson(person.id) }
                    }
            }
        }
        .palaceList()
        .navigationTitle("Personen")
        .toolbar {
            Button("Person anlegen", systemImage: "plus") { editing = PersonDraft() }
        }
        .sheet(item: $editing) { PersonEditor(draft: $0) }
    }
}

private struct PersonRow: View {
    let person: Person

    var body: some View {
        HStack(spacing: 12) {
            PersonTag(code: person.id, style: .footnote)
                .frame(minWidth: 38, alignment: .leading)
            Text(verbatim: person.name)
            if person.isMe {
                Text("Ich")
                    .font(.ui(.footnote))
                    .foregroundStyle(.inkMuted)
            }
            Spacer()
            Text(person.open, format: .number)
                .font(.ui(.subheadline))
                .monospacedDigit()
                .foregroundStyle(.inkMuted)
                .accessibilityLabel("\(person.open) offene Aufgaben")
        }
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
    }
}

struct PersonDraft: Identifiable {
    let id = UUID()
    /// nil = a new person
    var old: Person.ID?
    var code = ""
    var name = ""
    var aliases = ""
    var isMe = false

    init(isMe: Bool = false) {
        self.isMe = isMe
    }

    init(_ p: Person) {
        (old, code, name, aliases, isMe) = (p.id, p.id, p.name, p.aliases, p.isMe)
    }
}

struct PersonEditor: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State var draft: PersonDraft
    @State private var problem: String?

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Kürzel, z. B. EM", text: $draft.code)
                        .textInputAutocapitalization(.characters)
                        .autocorrectionDisabled()
                    TextField("Name", text: $draft.name)
                        .textContentType(.name)
                    TextField("Auch genannt (mit Komma getrennt)", text: $draft.aliases)
                    Toggle("Das bin ich", isOn: $draft.isMe)
                } footer: {
                    if let problem {
                        Text(verbatim: problem).font(.ui(.footnote)).foregroundStyle(.danger)
                    } else {
                        VStack(alignment: .leading, spacing: 8) {
                            GroupFooter(text: "An Namen und Spitznamen erkennt die KI, wer gemeint ist.")
                            if draft.isMe && store.sync.isPaired {
                                GroupFooter(text: "Deinen eigenen Namen sieht auch, wer das Gateway betreibt.")
                            }
                        }
                    }
                }
                .plateRow()
            }
            .scrollContentBackground(.hidden)
            .background { Backdrop() }
            .navigationTitle(draft.old == nil ? "Neue Person" : "Person bearbeiten")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Abbrechen", systemImage: "xmark", role: .cancel) { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Sichern", systemImage: "checkmark", action: save)
                        .disabled(draft.code.allSatisfy(\.isWhitespace))
                }
            }
        }
        .paper()
        .presentationDetents([.medium, .large])
    }

    private func save() {
        do {
            try store.savePerson(draft.old, Person(id: draft.code, name: draft.name, aliases: draft.aliases, isMe: draft.isMe))
            dismiss()
        } catch {
            problem = message(of: error)
        }
    }
}

struct ArchiveView: View {
    @Environment(PalaceStore.self) private var store

    var body: some View {
        let entries = store.entries.filter(\.archived)
        // a topic inside an archived one comes back with it
        let topics = store.topics.filter { $0.archived && store.topic($0.parentID)?.archived != true }
        List {
            if entries.isEmpty && topics.isEmpty {
                EmptyPlace(icon: "archivebox", title: "Archiv ist leer", text: "Archiviertes stört nicht mehr, bleibt aber erhalten.")
                    .bareRow()
            }
            if !topics.isEmpty {
                Section {
                    ForEach(topics) { topic in
                        StoredRow(title: topic.name, detail: store.topic(topic.parentID)?.path) { store.setTopicArchived(topic.id, false) }
                    }
                } header: {
                    GroupHeader(title: "Themen", count: topics.count)
                }
            }
            if !entries.isEmpty {
                Section {
                    ForEach(entries) { entry in
                        StoredRow(title: entry.title, detail: store.topic(entry.topicID)?.path) { store.setArchived(entry.id, false) }
                    }
                } header: {
                    GroupHeader(title: "Einträge", count: entries.count)
                }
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
                EmptyPlace(icon: "trash", title: "Papierkorb ist leer", text: "Gelöschtes liegt hier, bis du es endgültig entfernst.")
                    .bareRow()
            }
            ForEach(store.trash) { item in
                StoredRow(title: item.title, detail: item.isTopic ? String(localized: "Thema") : nil, at: item.deletedAt) { store.restore(item.id) }
                    .swipeActions {
                        Button("Endgültig löschen", systemImage: "trash", role: .destructive) { store.purge(item.id) }
                    }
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
    let detail: String?
    var at: Date?
    let restore: () -> Void

    var body: some View {
        HStack {
            VStack(alignment: .leading, spacing: 4) {
                Text(verbatim: title)
                HStack(spacing: 8) {
                    if let detail { Text(verbatim: detail) }
                    if let at { Text(at, format: .relative(presentation: .named)) }
                }
                .font(.ui(.footnote))
                .foregroundStyle(.inkMuted)
            }
            Spacer()
            Button("Zurückholen", systemImage: "arrow.uturn.left", action: restore)
                .labelStyle(.iconOnly)
                .buttonStyle(.borderless)
        }
        .plateRow()
    }
}

/// Entries that say the same, and topics that exist twice after two devices were paired.
struct TidyView: View {
    @Environment(PalaceStore.self) private var store
    @State private var merging: EntryPair.ID?

    var body: some View {
        let pairs = store.duplicates()
        let topics = store.sameTopics()
        List {
            if pairs.isEmpty && topics.isEmpty {
                EmptyPlace(icon: "checkmark.circle", title: "Alles aufgeräumt", text: "Hier erscheinen Einträge, die dasselbe sagen, und Themen, die es doppelt gibt.")
                    .bareRow()
            }
            ForEach(topics) { pair in
                Section {
                    Text(verbatim: pair.a.path)
                    Text(verbatim: pair.b.path)
                    Button("Zusammenlegen") { store.mergeTopics(pair) }
                } header: {
                    GroupHeader(title: "Gleiches Thema")
                }
                .plateRow()
            }
            ForEach(pairs) { pair in
                Section {
                    EntryRow(entry: pair.a)
                    EntryRow(entry: pair.b)
                    HStack {
                        Button(merging == pair.id ? "Wird zusammengeführt" : "Zusammenführen") {
                            merging = pair.id
                            Task {
                                await store.mergeDuplicate(pair)
                                merging = nil
                            }
                        }
                        .buttonStyle(PlateButton(filled: true))
                        Button("Verschieden") { store.ignoreDuplicate(pair) }
                            .buttonStyle(PlateButton(filled: false))
                    }
                    .disabled(merging != nil)
                    .plateRow()
                } header: {
                    GroupHeader(title: "Sagen vielleicht dasselbe")
                }
            }
        }
        .palaceList()
        .navigationTitle("Aufräumen")
    }
}
