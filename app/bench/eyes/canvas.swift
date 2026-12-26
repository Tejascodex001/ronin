// An app that is only a picture, with no names for anything: what Photoshop's canvas or a video timeline looks like to a program. Writes every click and drag to a file.
// swiftc canvas.swift -o canvas; run it inside a small .app, see live.py.
import AppKit
let res = Bundle.main.resourceURL!, a = ["", res.appending(path: "page.jpg").path] + ((try? String(contentsOf: res.appending(path: "page.txt"), encoding: .utf8)) ?? "").components(separatedBy: "\n"), log = URL(filePath: a[2])
/// The things in the picture: one that is clicked lights up, and goes dark again with the next click on it.
let boxes: [NSRect] = ((try? JSONSerialization.jsonObject(with: Data(contentsOf: res.appending(path: "page.json")))) as? [[String: Any]] ?? []).compactMap { d in
    guard d["window"] as? String == a[3], let b = d["box"] as? [Double] else { return nil }; return NSRect(x: b[0], y: b[1], width: b[2], height: b[3]) }
var lit = Set<Int>()
func note(_ s: String) { let h = (try? FileHandle(forWritingTo: log)) ?? { FileManager.default.createFile(atPath: log.path, contents: nil); return try! FileHandle(forWritingTo: log) }(); h.seekToEndOfFile(); h.write(Data((s + "\n").utf8)); try? h.close() }
final class Pic: NSView {
    let i = NSImage(contentsOfFile: a[1])!; override var isFlipped: Bool { true }; override func acceptsFirstMouse(for e: NSEvent?) -> Bool { true }
    override func draw(_ r: NSRect) { i.draw(in: bounds, from: .zero, operation: .copy, fraction: 1, respectFlipped: true, hints: nil); for i in lit { NSColor.systemBlue.withAlphaComponent(0.45).setFill(); NSBezierPath(roundedRect: boxes[i], xRadius: 5, yRadius: 5).fill() } }
    func at(_ e: NSEvent) -> String { let p = convert(e.locationInWindow, from: nil); return "\(Int(p.x)) \(Int(p.y))" }
    override func mouseDown(with e: NSEvent) { note("down \(at(e))"); let p = convert(e.locationInWindow, from: nil); if let i = boxes.firstIndex(where: { $0.contains(p) }) { if lit.remove(i) == nil { lit.insert(i) }; needsDisplay = true } }; override func mouseUp(with e: NSEvent) { note("up \(at(e))") }; override func rightMouseDown(with e: NSEvent) { note("right \(at(e))") }
    override func isAccessibilityElement() -> Bool { false }
}
let app = NSApplication.shared; app.setActivationPolicy(.regular)
let w = NSWindow(contentRect: NSRect(x: 120, y: 120, width: 1100, height: 720), styleMask: [.titled, .closable, .miniaturizable], backing: .buffered, defer: false)
w.title = "Canvas"; w.contentView = Pic(); w.isReleasedWhenClosed = false; w.orderBack(nil); app.run()
