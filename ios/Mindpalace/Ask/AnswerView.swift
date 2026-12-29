import SwiftUI

/// An answer over the full width: formatted text, the entries it rests on, and what can be done with it.
struct AnswerView: View {
    @Environment(PalaceStore.self) private var store
    @Environment(Navigator.self) private var navigator
    let message: ChatMessage
    /// Only the last answer can be asked for again.
    let again: (() -> Void)?
    /// Only an answer that has just come runs in; an earlier one is simply there.
    @State private var arrival: (parts: [ArrivalTime], end: Double)?

    init(message: ChatMessage, again: (() -> Void)?) {
        self.message = message
        self.again = again
        _arrival = State(initialValue: message.isNew ? ArrivalTime.plan(message.blocks.map(\.length)) : nil)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            if message.failed {
                Label { Text(verbatim: message.text) } icon: { Image(systemName: "exclamationmark.triangle") }
                    .foregroundStyle(.danger)
                if let again {
                    Button("Nochmal versuchen", action: again)
                        .buttonStyle(PlateButton(filled: false))
                }
            } else {
                AnswerText(blocks: message.blocks, citations: message.citations, arrival: arrival?.parts)
                let cited = message.citations.enumerated().compactMap { i, id in store.entry(id).map { Source(number: i + 1, entry: $0) } }
                if !cited.isEmpty { SourceList(sources: cited).risesIn(after: arrival?.end) }
                AnswerActions(message: message, again: again)
                    .risesIn(after: arrival.map { $0.end + 0.15 })
            }
        }
        .environment(\.openURL, OpenURLAction { url in
            guard let id = Citation.entry(url) else { return .systemAction }
            navigator.path.append(.entry(id))
            return .handled
        })
    }
}

/// The small numbers in the text are links to the entries.
private enum Citation {
    private static let scheme = "mindpalace-cite"

    static func url(_ id: Entry.ID) -> URL? { URL(string: "\(scheme):\(id)") }

    static func entry(_ url: URL) -> Entry.ID? {
        url.scheme == scheme ? String(url.absoluteString.dropFirst(scheme.count + 1)) : nil
    }
}

private struct AnswerText: View {
    let blocks: [ChatBlock]
    let citations: [Entry.ID]
    let arrival: [ArrivalTime]?

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            // an answer does not change any more, its blocks have no identity but their place
            ForEach(Array(blocks.enumerated()), id: \.offset) { i, block in
                BlockView(block: block, citations: citations)
                    .arrives(arrival?[i])
            }
        }
        .textSelection(.enabled)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

private struct BlockView: View {
    let block: ChatBlock
    let citations: [Entry.ID]

    var body: some View {
        switch block {
        case .heading(let runs):
            Text(line(runs))
                .font(.ui(.title3, weight: .semibold))
                .padding(.top, 8)
                .accessibilityAddTraits(.isHeader)
        case .text(let runs):
            Text(line(runs)).lineSpacing(4.5)
        case .item(let depth, let marker, let checked, let runs):
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                if let checked {
                    Image(systemName: checked ? "checkmark.circle.fill" : "circle")
                        .foregroundStyle(.inkMuted)
                        .accessibilityLabel(checked ? "Erledigt" : "Offen")
                } else {
                    Text(verbatim: marker)
                        .monospacedDigit()
                        .foregroundStyle(.inkFaint)
                }
                Text(line(runs)).lineSpacing(4.5)
            }
            .padding(.leading, CGFloat(min(depth, 3)) * 20)
        case .quote(let runs):
            Text(line(runs))
                .foregroundStyle(.inkMuted)
                .padding(.leading, 14)
                .overlay(alignment: .leading) { Capsule().fill(.line).frame(width: 3) }
        case .code(let text):
            ScrollView(.horizontal) {
                Text(verbatim: text).font(.mono(.footnote)).padding(14)
            }
            .background(Color.fill, in: .rect(cornerRadius: 14))
        case .table(let rows):
            ScrollView(.horizontal) {
                Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 18, verticalSpacing: 9) {
                    ForEach(Array(rows.enumerated()), id: \.offset) { r, row in
                        GridRow {
                            ForEach(Array(row.enumerated()), id: \.offset) { _, cell in
                                Text(line(cell))
                                    .font(.ui(.subheadline, weight: r == 0 ? .semibold : .regular))
                                    .frame(maxWidth: 220, alignment: .leading)
                            }
                        }
                        if r == 0 { Divider().overlay(Color.line) }
                    }
                }
                .padding(14)
            }
            .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
            .background(Color.plate, in: .rect(cornerRadius: 20))
        case .rule:
            Divider().overlay(Color.line)
        }
    }

    private func line(_ runs: [ChatRun]) -> AttributedString {
        runs.reduce(into: AttributedString()) { all, run in
            var part: AttributedString
            if let number = run.cite {
                // the number stands close to its word
                if all.characters.last == " " { all.characters.removeLast() }
                part = AttributedString("\u{2009}\(number)")
                part.font = .ui(.caption2, weight: .medium)
                part.baselineOffset = 5
                part.foregroundColor = .inkMuted
                if citations.indices.contains(number - 1) { part.link = Citation.url(citations[number - 1]) }
            } else {
                part = AttributedString(run.text)
                var intent: InlinePresentationIntent = []
                if run.bold { intent.insert(.stronglyEmphasized) }
                if run.italic { intent.insert(.emphasized) }
                if !intent.isEmpty { part.inlinePresentationIntent = intent }
                if run.code {
                    part.font = .mono(.subheadline)
                    part.backgroundColor = .fill
                }
                if let link = run.link {
                    part.link = link
                    part.underlineStyle = .single
                }
            }
            all += part
        }
    }
}

private struct Source: Identifiable {
    let number: Int
    let entry: Entry
    var id: Entry.ID { entry.id }
}

/// The entries behind an answer, ready to be opened or ticked off.
private struct SourceList: View {
    private static let shown = 4
    let sources: [Source]
    @State private var showsAll = false

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            GroupHeader(title: "Einträge", count: sources.count)
                .padding(.leading, 4)
            Plate {
                ForEach(showsAll ? sources[...] : sources.prefix(Self.shown)) { source in
                    if source.id != sources.first?.id { Divider().overlay(Color.line) }
                    SourceRow(source: source)
                }
                if sources.count > Self.shown && !showsAll {
                    Divider().overlay(Color.line)
                    Button { withAnimation { showsAll = true } } label: {
                        Text("\(sources.count - Self.shown) weitere zeigen")
                            .font(.ui(.subheadline, weight: .medium))
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 13)
                            .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }
}

private struct SourceRow: View {
    @Environment(PalaceStore.self) private var store
    let source: Source

    var body: some View {
        let entry = source.entry
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            EntryMark(isTask: entry.isTask, done: entry.done, urgent: entry.priority == .urgent) { store.toggleDone(entry.id) }
            NavigationLink(value: Route.entry(entry.id)) {
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(verbatim: entry.title)
                            .font(.ui(.subheadline, weight: .medium))
                            .foregroundStyle(entry.done ? .inkFaint : .ink)
                            .strikethrough(entry.done, color: .inkFaint)
                            .lineLimit(2)
                            .multilineTextAlignment(.leading)
                        EntryMeta(entry: entry, topic: store.topic(entry.topicID))
                    }
                    Spacer(minLength: 0)
                    Text(source.number, format: .number)
                        .font(.ui(.caption2, weight: .medium))
                        .monospacedDigit()
                        .foregroundStyle(.inkFaint)
                        .accessibilityHidden(true)
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 13)
    }
}

private struct AnswerActions: View {
    @Environment(PalaceStore.self) private var store
    let message: ChatMessage
    let again: (() -> Void)?
    @State private var copied = false
    @State private var kept = false

    var body: some View {
        HStack(spacing: 4) {
            Button(copied ? "Kopiert" : "Kopieren", systemImage: copied ? "checkmark" : "doc.on.doc") {
                UIPasteboard.general.string = message.text
                copied = true
            }
            .task(id: copied) {
                guard copied, (try? await Task.sleep(for: .seconds(2))) != nil else { return }
                copied = false
            }
            Button(kept ? "Gesichert" : "Als Gedanke sichern", systemImage: kept ? "checkmark" : "tray.and.arrow.down") {
                store.keepAnswer(message.id)
                kept = true
            }
            .disabled(kept)
            if let again {
                Button("Nochmal fragen", systemImage: "arrow.clockwise", action: again)
            }
        }
        .buttonStyle(QuietIconButton())
        .padding(.leading, -10)
    }
}

/// An icon with a large area to hit.
private struct QuietIconButton: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .labelStyle(.iconOnly)
            .font(.ui(.subheadline))
            .foregroundStyle(.inkMuted)
            .frame(width: 42, height: 36)
            .contentShape(.rect)
            .opacity(configuration.isPressed ? 0.5 : 1)
    }
}
