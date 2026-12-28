import SwiftUI

struct AskView: View {
    @Environment(PalaceStore.self) private var store

    var body: some View {
        ZStack {
            if !store.aiReady && store.chat.isEmpty { AskWithoutAI() } else { ChatView() }
        }
        .navigationTitle("Fragen")
        .toolbarTitleDisplayMode(.inlineLarge)
    }
}

/// Without an AI this place explains the ways to get one and offers the ordinary search.
private struct AskWithoutAI: View {
    @Environment(PalaceStore.self) private var store
    @State private var query = ""

    var body: some View {
        ZStack {
            if query.isEmpty {
                ScrollView {
                    EmptyPlace(title: "Frag deine Notizen", text: "Mit einer KI beantwortet Mindpalace Fragen wie „Was ist diese Woche dringend?“ und zeigt die passenden Einträge. Alles andere geht auch ohne.") {
                        NavigationLink(value: Route.ai) { Text("KI einrichten") }
                            .buttonStyle(PlateButton(filled: true))
                    }
                }
                .background(Color.canvas)
            } else {
                List { SearchResults(entries: store.search(query)) }
                    .palaceList()
            }
        }
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: "Einträge durchsuchen")
    }
}

private struct ChatView: View {
    @Environment(PalaceStore.self) private var store
    @State private var question = ""
    @State private var searchesArchive = false

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 20) {
                if store.chat.isEmpty {
                    EmptyPlace(title: "Was willst du wissen?", text: "Die Antwort stützt sich nur auf deine Einträge und verweist auf sie.")
                    ChatSuggestions(ask: ask)
                }
                ForEach(store.chat) { ChatBubble(message: $0) }
                if store.answering {
                    HStack(spacing: 8) {
                        WorkingDots()
                        Text("Sucht in deinen Einträgen")
                            .font(.ui(.subheadline))
                            .foregroundStyle(.inkMuted)
                    }
                }
            }
            .padding(20)
        }
        .defaultScrollAnchor(store.chat.isEmpty ? .top : .bottom)
        .scrollDismissesKeyboard(.interactively)
        .background(Color.canvas)
        .safeAreaBar(edge: .bottom) {
            QuestionField(question: $question, disabled: store.answering) {
                ask(question)
                question = ""
            }
        }
        .toolbar {
            ToolbarItem {
                Menu("Chats", systemImage: "clock.arrow.circlepath") {
                    Toggle("Archiv mit durchsuchen", systemImage: "archivebox", isOn: $searchesArchive)
                    if !store.chats.isEmpty {
                        ChatHistory(chats: store.chats, current: store.chatID)
                    }
                }
            }
            if !store.chat.isEmpty {
                ToolbarItem {
                    Button("Neuer Chat", systemImage: "square.and.pencil") { store.openChat(nil) }
                        .disabled(store.answering)
                }
            }
        }
    }

    private func ask(_ question: String) {
        Task { await store.ask(question, archive: searchesArchive) }
    }
}

private struct ChatHistory: View {
    @Environment(PalaceStore.self) private var store
    let chats: [ChatInfo]
    let current: String?

    var body: some View {
        Section("Frühere Chats") {
            ForEach(chats.prefix(12)) { chat in
                Button { store.openChat(chat.id) } label: {
                    if chat.id == current {
                        Label { Text(verbatim: chat.title) } icon: { Image(systemName: "checkmark") }
                    } else {
                        Text(verbatim: chat.title)
                    }
                }
            }
        }
        if let current {
            Button("Diesen Chat löschen", systemImage: "trash", role: .destructive) { store.deleteChat(current) }
        }
    }
}

private struct ChatSuggestions: View {
    let ask: (String) -> Void
    private let questions = [
        String(localized: "Was ist diese Woche dringend?"),
        String(localized: "Was ist überfällig?"),
        String(localized: "Was habe ich zuletzt notiert?"),
    ]

    var body: some View {
        VStack(spacing: 8) {
            ForEach(questions, id: \.self) { q in
                Button { ask(q) } label: {
                    Text(q)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(14)
                        .background(Color.card, in: .rect(cornerRadius: 16))
                        .overlay { RoundedRectangle(cornerRadius: 16).strokeBorder(.line) }
                }
                .buttonStyle(.plain)
            }
        }
    }
}

private struct ChatBubble: View {
    @Environment(PalaceStore.self) private var store
    let message: ChatMessage

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if message.fromUser {
                Text(message.text)
                    .padding(.horizontal, 14)
                    .padding(.vertical, 10)
                    .background(Color.fill, in: .rect(cornerRadius: 18))
                    .frame(maxWidth: .infinity, alignment: .trailing)
            } else {
                Text(message.text)
                    .foregroundStyle(message.failed ? .danger : .ink)
                    .textSelection(.enabled)
                ForEach(message.citations.compactMap(store.entry)) { CitationLink(id: $0.id, title: $0.title, due: $0.due) }
            }
        }
    }
}

private struct CitationLink: View {
    let id: Entry.ID
    let title: String
    let due: Date?

    var body: some View {
        NavigationLink(value: Route.entry(id)) {
            HStack {
                Text(title)
                    .font(.ui(.subheadline, weight: .medium))
                    .multilineTextAlignment(.leading)
                Spacer()
                if let due {
                    Text(dueLabel(due))
                        .font(.mono(.caption))
                        .foregroundStyle(.inkMuted)
                }
            }
            .padding(14)
            .background(Color.card, in: .rect(cornerRadius: 16))
            .overlay { RoundedRectangle(cornerRadius: 16).strokeBorder(.line) }
        }
        .buttonStyle(.plain)
    }
}

private struct QuestionField: View {
    @Binding var question: String
    let disabled: Bool
    let send: () -> Void

    private var empty: Bool { question.allSatisfy(\.isWhitespace) }

    var body: some View {
        HStack(alignment: .bottom, spacing: 8) {
            TextField("Frage stellen", text: $question, axis: .vertical)
                .lineLimit(1...5)
                .padding(.vertical, 6)
            Button("Senden", systemImage: "arrow.up", action: send)
                .labelStyle(.iconOnly)
                .fontWeight(.semibold)
                .foregroundStyle(.onInk)
                .frame(width: 34, height: 34)
                .background(Color.ink.opacity(empty || disabled ? 0.3 : 1), in: .circle)
                .buttonStyle(.plain)
                .disabled(empty || disabled)
        }
        .padding(.leading, 18)
        .padding([.vertical, .trailing], 7)
        .glassEffect(.regular.interactive(), in: .rect(cornerRadius: 24))
        .padding(.horizontal, 16)
        .padding(.bottom, 8)
    }
}
