import SwiftUI

/// An entry at a glance, shown while a row is held: everything to read, nothing to change.
struct EntryPreview: View {
    let entry: Entry
    let topic: Topic?
    let people: [Person]

    private static let steps = 6

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Text(verbatim: entry.title)
                    .font(.ui(.title3, weight: .semibold))
                    .strikethrough(entry.done)
                Spacer(minLength: 0)
                if entry.isTask && entry.priority != .none { PriorityMark(priority: entry.priority) }
            }
            if !entry.body.isEmpty {
                Text(verbatim: entry.body)
                    .font(.ui(.subheadline))
                    .foregroundStyle(.ink.opacity(0.85))
                    .lineLimit(8)
            }
            if !entry.subtasks.isEmpty {
                PreviewLines(lines: entry.subtasks.map { .init(id: $0.id, icon: $0.done ? "checkmark.square.fill" : "square", text: $0.text) }, limit: Self.steps)
            } else if !entry.bullets.isEmpty {
                PreviewLines(lines: entry.bullets.enumerated().map { .init(id: "\($0)", icon: "circlebadge.fill", text: $1) }, limit: Self.steps)
            }
            Divider().overlay(Color.line)
            VStack(alignment: .leading, spacing: 8) {
                Label { topic.map { Text(verbatim: $0.path) } ?? Text("Unsortiert") } icon: { TopicIcon(name: topic?.icon ?? "inbox", size: 15).frame(width: 20) }
                if let due = entry.due {
                    Label { Text(verbatim: entry.isOpenTask && daysUntil(due) < 0 ? "\(due.formatted(date: .abbreviated, time: .omitted)) · \(dueLabel(due))" : dueLabel(due)) } icon: { icon("calendar") }
                        .foregroundStyle(entry.isOpenTask && daysUntil(due) < 0 ? .danger : .inkMuted)
                }
                if let recurrence = entry.recurrence {
                    Label { Text(recurrence.label) } icon: { icon("repeat") }
                }
                if let remind = entry.remindAt, remind > .now, !entry.done {
                    Label { Text(verbatim: momentLabel(remind)) } icon: { icon("bell") }
                }
                if !entry.assignees.isEmpty {
                    Label { Text(entry.assignees.map(name), format: .list(type: .and)) } icon: { icon("person") }
                }
                if !entry.resources.isEmpty {
                    Label { Text(verbatim: entry.resources.map(\.name).joined(separator: ", ")).lineLimit(2) } icon: { icon("paperclip") }
                }
            }
            .font(.ui(.footnote))
            .foregroundStyle(.inkMuted)
        }
        .frame(width: 320, alignment: .leading)
        .padding(20)
        .background { Backdrop() }
    }

    private func icon(_ name: String) -> some View {
        Image(systemName: name).frame(width: 20)
    }

    private func name(_ code: Person.ID) -> String {
        people.first { $0.id == code }.flatMap { $0.name.isEmpty ? nil : $0.name } ?? code
    }
}

struct PreviewLines: View {
    struct Line: Identifiable {
        let id: String
        let icon: String
        let text: String
    }

    let lines: [Line]
    let limit: Int

    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            ForEach(lines.prefix(limit)) { line in
                HStack(alignment: .firstTextBaseline, spacing: 9) {
                    Image(systemName: line.icon)
                        .imageScale(line.icon == "circlebadge.fill" ? .small : .medium)
                        .foregroundStyle(line.icon.hasPrefix("checkmark") ? .success : .inkFaint)
                        .frame(width: 20)
                    Text(verbatim: line.text).lineLimit(2)
                }
            }
            if lines.count > limit {
                Text("und \(lines.count - limit) weitere")
                    .foregroundStyle(.inkMuted)
                    .padding(.leading, 29)
            }
        }
        .font(.ui(.subheadline))
    }
}
