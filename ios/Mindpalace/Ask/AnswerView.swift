import SwiftUI

/// An answer over the full width: formatted text, the entries it rests on, and a button to copy it.
struct AnswerView: View {
    @Environment(PalaceStore.self) private var store
    @Environment(Navigator.self) private var navigator
    let message: ChatMessage
    /// Only the last answer can be asked for again. Here that is offered when it failed.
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
                CopyAnswer(message: message)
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

    /// The number in a circle, as one character: it runs with the text and is big enough to hit.
    static func mark(_ number: Int) -> String {
        let code = switch number {
        case 1...20: 0x2460 + number - 1
        case 21...35: 0x3251 + number - 21
        case 36...50: 0x32B1 + number - 36
        default: 0
        }
        return Unicode.Scalar(code).flatMap { code > 0 ? String($0) : nil } ?? "(\(number))"
    }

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
                part = AttributedString("\u{00A0}" + Citation.mark(number))
                part.font = .system(.subheadline)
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

/// The entries behind an answer: a quiet list on the page, one line each, with the numbers from the text in front.
private struct SourceList: View {
    private static let shown = 4
    let sources: [Source]
    @State private var showsAll = false

    var body: some View {
        // one more line is no longer than the button that would hide it
        let all = showsAll || sources.count <= Self.shown + 1
        VStack(alignment: .leading, spacing: 0) {
            Text("Quellen")
                .font(.ui(.footnote, weight: .semibold))
                .foregroundStyle(.inkMuted)
                .padding(.bottom, 4)
                .accessibilityAddTraits(.isHeader)
            ForEach(all ? sources[...] : sources.prefix(Self.shown)) { source in
                if source.id != sources.first?.id { Divider().overlay(Color.line) }
                SourceRow(source: source)
            }
            if !all {
                Divider().overlay(Color.line)
                Button { withAnimation(.snappy) { showsAll = true } } label: {
                    Text("\(sources.count - Self.shown) weitere zeigen")
                        .font(.ui(.subheadline))
                        .foregroundStyle(.inkMuted)
                        .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.top, 8)
    }
}

private struct SourceRow: View {
    @Environment(PalaceStore.self) private var store
    let source: Source

    var body: some View {
        let entry = source.entry
        NavigationLink(value: Route.entry(entry.id)) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Text(verbatim: Citation.mark(source.number))
                    .font(.system(.subheadline))
                    .foregroundStyle(.inkMuted)
                    .accessibilityHidden(true)
                Text(verbatim: entry.title)
                    .font(.ui(.subheadline, weight: .medium))
                    .foregroundStyle(entry.done ? .inkFaint : .ink)
                    .strikethrough(entry.done, color: .inkFaint)
                    .lineLimit(1)
                Spacer(minLength: 0)
                if let due = entry.due, !entry.done {
                    DueFact(due: due)
                } else if let topic = store.topic(entry.topicID) {
                    Text(verbatim: topic.name)
                        .font(.ui(.footnote))
                        .foregroundStyle(.inkFaint)
                        .lineLimit(1)
                        .layoutPriority(-1)
                }
            }
            .frame(minHeight: 44)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .contextMenu {
            if entry.isTask {
                Button(entry.done ? "Wieder öffnen" : "Erledigen", systemImage: entry.done ? "arrow.uturn.backward" : "checkmark.circle") {
                    store.toggleDone(entry.id)
                }
            }
            EntryActions(id: entry.id, pinned: entry.pinned)
        }
    }
}

/// The one button under an answer, in line with its text. What is needed less often lies behind a long press.
private struct CopyAnswer: View {
    @Environment(PalaceStore.self) private var store
    let message: ChatMessage
    @State private var copied = false

    var body: some View {
        Button(action: copy) {
            // the taller of the two symbols keeps the row from moving
            Image(systemName: "square.on.square")
                .hidden()
                .overlay {
                    Image(systemName: copied ? "checkmark" : "square.on.square")
                        .contentTransition(.symbolEffect(.replace))
                }
                .font(.system(.subheadline, weight: .medium))
                .foregroundStyle(.inkMuted)
                .frame(width: 44, height: 44, alignment: .leading)
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .contextMenu {
            Button("Kopieren", systemImage: "square.on.square", action: copy)
            Button("Als Gedanke sichern", systemImage: "tray.and.arrow.down") { store.keepAnswer(message.id) }
        }
        .padding(.vertical, -8)
        .animation(.snappy(duration: 0.2), value: copied)
        .sensoryFeedback(.selection, trigger: copied) { _, now in now }
        .accessibilityLabel(copied ? "Kopiert" : "Kopieren")
        .task(id: copied) {
            guard copied, (try? await Task.sleep(for: .seconds(1.5))) != nil else { return }
            copied = false
        }
    }

    private func copy() {
        UIPasteboard.general.string = message.text
        copied = true
    }
}
