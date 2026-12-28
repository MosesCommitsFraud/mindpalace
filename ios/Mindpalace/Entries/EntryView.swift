import SwiftUI

/// One entry, edited in place: there is no separate edit mode.
struct EntryView: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let id: Entry.ID

    var body: some View {
        @Bindable var store = store
        let entry = store[entry: id]
        List {
            if entry.draft == .proposed {
                ProposalCard(original: entry.original) { store.resolveDraft(id, keepOriginal: $0) }
                    .plateRow()
            }
            EntryText(entry: $store[entry: id])
            if entry.isTask {
                SubtaskSection(subtasks: $store[entry: id].subtasks)
            } else {
                BulletSection(bullets: entry.bullets)
            }
            EntryProperties(entry: $store[entry: id], topicPath: store.path(entry.topicID))
            if !entry.original.isEmpty && entry.original != entry.title {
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
                Menu("Aktionen", systemImage: "ellipsis") {
                    EntryActions(id: id, pinned: entry.pinned)
                }
            }
        }
        // initial: the entry may have been deleted in another tab before this one appears
        .onChange(of: store.entry(id) == nil, initial: true) { _, gone in
            if gone { dismiss() }
        }
        .onChange(of: store.entry(id)?.archived == true) { _, archived in
            if archived { dismiss() }
        }
    }
}

private struct ProposalCard: View {
    let original: String
    let resolve: (_ keepOriginal: Bool) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Label("Von der KI ausformuliert", systemImage: "sparkles")
                .font(.ui(.subheadline, weight: .semibold))
            Text("Deine Notiz: \(original)")
                .font(.ui(.subheadline))
                .foregroundStyle(.inkMuted)
            HStack {
                Button("Übernehmen") { resolve(false) }
                    .buttonStyle(PlateButton(filled: true))
                Button("Notiz behalten") { resolve(true) }
                    .buttonStyle(PlateButton(filled: false))
            }
        }
        .padding(.vertical, 6)
    }
}

/// Matte button for actions inside the content (glass is for what floats above it).
struct PlateButton: ButtonStyle {
    let filled: Bool

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.ui(.subheadline, weight: .medium))
            .foregroundStyle(filled ? .onInk : .ink)
            .padding(.horizontal, 16)
            .padding(.vertical, 10)
            .background(filled ? Color.ink : .fill, in: .capsule)
            .opacity(configuration.isPressed ? 0.7 : 1)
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
    @State private var new = ""
    @FocusState private var adding: Bool

    var body: some View {
        Section {
            ForEach($subtasks) { $sub in
                HStack(alignment: .firstTextBaseline, spacing: 12) {
                    EntryMark(isTask: true, done: sub.done, urgent: false) { sub.done.toggle() }
                    TextField("Schritt", text: $sub.text, axis: .vertical)
                        .foregroundStyle(sub.done ? .inkFaint : .ink)
                }
            }
            .onDelete { subtasks.remove(atOffsets: $0) }
            .onMove { subtasks.move(fromOffsets: $0, toOffset: $1) }
            HStack(spacing: 12) {
                Image(systemName: "plus")
                    .foregroundStyle(.inkFaint)
                    .frame(width: 21)
                    .accessibilityHidden(true)
                TextField("Schritt hinzufügen", text: $new)
                    .focused($adding)
                    .submitLabel(.next)
                    .onSubmit(add)
            }
        } header: {
            GroupHeader(title: "Unteraufgaben", count: subtasks.isEmpty ? nil : subtasks.count)
        }
        .plateRow()
    }

    private func add() {
        let text = new.trimmingCharacters(in: .whitespaces)
        guard !text.isEmpty else { return }
        subtasks.append(Subtask(id: UUID().uuidString, text: text))
        new = ""
        adding = true
    }
}

private struct BulletSection: View {
    let bullets: [String]

    var body: some View {
        if !bullets.isEmpty {
            Section {
                ForEach(bullets, id: \.self) { bullet in
                    HStack(alignment: .firstTextBaseline, spacing: 12) {
                        EntryMark(isTask: false, done: false, urgent: false) {}
                        Text(bullet)
                    }
                }
            } header: {
                GroupHeader(title: "Stichpunkte")
            }
            .plateRow()
        }
    }
}

private struct EntryProperties: View {
    @Binding var entry: Entry
    let topicPath: String

    var body: some View {
        Section {
            Menu {
                TopicChoices { entry.topicID = $0 }
            } label: {
                PropertyRow(label: "Thema", value: topicPath.isEmpty ? String(localized: "Unsortiert") : topicPath)
            }
            if entry.isTask {
                DateRow(label: "Fällig", date: $entry.due, components: .date)
                Picker(selection: $entry.priority) {
                    ForEach(Priority.allCases) { Text($0.label).tag($0) }
                } label: {
                    Text("Priorität").foregroundStyle(.inkMuted)
                }
                Picker(selection: $entry.recurrence) {
                    ForEach(Recurrence.allCases) { Text($0.label).tag($0) }
                } label: {
                    Text("Wiederholung").foregroundStyle(.inkMuted)
                }
                DateRow(label: "Erinnerung", date: $entry.remindAt, components: [.date, .hourAndMinute])
                AssigneeRow(assignees: $entry.assignees)
            }
            Picker(selection: $entry.kind) {
                Text("Aufgabe").tag(Entry.Kind.task)
                Text("Gedanke").tag(Entry.Kind.thought)
            } label: {
                Text("Art").foregroundStyle(.inkMuted)
            }
        } header: {
            GroupHeader(title: "Details")
        }
        .plateRow()
    }
}

private struct PropertyRow: View {
    let label: LocalizedStringResource
    let value: String

    var body: some View {
        HStack {
            Text(label)
                .foregroundStyle(.inkMuted)
            Spacer()
            Text(value)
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
                Button("Festlegen") { date = .now }
                    .buttonStyle(.plain)
            }
        }
    }
}

private struct AssigneeRow: View {
    @Environment(PalaceStore.self) private var store
    @Binding var assignees: [String]

    var body: some View {
        Menu {
            ForEach(store.people) { person in
                Toggle(isOn: Binding {
                    assignees.contains(person.id)
                } set: { on in
                    if on { assignees.append(person.id) } else { assignees.removeAll { $0 == person.id } }
                }) {
                    Text("\(person.name) (\(person.id))")
                }
            }
        } label: {
            PropertyRow(label: "Bearbeiter", value: assignees.isEmpty ? String(localized: "Niemand") : assignees.joined(separator: ", "))
        }
        .menuActionDismissBehavior(.disabled)
    }
}

private struct OriginalNote: View {
    let text: String

    var body: some View {
        Section {
            Text(text)
                .font(.ui(.subheadline))
                .foregroundStyle(.inkMuted)
                .textSelection(.enabled)
        } header: {
            GroupHeader(title: "Ursprüngliche Notiz")
        }
        .plateRow()
    }
}
