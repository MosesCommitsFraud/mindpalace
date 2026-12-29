import BackgroundTasks
import Network
import SwiftUI

@main
struct MindpalaceApp: App {
    @State private var palace = Result { try PalaceStore.launch() }
    @AppStorage(Appearance.key) private var appearance = Appearance.system

    init() {
        Typeface.installNavigationFonts()
    }

    var body: some Scene {
        WindowGroup {
            StartView(palace: palace)
                .paper()
                .tint(.ink)
                .preferredColorScheme(appearance.scheme)
        }
        .backgroundTask(.appRefresh(BackgroundSync.id)) {
            await BackgroundSync.plan()
            await (try? palace.get())?.syncInBackground()
        }
    }
}

/// Now and then iOS wakes the app for a moment, so that reminders and lists are fresh when it is opened.
enum BackgroundSync {
    nonisolated static var id: String { (Bundle.main.bundleIdentifier ?? "") + ".sync" }

    static func plan() {
        let request = BGAppRefreshTaskRequest(identifier: id)
        request.earliestBeginDate = .now.addingTimeInterval(30 * 60)
        try? BGTaskScheduler.shared.submit(request)
    }
}

private struct StartView: View {
    let palace: Result<PalaceStore, any Error>

    var body: some View {
        switch palace {
        case .success(let store):
            RootView()
                .environment(store)
                .modifier(Lifecycle(store: store))
        case .failure(let error):
            // Never start empty over a palace that could not be read
            ScrollView {
                EmptyPlace(icon: "exclamationmark.triangle", title: "Dein Palace lässt sich nicht öffnen", text: "\(message(of: error)) Es wurde nichts verändert oder gelöscht.")
            }
            .background { Backdrop() }
        }
    }
}

/// Syncs while the app is open, and once more when it is left.
private struct Lifecycle: ViewModifier {
    @Environment(\.scenePhase) private var phase
    let store: PalaceStore

    func body(content: Content) -> some View {
        content
            .onChange(of: phase, initial: true) { _, now in
                switch now {
                case .active: store.becameActive()
                case .background: leave()
                default: break
                }
            }
            .task {
                var first = true
                for await _ in NWPathMonitor() {
                    if !first { await store.networkChanged() }
                    first = false
                }
            }
            .onOpenURL { store.open($0) }
    }

    private func leave() {
        if store.sync.isPaired { BackgroundSync.plan() }
        let work = Task { await store.wentToBackground() }
        // iOS gives a few seconds; when they run out, the work is given up
        let id = UIApplication.shared.beginBackgroundTask { work.cancel() }
        Task {
            await work.value
            UIApplication.shared.endBackgroundTask(id)
        }
    }
}

enum Appearance: String, CaseIterable, Identifiable {
    case system, light, dark

    static let key = "appearance"
    var id: Self { self }

    var label: LocalizedStringResource {
        switch self {
        case .system: "Wie das iPhone"
        case .light: "Hell"
        case .dark: "Dunkel"
        }
    }

    var scheme: ColorScheme? {
        switch self {
        case .system: nil
        case .light: .light
        case .dark: .dark
        }
    }
}
