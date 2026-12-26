import AppKit
import QuartzCore

/// Ronin's own pointer. It glides to the spot, frames what it is about to touch, and presses then, so you see where he goes before anything happens. Your own pointer stays yours.
/// It is only a picture: clicks go through it, and it shows only where the window he works in can be seen.
/// macOS itself moves it (Core Animation), not a loop in the app, so it stays smooth on every screen while he is busy with other things.
@MainActor final class Hand {
    static let shared = Hand()
    /// How quickly it moves. 0 switches it off, 1 is normal, 2 takes twice as long.
    static var pace = 1.0
    /// Whether he is still at work. As long as he is, the pointer waits where it last was, as a hand on a mouse does.
    static var busy: () -> Bool = { false }
    private var w: NSPanel?, art = HandArt(), at: CGPoint?, last: CGPoint?, gone: Task<Void, Never>?, on = CGRect.zero

    /// Fitts's law: a near or a big thing is reached sooner than a far or a small one. Never so slow that a job of many taps drags on.
    nonisolated static func time(_ far: CGFloat, _ pace: Double, wide: CGFloat = 24) -> Double { far < 2 ? 0 : min(0.46, max(0.12, 0.05 + 0.062 * log2(1 + Double(far / max(12, min(wide, 120)))))) * pace }
    /// The speed of a real hand (minimum jerk): starts gently, is quickest just before the middle of the way, lands softly.
    nonisolated static func ease(_ t: Double) -> Double { let x = pow(min(1, max(0, t)), 0.86); return x * x * x * (10 - 15 * x + 6 * x * x) }
    /// A slight bow, the way a hand moves, so the eye can follow it. It starts and ends exactly on the spot.
    nonisolated static func way(_ a: CGPoint, _ b: CGPoint, _ t: Double) -> CGPoint {
        if t >= 1 { return b }
        let e = CGFloat(ease(t)), dx = b.x - a.x, dy = b.y - a.y, d = max(1, hypot(dx, dy)), bow = CGFloat(sin(Double(e) * .pi)) * min(46, d * 0.09) * (dx < 0 ? -1 : 1)
        return CGPoint(x: a.x + dx * e + dy / d * bow, y: a.y + dy * e - dx / d * bow)
    }

    /// p counts from the top left of the main screen, as everywhere in Screen. `box` is the thing itself, when he knows how big it is.
    func go(_ p: CGPoint, _ text: String, box: CGRect? = nil) async {
        guard Hand.pace > 0 else { return }; gone?.cancel()
        let n = w ?? panel(); w = n; let s = NSScreen.screens.map { flat($0.frame) }.first { $0.contains(p) } ?? flat(NSScreen.screens.first?.frame ?? .zero)
        // It goes on from its last spot. It never flies in from his icon: the first time it just appears a little beside the thing.
        let from = now ?? last.flatMap { s.contains($0) ? $0 : nil } ?? CGPoint(x: max(s.minX + 4, p.x - 90), y: min(s.maxY - 4, p.y + 60)), fresh = at == nil
        if s != on { on = s; n.setFrame(NSRect(x: s.minX, y: tall - s.maxY, width: s.width, height: s.height), display: false); art.size(s.size) }
        let calm = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion, a = here(from), b = here(p), fits = box.flatMap { $0.width > 3 && $0.height > 3 && $0.width < 700 && $0.height < 260 && $0.contains(p) ? $0.offsetBy(dx: -s.minX, dy: -s.minY) : nil }
        let long = calm ? 0 : Hand.time(hypot(b.x - a.x, b.y - a.y), Hand.pace, wide: fits.map { min($0.width, $0.height) } ?? 24)
        n.orderFrontRegardless(); at = p; last = p
        art.move(a, b, long, text.count > 46 ? text.prefix(45) + "…" : text, fits, fresh: fresh)
        try? await Task.sleep(for: .milliseconds(Int(long * 1000) + Int(45 * Hand.pace))); rest()
    }
    /// The press, at the moment he really taps.
    func tap() { guard at != nil, w?.isVisible == true else { return }; art.press(); rest() }
    /// Goes along with something he drags.
    func follow(_ p: CGPoint) { guard at != nil, let w, w.isVisible else { return }; art.put(here(p)); at = p; last = p; rest() }
    /// It stays until the job is done, then fades. Its words go sooner: they tell of a step that is over, and cover what stands there. After two minutes without a move it goes in any case.
    private func rest() { gone?.cancel(); gone = Task { var s = 0.0; repeat { try? await Task.sleep(for: .seconds(1.2)); s += 1.2; if s > 2, !Task.isCancelled { art.hush() } } while !Task.isCancelled && Hand.busy() && s < 120; guard !Task.isCancelled else { return }; art.fade(); try? await Task.sleep(for: .milliseconds(280)); if !Task.isCancelled { hide() } } }
    func hide() { gone?.cancel(); at = nil; w?.orderOut(nil) }

    /// Where it is this very moment, also in the middle of a move, so a new goal bends its way and never makes it jump.
    private var now: CGPoint? { at.map { p in let q = art.now ?? here(p); return CGPoint(x: q.x + on.minX, y: q.y + on.minY) } }
    private var tall: CGFloat { NSScreen.screens.first?.frame.height ?? 0 }
    private func here(_ p: CGPoint) -> CGPoint { CGPoint(x: p.x - on.minX, y: p.y - on.minY) }
    private func flat(_ r: CGRect) -> CGRect { CGRect(x: r.minX, y: tall - r.maxY, width: r.width, height: r.height) }
    private func panel() -> NSPanel {
        let n = NSPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        n.isOpaque = false; n.backgroundColor = .clear; n.hasShadow = false; n.level = NSWindow.Level(rawValue: NSWindow.Level.popUpMenu.rawValue + 1) /* above an opened list, or the list would cover it */; n.ignoresMouseEvents = true; n.hidesOnDeactivate = false; n.animationBehavior = .none; n.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
        let v = NSView(), base = CALayer(); v.layer = base; v.wantsLayer = true; base.addSublayer(art.root) /* not as the view's own layer: AppKit turns that one the other way up, and the pointer stood mirrored */; v.setAccessibilityElement(false); n.contentView = v; return n
    }

    #if RONIN_TEST
    /// A picture of it on light and dark, on its way and pressing, and whether it goes where it should and how long it takes. Shows nothing on the screen.
    func test(_ file: String) async {
        let one = CGSize(width: 340, height: 130), all: [(String, CGPoint, CGRect?, Double)] = [("Click Send", CGPoint(x: 90, y: 50), CGRect(x: 60, y: 36, width: 62, height: 28), 1), ("Choose Maharashtra", CGPoint(x: 300, y: 50), CGRect(x: 270, y: 36, width: 60, height: 28), 1), ("Click the brush tool", CGPoint(x: 220, y: 100), nil, 0.55)]
        let c = CGContext(data: nil, width: Int(one.width) * all.count * 2, height: Int(one.height) * 4, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        c.translateBy(x: 0, y: CGFloat(c.height)); c.scaleBy(x: 2, y: -2)
        for (row, g) in [0.96, 0.14].enumerated() { for (i, x) in all.enumerated() {
            c.saveGState(); c.translateBy(x: CGFloat(i) * one.width, y: CGFloat(row) * one.height); c.setFillColor(gray: g, alpha: 1); c.fill(CGRect(origin: .zero, size: one)); c.clip(to: CGRect(origin: .zero, size: one))
            let h = HandArt(); h.size(one); h.still(CGPoint(x: 20, y: 20), x.1, x.0, x.2, x.3); h.root.render(in: c); c.restoreGState()
        } }
        if let i = c.makeImage(), let d = NSBitmapImageRep(cgImage: i).representation(using: .png, properties: [:]) { try? d.write(to: URL(filePath: file)) }
        for (a, b) in [(CGPoint(x: 1700, y: 1000), CGPoint(x: 100, y: 80)), (CGPoint(x: 300, y: 300), CGPoint(x: 340, y: 300)), (CGPoint(x: 5, y: 5), CGPoint(x: 5, y: 5))] {
            let l = (0...20).map { Hand.way(a, b, Double($0) / 20) }, far = hypot(b.x - a.x, b.y - a.y), off = l.map { p in far < 1 ? 0 : abs((b.x - a.x) * (a.y - p.y) - (a.x - p.x) * (b.y - a.y)) / far }.max() ?? 0
            print("way \(Int(far)): \(l[0] == a && hypot(l[20].x - b.x, l[20].y - b.y) < 0.01 ? "ends right" : "WRONG END"), \(String(format: "%.2f", Hand.time(far, 1))) s, bows \(Int(off))")
        }
    }
    #endif
}

/// The arrow, its trail, the frame around the thing, and the words. Counts from the top left.
@MainActor private final class HandArt {
    let root = CALayer(); private let arrow = CALayer(), shape = CAShapeLayer(), glow = CAShapeLayer(), trail = CAShapeLayer(), frame = CAShapeLayer(), ring = CAShapeLayer(), pill = CALayer(), words = CATextLayer()
    private static let blue = CGColor(srgbRed: 0.2, green: 0.52, blue: 1, alpha: 1)
    private static let font = NSFont.systemFont(ofSize: 11.5, weight: .semibold)
    private static let still: [String: CAAction] = Dictionary(uniqueKeysWithValues: ["position", "bounds", "opacity", "path", "transform", "contents", "hidden", "strokeEnd", "strokeStart", "string", "frame", "sublayers", "backgroundColor"].map { ($0, NSNull()) })

    init() {
        root.isGeometryFlipped = true; let sharp = NSScreen.screens.map(\.backingScaleFactor).max() ?? 2
        for l in [root, trail, frame, ring, arrow, glow, shape, pill, words] { l.actions = HandArt.still; l.contentsScale = sharp }
        trail.fillColor = nil; trail.strokeColor = HandArt.blue.copy(alpha: 0.5); trail.lineWidth = 3.5; trail.lineCap = .round; trail.opacity = 0
        frame.fillColor = HandArt.blue.copy(alpha: 0.1); frame.strokeColor = HandArt.blue; frame.lineWidth = 2; frame.opacity = 0
        ring.path = CGPath(ellipseIn: CGRect(x: -22, y: -22, width: 44, height: 44), transform: nil); ring.fillColor = HandArt.blue.copy(alpha: 0.18); ring.strokeColor = HandArt.blue; ring.lineWidth = 2.5; ring.opacity = 0
        // A rounded arrow whose tip is exactly at 0,0: it turns and presses around that spot, so it never points beside it.
        let p = CGMutablePath(), s: [CGPoint] = [(0, 0), (1.2, 20.5), (6.6, 15.4), (15.8, 13.6)].map { CGPoint(x: $0.0, y: $0.1) }
        p.move(to: CGPoint(x: 0.6, y: 1.6)); p.addArc(tangent1End: s[1], tangent2End: s[2], radius: 2.4); p.addArc(tangent1End: s[2], tangent2End: s[3], radius: 2); p.addArc(tangent1End: s[3], tangent2End: s[0], radius: 2.4); p.addArc(tangent1End: s[0], tangent2End: s[1], radius: 0.8); p.closeSubpath()
        shape.path = p; shape.fillColor = HandArt.blue; shape.strokeColor = .white; shape.lineWidth = 1.7; shape.lineJoin = .round
        shape.shadowColor = .black; shape.shadowOpacity = 0.38; shape.shadowRadius = 3; shape.shadowOffset = CGSize(width: 0, height: 2)
        glow.path = CGPath(ellipseIn: CGRect(x: -9, y: -7, width: 34, height: 34), transform: nil); glow.fillColor = HandArt.blue.copy(alpha: 0.16)
        arrow.anchorPoint = .zero; arrow.addSublayer(glow); arrow.addSublayer(shape)
        pill.backgroundColor = HandArt.blue; pill.cornerRadius = 10.5; pill.borderWidth = 1; pill.borderColor = CGColor(gray: 1, alpha: 0.5); pill.shadowColor = .black; pill.shadowOpacity = 0.22; pill.shadowRadius = 4; pill.shadowOffset = CGSize(width: 0, height: 2)
        words.font = HandArt.font; words.fontSize = 11.5; words.foregroundColor = .white; words.alignmentMode = .center; words.truncationMode = .end; pill.addSublayer(words)
        for l in [trail, frame, ring, pill, arrow] as [CALayer] { root.addSublayer(l) }
    }
    func size(_ s: CGSize) { root.frame = CGRect(origin: .zero, size: s) }
    var now: CGPoint? { arrow.presentation()?.position }

    private func run(_ l: CALayer, _ key: String, _ v: [Any], _ long: Double, times: [NSNumber]? = nil, soft: Bool = false) {
        guard long > 0 else { return }; let a = CAKeyframeAnimation(keyPath: key); a.values = v; a.keyTimes = times; a.duration = long; a.calculationMode = .linear; if soft { a.timingFunctions = Array(repeating: CAMediaTimingFunction(name: .easeOut), count: v.count - 1) }
        a.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: 120, preferred: 120); l.add(a, forKey: key)
    }
    /// The words sit beside the arrow, on the side where there is room.
    private func say(_ t: String, _ b: CGPoint) -> CGPoint {
        words.string = t; pill.isHidden = t.isEmpty; let w = ceil((t as NSString).size(withAttributes: [.font: HandArt.font]).width) + 20, area = root.bounds, left = b.x + 22 + w > area.width - 6, up = b.y + 48 > area.height - 6
        pill.bounds = CGRect(x: 0, y: 0, width: w, height: 21); words.frame = CGRect(x: 4, y: 3, width: w - 8, height: 15)
        return CGPoint(x: left ? -w / 2 - 8 : w / 2 + 14, y: up ? -20 : 34)
    }
    func hush() { guard pill.opacity > 0 else { return }; CATransaction.begin(); CATransaction.setDisableActions(true); pill.opacity = 0; frame.opacity = 0; run(pill, "opacity", [1, 0], 0.3); CATransaction.commit() }
    private func outline(_ box: CGRect?) { frame.path = box.map { let r = $0.insetBy(dx: -4, dy: -4); return CGPath(roundedRect: r, cornerWidth: min(9, r.height / 2), cornerHeight: min(9, r.height / 2), transform: nil) } }

    func move(_ a: CGPoint, _ b: CGPoint, _ long: Double, _ text: String, _ box: CGRect?, fresh: Bool) {
        CATransaction.begin(); CATransaction.setDisableActions(true); defer { CATransaction.commit() }
        for l in [arrow, pill, trail, frame] as [CALayer] { l.removeAllAnimations() }
        let off = say(text, b), n = max(2, Int(long * 120)), l = (0...n).map { Hand.way(a, b, Double($0) / Double(n)) }, d = hypot(b.x - a.x, b.y - a.y)
        arrow.position = b; pill.position = CGPoint(x: b.x + off.x, y: b.y + off.y); arrow.opacity = 1; pill.opacity = 1; root.opacity = 1
        run(arrow, "position", l.map { NSValue(point: $0) }, long)
        // The words come after it by a breath, as if they hung on it.
        run(pill, "position", (0...n).map { i in let q = l[max(0, i - 4)], e = l[i], k = CGFloat(i) / CGFloat(n); return NSValue(point: CGPoint(x: q.x + (e.x - q.x) * k + off.x, y: q.y + (e.y - q.y) * k + off.y)) }, long)
        // It leans into the way it goes, and stands straight again when it is there.
        let lean = max(-0.3, min(0.3, (b.x - a.x) / 1500 + (b.x >= a.x ? 0.05 : -0.05))) * min(1, d / 120); run(arrow, "transform.rotation.z", [0, lean, lean * 0.6, -lean * 0.12, 0], long, times: [0, 0.3, 0.7, 0.93, 1])
        if fresh { run(arrow, "opacity", [0, 1], 0.12); run(pill, "opacity", [0, 0, 1], max(long, 0.16)) }
        trail.path = line(l); trail.strokeStart = 1; trail.strokeEnd = 1
        if d > 60 { run(trail, "strokeEnd", l.map { q in NSNumber(value: Double(hypot(q.x - a.x, q.y - a.y) / d)) }, long); run(trail, "strokeStart", (0...n).map { i in let q = l[max(0, i - n * 2 / 5)]; return NSNumber(value: Double(hypot(q.x - a.x, q.y - a.y) / d)) }, long); run(trail, "opacity", [0, 0.9, 0.7, 0], long + 0.12) }
        outline(box); frame.opacity = box == nil ? 0 : 1; if box != nil { run(frame, "opacity", [0, 0, 1], long, times: [0, 0.45, 0.95]) }
    }
    private func line(_ l: [CGPoint]) -> CGPath { let p = CGMutablePath(); p.addLines(between: l); return p }
    func put(_ p: CGPoint) {
        CATransaction.begin(); CATransaction.setDisableActions(true); defer { CATransaction.commit() }
        let o = CGPoint(x: pill.position.x - arrow.position.x, y: pill.position.y - arrow.position.y); arrow.removeAnimation(forKey: "position"); pill.removeAnimation(forKey: "position"); arrow.position = p; pill.position = CGPoint(x: p.x + o.x, y: p.y + o.y); frame.opacity = 0
    }
    func press() {
        CATransaction.begin(); CATransaction.setDisableActions(true); defer { CATransaction.commit() }
        run(arrow, "transform.scale", [1, 0.78, 1.08, 1], 0.3, times: [0, 0.28, 0.65, 1], soft: true)
        ring.position = arrow.position; run(ring, "transform.scale", [0.2, 1.05], 0.42, soft: true); run(ring, "opacity", [0.95, 0], 0.42, soft: true)
        if frame.opacity > 0 { frame.opacity = 0; run(frame, "opacity", [1, 1, 0], 0.4) }
    }
    func fade() { root.opacity = 0; run(root, "opacity", [1, 0], 0.25) }
    #if RONIN_TEST
    /// One moment of it, for a picture.
    func still(_ a: CGPoint, _ b: CGPoint, _ text: String, _ box: CGRect?, _ t: Double) {
        let q = Hand.way(a, b, t), off = say(text, q), part = (0...20).map { Hand.way(a, b, t * (0.55 + 0.45 * Double($0) / 20)) }
        arrow.position = q; pill.position = CGPoint(x: q.x + off.x, y: q.y + off.y); outline(box); frame.opacity = box == nil ? 0 : 1
        if t < 1 { arrow.transform = CATransform3DMakeRotation(0.16, 0, 0, 1); trail.path = line(part); trail.opacity = 0.8 } else { ring.position = q; ring.transform = CATransform3DMakeScale(0.7, 0.7, 1); ring.opacity = 0.5 }
    }
    #endif
}
