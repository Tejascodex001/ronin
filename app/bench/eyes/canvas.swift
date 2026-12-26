// An app that is only a picture, with no names for anything: what Photoshop's canvas or a video timeline looks like to a program. Writes every click and drag to a file.
// swiftc canvas.swift -o canvas; run it inside a small .app, see live.py.
import AppKit
let res = Bundle.main.resourceURL!, a = ["", res.appending(path: "page.jpg").path] + ((try? String(contentsOf: res.appending(path: "page.txt"), encoding: .utf8)) ?? "").components(separatedBy: "\n"), log = URL(filePath: a[2])
/// The things in the picture: one that is clicked lights up, and goes dark again with the next click on it.
let boxes: [NSRect] = ((try? JSONSerialization.jsonObject(with: Data(contentsOf: res.appending(path: "page.json")))) as? [[String: Any]] ?? []).compactMap { d in
    guard d["window"] as? String == a[3], let b = d["box"] as? [Double] else { return nil }; return NSRect(x: b[0], y: b[1], width: b[2], height: b[3]) }
let asks: [String] = ((try? JSONSerialization.jsonObject(with: Data(contentsOf: res.appending(path: "page.json")))) as? [[String: Any]] ?? []).compactMap { $0["window"] as? String == a[3] ? $0["ask"] as? String : nil }
var lit = Set<Int>()
/// The boat goes away and its eye is struck through, as in a real app.
func hideBoat(_ b: NSRect) {
    NSColor(srgbRed: 0.83, green: 0.92, blue: 1, alpha: 1).setFill(); NSRect(x: 325, y: 305, width: 140, height: 106).fill(); NSColor(srgbRed: 0.17, green: 0.42, blue: 0.54, alpha: 1).setFill(); NSRect(x: 325, y: 411, width: 140, height: 50).fill()
    NSColor(white: 0.17, alpha: 0.75).setFill(); b.fill(); NSColor.white.setStroke(); let l = NSBezierPath(); l.lineWidth = 2; l.move(to: NSPoint(x: b.minX + 5, y: b.minY + 5)); l.line(to: NSPoint(x: b.maxX - 5, y: b.maxY - 5)); l.stroke()
}
func note(_ s: String) { let h = (try? FileHandle(forWritingTo: log)) ?? { FileManager.default.createFile(atPath: log.path, contents: nil); return try! FileHandle(forWritingTo: log) }(); h.seekToEndOfFile(); h.write(Data((s + "\n").utf8)); try? h.close() }
final class Pic: NSView {
    let i = NSImage(contentsOfFile: a[1])!; override var isFlipped: Bool { true }; override func acceptsFirstMouse(for e: NSEvent?) -> Bool { true }
    override func draw(_ r: NSRect) { i.draw(in: bounds, from: .zero, operation: .copy, fraction: 1, respectFlipped: true, hints: nil); for i in lit { if asks[i] == "the eye that hides the layer Boat" { hideBoat(boxes[i]); continue }; NSColor.systemBlue.withAlphaComponent(0.45).setFill(); NSBezierPath(roundedRect: boxes[i], xRadius: 5, yRadius: 5).fill() } }
    func at(_ e: NSEvent) -> String { let p = convert(e.locationInWindow, from: nil); return "\(Int(p.x)) \(Int(p.y))" }
    override func mouseDown(with e: NSEvent) { note("down \(at(e))"); let p = convert(e.locationInWindow, from: nil); if let i = boxes.firstIndex(where: { $0.contains(p) }) { if lit.remove(i) == nil { lit.insert(i) }; needsDisplay = true } }; override func mouseUp(with e: NSEvent) { note("up \(at(e))") }; override func rightMouseDown(with e: NSEvent) { note("right \(at(e))") }
    override func isAccessibilityElement() -> Bool { false }
}
let app = NSApplication.shared; app.setActivationPolicy(.regular)
let w = NSWindow(contentRect: NSRect(x: 120, y: 120, width: 1100, height: 720), styleMask: [.titled, .closable, .miniaturizable], backing: .buffered, defer: false)
w.title = "Canvas"; w.contentView = Pic(); w.isReleasedWhenClosed = false; w.orderBack(nil); app.run()
