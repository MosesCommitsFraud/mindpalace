import SwiftUI

/// Every earlier chat, by day.
struct ChatHistory: View {
    private struct Day: Identifiable {
        let id: Date
        var chats: [ChatInfo]
    }

    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var query = ""

    private var days: [Day] {
        store.chats
            .filter { query.isEmpty || $0.title.localizedStandardContains(query) }
            .sorted { $0.updatedAt > $1.updatedAt }
            .reduce(into: []) { days, chat in
                let day = Calendar.current.startOfDay(for: chat.updatedAt)
                if days.last?.id == day { days[days.count - 1].chats.append(chat) } else { days.append(Day(id: day, chats: [chat])) }
            }
    }

    var body: some View {
        NavigationStack {
            List {
                if store.chats.isEmpty {
                    EmptyPlace(icon: "clock.arrow.circlepath", title: "Keine Chats", text: "Deine Fragen und die Antworten darauf findest du später hier wieder.")
                        .bareRow()
                }
                ForEach(days) { day in
                    Section {
                        ForEach(day.chats) { chat in
                            Button {
                                store.openChat(chat.id)
                                dismiss()
                            } label: {
                                HStack {
                                    Text(verbatim: chat.title).lineLimit(2)
                                    Spacer(minLength: 0)
                                    if chat.id == store.chatID {
                                        Image(systemName: "checkmark").accessibilityLabel("Geöffnet")
                                    } else {
                                        Text(chat.updatedAt, format: .dateTime.hour().minute())
                                            .font(.ui(.footnote))
                                            .monospacedDigit()
                                            .foregroundStyle(.inkFaint)
                                    }
                                }
                                .contentShape(.rect)
                            }
                            .buttonStyle(.plain)
                            .disabled(store.answering)
                            .swipeActions {
                                Button("Löschen", systemImage: "trash", role: .destructive) { store.deleteChat(chat.id) }
                            }
                        }
                    } header: {
                        Text(verbatim: dayLabel(day.id))
                            .font(.ui(.footnote, weight: .medium))
                            .foregroundStyle(.inkMuted)
                    }
                    .plateRow()
                }
            }
            .palaceList()
            .searchable(text: $query, prompt: "Chats durchsuchen")
            .navigationTitle("Frühere Chats")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Schließen", systemImage: "xmark", role: .cancel) { dismiss() }
                }
            }
        }
        .paper()
        .presentationDetents([.medium, .large])
    }

    private func dayLabel(_ day: Date) -> String {
        switch daysUntil(day) {
        case 0: String(localized: "Heute")
        case -1: String(localized: "Gestern")
        default: day.formatted(.dateTime.weekday(.wide).day().month(.wide))
        }
    }
}
