import SwiftUI
import UIKit

/// One text to write into. With `titled` its first line is the title and looks like one, the rest is the description:
/// a single field, so that Return, deleting across the line break and pasting work like in any text.
struct PaperEditor: UIViewRepresentable {
    @Binding var text: String
    @Binding var isFocused: Bool
    var titled = true

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeUIView(context: Context) -> PaperTextView {
        let view = PaperTextView()
        view.delegate = context.coordinator
        view.backgroundColor = .clear
        view.textContainerInset = .zero
        view.textContainer.lineFragmentPadding = 0
        // it grows with its text, the page around it scrolls
        view.isScrollEnabled = false
        view.tintColor = UIColor(Color.ink)
        view.adjustsFontForContentSizeCategory = false
        view.titled = titled
        view.accessibilityLabel = titled ? String(localized: "Titel, darunter die Beschreibung") : String(localized: "Notiz")
        view.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        view.text = text
        view.style()
        return view
    }

    func updateUIView(_ view: PaperTextView, context: Context) {
        context.coordinator.parent = self
        if view.text != text {
            view.text = text
        }
        view.style()
        view.wantsFocus = isFocused
        // not during the update: UIKit asks SwiftUI about the focus in return, and the app would hang in a circle
        if view.wantsFocus != view.isFirstResponder { Task { view.followFocus() } }
    }

    func sizeThatFits(_ proposal: ProposedViewSize, uiView: PaperTextView, context: Context) -> CGSize? {
        guard let width = proposal.width, width.isFinite, width > 0 else { return nil }
        return CGSize(width: width, height: uiView.sizeThatFits(CGSize(width: width, height: .greatestFiniteMagnitude)).height)
    }

    final class Coordinator: NSObject, UITextViewDelegate {
        var parent: PaperEditor

        init(_ parent: PaperEditor) {
            self.parent = parent
        }

        func textViewDidChange(_ view: UITextView) {
            parent.text = view.text
            (view as? PaperTextView)?.style()
            view.invalidateIntrinsicContentSize()
            // once the page has grown
            Task { (view as? PaperTextView)?.showCaret() }
        }

        func textViewDidChangeSelection(_ view: UITextView) {
            (view as? PaperTextView)?.styleTyping()
        }

        func textViewDidBeginEditing(_ view: UITextView) {
            if !parent.isFocused { parent.isFocused = true }
        }

        func textViewDidEndEditing(_ view: UITextView) {
            if parent.isFocused { parent.isFocused = false }
        }
    }
}

final class PaperTextView: UITextView {
    var wantsFocus = false
    var titled = true

    private static func attributes(title: Bool) -> [NSAttributedString.Key: Any] {
        let paragraph = NSMutableParagraphStyle()
        paragraph.lineSpacing = title ? 0 : 3
        paragraph.paragraphSpacing = title ? 6 : 0
        return [
            .font: title ? Typeface.uiFont(20, .title3, .semibold) : Typeface.uiFont(17, .body, .regular),
            .foregroundColor: UIColor(Color.ink), .paragraphStyle: paragraph,
        ]
    }

    private var titleLength: Int {
        guard titled else { return 0 }
        let all = text as NSString
        let end = all.rangeOfCharacter(from: .newlines)
        return end.location == NSNotFound ? all.length : end.location + end.length
    }

    /// Only looks change here, never the text, so a word still being composed is not disturbed.
    func style() {
        let title = titleLength
        textStorage.beginEditing()
        textStorage.setAttributes(Self.attributes(title: true), range: NSRange(location: 0, length: title))
        textStorage.setAttributes(Self.attributes(title: false), range: NSRange(location: title, length: textStorage.length - title))
        textStorage.endEditing()
        styleTyping()
    }

    /// What is typed next: an empty second line already has the height of the description.
    func styleTyping() {
        let hasBreak = titleLength > 0 && (text as NSString).rangeOfCharacter(from: .newlines).location != NSNotFound
        typingAttributes = Self.attributes(title: titled && (!hasBreak || selectedRange.location < titleLength))
    }

    func followFocus() {
        guard window != nil, wantsFocus != isFirstResponder else { return }
        if wantsFocus { becomeFirstResponder() } else { resignFirstResponder() }
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        Task { followFocus() }
    }

    func showCaret() {
        guard isFirstResponder, let caret = selectedTextRange.map({ caretRect(for: $0.end) }), !caret.isInfinite, !caret.isNull else { return }
        var parent = superview
        while let view = parent, !(view is UIScrollView) { parent = view.superview }
        guard let page = parent as? UIScrollView else { return }
        page.scrollRectToVisible(convert(caret, to: page).insetBy(dx: 0, dy: -10), animated: false)
    }
}
