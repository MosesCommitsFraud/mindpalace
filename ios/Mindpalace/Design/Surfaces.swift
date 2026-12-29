import SwiftUI

enum Keyboard {
    /// For pages with many fields; whichever has the keyboard gives it back.
    static func close() {
        UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
    }
}

extension View {
    /// At the root of the app and of every sheet: font and ink for all text that names none.
    func paper() -> some View {
        font(.ui(.body)).foregroundStyle(.ink).tint(.ink)
    }

    /// Lists in Mindpalace's look: plates on the backdrop.
    func palaceList() -> some View {
        listStyle(.insetGrouped)
            .scrollContentBackground(.hidden)
            .background { Backdrop() }
    }

    func plateRow() -> some View {
        listRowBackground(Color.plate)
            .listRowSeparatorTint(.line)
    }

    /// An entry in a list: only a hairline to the next one.
    func canvasRow() -> some View {
        listRowBackground(Color.clear)
            .listRowSeparatorTint(.line)
            .listRowInsets(EdgeInsets(top: 8, leading: 4, bottom: 8, trailing: 4))
            .alignmentGuide(.listRowSeparatorTrailing) { $0.width }
    }

    /// A row that sits on the canvas itself.
    func bareRow() -> some View {
        listRowBackground(Color.clear)
            .listRowSeparator(.hidden)
            .listRowInsets(EdgeInsets())
    }
}

extension Section where Parent: View, Content: View, Footer: View {
    /// For glass inside a list: rows cut off what reaches beyond them, so the row is as wide as the page and leaves room for
    /// the shadow. Its content pads itself with `glassPadding`.
    func glassSection() -> some View {
        listSectionMargins(.horizontal, 0)
            .listSectionSpacing(0)
    }
}

extension View {
    func glassPadding() -> some View {
        padding(EdgeInsets(top: 10, leading: 16, bottom: 26, trailing: 16))
    }
}

/// Above the keyboard on pages with many fields.
struct KeyboardClose: ToolbarContent {
    var body: some ToolbarContent {
        ToolbarItemGroup(placement: .keyboard) {
            Spacer()
            Button("Tastatur schließen", systemImage: "keyboard.chevron.compact.down") { Keyboard.close() }
        }
    }
}

/// Behind every page. Calm on purpose: glass belongs to what can be touched and shows what scrolls beneath it.
struct Backdrop: View {
    var body: some View {
        Color.canvas
            .ignoresSafeArea()
            .accessibilityHidden(true)
    }
}

extension View {
    /// Everything that can be touched is made of the same glass; what is chosen is filled with ink.
    func glass(_ shape: some Shape = .capsule, filled: Bool = false, tint: Color = .ink) -> some View {
        glassEffect(filled ? .regular.tint(tint).interactive() : .regular.interactive(), in: shape)
    }
}

/// An icon in a circle, big enough to hit. Glass where it stands on a page; on glass it is soft or bare, because
/// glass on glass turns grey.
struct RoundIcon: View {
    enum Style { case soft, plain, faint, glass, filled, record }

    let icon: String
    var style = Style.soft

    var body: some View {
        let face = Image(systemName: icon)
            .font(.system(.body, weight: style == .filled ? .semibold : .medium))
            .imageScale(style == .record ? .small : .medium)
            .foregroundStyle(foreground)
            .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        ZStack {
            switch style {
            case .glass: face.frame(width: 44, height: 44).glass(.circle)
            case .soft: face.frame(width: 44, height: 44).background(Color.fill, in: .circle)
            case .plain, .faint: face
            case .filled: face.frame(width: 36, height: 36).background(Color.ink, in: .circle)
            case .record: face.frame(width: 36, height: 36).background(Color.danger, in: .circle)
            }
        }
        .frame(width: 44, height: 44)
        .contentShape(.rect)
    }

    private var foreground: Color {
        switch style {
        case .soft, .plain, .glass: .ink
        case .faint: .inkMuted
        case .filled: .onInk
        case .record: .canvas
        }
    }
}

/// The send button of an empty field: faded as one piece, so that the arrow stays visible on its disc.
struct NothingToSend: ViewModifier {
    let isEmpty: Bool

    init(_ isEmpty: Bool) {
        self.isEmpty = isEmpty
    }

    func body(content: Content) -> some View {
        content
            .allowsHitTesting(!isEmpty)
            .accessibilityHidden(isEmpty)
            .compositingGroup()
            .opacity(isEmpty ? 0.3 : 1)
            .animation(.easeOut(duration: 0.15), value: isEmpty)
    }
}

/// The name over every group: a bubble of the same glass as everything around it, but calm, because it cannot be touched.
struct GroupHeader: View {
    let title: Text
    var color = Color.ink
    var count: Int?

    init(title: LocalizedStringResource, color: Color = .ink, count: Int? = nil) {
        (self.title, self.color, self.count) = (Text(title), color, count)
    }

    init(verbatim title: String) {
        self.title = Text(verbatim: title)
    }

    var body: some View {
        HStack(spacing: 7) {
            title
            if let count {
                Text(count, format: .number)
                    .monospacedDigit()
                    .fontWeight(.regular)
                    .foregroundStyle(color == .ink ? .inkMuted : color)
            }
        }
        .textCase(nil)
        .font(.ui(.subheadline, weight: .semibold))
        .foregroundStyle(color)
        .padding(.horizontal, 13)
        .padding(.vertical, 6)
        .glassEffect(.regular, in: .capsule)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }
}

struct GroupFooter: View {
    let text: LocalizedStringResource

    var body: some View {
        Text(text)
            .font(.ui(.footnote))
            .foregroundStyle(.inkMuted)
    }
}

/// The button for actions inside a page.
struct PlateButton: ButtonStyle {
    @Environment(\.isEnabled) private var isEnabled
    let filled: Bool

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.ui(.subheadline, weight: .medium))
            .foregroundStyle(filled ? .onInk : .ink)
            .padding(.horizontal, 16)
            .padding(.vertical, 10)
            .contentShape(.capsule)
            .glass(filled: filled)
            .opacity(isEnabled ? 1 : 0.4)
    }
}

/// Explains an empty place.
struct EmptyPlace<Actions: View>: View {
    let icon: String
    let title: LocalizedStringResource
    let text: LocalizedStringResource
    @ViewBuilder var actions: Actions

    var body: some View {
        VStack(spacing: 12) {
            Image(systemName: icon)
                .font(.system(size: 44, weight: .light))
                .foregroundStyle(.inkMuted)
                .padding(.bottom, 6)
                .accessibilityHidden(true)
            Text(title)
                .font(.ui(.title3, weight: .semibold))
            Text(text)
                .font(.ui(.subheadline))
                .foregroundStyle(.inkMuted)
            actions
                .padding(.top, 8)
        }
        .multilineTextAlignment(.center)
        .frame(maxWidth: 320)
        .padding(.vertical, 40)
        .frame(maxWidth: .infinity)
    }
}

extension EmptyPlace where Actions == EmptyView {
    init(icon: String, title: LocalizedStringResource, text: LocalizedStringResource) {
        self.init(icon: icon, title: title, text: text) { EmptyView() }
    }
}
