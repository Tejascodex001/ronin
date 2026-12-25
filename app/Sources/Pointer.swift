import AppKit
import SwiftUI

/// Ronin's own pointer. It glides to the spot first and taps then, so you see where he goes before anything happens. Your own pointer stays yours.
/// It is only a picture: clicks go through it, and it shows only where the window he works in can be seen.
@MainActor final class Hand: ObservableObject {
    static let shared = Hand()
    /// How quickly it moves. 0 switches it off, 1 is normal, 2 takes twice as long.
    static var pace = 1.0
    /// Where it sets out from: Ronin's icon.
    static var home: (() -> CGPoint?)?
    @Published fileprivate var words = ""
    @Published fileprivate var taps = 0
    fileprivate var left = false, up = false
    private var w: NSPanel?, at: CGPoint?, gone: Task<Void, Never>?
    private static let size = CGSize(width: 560, height: 120)

    /// Quick for a short way, and never so slow that a job of many taps drags on.
    nonisolated static func time(_ far: CGFloat, _ pace: Double) -> Double { far < 2 ? 0 : min(0.55, 0.16 + Double(far) / 3200) * pace }
    /// Starts gently, ends gently.
    nonisolated static func ease(_ t: Double) -> Double { let x = min(1, max(0, t)); return x * x * (3 - 2 * x) }
    /// A slight bow, the way a hand moves, so the eye can follow it. It starts and ends exactly on the spot.
    nonisolated static func way(_ a: CGPoint, _ b: CGPoint, _ t: Double) -> CGPoint {
        let e = CGFloat(ease(t)), dx = b.x - a.x, dy = b.y - a.y, bow = CGFloat(sin(Double(e) * .pi)) * min(40, hypot(dx, dy) * 0.08), d = max(1, hypot(dx, dy))
        return CGPoint(x: a.x + dx * e - dy / d * bow, y: a.y + dy * e + dx / d * bow)
    }

    /// p counts from the top left of the main screen, as everywhere in Screen.
    func go(_ p: CGPoint, _ text: String) async {
        guard Hand.pace > 0 else { return }; gone?.cancel()
        let n = w ?? panel(); w = n; let from = at ?? Hand.home?() ?? p, screen = NSScreen.screens.first { flat($0.frame).contains(p) }.map { flat($0.frame) }
        // The words go to the side where there is room.
        words = text.count > 46 ? text.prefix(45) + "…" : text; left = screen.map { p.x > $0.maxX - 270 } ?? false; up = screen.map { p.y > $0.maxY - 70 } ?? false
        put(n, from); n.orderFrontRegardless()
        let long = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion ? 0 : Hand.time(hypot(p.x - from.x, p.y - from.y), Hand.pace), start = Date()
        while !Task.isCancelled { let t = Date().timeIntervalSince(start); if t >= long { break }; put(n, Hand.way(from, p, t / long)); try? await Task.sleep(for: .milliseconds(8)) }
        put(n, p); at = p; if !Task.isCancelled { try? await Task.sleep(for: .milliseconds(Int(90 * Hand.pace))) }; rest()
    }
    /// The ripple, at the moment he really taps.
    func tap() { guard at != nil, w?.isVisible == true else { return }; taps += 1; rest() }
    /// Goes along with something he drags.
    func follow(_ p: CGPoint) { guard at != nil, let w, w.isVisible else { return }; put(w, p); at = p; rest() }
    /// It stays a little for the next step, then goes back to him.
    private func rest() { gone?.cancel(); gone = Task { try? await Task.sleep(for: .seconds(3)); if !Task.isCancelled { hide() } } }
    func hide() { gone?.cancel(); at = nil; w?.orderOut(nil) }

    #if RONIN_TEST
    /// Pictures of it on light and dark, and whether it goes where it should and how long it takes. Shows nothing on the screen.
    func test(_ file: String) async {
        let cases: [(String, Bool, Bool)] = [("Click Send", false, false), ("Choose Maharashtra", true, false), ("Type", false, true)]
        let v = VStack(spacing: 0) { ForEach([Color(white: 0.96), Color(white: 0.14)], id: \.self) { c in ForEach(0..<cases.count, id: \.self) { i in HandPicture(h: { let h = Hand(); (h.words, h.left, h.up) = cases[i]; return h }()).background(c) } } }
        let r = ImageRenderer(content: v); r.scale = 2; if let i = r.cgImage, let d = NSBitmapImageRep(cgImage: i).representation(using: .png, properties: [:]) { try? d.write(to: URL(filePath: file)) }
        for (a, b) in [(CGPoint(x: 1700, y: 1000), CGPoint(x: 100, y: 80)), (CGPoint(x: 300, y: 300), CGPoint(x: 340, y: 300)), (CGPoint(x: 5, y: 5), CGPoint(x: 5, y: 5))] {
            let l = (0...20).map { Hand.way(a, b, Double($0) / 20) }, far = hypot(b.x - a.x, b.y - a.y), off = l.map { p in far < 1 ? 0 : abs((b.x - a.x) * (a.y - p.y) - (a.x - p.x) * (b.y - a.y)) / far }.max() ?? 0
            print("way \(Int(far)): \(l[0] == a && hypot(l[20].x - b.x, l[20].y - b.y) < 0.01 ? "ends right" : "WRONG END"), \(String(format: "%.2f", Hand.time(far, 1))) s, bows \(Int(off))")
        }
    }
    #endif
    private func flat(_ r: CGRect) -> CGRect { CGRect(x: r.minX, y: (NSScreen.screens.first?.frame.height ?? 0) - r.maxY, width: r.width, height: r.height) }
    private func put(_ n: NSPanel, _ p: CGPoint) { n.setFrameOrigin(NSPoint(x: p.x - Hand.size.width / 2, y: (NSScreen.screens.first?.frame.height ?? 0) - p.y - Hand.size.height / 2)) }
    private func panel() -> NSPanel {
        let n = NSPanel(contentRect: NSRect(origin: .zero, size: Hand.size), styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        n.isOpaque = false; n.backgroundColor = .clear; n.hasShadow = false; n.level = NSWindow.Level(rawValue: NSWindow.Level.popUpMenu.rawValue + 1) /* above an opened list, or the list would cover it */; n.ignoresMouseEvents = true; n.hidesOnDeactivate = false; n.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
        n.contentView = NSHostingView(rootView: HandPicture(h: self)); return n
    }
}

/// The arrow, with its tip in the very middle of the picture.
struct HandPicture: View {
    @ObservedObject var h: Hand
    static let blue = Color(red: 0.29, green: 0.6, blue: 1)
    var body: some View {
        ZStack {
            Ripple(n: h.taps)
            Arrow().fill(HandPicture.blue).overlay(Arrow().stroke(.white, style: StrokeStyle(lineWidth: 1.8, lineJoin: .round))).frame(width: 17, height: 24).shadow(color: .black.opacity(0.35), radius: 2, y: 1).offset(x: 8.5, y: 12)
            if !h.words.isEmpty {
                Text(h.words).font(.system(size: 11.5, weight: .semibold)).foregroundStyle(.white).lineLimit(1).fixedSize().padding(.horizontal, 8).padding(.vertical, 3.5).background(HandPicture.blue, in: Capsule()).overlay(Capsule().strokeBorder(.white.opacity(0.55), lineWidth: 1))
                    .frame(width: 258, alignment: h.left ? .trailing : .leading).offset(x: h.left ? -136 : 148, y: h.up ? -26 : 32)
            }
        }.frame(width: 560, height: 120).accessibilityHidden(true)
    }
}
private struct Arrow: Shape {
    func path(in r: CGRect) -> Path {
        let p: [(CGFloat, CGFloat)] = [(0, 0), (0, 0.84), (0.27, 0.64), (0.47, 1), (0.68, 0.9), (0.49, 0.56), (0.94, 0.56)]
        return Path { a in a.addLines(p.map { CGPoint(x: r.minX + $0.0 * r.width, y: r.minY + $0.1 * r.height) }); a.closeSubpath() }
    }
}
private struct Ripple: View {
    let n: Int; @State private var wide = 1.0
    var body: some View { Circle().stroke(HandPicture.blue, lineWidth: 3).frame(width: 46, height: 46).scaleEffect(0.25 + 0.75 * wide).opacity(1 - wide).onChange(of: n) { wide = 0; withAnimation(.easeOut(duration: 0.45)) { wide = 1 } } }
}
