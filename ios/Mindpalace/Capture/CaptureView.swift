import SwiftUI

/// Quick capture. On top one sheet of paper to write on, below it everything else at a glance: nothing is hidden in
/// a menu that is needed often, and each choice takes one tap while the keyboard stays open.
struct CaptureView: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var typeSize
    @AppStorage("captureWithAI") private var wantsAI = true
    @State private var note: Note
    @State private var height: CGFloat = 0
    @State private var writing = false
    @FocusState private var step: Subtask.ID?

    init(topicID: Topic.ID?) {
        // launch argument for screenshots: -note "Text"
        _note = State(initialValue: Note(text: UserDefaults.standard.string(forKey: "note") ?? "", topicID: topicID))
    }

    private var usesAI: Bool { store.aiReady && wantsAI }
    /// The choices stay in view above the keyboard where there is room; otherwise they follow the text.
    private var docked: Bool { height > 640 && !typeSize.isAccessibilitySize }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    CapturePaper(note: $note, writing: $writing, step: $step, addStep: addStep)
                    if typeSize.isAccessibilitySize { KindTrack(note: $note, usesAI: usesAI).padding(.top, 20) }
                    if !docked { CapturePanel(note: $note).padding(.top, 20) }
                }
                .padding(.horizontal, 20)
                .padding(.vertical, 8)
            }
            .scrollBounceBehavior(.basedOnSize)
            .scrollDismissesKeyboard(.interactively)
            .background {
                // the empty rest of the paper is for writing too
                Color.canvas.contentShape(.rect).onTapGesture { writing = true }
            }
            .safeAreaInset(edge: .bottom, spacing: 0) {
                VStack(spacing: 12) {
                    if docked { CapturePanel(note: $note) }
                    CaptureBar(
                        note: $note, wantsAI: $wantsAI, canUseAI: store.aiReady, typing: writing || step != nil,
                        closeKeyboard: { (writing, step) = (false, nil) }, addStep: addStep, save: save)
                }
                .padding(.horizontal, 20)
                .padding(.vertical, 12)
                .background(Color.canvas)
                .overlay(alignment: .top) { Rectangle().fill(.line).frame(height: 0.5) }
            }
            .navigationTitle("Erfassen")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Abbrechen", systemImage: "xmark", role: .cancel) { dismiss() }
                }
                if !typeSize.isAccessibilitySize {
                    ToolbarItem(placement: .principal) {
                        KindTrack(note: $note, usesAI: usesAI).frame(width: usesAI ? 268 : 210)
                    }
                }
            }
        }
        // without the keyboard, or the choices would jump when it comes and goes
        .background {
            GeometryReader { space in
                Color.clear.onChange(of: space.size.height, initial: true) { _, new in height = new }
            }
            .ignoresSafeArea(.keyboard)
        }
        .paper()
        .presentationDetents([.large])
        .presentationBackground(Color.canvas)
        .interactiveDismissDisabled(!note.isEmpty)
        .onAppear { writing = true }
        .onDisappear { PickedFile.tidy() }
    }

    private func addStep() {
        let new = Subtask(id: UUID().uuidString, text: "")
        if note.kind == .thought { note.kind = .task }
        note.subtasks.append(new)
        // the field has to exist before it can take the keyboard
        Task { step = new.id }
    }

    private func save() {
        if store.capture(note, useAI: usesAI) { dismiss() }
    }
}

private struct CapturePaper: View {
    @Binding var note: Note
    @Binding var writing: Bool
    @FocusState.Binding var step: Subtask.ID?
    let addStep: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            PaperEditor(text: $note.text, isFocused: $writing)
                .overlay(alignment: .topLeading) {
                    if note.text.isEmpty {
                        Text("Was geht dir durch den Kopf?")
                            .font(.ui(.title2, weight: .semibold))
                            .foregroundStyle(.inkFaint)
                            .allowsHitTesting(false)
                            .accessibilityHidden(true)
                    }
                }
            if !note.text.contains(where: \.isNewline) {
                Text("Neue Zeile für die Beschreibung")
                    .foregroundStyle(.inkFaint)
                    .contentShape(.rect)
                    .onTapGesture {
                        if !note.text.isEmpty { note.text += "\n" }
                        writing = true
                    }
                    .accessibilityHidden(true)
            }
            ForEach($note.subtasks) { $item in
                CaptureStep(text: $item.text, next: addStep) { note.subtasks.removeAll { [id = item.id] in $0.id == id } }
                    .focused($step, equals: item.id)
            }
            if !note.files.isEmpty {
                ScrollView(.horizontal) {
                    HStack(spacing: 10) {
                        ForEach(note.files) { file in
                            CaptureFile(file: file) { note.files.removeAll { $0.id == file.id } }
                        }
                    }
                }
                .scrollIndicators(.hidden)
                .scrollClipDisabled()
                .padding(.top, 6)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

private struct CaptureStep: View {
    @Binding var text: String
    let next: () -> Void
    let remove: () -> Void

    var body: some View {
        HStack(spacing: 12) {
            RoundedRectangle(cornerRadius: 5)
                .strokeBorder(.inkFaint, lineWidth: 1.5)
                .frame(width: 18, height: 18)
                .accessibilityHidden(true)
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

private struct CaptureFile: View {
    let file: PickedFile
    let remove: () -> Void

    var body: some View {
        HStack(spacing: 10) {
            FileThumb(name: file.name, url: file.url, size: 36)
            Text(verbatim: file.name)
                .font(.ui(.footnote))
                .lineLimit(1)
                .truncationMode(.middle)
                .frame(maxWidth: 130)
            Button("„\(file.name)“ entfernen", systemImage: "xmark", action: remove)
                .labelStyle(.iconOnly)
                .buttonStyle(.plain)
                .imageScale(.small)
                .foregroundStyle(.inkMuted)
                .frame(width: 28, height: 36)
                .contentShape(.rect)
        }
        .padding(6)
        .background(Color.card, in: .rect(cornerRadius: 14))
        .overlay { RoundedRectangle(cornerRadius: 14).strokeBorder(.line) }
    }
}

/// Thought or task. Stands where other pages have their title.
private struct KindTrack: View {
    @Binding var note: Note
    let usesAI: Bool

    private var kind: Entry.Kind? {
        note.kind ?? (note.hasTaskDetails ? .task : usesAI ? nil : .thought)
    }

    private func choose(_ new: Entry.Kind?) {
        note.kind = new
        if new == .thought {
            (note.priority, note.due, note.recurrence, note.remindAt, note.assignees, note.subtasks) = (.none, nil, nil, nil, [], [])
        }
    }

    var body: some View {
        Track {
            if usesAI {
                Choice(selected: kind == nil) { choose(nil) } label: { Text("Automatisch") }
            }
            Choice(selected: kind == .thought) { choose(.thought) } label: { Text("Gedanke") }
            Choice(selected: kind == .task) { choose(.task) } label: { Text("Aufgabe") }
        }
        .font(.ui(.footnote, weight: .medium))
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Art")
    }
}

/// Every choice with its options side by side. A second tap takes a choice back.
private struct CapturePanel: View {
    @Environment(PalaceStore.self) private var store
    @Binding var note: Note

    /// Choosing something only tasks have makes it a task.
    private func task<T>(_ path: WritableKeyPath<Note, T>) -> Binding<T> {
        Binding {
            note[keyPath: path]
        } set: { new in
            note[keyPath: path] = new
            if note.kind == .thought && note.hasTaskDetails { note.kind = .task }
        }
    }

    var body: some View {
        VStack(spacing: 8) {
            DueTrack(due: task(\.due))
            PriorityTrack(priority: task(\.priority))
            TopicField(topicID: $note.topicID)
            HStack(spacing: 8) {
                if !store.people.isEmpty {
                    Menu {
                        PeopleToggles(people: store.people, assignees: task(\.assignees))
                    } label: {
                        MoreTile(icon: "person", title: "Person", value: note.assignees.isEmpty ? nil : note.assignees.joined(separator: ", "))
                    }
                    .menuActionDismissBehavior(.disabled)
                }
                Menu {
                    RepeatPicker(recurrence: task(\.recurrence))
                } label: {
                    MoreTile(icon: "repeat", title: "Wiederholen", value: note.recurrence.map { String(localized: $0.label) })
                }
                ReminderTile(date: task(\.remindAt))
            }
        }
        .font(.ui(.subheadline, weight: .medium))
    }
}

/// Options in one strip, all the same width.
private struct Track<Content: View>: View {
    @Environment(\.dynamicTypeSize) private var typeSize
    @ViewBuilder let content: Content

    var body: some View {
        let layout = typeSize.isAccessibilitySize ? AnyLayout(VStackLayout(spacing: 2)) : AnyLayout(HStackLayout(spacing: 2))
        layout { content }
            .padding(3)
            .background(Color.fill, in: .rect(cornerRadius: 13))
    }
}

private struct Choice<Content: View>: View {
    let selected: Bool
    var tint = Color.ink
    let action: () -> Void
    @ViewBuilder let label: Content

    var body: some View {
        Button(action: action) {
            label
                .lineLimit(1)
                .minimumScaleFactor(0.75)
                .foregroundStyle(selected ? .onInk : .ink)
                .padding(.horizontal, 4)
                .frame(maxWidth: .infinity, minHeight: 32)
                .background(selected ? tint : .clear, in: .rect(cornerRadius: 10))
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
        .sensoryFeedback(.selection, trigger: selected)
    }
}

private struct DueTrack: View {
    @Binding var due: Date?
    @State private var choosing = false

    private var days: Int? { due.map(daysUntil) }
    private var isOther: Bool { days.map { ![0, 1, 7].contains($0) } ?? false }

    var body: some View {
        Track {
            Choice(selected: days == 0) { toggle(0) } label: { Text("Heute") }
            Choice(selected: days == 1) { toggle(1) } label: { Text("Morgen") }
            Choice(selected: days == 7) { toggle(7) } label: { Text("In 1 Woche") }
            Choice(selected: isOther) { choosing = true } label: {
                if isOther, let due {
                    Text(due, format: .dateTime.day().month(.abbreviated))
                } else {
                    Label("Datum", systemImage: "calendar").labelStyle(TightLabel())
                }
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Fällig")
        .sheet(isPresented: $choosing) {
            DateSheet(title: "Fällig", date: due ?? .now, withTime: false, isSet: due != nil) { due = $0 }
        }
    }

    private func toggle(_ n: Int) {
        due = days == n ? nil : Date.at(days: n)
    }
}

private struct PriorityTrack: View {
    @Binding var priority: Priority

    var body: some View {
        Track {
            ForEach(Priority.allCases.filter { $0 != .none }) { p in
                Choice(selected: priority == p, tint: p == .urgent ? .danger : .ink) { priority = priority == p ? .none : p } label: { Text(p.label) }
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Priorität")
    }
}

private struct TopicField: View {
    @Environment(PalaceStore.self) private var store
    @Binding var topicID: Topic.ID?

    var body: some View {
        let topic = store.topic(topicID)
        Menu {
            TopicChoices(none: "Ohne Thema") { topicID = $0 }
        } label: {
            HStack(spacing: 8) {
                TopicIcon(name: topic?.icon, size: 16)
                if let topic { Text(verbatim: topic.path).lineLimit(1).truncationMode(.head) } else { Text("Thema wählen") }
                Spacer(minLength: 0)
                Image(systemName: "chevron.up.chevron.down").imageScale(.small).foregroundStyle(.inkFaint).accessibilityHidden(true)
            }
            .foregroundStyle(topic == nil ? .inkMuted : .ink)
            .padding(.horizontal, 14)
            .frame(minHeight: 38)
            .background(Color.fill, in: .rect(cornerRadius: 13))
            .contentShape(.rect)
        }
    }
}

private struct ReminderTile: View {
    @Binding var date: Date?
    @State private var choosing = false

    var body: some View {
        Menu {
            Button("In einer Stunde") { date = .now.addingTimeInterval(3600) }
            Button("Heute Abend, 18:00") { date = .at(days: 0, hour: 18) }.disabled((.at(days: 0, hour: 18) ?? .now) < Date.now)
            Button("Morgen früh, 9:00") { date = .at(days: 1, hour: 9) }
            Button("Datum wählen …") { choosing = true }
            if date != nil { Button("Entfernen", role: .destructive) { date = nil } }
        } label: {
            MoreTile(icon: "bell", title: "Erinnern", value: date.map { "\(dueLabel($0)), \($0.formatted(date: .omitted, time: .shortened))" })
        }
        .sheet(isPresented: $choosing) {
            DateSheet(title: "Erinnerung", date: date ?? .at(days: 1, hour: 9) ?? .now, withTime: true, isSet: date != nil) { date = $0 }
        }
    }
}

private struct MoreTile: View {
    let icon: String
    let title: LocalizedStringResource
    let value: String?

    var body: some View {
        HStack(spacing: 6) {
            Image(systemName: icon).imageScale(.small).accessibilityHidden(true)
            if let value { Text(verbatim: value) } else { Text(title) }
        }
        .lineLimit(1)
        .minimumScaleFactor(0.75)
        .foregroundStyle(value == nil ? .inkMuted : .onInk)
        .padding(.horizontal, 8)
        .frame(maxWidth: .infinity, minHeight: 38)
        .background(value == nil ? Color.fill : .ink, in: .rect(cornerRadius: 13))
        .contentShape(.rect)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(title))
        .accessibilityValue(value ?? "")
    }
}

/// Always at the same place above the keyboard: put it away, attach, add a step, and store.
private struct CaptureBar: View {
    @Binding var note: Note
    @Binding var wantsAI: Bool
    let canUseAI: Bool
    let typing: Bool
    let closeKeyboard: () -> Void
    let addStep: () -> Void
    let save: () -> Void

    var body: some View {
        HStack(spacing: 4) {
            if typing {
                KeyboardDownButton(action: closeKeyboard).frame(width: 42, height: 44)
            }
            AttachMenu { note.files += $0 } label: {
                Image(systemName: "paperclip").frame(width: 42, height: 44).contentShape(.rect)
            }
            .accessibilityLabel("Datei anhängen")
            Button(action: addStep) {
                Image(systemName: "checklist").frame(width: 42, height: 44).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Schritt hinzufügen")
            Spacer(minLength: 4)
            if canUseAI {
                Button { wantsAI.toggle() } label: {
                    HStack(spacing: 6) {
                        Image(systemName: wantsAI ? "checkmark.square.fill" : "square")
                        Text("Ausformulieren")
                    }
                    .font(.ui(.footnote, weight: .medium))
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
                    .foregroundStyle(wantsAI ? .ink : .inkMuted)
                    .frame(minHeight: 44)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Von der KI ausformulieren lassen")
                .accessibilityAddTraits(wantsAI ? .isSelected : [])
                Spacer(minLength: 4)
            }
            Button("Sichern", action: save)
                .font(.ui(.body, weight: .semibold))
                .foregroundStyle(.onInk)
                .padding(.horizontal, 22)
                .frame(minHeight: 44)
                .background(Color.ink.opacity(note.isEmpty ? 0.3 : 1), in: .capsule)
                .contentShape(.capsule)
                .buttonStyle(.plain)
                .disabled(note.isEmpty)
        }
        .foregroundStyle(.ink)
    }
}

private extension Date {
    static func at(days: Int, hour: Int = 0) -> Date? {
        let calendar = Calendar.current
        return calendar.date(byAdding: .day, value: days, to: .now).flatMap { calendar.date(bySettingHour: hour, minute: 0, second: 0, of: $0) }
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

private struct DateSheet: View {
    @Environment(\.dismiss) private var dismiss
    let title: LocalizedStringResource
    @State var date: Date
    let withTime: Bool
    var isSet = false
    let choose: (Date?) -> Void

    var body: some View {
        NavigationStack {
            ScrollView {
                DatePicker(selection: $date, displayedComponents: withTime ? [.date, .hourAndMinute] : .date) { Text(title) }
                    .datePickerStyle(.graphical)
                    .padding(.horizontal)
            }
            .safeAreaInset(edge: .bottom) {
                if isSet {
                    Button("Datum entfernen", role: .destructive) {
                        choose(nil)
                        dismiss()
                    }
                    .foregroundStyle(.danger)
                    .padding()
                }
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
        .paper()
        .presentationDetents([.height(560), .large])
    }
}
