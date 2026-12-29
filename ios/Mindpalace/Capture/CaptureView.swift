import SwiftUI

/// Quick capture: one piece of glass over the keyboard that holds the words and grows with them. With an AI the words are
/// enough: it finds title, date, priority, steps and topic, and what it made can be changed right away. Without one, the
/// choices stand above it as small pills.
struct CaptureView: View {
    private enum Stage: Equatable {
        case writing
        case reviewing(Entry.ID)
    }

    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var note: Note
    @State private var stage = Stage.writing
    @State private var dictation = Dictation()

    init(topicID: Topic.ID?) {
        // launch argument for screenshots: -note "Text"
        _note = State(initialValue: Note(text: UserDefaults.standard.string(forKey: "note") ?? "", topicID: topicID))
    }

    var body: some View {
        ZStack {
            switch stage {
            case .writing: NotePage(note: $note, usesAI: store.aiReady, dictation: dictation, send: send)
            case .reviewing(let id): CaptureReview(id: id)
            }
        }
        .paper()
        .presentationDetents([.large])
        .presentationDragIndicator(.hidden)
        .interactiveDismissDisabled(stage == .writing && !note.isEmpty || dictation.isActive)
        .onDisappear {
            PickedFile.tidy()
            dictation.cancel()
        }
    }

    private func send(useAI: Bool) {
        guard let id = store.capture(note, useAI: useAI) else { return }
        if useAI {
            Keyboard.close()
            withAnimation(.snappy) { stage = .reviewing(id) }
        } else {
            dismiss()
        }
    }
}

extension Entry {
    /// The AI has not finished its version yet.
    var isBeingWritten: Bool {
        switch draft {
        case .working, .waiting: true
        case .none, .proposed: false
        }
    }
}

private struct NotePage: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @Binding var note: Note
    let usesAI: Bool
    let dictation: Dictation
    let send: (_ useAI: Bool) -> Void
    @State private var writing = false
    @FocusState private var step: Subtask.ID?

    private var typing: Bool { writing || step != nil }

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                CaptureGreeting(orb: usesAI || dictation.isActive, dictation: dictation)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .contentShape(.rect)
                    .onTapGesture { if typing { Keyboard.close() } else { writing = true } }
                // the words take the room they need, the greeting gets what is left
                VStack(spacing: 2) {
                    if !usesAI { CaptureDetails(note: $note, edge: typing ? 8 : 16) }
                    composer
                        .padding(.horizontal, typing ? 8 : 16)
                }
                .padding(.bottom, 8)
                .layoutPriority(1)
            }
            .animation(.snappy(duration: 0.25), value: typing)
            .background { Backdrop() }
            .navigationTitle("Erfassen")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Abbrechen", systemImage: "xmark", role: .cancel) { dismiss() }
                }
            }
        }
        .onAppear { writing = true }
    }

    private var composer: some View {
        VStack(spacing: 4) {
            GrowingScroll {
                CapturePaper(note: $note, usesAI: usesAI, writing: $writing, step: $step, addStep: addStep)
                    .padding(EdgeInsets(top: 14, leading: 16, bottom: 6, trailing: 16))
            }
            ZStack {
                if dictation.isActive {
                    DictationBar(dictation: dictation, finish: dictated)
                } else {
                    actions
                }
            }
            .animation(.snappy(duration: 0.25), value: dictation.isActive)
            .padding(.horizontal, 5)
            .padding(.bottom, 5)
        }
        .clipShape(.rect(cornerRadius: 28))
        // behind the controls, not around them: menus opened from inside interactive glass take no taps
        .background { Color.clear.glassEffect(.regular, in: .rect(cornerRadius: 28)) }
    }

    private var actions: some View {
        HStack(spacing: 0) {
            AttachMenu(addStep: usesAI ? nil : { addStep() }, add: { note.files += $0 }) {
                RoundIcon(icon: "plus", style: .plain)
            }
            .accessibilityLabel("Hinzufügen")
            if usesAI {
                TopicField(topicID: $note.topicID, none: "Thema: automatisch", noneIcon: "folder.badge.gearshape", isBare: true)
            }
            Spacer(minLength: 0)
            MicButton(dictation: dictation)
            Button { send(usesAI) } label: { RoundIcon(icon: "arrow.up", style: .filled) }
                .buttonStyle(.plain)
                .keyboardShortcut(.return, modifiers: .command)
                .accessibilityLabel(usesAI ? "Senden" : "Sichern")
                .contextMenu {
                    if usesAI {
                        Button("Ohne KI sichern", systemImage: "tray.and.arrow.down") { send(false) }
                    }
                }
                .modifier(NothingToSend(note.isEmpty))
        }
    }

    private func dictated(_ sends: Bool) {
        Task {
            guard let words = await dictation.finish(send: sends, with: store) else { return }
            note.text.dictate(words)
            if sends { send(usesAI) }
        }
    }

    private func addStep() {
        let new = Subtask(id: UUID().uuidString, text: "")
        if note.kind == .thought { note.kind = .task }
        note.subtasks.append(new)
        // the field has to exist before it can take the keyboard
        Task { step = new.id }
    }
}

/// As high as its content, until there is no more room; then it scrolls.
private struct GrowingScroll<Content: View>: View {
    @ViewBuilder let content: Content
    @State private var height: CGFloat = 40

    var body: some View {
        ScrollView {
            content.onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
        }
        .scrollBounceBehavior(.basedOnSize)
        .frame(maxHeight: height)
        .animation(.snappy(duration: 0.25), value: height)
    }
}

/// Stands on the free page and makes room as the words need it.
private struct CaptureGreeting: View {
    let orb: Bool
    let dictation: Dictation

    var body: some View {
        ViewThatFits(in: .vertical) {
            if orb {
                VStack(spacing: 22) {
                    ListeningOrb(dictation: dictation, size: 112)
                    title
                }
                .padding(.vertical, 16)
            }
            title.padding(.vertical, 24)
            Color.clear.frame(height: 0)
        }
    }

    private var title: some View {
        Text("Was geht dir durch den Kopf?")
            .font(.ui(.title2, weight: .semibold))
            .multilineTextAlignment(.center)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, 24)
    }
}

private struct FileStrip: View {
    @Binding var files: [PickedFile]

    var body: some View {
        if !files.isEmpty {
            ScrollView(.horizontal) {
                HStack(spacing: 10) {
                    ForEach(files) { file in
                        CaptureFile(file: file) { files.removeAll { $0.id == file.id } }
                    }
                }
            }
            .scrollIndicators(.hidden)
            .scrollClipDisabled()
        }
    }
}

private struct CapturePaper: View {
    @Binding var note: Note
    let usesAI: Bool
    @Binding var writing: Bool
    @FocusState.Binding var step: Subtask.ID?
    let addStep: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            PaperEditor(text: $note.text, isFocused: $writing, titled: !usesAI)
                .overlay(alignment: .topLeading) {
                    if note.text.isEmpty {
                        Text("Gedanke oder Aufgabe …")
                            .font(usesAI ? .ui(.body) : .ui(.title3, weight: .semibold))
                            .foregroundStyle(.inkFaint)
                            .allowsHitTesting(false)
                            .accessibilityHidden(true)
                    }
                }
            if !usesAI && !note.text.contains(where: \.isNewline) {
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
            FileStrip(files: $note.files)
                .padding(.top, 6)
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
            CheckBox(done: false, size: 20)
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
        .background(Color.fill, in: .rect(cornerRadius: 16))
    }
}

/// Every choice by hand in one line that scrolls: open one, pick, and it shows what was picked.
private struct CaptureDetails: View {
    @Environment(PalaceStore.self) private var store
    @Binding var note: Note
    let edge: CGFloat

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
        ScrollView(.horizontal) {
            HStack(spacing: 8) {
                KindTile(note: $note)
                DueTile(due: task(\.due))
                PriorityTile(priority: task(\.priority))
                TopicField(topicID: $note.topicID, none: "Ohne Thema", noneIcon: "tray")
                if !store.people.isEmpty {
                    Menu {
                        PeopleToggles(people: store.people, assignees: task(\.assignees))
                    } label: {
                        MoreTile(icon: "person", title: "Person", value: note.assignees.isEmpty ? nil : note.assignees.joined(separator: ", "))
                    }
                    .menuActionDismissBehavior(.disabled)
                }
                ReminderTile(date: task(\.remindAt))
                Menu {
                    RepeatPicker(recurrence: task(\.recurrence))
                } label: {
                    MoreTile(icon: "repeat", title: "Wiederholen", value: note.recurrence.map { String(localized: $0.label) })
                }
            }
            .padding(.horizontal, edge)
        }
        .scrollIndicators(.hidden)
        // the glass throws a shadow and swells when it is touched
        .scrollClipDisabled()
    }
}

/// Thought or task: a tap changes it.
private struct KindTile: View {
    @Binding var note: Note

    var body: some View {
        let isTask = (note.kind ?? (note.hasTaskDetails ? .task : .thought)) == .task
        Button {
            note.kind = isTask ? .thought : .task
            if isTask {
                (note.priority, note.due, note.recurrence, note.remindAt, note.assignees, note.subtasks) = (.none, nil, nil, nil, [], [])
            }
        } label: {
            HStack(spacing: 7) {
                Image(systemName: isTask ? "checkmark.square" : "lightbulb")
                    .contentTransition(.symbolEffect(.replace))
                Text(isTask ? "Aufgabe" : "Gedanke")
            }
            .font(.ui(.subheadline, weight: .medium))
            .modifier(Pill())
        }
        .buttonStyle(.plain)
        .sensoryFeedback(.selection, trigger: isTask)
        .accessibilityHint("Wechselt zwischen Aufgabe und Gedanke")
    }
}

private struct DueTile: View {
    @Binding var due: Date?
    @State private var choosing = false

    var body: some View {
        Menu {
            Button("Heute") { due = .at(days: 0) }
            Button("Morgen") { due = .at(days: 1) }
            Button("In 1 Woche") { due = .at(days: 7) }
            Button("Datum wählen …") { choosing = true }
            if due != nil { Button("Entfernen", role: .destructive) { due = nil } }
        } label: {
            MoreTile(icon: "calendar", title: "Fällig", value: due.map(dueLabel))
        }
        .sheet(isPresented: $choosing) {
            DateSheet(title: "Fällig", date: due ?? .now, withTime: false, isSet: due != nil) { due = $0 }
        }
    }
}

private struct PriorityTile: View {
    @Binding var priority: Priority

    var body: some View {
        Menu {
            Picker("Priorität", selection: $priority) {
                ForEach(Priority.allCases) { Text($0.label).tag($0) }
            }
        } label: {
            MoreTile(icon: "chart.bar", title: "Priorität", value: priority == .none ? nil : String(localized: priority.label))
        }
    }
}

/// The topic, chosen from all with their full paths.
private struct TopicField: View {
    @Environment(PalaceStore.self) private var store
    @Binding var topicID: Topic.ID?
    let none: LocalizedStringResource
    let noneIcon: String
    /// Inside the glass of the field: only the words.
    var isBare = false

    var body: some View {
        let topic = store.topic(topicID)
        Menu {
            TopicChoices(none: none, noneIcon: noneIcon) { topicID = $0 }
        } label: {
            HStack(spacing: 7) {
                if let topic {
                    TopicIcon(name: topic.icon, size: 16)
                    Text(verbatim: topic.path).truncationMode(.head)
                } else {
                    Image(systemName: noneIcon).imageScale(.small).accessibilityHidden(true)
                    Text(none)
                }
                Image(systemName: "chevron.up.chevron.down").imageScale(.small).foregroundStyle(.inkFaint).accessibilityHidden(true)
            }
            .font(.ui(.subheadline, weight: .medium))
            .foregroundStyle(topic == nil ? .inkMuted : .ink)
            .lineLimit(1)
            .minimumScaleFactor(0.8)
            .modifier(Pill(isBare: isBare))
        }
    }
}

/// One choice above the field: slim glass that is easy to hit, filled with ink once it was made.
private struct Pill: ViewModifier {
    var filled = false
    var isBare = false

    func body(content: Content) -> some View {
        let face = content
            .foregroundStyle(filled ? .onInk : .ink)
            .padding(.horizontal, isBare ? 4 : 13)
            .frame(minHeight: 36)
            .contentShape(.capsule)
        ZStack {
            if isBare { face } else { face.glass(filled: filled) }
        }
        .padding(.vertical, 4)
        .contentShape(.rect)
    }
}

private struct ReminderTile: View {
    @Binding var date: Date?
    @State private var choosing = false

    var body: some View {
        Menu {
            Button("In einer Stunde") { date = .now.addingTimeInterval(3600) }
            if let evening = Date.at(days: 0, hour: 18), evening > .now {
                Button("Heute Abend, \(evening.formatted(date: .omitted, time: .shortened))") { date = evening }
            }
            if let morning = Date.at(days: 1, hour: 9) {
                Button("Morgen früh, \(morning.formatted(date: .omitted, time: .shortened))") { date = morning }
            }
            Button("Datum wählen …") { choosing = true }
            if date != nil { Button("Entfernen", role: .destructive) { date = nil } }
        } label: {
            MoreTile(icon: "bell", title: "Erinnern", value: date.map(momentLabel))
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
        .font(.ui(.subheadline, weight: .medium))
        .lineLimit(1)
        .fixedSize()
        .modifier(Pill(filled: value != nil))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(title))
        .accessibilityValue(value ?? "")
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
