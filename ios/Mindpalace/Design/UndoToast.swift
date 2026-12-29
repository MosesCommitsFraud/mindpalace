import SwiftUI

/// Floats above the tab bar after a step that can be taken back, so it is glass like the bar.
struct UndoToast: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.accessibilityVoiceOverEnabled) private var voiceOver
    /// The page has something of its own at the bottom.
    var aboveBar = false

    var body: some View {
        ZStack {
            if let toast = store.toast {
                HStack(spacing: 16) {
                    Text(toast.message)
                    if toast.undoes > 0 {
                        Button("Rückgängig") { store.undo(toast.undoes) }
                            .fontWeight(.semibold)
                    }
                }
                .font(.ui(.subheadline))
                .padding(.horizontal, 18)
                .padding(.vertical, 12)
                .glassEffect(.regular.interactive())
                .padding(.bottom, aboveBar ? 60 : 8)
                .transition(.move(edge: .bottom).combined(with: .opacity))
                .task(id: toast.id) {
                    guard !voiceOver, (try? await Task.sleep(for: .seconds(5))) != nil else { return }
                    store.dismissToast(toast.id)
                }
            }
        }
        .animation(.snappy, value: store.toast)
    }
}
