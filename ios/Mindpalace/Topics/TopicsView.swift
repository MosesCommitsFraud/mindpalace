import SwiftUI

/// All main topics as cards to go into.
struct TopicsView: View {
    @Environment(PalaceStore.self) private var store
    @State private var editing: TopicDraft?
    @State private var query = ""
    @State private var searching = false

    private var found: [Topic] {
        store.topics.filter { !$0.archived && $0.path.localizedStandardContains(query) }
    }

    var body: some View {
        let hasUnsorted = store.unsorted.figures.open + store.unsorted.figures.thoughts > 0
        ScrollView {
            if !query.isEmpty {
                if found.isEmpty {
                    EmptyPlace(icon: "magnifyingglass", title: "Kein Thema gefunden", text: "Versuch es mit einem anderen Wort.")
                } else {
                    TopicGrid(topics: found, showsPath: true) { editing = $0 }
                        .padding(16)
                }
            } else {
                if store.topics.isEmpty {
                    EmptyPlace(icon: "folder", title: "Noch keine Themen", text: "Themen ordnen deine Einträge, auch ineinander verschachtelt. Ohne Thema landet alles unter Unsortiert.") {
                        Button("Thema anlegen") { editing = TopicDraft() }
                            .buttonStyle(PlateButton(filled: true))
                    }
                }
                TopicGrid(topics: store.children(nil), unsorted: hasUnsorted ? store.unsorted : nil) { editing = $0 }
                    .padding(16)
            }
        }
        .background { Backdrop() }
        .animation(.default, value: store.topics)
        .navigationTitle("Themen")
        .pageHead(search: $query, isSearching: $searching, prompt: "Themen durchsuchen") {
            Text("Themen")
                .font(.ui(.title, weight: .bold))
                .accessibilityAddTraits(.isHeader)
        } actions: {
            Button { editing = TopicDraft() } label: { RoundIcon(icon: "folder.badge.plus", style: .glass) }
                .buttonStyle(.plain)
                .accessibilityLabel("Neues Thema")
        }
        .sheet(item: $editing) { TopicEditor(draft: $0) }
    }
}
