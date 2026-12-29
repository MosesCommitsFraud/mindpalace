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
        let entry = store[entry: id]
        List {
            EntryNotice(id: id, draft: entry.draft, original: entry.original)
            ForEach(entry.versions) { version in
                VersionCard(version: version) { store.settleVersion(id, version.id, take: $0) }
            }
            EntryFields(id: id)
            if !entry.links.isEmpty {
                ConnectionSection(id: id, links: entry.links.compactMap(store.entry))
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
            KeyboardClose()
            ToolbarItem {
                Menu {
                    if store.aiReady {
                        Button(entry.isTask ? "Schritte vorschlagen" : "Strukturieren", systemImage: entry.isTask ? "checklist" : "list.bullet.indent") {
                            think { entry.isTask ? await store.suggestSteps(id) : await store.structure(id) }
                        }
                    }
                    if let url = store.shareLink(id) {
                        ShareLink("Als Link teilen", item: url)
                    }
                    Divider()
                    Button("Archivieren", systemImage: "archivebox") { store.setArchived(id, true) }
                    Button("Löschen", systemImage: "trash", role: .destructive) { store.delete(id) }
                    if store.canUndo {
                        Divider()
                        Button("Letzten Schritt zurücknehmen", systemImage: "arrow.uturn.backward", action: store.undoLast)
                    }
                } label: {
                    if working { WorkingDots() } else { Label("Aktionen", systemImage: "ellipsis") }
                }
            }
            if entry.isTask {
                ToolbarItem(placement: .bottomBar) { DoneButton(done: entry.done) { store.toggleDone(id) } }
            }
            ToolbarSpacer(.flexible, placement: .bottomBar)
            ToolbarItemGroup(placement: .bottomBar) {
                Button(entry.pinned ? "Lösen" : "Anpinnen", systemImage: entry.pinned ? "pin.slash" : "pin") { store.setPinned(id, !entry.pinned) }
                Menu("Verschieben", systemImage: "folder") {
                    TopicChoices { store.move(id, to: $0) }
                }
                Menu("Verknüpfen", systemImage: "link") {
                    Button("Mit Eintrag verknüpfen", systemImage: "link") { connecting = true }
                    Button("Webadresse hinzufügen", systemImage: "globe") { addingLink = true }
                }
            }
        }
        .toolbarVisibility(.hidden, for: .tabBar)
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

/// The one thing most entries are opened for, always within reach of the thumb.
private struct DoneButton: View {
    let done: Bool
    let toggle: () -> Void

    var body: some View {
        // no Label: a bar at the bottom would show only its icon
        let label = HStack(spacing: 7) {
            Image(systemName: done ? "arrow.uturn.backward" : "checkmark")
            Text(done ? "Wieder öffnen" : "Erledigen")
        }
        .font(.ui(.body, weight: .semibold))
        .fixedSize()
        .padding(.horizontal, 6)
        if done {
            Button(action: toggle) { label }
        } else {
            Button(action: toggle) { label.foregroundStyle(.onInk) }
                .buttonStyle(.glassProminent)
        }
    }
}

/// Everything of an entry that can be changed, as sections of a list.
struct EntryFields: View {
    @Environment(PalaceStore.self) private var store
    let id: Entry.ID

    var body: some View {
        @Bindable var store = store
        let entry = store[entry: id]
        EntryText(entry: $store[entry: id])
        if entry.isTask {
            SubtaskSection(subtasks: $store[entry: id].subtasks)
        } else {
            BulletSection(bullets: $store[entry: id].bullets)
        }
        EntryProperties(entry: $store[entry: id], topicPath: store.topic(entry.topicID)?.path)
        ResourceSection(owner: id, resources: entry.resources)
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
        case .working, .waiting(reason: ""):
            HStack(spacing: 8) {
                WorkingDots()
                Text("Wird ausformuliert").foregroundStyle(.inkMuted)
            }
            .plateRow()
        case .waiting(let reason):
            VStack(alignment: .leading, spacing: 10) {
                Label("Wartet auf die KI", systemImage: "clock")
                    .font(.ui(.subheadline, weight: .semibold))
                Text(verbatim: reason)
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
        case .proposed(let added):
            let more = added.count { store.entry($0) != nil }
            VStack(alignment: .leading, spacing: 12) {
                Label("Von der KI ausformuliert", systemImage: "brain")
                    .font(.ui(.subheadline, weight: .semibold))
                Text("Deine Notiz: \(original)")
                    .font(.ui(.subheadline))
                    .foregroundStyle(.inkMuted)
                if more > 0 {
                    Text("Daraus sind noch \(more) weitere Einträge entstanden.")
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
                PropertyRow(icon: "folder", label: "Thema", value: topicPath ?? String(localized: "Unsortiert"))
            }
            if entry.isTask {
                DateRow(icon: "calendar", label: "Fällig", date: $entry.due, components: .date)
                Menu {
                    PriorityChoices(priority: $entry.priority)
                } label: {
                    PropertyRow(icon: "flag", label: "Priorität", value: String(localized: entry.priority.label))
                }
                Menu {
                    RepeatPicker(recurrence: $entry.recurrence)
                } label: {
                    PropertyRow(icon: "repeat", label: "Wiederholung", value: entry.recurrence.map { String(localized: $0.label) } ?? String(localized: "Nie"))
                }
                DateRow(icon: "bell", label: "Erinnerung", date: $entry.remindAt, components: [.date, .hourAndMinute])
                if !store.people.isEmpty {
                    Menu {
                        PeopleToggles(people: store.people, assignees: $entry.assignees)
                    } label: {
                        PropertyRow(icon: "person", label: "Bearbeiter", value: entry.assignees.isEmpty ? String(localized: "Niemand") : entry.assignees.joined(separator: ", "))
                    }
                    .menuActionDismissBehavior(.disabled)
                }
            }
            Menu {
                Picker("Art", selection: $entry.kind) {
                    Text("Aufgabe").tag(Entry.Kind.task)
                    Text("Gedanke").tag(Entry.Kind.thought)
                }
            } label: {
                PropertyRow(icon: entry.isTask ? "checkmark.square" : "lightbulb", label: "Art", value: entry.isTask ? String(localized: "Aufgabe") : String(localized: "Gedanke"))
            }
        } header: {
            GroupHeader(title: "Details")
        } footer: {
            GroupFooter(text: "Erfasst am \(entry.createdAt.formatted(date: .long, time: .shortened))")
        }
        .plateRow()
    }
}

struct PropertyLabel: View {
    let icon: String
    let label: LocalizedStringResource

    var body: some View {
        Label { Text(label) } icon: { Image(systemName: icon).imageScale(.medium).frame(width: 22) }
            .labelStyle(PropertyLabelStyle())
            .foregroundStyle(.inkMuted)
    }
}

private struct PropertyLabelStyle: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 10) {
            configuration.icon
            // beside a date and a time there is little room, and a single word has no good place to break
            configuration.title
                .lineLimit(1)
                .minimumScaleFactor(0.7)
        }
    }
}

/// What can be changed looks like a button, in the shape the system gives its dates.
private struct ValueChip: View {
    let value: String
    var icon = "chevron.up.chevron.down"

    var body: some View {
        HStack(spacing: 7) {
            Text(verbatim: value)
                .lineLimit(1)
                .truncationMode(.head)
            Image(systemName: icon)
                .font(.system(.caption2, weight: .semibold))
                .foregroundStyle(.inkMuted)
                .accessibilityHidden(true)
        }
        .foregroundStyle(.ink)
        .padding(.horizontal, 12)
        .padding(.vertical, 6)
        .background(Color.fill, in: .capsule)
    }
}

/// The label of a menu: the whole row opens it.
struct PropertyRow: View {
    var icon: String?
    let label: LocalizedStringResource
    let value: String

    var body: some View {
        HStack {
            if let icon { PropertyLabel(icon: icon, label: label) } else { Text(label).foregroundStyle(.inkMuted) }
            Spacer(minLength: 12)
            ValueChip(value: value)
        }
        .contentShape(.rect)
    }
}

/// A date that can be missing: a button sets it, a cross clears it.
private struct DateRow: View {
    let icon: String
    let label: LocalizedStringResource
    @Binding var date: Date?
    let components: DatePickerComponents

    var body: some View {
        HStack {
            PropertyLabel(icon: icon, label: label)
            Spacer()
            if let value = date {
                DatePicker(selection: Binding { value } set: { date = $0 }, displayedComponents: components) { Text(label) }
                    .labelsHidden()
                Button("Entfernen", systemImage: "xmark.circle.fill") { date = nil }
                    .labelStyle(.iconOnly)
                    .buttonStyle(.plain)
                    .foregroundStyle(.inkFaint)
            } else {
                Button { date = components == .date ? .now : .now.addingTimeInterval(3600) } label: {
                    ValueChip(value: String(localized: "Festlegen"), icon: "plus")
                }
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
                        Image(systemName: other.isTask ? (other.done ? "checkmark.circle.fill" : "circle") : "lightbulb")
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
        .paper()
    }
}

struct OriginalNote: View {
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
