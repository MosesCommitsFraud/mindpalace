import SwiftUI

/// Places chips next to each other and wraps them into the next line.
struct FlowLayout: Layout {
    var spacing: CGFloat = 8

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        var size = arrange(subviews, width: proposal.width ?? .infinity).size
        // always the full width, or the chips move sideways when the widest line changes
        if let width = proposal.width, width.isFinite { size.width = max(size.width, width) }
        return size
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for (view, spot) in zip(subviews, arrange(subviews, width: bounds.width).spots) {
            view.place(at: CGPoint(x: bounds.minX + spot.minX, y: bounds.minY + spot.minY), proposal: ProposedViewSize(spot.size))
        }
    }

    private func arrange(_ subviews: Subviews, width: CGFloat) -> (spots: [CGRect], size: CGSize) {
        var spots: [CGRect] = []
        var x: CGFloat = 0, y: CGFloat = 0, line: CGFloat = 0, widest: CGFloat = 0
        for view in subviews {
            let ideal = view.sizeThatFits(.unspecified)
            let size = CGSize(width: min(ideal.width, width), height: ideal.height)
            if x > 0, x + size.width > width {
                (x, y, line) = (0, y + line + spacing, 0)
            }
            spots.append(CGRect(origin: CGPoint(x: x, y: y), size: size))
            x += size.width + spacing
            line = max(line, size.height)
            widest = max(widest, x - spacing)
        }
        return (spots, CGSize(width: widest, height: y + line))
    }
}
