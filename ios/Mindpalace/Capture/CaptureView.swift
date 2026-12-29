import SwiftUI

/// Quick capture: the keyboard is open at once. The title is enough, everything else is optional.
struct CaptureView: View {
    private enum Field: Hashable { case title, body, step(Subtask.ID) }

    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @AppStorage("captureWithAI") private var wantsAI = true
    @State private var note: Note
    @FocusState private var field: Field?

    init(topicID: Topic.ID?) {
        // launch argument for screenshots: -note "Text"
        _note = State(initialValue: Note(title: UserDefaults.standard.string(forKey: "note") ?? "", topicID: topicID))
    }

    private var usesAI: Bool { store.aiReady && wantsAI }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    TextField("Was geht dir durch den Kopf?", text: $note.title, axis: .vertical)
                        .font(.ui(.title3, weight: .medium))
                        .focused($field, equals: .title)
                    TextField("Beschreibung", text: $note.body, axis: .vertical)
                        .focused($field, equals: .body)
                    ForEach($note.subtasks) { $step in
                        CaptureStep(text: $step.text) { addStep() } remove: { note.subtasks.removeAll { $0.id == step.id } }
                            .focused($field, equals: .step(step.id))
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 20)
                .padding(.top, 8)
            }
            .scrollBounceBehavior(.basedOnSize)
            .safeAreaInset(edge: .bottom) {
                CaptureOptions(note: $note, wantsAI: $wantsAI, canUseAI: store.aiReady, addStep: addStep)
                    .padding(.horizontal, 20)
                    .padding(.vertical, 12)
            }
            .navigationTitle("Erfassen")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Abbrechen", systemImage: "xmark", role: .cancel) { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Sichern", systemImage: "arrow.up", action: save)
                        .disabled(note.isEmpty)
                }
            }
        }
        .font(.ui(.body))
        .presentationDetents([.large])
        .interactiveDismissDisabled(!note.isEmpty)
        .onAppear { field = .title }
    }

    private func addStep() {
        let step = Subtask(id: UUID().uuidString, text: "")
        if note.kind == .thought { note.kind = .task }
        note.subtasks.append(step)
        // the field has to exist before it can take the keyboard
        Task { field = .step(step.id) }
    }

    private func save() {
        store.capture(note, useAI: usesAI)
        dismiss()
    }
}

private struct CaptureStep: View {
    @Binding var text: String
    let next: () -> Void
    let remove: () -> Void

    var body: some View {
        HStack(spacing: 12) {
            EntryMark(isTask: false, done: false, urgent: false) {}
            TextField("Schritt", text: $text)
                .submitLabel(.next)
                .onSubmit { if text.isEmpty { remove() } else { next() } }
            Button("Schritt entfernen", systemImage: "xmark", action: remove)
                .labelStyle(.iconOnly)
                .buttonStyle(.plain)
                .foregroundStyle(.inkFaint)
        }
    }
}

private struct CaptureOptions: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dynamicTypeSize) private var typeSize
    @Environment(\.verticalSizeClass) private var height
    @Binding var note: Note
    @Binding var wantsAI: Bool
    let canUseAI: Bool
    let addStep: () -> Void

    private var usesAI: Bool { canUseAI && wantsAI }

    /// Choosing something only tasks have makes it a task.
    private func task<T>(_ path: WritableKeyPath<Note, T>) -> Binding<T> {
        Binding {
            note[keyPath: path]
        } set: { new in
            note[keyPath: path] = new
            if note.kind == .thought && note.hasTaskDetails { note.kind = .task }
        }
    }

    private var kind: Binding<Entry.Kind?> {
        Binding {
            note.kind ?? (note.hasTaskDetails ? .task : usesAI ? nil : .thought)
        } set: { new in
            note.kind = new
            if new == .thought {
                (note.priority, note.due, note.recurrence, note.remindAt, note.assignees, note.subtasks) = (.none, nil, nil, nil, [], [])
            }
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if typeSize.isAccessibilitySize || height == .compact {
                // several lines of chips would leave no room for the text
                ScrollView(.horizontal) { HStack(spacing: 8) { chips } }
                    .scrollIndicators(.hidden)
                    .scrollClipDisabled()
            } else {
                FlowLayout { chips }
            }
            if usesAI {
                Text("Die Notiz ist sofort gesichert. Danach formuliert die KI sie aus, deine Angaben bleiben.")
                    .font(.ui(.footnote))
                    .foregroundStyle(.inkMuted)
            }
        }
    }

    @ViewBuilder private var chips: some View {
        KindChip(kind: kind, usesAI: usesAI)
        Menu {
            TopicChoices { note.topicID = $0 }
        } label: {
            OptionChip(isSet: note.topicID != nil) {
                Label { Text(store.topic(note.topicID)?.name ?? String(localized: "Thema")) } icon: {
                    TopicIcon(name: store.topic(note.topicID)?.icon, size: 15)
                }
            }
        }
        PriorityChip(priority: task(\.priority))
        DateChip(title: "Fällig", icon: "calendar", date: task(\.due), withTime: false)
        RepeatChip(recurrence: task(\.recurrence))
        DateChip(title: "Erinnerung", icon: "bell", date: task(\.remindAt), withTime: true)
        if !store.people.isEmpty {
            PeopleChip(people: store.people, assignees: task(\.assignees))
        }
        Button(action: addStep) {
            OptionChip(isSet: false) { Label("Schritt", systemImage: "plus") }
        }
        .buttonStyle(.plain)
        if canUseAI {
            Button { wantsAI.toggle() } label: {
                OptionChip(isSet: wantsAI) { Label("KI", systemImage: "sparkles") }
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Von der KI ausformulieren lassen")
            .accessibilityAddTraits(wantsAI ? .isSelected : [])
        }
    }
}

private struct KindChip: View {
    @Binding var kind: Entry.Kind?
    let usesAI: Bool

    var body: some View {
        Menu {
            Picker("Art", selection: $kind) {
                if usesAI { Text("Automatisch").tag(Entry.Kind?.none) }
                Text("Aufgabe").tag(Entry.Kind?.some(.task))
                Text("Gedanke").tag(Entry.Kind?.some(.thought))
            }
        } label: {
            OptionChip(isSet: kind == .task) {
                switch kind {
                case .task: Label("Aufgabe", systemImage: "checkmark.square")
                case .thought: Label("Gedanke", systemImage: "lightbulb")
                case nil: Label("Automatisch", systemImage: "wand.and.sparkles")
                }
            }
        }
    }
}

private struct PriorityChip: View {
    @Binding var priority: Priority

    var body: some View {
        Menu {
            Picker("Priorität", selection: $priority) {
                ForEach(Priority.allCases.reversed()) { Text($0.label).tag($0) }
            }
        } label: {
            OptionChip(isSet: priority != .none, tint: priority == .urgent ? .danger : .ink) {
                Label { priority == .none ? Text("Priorität") : Text(priority.label) } icon: { Image(systemName: "flag") }
            }
        }
    }
}

private struct RepeatChip: View {
    @Binding var recurrence: Recurrence?

    var body: some View {
        Menu {
            RepeatPicker(recurrence: $recurrence)
        } label: {
            OptionChip(isSet: recurrence != nil) {
                Label { recurrence.map { Text($0.label) } ?? Text("Wiederholen") } icon: { Image(systemName: "repeat") }
            }
        }
    }
}

struct RepeatPicker: View {
    @Binding var recurrence: Recurrence?

    var body: some View {
        Picker("Wiederholung", selection: $recurrence) {
            Text("Nicht wiederholen").tag(Recurrence?.none)
            ForEach(Recurrence.choices, id: \.self) { Text($0.label).tag(Recurrence?.some($0)) }
            // an unusual rule from another device stays selectable
            if let recurrence, !Recurrence.choices.contains(recurrence) {
                Text(recurrence.label).tag(Recurrence?.some(recurrence))
            }
        }
    }
}

private struct PeopleChip: View {
    let people: [Person]
    @Binding var assignees: [Person.ID]

    var body: some View {
        Menu {
            PeopleToggles(people: people, assignees: $assignees)
        } label: {
            OptionChip(isSet: !assignees.isEmpty) {
                Label { assignees.isEmpty ? Text("Person") : Text(assignees.joined(separator: ", ")) } icon: { Image(systemName: "person") }
            }
        }
        .menuActionDismissBehavior(.disabled)
    }
}

struct PeopleToggles: View {
    let people: [Person]
    @Binding var assignees: [Person.ID]

    var body: some View {
        ForEach(people) { person in
            Toggle(isOn: Binding {
                assignees.contains(person.id)
            } set: { on in
                if on { assignees.append(person.id) } else { assignees.removeAll { $0 == person.id } }
            }) {
                Text(verbatim: person.name.isEmpty ? person.id : "\(person.name) (\(person.id))")
            }
        }
    }
}

/// Offers the usual days at once and every other one in a calendar.
private struct DateChip: View {
    let title: LocalizedStringResource
    let icon: String
    @Binding var date: Date?
    let withTime: Bool
    @State private var choosing = false

    var body: some View {
        Menu {
            if withTime {
                Button("In einer Stunde") { date = .now.addingTimeInterval(3600) }
                Button("Heute Abend, 18:00") { date = at(0, 18) }.disabled((at(0, 18) ?? .now) < .now)
                Button("Morgen früh, 9:00") { date = at(1, 9) }
            } else {
                Button("Heute") { date = at(0) }
                Button("Morgen") { date = at(1) }
                Button("In einer Woche") { date = at(7) }
            }
            Button("Datum wählen …") { choosing = true }
            if date != nil {
                Button("Entfernen", role: .destructive) { date = nil }
            }
        } label: {
            OptionChip(isSet: date != nil) {
                Label {
                    if let date {
                        Text(verbatim: withTime ? "\(dueLabel(date)), \(date.formatted(date: .omitted, time: .shortened))" : dueLabel(date))
                    } else {
                        Text(title)
                    }
                } icon: {
                    Image(systemName: icon)
                }
            }
        }
        .sheet(isPresented: $choosing) {
            DateSheet(title: title, date: date ?? (withTime ? at(1, 9) : nil) ?? .now, withTime: withTime) { date = $0 }
        }
    }

    private func at(_ days: Int, _ hour: Int = 0) -> Date? {
        let calendar = Calendar.current
        return calendar.date(byAdding: .day, value: days, to: .now).flatMap { calendar.date(bySettingHour: hour, minute: 0, second: 0, of: $0) }
    }
}

private struct DateSheet: View {
    @Environment(\.dismiss) private var dismiss
    let title: LocalizedStringResource
    @State var date: Date
    let withTime: Bool
    let choose: (Date) -> Void

    var body: some View {
        NavigationStack {
            ScrollView {
                DatePicker(selection: $date, displayedComponents: withTime ? [.date, .hourAndMinute] : .date) { Text(title) }
                    .datePickerStyle(.graphical)
                    .padding(.horizontal)
            }
            .navigationTitle(Text(title))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Abbrechen", systemImage: "xmark", role: .cancel) { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Übernehmen", systemImage: "checkmark") {
                        choose(date)
                        dismiss()
                    }
                }
            }
        }
        .font(.ui(.body))
        .presentationDetents([.height(520), .large])
    }
}

private struct OptionChip<Content: View>: View {
    let isSet: Bool
    var tint: Color = .ink
    @ViewBuilder let content: Content

    var body: some View {
        content
            .labelStyle(TightLabel())
            .font(.ui(.subheadline, weight: .medium))
            .foregroundStyle(isSet ? .onInk : .ink)
            .lineLimit(1)
            .padding(.horizontal, 12)
            .padding(.vertical, 9)
            .background(isSet ? tint : .fill, in: .capsule)
            .contentShape(.capsule)
    }
}
