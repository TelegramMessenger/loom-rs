import Foundation
import LoomCore

public final class FixedMeasurer: TextMeasurer {
    public init() {}

    static func fontSize(_ e: Element) -> CGFloat { e.effectiveFont.size ?? 16 }

    static func lines(_ text: String, _ most: Int) -> [Int] {
        var out: [Int] = []
        for paragraph in text.split(separator: "\n", omittingEmptySubsequences: false) {
            var line = -1
            for word in paragraph.split(separator: " ", omittingEmptySubsequences: false) {
                var w = word.unicodeScalars.count
                if line >= 0, line + 1 + w <= most {
                    line += 1 + w
                    continue
                }
                if line >= 0 { out.append(line) }
                while w > most {
                    out.append(most)
                    w -= most
                }
                line = w
            }
            out.append(max(line, 0))
        }
        return out
    }

    public func measureText(_ e: Element, maxWidth: CGFloat) -> CGSize {
        let size = FixedMeasurer.fontSize(e)
        let advance = size / 2
        let fit = maxWidth / max(advance, 0.001)
        let most = fit.isFinite && fit < 1e9 ? max(1, Int(fit.rounded(.down))) : Int.max
        var lines = FixedMeasurer.lines(e.style.text, most)
        if e.style.lineLimit > 0, lines.count > e.style.lineLimit { lines.removeLast(lines.count - e.style.lineLimit) }
        return CGSize(width: CGFloat(lines.max() ?? 0) * advance, height: CGFloat(lines.count) * size * 1.2)
    }

    public func imageSize(_ e: Element) -> CGSize {
        let side = FixedMeasurer.fontSize(e) + 4
        return CGSize(width: side, height: side)
    }

    public func firstBaseline(_ e: Element) -> CGFloat? {
        e.kind == .text ? FixedMeasurer.fontSize(e) : nil
    }
}

public func realizeRows(_ runtime: LoomRuntime) -> Bool {
    var changed = false
    for fe in runtime.lazyForEaches {
        guard let list = fe.layoutParent, fe.rowCount > 0, fe.rowOffsets.count == fe.rowCount else { continue }
        var offset = list.style.padding.top
        var node = list
        var scroller: Element?
        while true {
            offset += node.frame.minY
            guard let parent = node.layoutParent else { break }
            if parent.kind == .scroll { scroller = parent; break }
            node = parent
        }
        guard let scroller else { continue }
        let viewport = scroller.frame.height
        let top = scroller.scrollOffset.y - offset
        if fe.lazyRows?.contains(where: { $0 != nil }) != true {
            if fe.lazyRows?[0] == nil, runtime.realize(fe, row: 0) != nil { changed = true }
            continue
        }
        let offsets = fe.rowOffsets
        for i in offsets.indices where offsets[i] <= top + 2 * viewport && (i + 1 == offsets.count || offsets[i + 1] >= top - viewport) {
            if fe.lazyRows?[i] == nil, runtime.realize(fe, row: i) != nil { changed = true }
        }
    }
    return changed
}

public final class Layout {
    public var size: CGSize?
    public let lazy: Bool
    let engine = LayoutEngine(measurer: FixedMeasurer())

    public init(size: CGSize?, lazy: Bool) {
        self.size = size
        self.lazy = lazy
    }

    public func run(_ runtime: LoomRuntime) {
        _ = runtime.flush()
        guard let size else { return }
        engine.layout(runtime.root, in: size)
        for _ in 0..<16 where lazy {
            guard realizeRows(runtime) else { break }
            _ = runtime.flush()
            engine.layout(runtime.root, in: size)
        }
    }
}
