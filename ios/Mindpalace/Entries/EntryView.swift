import SwiftUI

/// One entry, edited in place: there is no separate edit mode.
struct EntryView: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let id: Entry.ID
    @State private var connecting = false
    @State private var addingLink = false
    @State private var working = false

    var body: some View {
        @Bindable var store = store
        let entry = store[entry: id]
        List {
            EntryNotice(id: id, draft: entry.draft, original: entry.original)
            ForEach(entry.versions) { version in
                VersionCard(version: version) { store.settleVersion(id, version.id, take: $0) }
            }
            EntryText(entry: $store[entry: id])
            if entry.isTask {
                SubtaskSection(subtasks: $store[entry: id].subtasks)
            } else {
                BulletSection(bullets: $store[entry: id].bullets)
            }
            EntryProperties(entry: $store[entry: id], topicPath: store.topic(entry.topicID)?.path)
            if !entry.links.isEmpty {
                ConnectionSection(id: id, links: entry.links.compactMap(store.entry))
            }
            if !entry.resources.isEmpty {
                ResourceSection(owner: id, resources: entry.resources)
            }
            if !entry.original.isEmpty && ![entry.title, "\(entry.title)\n\(entry.body)"].contains(entry.original) {
                OriginalNote(text: entry.original)
            }
        }
        .palaceList()
        .contentMargins(.top, 0, for: .scrollContent)
        .scrollDismissesKeyboard(.interactively)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if entry.isTask {
                ToolbarItem {
                    Button(entry.done ? "Wieder öffnen" : "Erledigen", systemImage: entry.done ? "arrow.uturn.left" : "checkmark") {
                        store.toggleDone(id)
                    }
                }
            }
            ToolbarItem {
                Menu {
                    if store.aiReady {
                        Button(entry.isTask ? "Schritte vorschlagen" : "Strukturieren", systemImage: "sparkles") {
                            think { entry.isTask ? await store.suggestSteps(id) : await store.structure(id) }
                        }
                    }
                    Button("Mit Eintrag verknüpfen", systemImage: "link") { connecting = true }
                    Button("Webadresse hinzufügen", systemImage: "globe") { addingLink = true }
                    if let url = store.shareLink(id) {
                        ShareLink("Als Link teilen", item: url)
                    }
                    Divider()
                    EntryActions(id: id, pinned: entry.pinned)
                    if store.canUndo {
                        Divider()
                        Button("Letzten Schritt zurücknehmen", systemImage: "arrow.uturn.backward", action: store.undoLast)
                    }
                } label: {
                    if working { WorkingDots() } else { Label("Aktionen", systemImage: "ellipsis") }
                }
            }
        }
        .sheet(isPresented: $connecting) {
            EntryPicker(excluded: [id] + entry.links) { store.connect(id, $0) }
        }
        .modifier(WebLinkDialog(isPresented: $addingLink) { store.addWebLink($0, to: id) })
        // initial: the entry may have been deleted in another tab before this one appears
        .onChange(of: store.entry(id) == nil, initial: true) { _, gone in
            if gone { dismiss() }
        }
        .onChange(of: store.entry(id)?.archived == true) { _, archived in
            if archived { dismiss() }
        }
    }

    private func think(_ work: @escaping () async -> Void) {
        working = true
        Task {
            await work()
            working = false
        }
    }
}

/// What the AI has done or still has to do with this note.
private struct EntryNotice: View {
    @Environment(PalaceStore.self) private var store
    let id: Entry.ID
    let draft: Entry.Draft
    let original: String

    var body: some View {
        switch draft {
        case .none:
            EmptyView()
        case .working:
            HStack(spacing: 8) {
                WorkingDots()
                Text("Wird ausformuliert").foregroundStyle(.inkMuted)
            }
            .plateRow()
        case .waiting(let reason):
            VStack(alignment: .leading, spacing: 10) {
                Label("Wartet auf die KI", systemImage: "clock")
                    .font(.ui(.subheadline, weight: .semibold))
                Text(verbatim: reason.isEmpty ? String(localized: "Wird ausformuliert, sobald die KI erreichbar ist.") : reason)
                    .font(.ui(.subheadline))
                    .foregroundStyle(.inkMuted)
                HStack {
                    Button("Nochmal versuchen") { store.core.workOnNotes() }
                        .buttonStyle(PlateButton(filled: true))
                    Button("So lassen") { store.skipAI(id) }
                        .buttonStyle(PlateButton(filled: false))
                }
            }
            .padding(.vertical, 6)
            .plateRow()
        case .proposed(let more):
            VStack(alignment: .leading, spacing: 12) {
                Label("Von der KI ausformuliert", systemImage: "sparkles")
                    .font(.ui(.subheadline, weight: .semibold))
                Text("Deine Notiz: \(original)")
                    .font(.ui(.subheadline))
                    .foregroundStyle(.inkMuted)
                if more > 0 {
                    Text(more == 1 ? "Daraus ist noch ein weiterer Eintrag entstanden." : "Daraus sind noch \(more) weitere Einträge entstanden.")
                        .font(.ui(.subheadline))
                        .foregroundStyle(.inkMuted)
                }
                HStack {
                    Button("Übernehmen") { store.settleProposal(id, accept: true) }
                        .buttonStyle(PlateButton(filled: true))
                    Button("Notiz behalten") { store.settleProposal(id, accept: false) }
                        .buttonStyle(PlateButton(filled: false))
                }
            }
            .padding(.vertical, 6)
            .plateRow()
        }
    }
}

/// Two devices had changed the same text: the other version is kept until the user decides.
private struct VersionCard: View {
    let version: TextVersion
    let settle: (_ take: Bool) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Label("Andere Fassung vom \(version.at.formatted(date: .abbreviated, time: .shortened))", systemImage: "arrow.triangle.branch")
                .font(.ui(.subheadline, weight: .semibold))
            Text(verbatim: version.text)
                .font(.ui(.subheadline))
                .foregroundStyle(.inkMuted)
                .textSelection(.enabled)
            HStack {
                Button("Diese nehmen") { settle(true) }
                    .buttonStyle(PlateButton(filled: true))
                Button("Verwerfen") { settle(false) }
                    .buttonStyle(PlateButton(filled: false))
            }
        }
        .padding(.vertical, 6)
        .plateRow()
    }
}

/// Matte button for actions inside the content (glass is for what floats above it).
struct PlateButton: ButtonStyle {
    @Environment(\.isEnabled) private var isEnabled
    let filled: Bool

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.ui(.subheadline, weight: .medium))
            .foregroundStyle(filled ? .onInk : .ink)
            .padding(.horizontal, 16)
            .padding(.vertical, 10)
            .background(filled ? Color.ink : .fill, in: .capsule)
            .opacity(!isEnabled ? 0.4 : configuration.isPressed ? 0.7 : 1)
    }
}

private struct EntryText: View {
    @Binding var entry: Entry

    var body: some View {
        Section {
            VStack(alignment: .leading, spacing: 10) {
                TextField("Titel", text: $entry.title, axis: .vertical)
                    .font(.ui(.title2, weight: .semibold))
                TextField("Beschreibung", text: $entry.body, axis: .vertical)
                    .foregroundStyle(.ink.opacity(0.85))
            }
            .padding(.horizontal, 16)
            .bareRow()
        }
    }
}

private struct SubtaskSection: View {
    @Binding var subtasks: [Subtask]

    var body: some View {
        Section {
            ForEach($subtasks) { $sub in
                HStack(alignment: .firstTextBaseline, spacing: 12) {
                    EntryMark(isTask: true, done: sub.done, urgent: false) { sub.done.toggle() }
                    LineField(title: "Schritt", text: $sub.text) { subtasks.removeAll { [id = sub.id] in $0.id == id } }
                        .foregroundStyle(sub.done ? .inkFaint : .ink)
                }
            }
            .onDelete { subtasks.remove(atOffsets: $0) }
            .onMove { subtasks.move(fromOffsets: $0, toOffset: $1) }
            AddLine(title: "Schritt hinzufügen") { subtasks.append(Subtask(id: UUID().uuidString, text: $0)) }
        } header: {
            GroupHeader(title: "Unteraufgaben", count: subtasks.isEmpty ? nil : subtasks.count)
        }
        .plateRow()
    }
}

private struct BulletSection: View {
    @Binding var bullets: [String]

    var body: some View {
        Section {
            // bullets have no identity of their own, their place is all there is
            ForEach(bullets.indices, id: \.self) { i in
                HStack(alignment: .firstTextBaseline, spacing: 12) {
                    EntryMark(isTask: false, done: false, urgent: false) {}
                    LineField(title: "Stichpunkt", text: Binding {
                        bullets.indices.contains(i) ? bullets[i] : ""
                    } set: {
                        if bullets.indices.contains(i) { bullets[i] = $0 }
                    }) {
                        if bullets.indices.contains(i) { bullets.remove(at: i) }
                    }
                }
            }
            .onDelete { bullets.remove(atOffsets: $0) }
            AddLine(title: "Stichpunkt hinzufügen") { bullets.append($0) }
        } header: {
            GroupHeader(title: "Stichpunkte")
        }
        .plateRow()
    }
}

/// A line of a list. Emptied, it stays until the keyboard leaves it, then it is removed.
private struct LineField: View {
    let title: LocalizedStringKey
    @Binding var text: String
    let remove: () -> Void
    @State private var emptied = false
    @FocusState private var focused: Bool

    var body: some View {
        TextField(title, text: Binding {
            emptied ? "" : text
        } set: { new in
            emptied = new.allSatisfy(\.isWhitespace)
            if !emptied { text = new }
        }, axis: .vertical)
        .focused($focused)
        .onChange(of: focused) { _, now in
            guard !now, emptied else { return }
            emptied = false
            remove()
        }
    }
}

private struct AddLine: View {
    let title: LocalizedStringKey
    let add: (String) -> Void
    @State private var new = ""
    @FocusState private var adding: Bool

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: "plus")
                .foregroundStyle(.inkFaint)
                .frame(width: 21)
                .accessibilityHidden(true)
            TextField(title, text: $new)
                .focused($adding)
                .submitLabel(.next)
                .onSubmit(submit)
                .onChange(of: adding) { _, now in
                    if !now { submit() }
                }
        }
    }

    private func submit() {
        let text = new.trimmingCharacters(in: .whitespaces)
        guard !text.isEmpty else { return }
        let more = adding
        add(text)
        new = ""
        adding = more
    }
}

private struct EntryProperties: View {
    @Environment(PalaceStore.self) private var store
    @Binding var entry: Entry
    let topicPath: String?

    var body: some View {
        Section {
            Menu {
                TopicChoices { entry.topicID = $0 }
            } label: {
                PropertyRow(label: "Thema", value: topicPath ?? String(localized: "Unsortiert"))
            }
            if entry.isTask {
                DateRow(label: "Fällig", date: $entry.due, components: .date)
                Picker(selection: $entry.priority) {
                    ForEach(Priority.allCases) { Text($0.label).tag($0) }
                } label: {
                    Text("Priorität").foregroundStyle(.inkMuted)
                }
                Menu {
                    RepeatPicker(recurrence: $entry.recurrence)
                } label: {
                    PropertyRow(label: "Wiederholung", value: entry.recurrence.map { String(localized: $0.label) } ?? String(localized: "Nicht wiederholen"))
                }
                DateRow(label: "Erinnerung", date: $entry.remindAt, components: [.date, .hourAndMinute])
                if !store.people.isEmpty {
                    Menu {
                        PeopleToggles(people: store.people, assignees: $entry.assignees)
                    } label: {
                        PropertyRow(label: "Bearbeiter", value: entry.assignees.isEmpty ? String(localized: "Niemand") : entry.assignees.joined(separator: ", "))
                    }
                    .menuActionDismissBehavior(.disabled)
                }
            }
            Picker(selection: $entry.kind) {
                Text("Aufgabe").tag(Entry.Kind.task)
                Text("Gedanke").tag(Entry.Kind.thought)
            } label: {
                Text("Art").foregroundStyle(.inkMuted)
            }
        } header: {
            GroupHeader(title: "Details")
        } footer: {
            GroupFooter(text: "Erfasst am \(entry.createdAt.formatted(date: .long, time: .shortened))")
        }
        .plateRow()
    }
}

struct PropertyRow: View {
    let label: LocalizedStringResource
    let value: String

    var body: some View {
        HStack {
            Text(label)
                .foregroundStyle(.inkMuted)
            Spacer()
            Text(verbatim: value)
                .foregroundStyle(.ink)
                .multilineTextAlignment(.trailing)
        }
        .contentShape(.rect)
    }
}

/// A date that can be missing: a button sets it, a cross clears it.
private struct DateRow: View {
    let label: LocalizedStringResource
    @Binding var date: Date?
    let components: DatePickerComponents

    var body: some View {
        HStack {
            Text(label)
                .foregroundStyle(.inkMuted)
            Spacer()
            if let value = date {
                DatePicker(selection: Binding { value } set: { date = $0 }, displayedComponents: components) { Text(label) }
                    .labelsHidden()
                Button("Entfernen", systemImage: "xmark") { date = nil }
                    .labelStyle(.iconOnly)
                    .buttonStyle(.plain)
                    .foregroundStyle(.inkFaint)
            } else {
                Button("Festlegen") { date = components == .date ? .now : .now.addingTimeInterval(3600) }
                    .buttonStyle(.plain)
            }
        }
    }
}

private struct ConnectionSection: View {
    @Environment(PalaceStore.self) private var store
    let id: Entry.ID
    let links: [Entry]

    var body: some View {
        Section {
            ForEach(links) { other in
                NavigationLink(value: Route.entry(other.id)) {
                    HStack(spacing: 12) {
                        Image(systemName: other.isTask ? (other.done ? "checkmark.square" : "square") : "lightbulb")
                            .foregroundStyle(.inkMuted)
                            .accessibilityHidden(true)
                        Text(verbatim: other.title).lineLimit(2)
                    }
                }
                .swipeActions {
                    Button("Lösen", systemImage: "link.badge.minus", role: .destructive) { store.disconnect(id, other.id) }
                }
            }
        } header: {
            GroupHeader(title: "Verknüpft mit", count: links.count)
        }
        .plateRow()
    }
}

private struct ResourceSection: View {
    @Environment(PalaceStore.self) private var store
    let owner: String
    let resources: [Resource]

    var body: some View {
        Section {
            ForEach(resources) { r in
                if let url = r.url {
                    Link(destination: url) {
                        Label { Text(verbatim: r.name) } icon: { Image(systemName: "globe").foregroundStyle(.inkMuted) }
                    }
                    .swipeActions {
                        Button("Entfernen", systemImage: "trash", role: .destructive) { store.removeResource(r.id, of: owner) }
                    }
                } else {
                    VStack(alignment: .leading, spacing: 3) {
                        Label { Text(verbatim: r.name) } icon: { Image(systemName: "doc").foregroundStyle(.inkMuted) }
                        Text("Liegt nur auf „\(r.device ?? String(localized: "einem anderen Gerät"))“")
                            .font(.ui(.footnote))
                            .foregroundStyle(.inkMuted)
                    }
                }
            }
        } header: {
            GroupHeader(title: "Ressourcen", count: resources.count)
        }
        .plateRow()
    }
}

private struct WebLinkDialog: ViewModifier {
    @Binding var isPresented: Bool
    let add: (String) -> Void
    @State private var address = ""

    func body(content: Content) -> some View {
        content.alert("Webadresse hinzufügen", isPresented: $isPresented) {
            TextField("Adresse", text: $address, prompt: Text(verbatim: "example.org/seite"))
                .keyboardType(.URL)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
            Button("Hinzufügen") {
                add(address)
                address = ""
            }
            Button("Abbrechen", role: .cancel) { address = "" }
        }
    }
}

/// Finds another entry to connect with.
private struct EntryPicker: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let excluded: [Entry.ID]
    let choose: (Entry.ID) -> Void
    @State private var query = ""

    private var candidates: [Entry] {
        let all = query.isEmpty ? store.entries.filter { !$0.inArchive }.sorted { $0.createdAt > $1.createdAt } : store.search(query)
        return Array(all.filter { !excluded.contains($0.id) }.prefix(50))
    }

    var body: some View {
        NavigationStack {
            List(candidates) { entry in
                Button {
                    choose(entry.id)
                    dismiss()
                } label: {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(verbatim: entry.title).lineLimit(2)
                        if let topic = store.topic(entry.topicID) {
                            Text(verbatim: topic.path)
                                .font(.ui(.footnote))
                                .foregroundStyle(.inkMuted)
                        }
                    }
                }
                .plateRow()
            }
            .palaceList()
            .navigationTitle("Verknüpfen mit")
            .navigationBarTitleDisplayMode(.inline)
            .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: "Eintrag suchen")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Abbrechen", systemImage: "xmark", role: .cancel) { dismiss() }
                }
            }
        }
        .font(.ui(.body))
    }
}

private struct OriginalNote: View {
    let text: String

    var body: some View {
        Section {
            Text(verbatim: text)
                .font(.ui(.subheadline))
                .foregroundStyle(.inkMuted)
                .textSelection(.enabled)
        } header: {
            GroupHeader(title: "Ursprüngliche Notiz")
        }
        .plateRow()
    }
}
