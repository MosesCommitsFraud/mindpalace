import SwiftUI

enum AppTab: String, Hashable {
    case entries, topics, capture, ask, more
}

struct RootView: View {
    @Environment(PalaceStore.self) private var store
    @State private var tab = AppTab(rawValue: UserDefaults.standard.string(forKey: "tab") ?? "") ?? .entries
    @State private var capturing = false
    @State private var askDraft = AskDraft()

    /// The round tab beside the others is a button: it opens the capture sheet and leaves the current tab where it is.
    private var selection: Binding<AppTab> {
        Binding {
            tab
        } set: { new in
            if new == .capture { capturing = true } else { tab = new }
        }
    }

    var body: some View {
        @Bindable var store = store
        TabView(selection: selection) {
            Tab("Einträge", systemImage: "checklist", value: AppTab.entries) {
                TabRoot { EntriesView() }
            }
            Tab("Themen", systemImage: "square.grid.2x2", value: AppTab.topics) {
                TabRoot { TopicsView() }
            }
            Tab("Fragen", systemImage: "bubble.left.and.bubble.right", value: AppTab.ask) {
                TabRoot { AskView() }
            }
            Tab("Mehr", systemImage: "ellipsis", value: AppTab.more) {
                TabRoot { MoreView() }
            }
            Tab("Erfassen", systemImage: "plus", value: AppTab.capture, role: .apart) {
                Color.canvas
            }
        }
        .tabBarMinimizeBehavior(.onScrollDown)
        .tabViewBottomAccessory(isEnabled: tab == .ask && askDraft.isOnPage && !askDraft.isOpen) { AskField(draft: askDraft) }
        .environment(askDraft)
        .sheet(isPresented: $capturing) {
            CaptureView(topicID: nil)
        }
        .sheet(isPresented: Binding { store.opened != nil } set: { if !$0 { store.opened = nil } }) {
            if let id = store.opened { OpenedEntry(id: id) }
        }
        .modifier(DeviceRequests())
        .alert("Das hat nicht geklappt", isPresented: Binding { store.failure != nil } set: { if !$0 { store.failure = nil } }) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(store.failure ?? "")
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

/// An entry that a reminder or a link brought up, wherever the user was.
private struct OpenedEntry: View {
    @Environment(\.dismiss) private var dismiss
    @State private var navigator = Navigator()
    let id: Entry.ID

    var body: some View {
        NavigationStack(path: $navigator.path) {
            EntryView(id: id)
                .navigationDestination(for: Route.self) { RouteView(route: $0) }
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) {
                        Button("Schließen", systemImage: "xmark", role: .cancel) { dismiss() }
                    }
                }
        }
        .environment(navigator)
        .paper()
        .safeAreaInset(edge: .bottom) { UndoToast(aboveBar: navigator.path.isEmpty || navigator.showsEntry) }
    }
}

/// Another device wants to join: asks wherever the user is, the code runs out after a few minutes.
private struct DeviceRequests: ViewModifier {
    @Environment(PalaceStore.self) private var store
    @State private var later: Set<Device.ID> = []

    func body(content: Content) -> some View {
        let request = store.sync.devices.first { $0.waiting && !later.contains($0.id) }
        content.alert(
            "„\(request?.name ?? "")“ koppeln?", isPresented: Binding { request != nil } set: { _ in }, presenting: request
        ) { device in
            Button("Koppeln") { answer(device, accept: true) }
            Button("Ablehnen", role: .destructive) { answer(device, accept: false) }
        } message: { _ in
            Text("Das Gerät hat deinen Kopplungscode und bekommt alle deine Einträge. Erlaube es nur, wenn du es selbst gerade koppelst.")
        }
    }

    private func answer(_ device: Device, accept: Bool) {
        later.insert(device.id)
        Task {
            await store.decide(device.id, accept: accept)
            later.remove(device.id)
        }
    }
}

private extension TabRole {
    /// Stands in a glass circle of its own beside the bar. Before iOS 27 only the search could do that.
    static var apart: TabRole {
        // Xcode 26 does not know it yet, and the CI builds with that
        #if compiler(>=6.4)
        if #available(iOS 27, *) { .prominent } else { .search }
        #else
        .search
        #endif
    }
}

extension EnvironmentValues {
    /// Lets a topic card grow into its page.
    @Entry var topicCards: Namespace.ID?
}

/// The pages open in a stack. Several links in one row of a list would all open at once, so cards push their page here.
@Observable
final class Navigator {
    var path: [Route]

    var showsEntry: Bool {
        if case .entry = path.last { true } else { false }
    }

    init(path: [Route] = []) {
        self.path = path
    }
}

/// The navigation stack of one tab with all destinations and the undo message.
private struct TabRoot<Content: View>: View {
    @Environment(PalaceStore.self) private var store
    @Environment(AskDraft.self) private var askDraft
    @State private var navigator = Navigator(path: Route.launchPath)
    @Namespace private var cards
    @ViewBuilder let content: Content

    var body: some View {
        NavigationStack(path: $navigator.path) {
            content
                .navigationDestination(for: Route.self) { RouteView(route: $0) }
        }
        .environment(navigator)
        .environment(\.topicCards, cards)
        .safeAreaInset(edge: .bottom) { UndoToast(aboveBar: navigator.showsEntry || showsArrow) }
    }

    /// The button to the end of the chat stands where a message would appear.
    private var showsArrow: Bool { askDraft.isOnPage && !store.chat.isEmpty }
}

enum Route: Hashable {
    case entry(Entry.ID)
    /// nil = entries without a topic
    case topic(Topic.ID?)
    case people, archive, trash, tidy
    case ai, devices, storage, data, look, about

    /// Launch argument for screenshots: `-open devices`.
    static var launchPath: [Route] {
        switch UserDefaults.standard.string(forKey: "open") {
        case "people": [.people]
        case "archive": [.archive]
        case "trash": [.trash]
        case "tidy": [.tidy]
        case "ai": [.ai]
        case "devices": [.devices]
        case "data": [.data]
        case "storage": [.storage]
        case "look": [.look]
        default: []
        }
    }
}

struct RouteView: View {
    @Environment(\.topicCards) private var cards
    let route: Route

    var body: some View {
        switch route {
        case .entry(let id): EntryView(id: id)
        case .topic(let id):
            if let cards {
                TopicView(id: id).navigationTransition(.zoom(sourceID: id ?? "", in: cards))
            } else {
                TopicView(id: id)
            }
        case .people: PeopleView()
        case .archive: ArchiveView()
        case .trash: TrashView()
        case .tidy: TidyView()
        case .ai: AISettingsView()
        case .devices: DevicesView()
        case .storage: StorageView()
        case .data: DataView()
        case .look: LookView()
        case .about: AboutView()
        }
    }
}
