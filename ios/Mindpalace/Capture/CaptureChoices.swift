import SwiftUI

/// The dates that get a page of their own to choose them.
enum DateChoice: Identifiable {
    case due, reminder

    var id: Self { self }
}

private extension Binding where Value == Note {
    /// Choosing something only tasks have makes it a task.
    func task<T>(_ path: WritableKeyPath<Note, T>) -> Binding<T> {
        Binding<T> {
            wrappedValue[keyPath: path]
        } set: { new in
            wrappedValue[keyPath: path] = new
            if wrappedValue.kind == .thought && wrappedValue.hasTaskDetails { wrappedValue.kind = .task }
        }
    }
}

/// In front of the title, as in the lists: a light bulb or a box. A tap changes it.
struct KindMark: View {
    @Binding var note: Note
    /// What only a task has waits here while it is a thought, in case the tap was a mistake.
    @State private var aside: Note?
    @ScaledMetric(relativeTo: .title3) private var size = 24

    var body: some View {
        let isTask = (note.kind ?? (note.hasTaskDetails ? .task : .thought)) == .task
        Button {
            if isTask {
                if note.hasTaskDetails { aside = note }
                note.setTaskDetails(from: Note())
            } else if let aside {
                note.setTaskDetails(from: aside)
                self.aside = nil
            }
            note.kind = isTask ? .thought : .task
        } label: {
            ZStack {
                if isTask {
                    CheckBox(done: false, size: size * 0.92)
                } else {
                    Image(systemName: "lightbulb")
                        .font(.system(size: size * 0.8))
                        .foregroundStyle(.inkMuted)
                }
            }
            .transition(.opacity)
            .frame(width: size, height: size)
            .padding(10)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .padding(-10)
        .animation(.snappy(duration: 0.2), value: isTask)
        .sensoryFeedback(.selection, trigger: isTask)
        .accessibilityLabel(isTask ? "Aufgabe" : "Gedanke")
        .accessibilityHint("Wechselt zwischen Aufgabe und Gedanke")
    }
}

private extension Note {
    mutating func setTaskDetails(from other: Note) {
        priority = other.priority
        due = other.due
        recurrence = other.recurrence
        remindAt = other.remindAt
        assignees = other.assignees
        subtasks = other.subtasks
    }
}

/// What is chosen most, next to the plus: date, priority and topic. Once chosen it is written out by `CaptureFacts` and leaves here.
struct CaptureChoices: View {
    @Binding var note: Note
    @Binding var choosingDate: DateChoice?

    var body: some View {
        HStack(spacing: 0) {
            if note.due == nil {
                Menu {
                    DueChoices(due: $note.task(\.due), choosingDate: $choosingDate)
                } label: {
                    RoundIcon(icon: "calendar", style: .faint)
                }
                .accessibilityLabel("Fällig")
            }
            if note.priority == .none {
                Menu {
                    PriorityChoices(priority: $note.task(\.priority))
                } label: {
                    RoundIcon(icon: "flag", style: .faint)
                }
                .accessibilityLabel("Priorität")
            }
            if note.topicID == nil {
                Menu {
                    TopicChoices(none: "Ohne Thema") { note.topicID = $0 }
                } label: {
                    RoundIcon(icon: "folder", style: .faint)
                }
                .accessibilityLabel("Thema")
            }
        }
        .animation(.snappy(duration: 0.25), value: [note.due == nil, note.priority == .none, note.topicID == nil])
    }
}

/// What is needed now and then, in the menu of the plus.
struct RareChoices: View {
    @Environment(PalaceStore.self) private var store
    @Binding var note: Note
    @Binding var choosingDate: DateChoice?
    let addStep: () -> Void

    var body: some View {
        Button("Schritt hinzufügen", systemImage: "checklist", action: addStep)
        Menu("Erinnern", systemImage: "bell") {
            ReminderChoices(date: $note.task(\.remindAt), choosingDate: $choosingDate)
        }
        Menu("Wiederholen", systemImage: "repeat") { RepeatPicker(recurrence: $note.task(\.recurrence)) }
        if !store.people.isEmpty {
            Menu("Person", systemImage: "person") { PeopleToggles(people: store.people, assignees: $note.task(\.assignees)) }
                .menuActionDismissBehavior(.disabled)
        }
        Divider()
    }
}

/// Only what was chosen, written below the title like the line under an entry. A tap changes it.
struct CaptureFacts: View {
    @ScaledMetric(relativeTo: .title3) private var mark = 24
    @Environment(PalaceStore.self) private var store
    @Binding var note: Note
    @Binding var choosingDate: DateChoice?

    var body: some View {
        let topic = store.topic(note.topicID)
        if note.due != nil || note.priority != .none || topic != nil || !note.assignees.isEmpty || note.remindAt != nil || note.recurrence != nil {
            Flow(spacing: 16) {
                if let due = note.due {
                    Menu {
                        DueChoices(due: $note.task(\.due), choosingDate: $choosingDate)
                    } label: {
                        fact(icon: "calendar", Text(verbatim: dueLabel(due)))
                    }
                    .accessibilityLabel("Fällig")
                    .accessibilityValue(dueLabel(due))
                }
                if note.priority != .none {
                    Menu {
                        PriorityChoices(priority: $note.task(\.priority))
                    } label: {
                        fact(Text(note.priority.label)) { PriorityMark(priority: note.priority) }
                    }
                    .accessibilityLabel("Priorität")
                    .accessibilityValue(Text(note.priority.label))
                }
                if let topic {
                    Menu {
                        TopicChoices(none: "Ohne Thema") { note.topicID = $0 }
                    } label: {
                        fact(Text(verbatim: topic.path)) { TopicIcon(name: topic.icon, size: 15) }
                    }
                    .accessibilityLabel("Thema")
                    .accessibilityValue(topic.path)
                }
                if !note.assignees.isEmpty {
                    Menu {
                        PeopleToggles(people: store.people, assignees: $note.task(\.assignees))
                    } label: {
                        HStack(spacing: 4) {
                            ForEach(note.assignees, id: \.self) { PersonTag(code: $0, style: .caption) }
                        }
                        .frame(minHeight: 34)
                        .contentShape(.rect)
                    }
                    .menuActionDismissBehavior(.disabled)
                    .accessibilityLabel("Person")
                    .accessibilityValue(note.assignees.formatted(.list(type: .and)))
                }
                if let remindAt = note.remindAt {
                    Menu {
                        ReminderChoices(date: $note.task(\.remindAt), choosingDate: $choosingDate)
                    } label: {
                        fact(icon: "bell", Text(verbatim: momentLabel(remindAt)))
                    }
                    .accessibilityLabel("Erinnern")
                    .accessibilityValue(momentLabel(remindAt))
                }
                if let recurrence = note.recurrence {
                    Menu {
                        RepeatPicker(recurrence: $note.task(\.recurrence))
                    } label: {
                        fact(icon: "repeat", Text(recurrence.label))
                    }
                    .accessibilityLabel("Wiederholen")
                    .accessibilityValue(Text(recurrence.label))
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.leading, mark + 12)
        }
    }

    private func fact(icon: String, _ text: Text) -> some View {
        fact(text) { Image(systemName: icon).imageScale(.small).foregroundStyle(.inkMuted) }
    }

    private func fact(_ text: Text, @ViewBuilder icon: () -> some View) -> some View {
        HStack(spacing: 6) {
            icon()
            text.truncationMode(.head)
        }
        .font(.ui(.subheadline))
        .foregroundStyle(.ink)
        .lineLimit(1)
        .frame(minHeight: 34)
        .contentShape(.rect)
    }
}

private struct DueChoices: View {
    @Binding var due: Date?
    @Binding var choosingDate: DateChoice?

    var body: some View {
        Button("Heute") { due = .at(days: 0) }
        Button("Morgen") { due = .at(days: 1) }
        Button("In 1 Woche") { due = .at(days: 7) }
        Button("Datum wählen …") { choosingDate = .due }
        if due != nil { Button("Entfernen", role: .destructive) { due = nil } }
    }
}

private struct PriorityChoices: View {
    @Binding var priority: Priority

    var body: some View {
        Picker("Priorität", selection: $priority) {
            ForEach(Priority.allCases) { Text($0.label).tag($0) }
        }
    }
}

private struct ReminderChoices: View {
    @Binding var date: Date?
    @Binding var choosingDate: DateChoice?

    var body: some View {
        Button("In einer Stunde") { date = .now.addingTimeInterval(3600) }
        if let evening = Date.at(days: 0, hour: 18), evening > .now {
            Button("Heute Abend, \(evening.formatted(date: .omitted, time: .shortened))") { date = evening }
        }
        if let morning = Date.at(days: 1, hour: 9) {
            Button("Morgen früh, \(morning.formatted(date: .omitted, time: .shortened))") { date = morning }
        }
        Button("Datum wählen …") { choosingDate = .reminder }
        if date != nil { Button("Entfernen", role: .destructive) { date = nil } }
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

extension DateSheet {
    init(choice: DateChoice, note: Binding<Note>) {
        switch choice {
        case .due:
            let due = note.task(\.due)
            self.init(title: "Fällig", date: due.wrappedValue ?? .now, withTime: false, isSet: due.wrappedValue != nil) { due.wrappedValue = $0 }
        case .reminder:
            let at = note.task(\.remindAt)
            self.init(title: "Erinnerung", date: at.wrappedValue ?? .at(days: 1, hour: 9) ?? .now, withTime: true, isSet: at.wrappedValue != nil) {
                at.wrappedValue = $0
            }
        }
    }
}

private extension Date {
    static func at(days: Int, hour: Int = 0) -> Date? {
        let calendar = Calendar.current
        return calendar.date(byAdding: .day, value: days, to: .now).flatMap { calendar.date(bySettingHour: hour, minute: 0, second: 0, of: $0) }
    }
}

struct DateSheet: View {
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

/// Side by side as long as there is room, then in the next line.
private nonisolated struct Flow: Layout {
    let spacing: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        arrange(subviews, width: proposal.width ?? .infinity).size
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for (subview, frame) in zip(subviews, arrange(subviews, width: bounds.width).frames) {
            subview.place(at: CGPoint(x: bounds.minX + frame.minX, y: bounds.minY + frame.minY), proposal: ProposedViewSize(frame.size))
        }
    }

    private func arrange(_ subviews: Subviews, width: CGFloat) -> (size: CGSize, frames: [CGRect]) {
        var frames: [CGRect] = []
        var (x, y, line, widest): (CGFloat, CGFloat, CGFloat, CGFloat) = (0, 0, 0, 0)
        for subview in subviews {
            var size = subview.sizeThatFits(.unspecified)
            size.width = min(size.width, width)
            if x > 0 && x + size.width > width {
                (x, y, line) = (0, y + line, 0)
            }
            frames.append(CGRect(origin: CGPoint(x: x, y: y), size: size))
            x += size.width + spacing
            line = max(line, size.height)
            widest = max(widest, x - spacing)
        }
        return (CGSize(width: widest, height: y + line), frames)
    }
}
