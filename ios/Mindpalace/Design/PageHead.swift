import SwiftUI

extension View {
    /// The head of a main page: title and glass buttons float over what scrolls beneath them. The search is a glass circle
    /// that stretches into a field; `below` stands under it and makes room while searching.
    ///
    /// An inset and no `safeAreaBar`: at the top edge that swallows the touches of what lies in it.
    func pageHead(
        search: Binding<String>, isSearching: Binding<Bool>, prompt: LocalizedStringResource,
        @ViewBuilder title: () -> some View, @ViewBuilder actions: () -> some View, @ViewBuilder below: () -> some View = { EmptyView() }
    ) -> some View {
        toolbarVisibility(.hidden, for: .navigationBar)
            .safeAreaInset(edge: .top, spacing: 0) {
                PageHead(query: search, isSearching: isSearching, prompt: prompt, title: title(), actions: actions(), below: below())
            }
    }
}

struct PageTitle: View {
    let title: LocalizedStringKey

    init(_ title: LocalizedStringKey) {
        self.title = title
    }

    var body: some View {
        Text(title)
            .font(.ui(.title, weight: .bold))
            .accessibilityAddTraits(.isHeader)
    }
}

private struct PageHead<Title: View, Actions: View, Below: View>: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Binding var query: String
    @Binding var isSearching: Bool
    let prompt: LocalizedStringResource
    let title: Title
    let actions: Actions
    let below: Below
    @Namespace private var glass
    @FocusState private var focused: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            ZStack(alignment: .leading) {
                if !isSearching { title.transition(.opacity) }
                GlassEffectContainer(spacing: 8) {
                    HStack(spacing: 10) {
                        Spacer(minLength: 0)
                        if !isSearching { actions.transition(.opacity) }
                        field
                        if isSearching { close }
                    }
                }
            }
            .padding(.horizontal, 16)
            if !isSearching { below.transition(.opacity) }
        }
        .padding(.top, 4)
        .padding(.bottom, 8)
        // touches between the buttons do not reach the rows underneath
        .background { Color.clear.contentShape(.rect) }
        .background { HeadFade() }
        .onChange(of: isSearching) { _, now in focused = now }
    }

    /// One view in both states, otherwise the glass would not stretch.
    private var field: some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass")
                .font(.system(.body, weight: .medium))
                .dynamicTypeSize(...DynamicTypeSize.accessibility1)
                .accessibilityHidden(true)
            if isSearching {
                TextField(text: $query) { Text(prompt) }
                    .focused($focused)
                    .submitLabel(.search)
                    .autocorrectionDisabled()
                    .onAppear { focused = true }
                    .transition(.opacity)
            }
        }
        .padding(.horizontal, isSearching ? 14 : 0)
        .frame(maxWidth: isSearching ? .infinity : 44, minHeight: 44)
        .contentShape(.capsule)
        .glass()
        .glassEffectID("search", in: glass)
        .onTapGesture { if isSearching { focused = true } else { set(true) } }
        .accessibilityElement(children: isSearching ? .contain : .ignore)
        .accessibilityLabel(isSearching ? Text(verbatim: "") : Text(prompt))
        .accessibilityAddTraits(isSearching ? [] : .isButton)
        .accessibilityAction { if !isSearching { set(true) } }
    }

    private var close: some View {
        Button { set(false) } label: { RoundIcon(icon: "xmark", style: .glass) }
            .buttonStyle(.plain)
            .glassEffectID("close", in: glass)
            .accessibilityLabel("Suche schließen")
    }

    private func set(_ now: Bool) {
        withAnimation(reduceMotion ? .easeInOut(duration: 0.2) : .bouncy(duration: 0.4, extraBounce: 0.05)) {
            isSearching = now
            if !now { query = "" }
        }
    }
}

/// Rows soften on their way under the head and do not end at a line.
private struct HeadFade: View {
    var body: some View {
        let fade = LinearGradient(stops: [.init(color: .black, location: 0.55), .init(color: .clear, location: 1)], startPoint: .top, endPoint: .bottom)
        ZStack {
            Rectangle().fill(.ultraThinMaterial)
            Color.canvas.opacity(0.72)
        }
        .mask(fade)
        .padding(.bottom, -14)
        .ignoresSafeArea(edges: .top)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}
