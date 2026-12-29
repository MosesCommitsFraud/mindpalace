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

    /// Lists in Mindpalace's look: matte plates on the canvas, no glass below the bars.
    func palaceList() -> some View {
        listStyle(.insetGrouped)
            .scrollContentBackground(.hidden)
            .background(Color.canvas)
    }

    func plateRow() -> some View {
        listRowBackground(Color.card)
            .listRowSeparatorTint(.line)
    }

    /// A row that sits on the canvas itself.
    func bareRow() -> some View {
        listRowBackground(Color.clear)
            .listRowSeparator(.hidden)
            .listRowInsets(EdgeInsets())
    }
}

struct GroupHeader: View {
    let title: LocalizedStringResource
    var count: Int?

    var body: some View {
        HStack(spacing: 6) {
            Text(title)
                .font(.ui(.footnote, weight: .medium))
            if let count {
                Text(count, format: .number)
                    .font(.mono(.caption))
                    .foregroundStyle(.inkFaint)
            }
        }
        .foregroundStyle(.inkMuted)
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

/// Explains an empty place, with the dot-matrix cards as its picture.
struct EmptyPlace<Actions: View>: View {
    let title: LocalizedStringResource
    let text: LocalizedStringResource
    @ViewBuilder var actions: Actions

    var body: some View {
        VStack(spacing: 12) {
            DotCards()
                .frame(width: 116, height: 92)
                .padding(.bottom, 8)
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
    init(title: LocalizedStringResource, text: LocalizedStringResource) {
        self.init(title: title, text: text) { EmptyView() }
    }
}
