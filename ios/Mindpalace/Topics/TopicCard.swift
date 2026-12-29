import SwiftUI

/// Big cards, two next to each other on an iPhone, more where there is room, one with very large type.
struct TopicGrid: View {
    @Environment(\.dynamicTypeSize) private var typeSize
    @Environment(Navigator.self) private var navigator
    let topics: [Topic]
    /// Shown as the last card: what has no topic yet.
    var unsorted: Topic?
    var showsPath = false
    let edit: (TopicDraft) -> Void

    var body: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: typeSize.isAccessibilitySize ? 300 : 158), spacing: 12)], spacing: 12) {
            ForEach(topics) { topic in
                TopicCardLink(topic: topic, showsPath: showsPath, edit: edit)
            }
            if let unsorted {
                Button { navigator.path.append(.topic(nil)) } label: {
                    TopicCard(name: String(localized: "Unsortiert"), icon: "inbox", figures: unsorted.figures, detail: nil, isPlain: true)
                }
                .buttonStyle(CardButton())
                .modifier(GrowsIntoPage(id: ""))
            }
        }
    }
}

private struct TopicCardLink: View {
    @Environment(PalaceStore.self) private var store
    @Environment(Navigator.self) private var navigator
    let topic: Topic
    let showsPath: Bool
    let edit: (TopicDraft) -> Void
    @State private var confirming = false

    /// The subtopics by name, or where the topic lies.
    private var detail: String? {
        if showsPath { return store.topic(topic.parentID)?.path }
        let names = store.children(topic.id).map(\.name)
        return names.isEmpty ? nil : names.joined(separator: ", ")
    }

    var body: some View {
        Button { navigator.path.append(.topic(topic.id)) } label: {
            TopicCard(name: topic.name, icon: topic.icon, figures: topic.figures, detail: detail)
        }
        .buttonStyle(CardButton())
        .modifier(GrowsIntoPage(id: topic.id))
        .contextMenu {
            Button("Bearbeiten", systemImage: "pencil") { edit(TopicDraft(topic)) }
            Button("Unterthema anlegen", systemImage: "plus.square.on.square") { edit(TopicDraft(parentID: topic.id)) }
            Button("Archivieren", systemImage: "archivebox") { store.setTopicArchived(topic.id, true) }
            Button("Löschen", systemImage: "trash", role: .destructive) { confirming = true }
        }
        .modifier(DeleteTopicDialog(topic: topic, isPresented: $confirming))
    }
}

private struct TopicCard: View {
    let name: String
    let icon: String?
    let figures: Topic.Figures
    let detail: String?
    var isPlain = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .top) {
                TopicIcon(name: icon, size: 22)
                    .foregroundStyle(isPlain ? .inkMuted : .ink)
                    .frame(width: 44, height: 44)
                    .background(Color.fill, in: .rect(cornerRadius: 12))
                Spacer()
                if figures.open > 0 {
                    Text(figures.open, format: .number)
                        .font(.mono(.title2, weight: .medium))
                        .accessibilityLabel(figures.open == 1 ? "1 offene Aufgabe" : "\(figures.open) offene Aufgaben")
                }
            }
            Spacer(minLength: 14)
            Text(name)
                .font(.ui(.title3, weight: .semibold))
                // one long word would break somewhere in the middle, so it gets smaller instead
                .lineLimit(name.contains(" ") ? 2 : 1)
                .minimumScaleFactor(0.65)
            if let detail {
                Text(detail)
                    .font(.ui(.footnote))
                    .foregroundStyle(.inkMuted)
                    .lineLimit(1)
                    .padding(.top, 2)
            }
            TopicStatus(figures: figures)
                .padding(.top, 8)
        }
        .multilineTextAlignment(.leading)
        .padding(14)
        .frame(maxWidth: .infinity, minHeight: 172, alignment: .leading)
        .background(Color.card, in: .rect(cornerRadius: 22))
        .overlay { RoundedRectangle(cornerRadius: 22).strokeBorder(.line) }
        .contentShape(.rect(cornerRadius: 22))
        .accessibilityElement(children: .combine)
    }
}

/// The one thing worth knowing about a topic from outside: late, soon, or quiet.
private struct TopicStatus: View {
    let figures: Topic.Figures

    var body: some View {
        HStack(spacing: 6) {
            RoundedRectangle(cornerRadius: 2)
                .fill(figures.overdue > 0 ? .danger : figures.soon > 0 ? .ink : .inkFaint)
                .frame(width: 6, height: 6)
            if figures.overdue > 0 {
                Text("\(figures.overdue) überfällig").foregroundStyle(.danger)
            } else if figures.soon > 0 {
                Text("\(figures.soon) bald fällig")
            } else if figures.open > 0 {
                Text("Nichts eilig").foregroundStyle(.inkMuted)
            } else if figures.thoughts > 0 {
                Text(figures.thoughts == 1 ? "1 Gedanke" : "\(figures.thoughts) Gedanken").foregroundStyle(.inkMuted)
            } else {
                Text("Leer").foregroundStyle(.inkFaint)
            }
        }
        .font(.ui(.footnote, weight: .medium))
        .lineLimit(1)
    }
}

private struct CardButton: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .scaleEffect(configuration.isPressed ? 0.97 : 1)
            .animation(.snappy(duration: 0.2), value: configuration.isPressed)
    }
}

private struct GrowsIntoPage: ViewModifier {
    @Environment(\.topicCards) private var cards
    let id: String

    func body(content: Content) -> some View {
        if let cards {
            content.matchedTransitionSource(id: id, in: cards)
        } else {
            content
        }
    }
}

struct DeleteTopicDialog: ViewModifier {
    @Environment(PalaceStore.self) private var store
    let topic: Topic
    @Binding var isPresented: Bool

    func body(content: Content) -> some View {
        content.confirmationDialog("„\(topic.name)“ löschen?", isPresented: $isPresented, titleVisibility: .visible) {
            Button("Thema löschen", role: .destructive) { store.deleteTopic(topic.id) }
        } message: {
            Text("Unterthemen und Einträge bleiben erhalten und rücken eine Ebene nach oben.")
        }
    }
}
