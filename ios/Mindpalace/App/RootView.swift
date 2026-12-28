import SwiftUI

enum AppTab: String, Hashable {
    case entries, topics, capture, ask, more
}

struct RootView: View {
    @State private var tab = AppTab(rawValue: UserDefaults.standard.string(forKey: "tab") ?? "") ?? .entries
    @State private var capturing = false

    /// The middle tab is a button: it opens the capture sheet and leaves the current tab where it is.
    private var selection: Binding<AppTab> {
        Binding {
            tab
        } set: { new in
            if new == .capture { capturing = true } else { tab = new }
        }
    }

    var body: some View {
        TabView(selection: selection) {
            Tab("Einträge", systemImage: "checklist", value: AppTab.entries) {
                TabRoot { EntriesView() }
            }
            Tab("Themen", systemImage: "folder", value: AppTab.topics) {
                TabRoot { TopicsView() }
            }
            Tab("Erfassen", systemImage: "plus.circle.fill", value: AppTab.capture) {
                Color.canvas
            }
            Tab("Fragen", systemImage: "bubble.left.and.text.bubble.right", value: AppTab.ask) {
                TabRoot { AskView() }
            }
            Tab("Mehr", systemImage: "ellipsis", value: AppTab.more) {
                TabRoot { MoreView() }
            }
        }
        .sheet(isPresented: $capturing) {
            CaptureView(topicID: nil)
        }
        .onAppear {
            // launch argument for screenshots: -tab capture
            if tab == .capture {
                tab = .entries
                capturing = true
            }
        }
    }
}

/// The navigation stack of one tab with all destinations and the undo message.
private struct TabRoot<Content: View>: View {
    @State private var path: [Route] = Route.launchPath
    @ViewBuilder let content: Content

    var body: some View {
        NavigationStack(path: $path) {
            content
                .navigationDestination(for: Route.self) { RouteView(route: $0) }
        }
        .safeAreaInset(edge: .bottom) { UndoToast() }
    }
}

enum Route: Hashable {
    case entry(Entry.ID)
    /// nil = entries without a topic
    case topic(Topic.ID?)
    case people, archive, trash
    case ai, devices, data, about

    /// Launch argument for screenshots: `-open entry:e1`.
    static var launchPath: [Route] {
        guard let raw = UserDefaults.standard.string(forKey: "open") else { return [] }
        let parts = raw.split(separator: ":").map(String.init)
        switch parts.first {
        case "entry" where parts.count == 2: return [.entry(parts[1])]
        case "topic" where parts.count == 2: return [.topic(parts[1])]
        case "people": return [.people]
        case "trash": return [.trash]
        case "ai": return [.ai]
        case "devices": return [.devices]
        default: return []
        }
    }
}

private struct RouteView: View {
    let route: Route

    var body: some View {
        switch route {
        case .entry(let id): EntryView(id: id)
        case .topic(let id): TopicView(id: id)
        case .people: PeopleView()
        case .archive: ArchiveView()
        case .trash: TrashView()
        case .ai: AISettingsView()
        case .devices: DevicesView()
        case .data: DataView()
        case .about: AboutView()
        }
    }
}
