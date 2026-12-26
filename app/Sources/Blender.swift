import AppKit

/// Building in Blender. Clicking through its menus is slow and nobody can tell from outside what came of it. So he builds in the open scene through Blender's own Python,
/// one step after the other while you watch, and after each step Blender itself says what is different now. That, and not his own word, is what counts as done.
/// What he sends can build and look, nothing else: see blender/bridge.py. Files go through here, with the same rules and questions as everywhere.
enum Blender {
    static let id = "org.blenderfoundation.blender"
    static var line: String {
        #if RONIN_TEST
        if let p = ProcessInfo.processInfo.environment["RONIN_BLENDER"] { return p }
        #endif
        return Config.dir.appending(path: "blender.sock").path
    }
    /// Blender listens to him only when he started it.
    static var start: [String] { Bundle.main.path(forResource: "blender", ofType: "py").map { ["--python", $0, "--", "--ronin", line] } ?? [] }
    static var open: Bool { NSRunningApplication.runningApplications(withBundleIdentifier: id).contains { !$0.isTerminated } }
    @MainActor static let tool = Tool("blender", """
        Build, change or check anything in Blender: model, colours, light, camera, animation, view, render, save. Always use this for work in Blender, never its menus, buttons or keys. It opens Blender when it isn't open. Your Python (bpy) runs in the scene the user sees, so they watch it take shape: build in several calls, one part at a time, big shapes first, then details, then materials, light and camera. The scene starts with a cube, a camera and a light; remove the cube if it isn't needed.
        There besides bpy, bmesh, math, random and Vector: material(name, (r,g,b), rough, metal, glow), look_from("top"|"front"|"right"|"corner"|"camera"...), frame("names"...), show_as("material"|"rendered"|"solid"), studio("corner"|"front"...): good soft light, a floor and a camera that has everything in its picture; call it before a render the user asked for, unless they want another light or view. When a thing has several parts, never turn or copy them one by one, for each would turn around itself and fall apart: move(["Seat","Leg 1"...], by=(x,y,z), turn=degrees, copy="Chair 2") moves, turns or copies them as one, and ring([...], 6, radius, "Chair") sets whole copies in a circle, looking to the middle, in place of the first. Round things and bent bars come out clean from these two, better than from cut or subdivided cylinders: turned("Mug", [(0,0),(.4,0),(.4,1),(.35,1),(.35,.06),(0,.06)]) makes a round body from its outline, (radius, height) from the middle of the bottom up the outside and down the inside; tube("Handle", [(.38,0,.8),(.65,0,.75),(.68,0,.35),(.38,0,.25)], .05) is a smooth bar through the points, with its ends inside the wall it is fixed to. A flaw you see in the pictures is yours to put right, not to report. What you set stays for the next call. Give every object a clear name. Use bpy.data and bmesh where you can, bpy.ops where it is shorter.
        Each answer tells what REALLY changed, read from Blender itself, and shows four plain views of the objects. Only what is in that list happened. When the list shows what was asked and nothing odd was measured, that is the proof: answer, and don't check it once more or add light, renders or files nobody asked for. It also measures what floats, came apart, is hidden inside or is cut off by the camera: put that right before you say it is done, and never say something is there that these lines don't show. Compare the x, y, z spans: a part that sits on another begins where that one ends. To change a proportion, work out the new spans of all parts that hang together and move them with it, and add what people expect with it: a new floor of a house has windows too. Scaling moves a part around its own middle. For an animation read the line about how it really moves, and compare the numbers with what was asked: a ball that bounces three times goes up and down three times, each time to the floor and never into it. Round things are shaded smooth. "Make it smooth" means shade smooth, and for a rough shape a Subdivision modifier too.
        """, [Tools.need("code", "Python for the open scene. Leave out to only look", optional: true, blank: true), Tools.need("open", "Full path of a .blend file to open first", optional: true), Tools.need("render", "look: a picture through the scene's camera, only for your own eyes. When the user wants a picture or film: its full path, .png, or .mp4 for the animation. Never set paths in the code", optional: true), Tools.need("full", "true for a film in full size. Without it a film is 960 wide and much quicker", "boolean", optional: true), Tools.need("export", "Full path ending in .glb, .stl, .obj, .ply, .fbx or .usdz", optional: true), Tools.need("save", "Full path ending in .blend. Only when the user wants it kept", optional: true)]) { a, b in await work(a, b) }

    @MainActor static func work(_ a: Args, _ b: Brain) async -> String {
        guard let app = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id) ?? Mac.app("Blender").map({ $0.url }) else { return "Blender isn't on this Mac. It is free, at blender.org." }
        var ask: [String: Any] = [:], extra: [String] = []; let code = a.body("code"); if !code.trimmed.isEmpty { ask["code"] = code }
        for (k, kinds) in [("open", ["blend"]), ("save", ["blend"]), ("render", ["png", "mp4"]), ("export", ["glb", "stl", "obj", "ply", "fbx", "usd", "usdz"])] where !a.text(k).isEmpty {
            if k == "render", ["look", "true", "preview"].contains(a.text(k).lowercased()) { ask[k] = FileManager.default.temporaryDirectory.appending(path: "ronin-look-\(UUID().uuidString.prefix(8)).png").path; continue }
            // Files nobody asked for cost a minute and lie around afterwards.
            if k != "open", !b.wish.isEmpty, b.wish.groups("(?i)\\b(render\\w*|picture|pic|image|photo|png|film|video|movie|clip|animation|mp4|save\\w*|keep|file|export\\w*|stl|glb|obj|usdz?|fbx|blend|print\\w*|folder|desktop|documents|downloads|send|share|post|put it)\\b") == nil {
                extra.append(k == "render" ? "The user asked for no picture, so none was saved. The scene is open in front of them; that is the result." : "The user didn't ask for a file, so nothing was saved. The scene stays open in front of them. Don't offer a path; you may ask at the end if it should be kept."); continue
            }
            let u = Mac.path(a.text(k)); guard Mac.mayChange(u) else { return Tools.settings }; guard kinds.contains(u.pathExtension.lowercased()) else { return "Nothing was done: `\(k)` takes a path ending in .\(kinds.joined(separator: ", ."))." }
            let old = Tools.exists(u); if k == "open" { guard old else { return "Nothing was done: \(u.path) isn't there." } }
            else {
                if old, !mine.contains(u.path) { guard await b.ronin.confirm("Replace \(u.lastPathComponent)?", u.path, serious: true) else { return Tools.no } } else { guard await b.ronin.confirm("Save \(u.lastPathComponent)?", u.path) else { return Tools.no } }
                do { try FileManager.default.createDirectory(at: u.deletingLastPathComponent(), withIntermediateDirectories: true) } catch { return "Nothing was done: \(error.localizedDescription)" }; if !old { mine.insert(u.path) }
            }
            ask[k] = u.path
        }
        if a.yes("full") { ask["full"] = true }
        if !b.allowed.contains(id) { guard await b.ronin.confirm("Let me build in Blender?", "What is in the scene goes to \(b.who).") else { return Tools.no }; b.allowed.insert(id) }
        var new = false
        if await say([:]) == nil {
            #if RONIN_TEST
            if ProcessInfo.processInfo.environment["RONIN_BLENDER"] != nil { return "Nothing was done: no Blender listens." }
            #endif
            if open { return "Nothing was done: this Blender was opened without me, so I can't build in it. Tell the user: save what is open and close Blender, and I open it again myself. Don't click around in it instead." }
            b.ronin.step("Opening Blender"); let c = NSWorkspace.OpenConfiguration(); c.activates = true; c.arguments = start
            do { _ = try await NSWorkspace.shared.openApplication(at: app, configuration: c) } catch { return "Nothing was done: Blender didn't open: \(error.localizedDescription)" }
            new = true; var up = false; for _ in 0..<150 { if Task.isCancelled { return "Stopped by the user." }; if await say([:]) != nil { up = true; break }; try? await Task.sleep(for: .milliseconds(200)) }
            guard up else { return "Nothing was done: Blender opened but doesn't answer." }
        }
        if let u = ask["open"] as? String, let r = await say([:]), (r["scene"] as? [String: Any])?["unsaved"] as? Bool == true, !new { guard await b.ronin.confirm("Open \(URL(filePath: u).lastPathComponent) in Blender?", "The scene that is open now has changes that were not saved. They would be lost.", serious: true, always: true) else { return Tools.no } }
        b.ronin.step(ask["render"] != nil ? "Rendering in Blender" : code.trimmed.isEmpty ? "Looking at Blender" : "Building in Blender", quiet: ask["render"] == nil)
        let views = FileManager.default.temporaryDirectory.appending(path: "ronin-views-\(UUID().uuidString.prefix(8))").path; if !code.trimmed.isEmpty, ask["render"] == nil, b.sees { ask["sheet"] = views }
        guard let r = await say(ask) else { return Task.isCancelled ? "Stopped by the user." : "Blender stopped answering, so I can't say whether that worked. Look again with this tool and no code." }
        let wrong = r["error"] as? String ?? "", did = r["changed"] as? [String] ?? [], print = (r["printed"] as? String ?? "").trimmed; var t: [String] = []
        if !wrong.isEmpty { t.append((did.isEmpty ? "Nothing was done. " : "It failed half way. ") + wrong) }
        if let l = r["left"] as? [String], !l.isEmpty { t.append("Note: " + l.joined(separator: "; ") + ".") }
        t.append(did.isEmpty ? code.trimmed.isEmpty ? "" : wrong.isEmpty ? "Blender says NOTHING changed in objects, materials, light or camera." : "" : "What really changed, says Blender:\n" + did.prefix(60).joined(separator: "\n"))
        // Measured, for a picture alone is easily taken for good.
        let odd = r["odd"] as? [String] ?? []; if !odd.isEmpty { t.append("MEASURED, look at each and put it right unless the user wants it so:\n- " + odd.joined(separator: "\n- ")) } else if !code.trimmed.isEmpty, wrong.isEmpty { t.append("Measured: all parts touch, nothing floats, nothing is hidden inside.") }
        if let l = r["motion"] as? [String], !l.isEmpty { t.append("How it REALLY moves, read frame by frame:\n" + l.joined(separator: "\n")) }
        t += extra; if !print.isEmpty { t.append("Printed:\n" + print) }
        for (k, w) in [("rendered", "Rendered"), ("exported", "Exported"), ("saved", "Saved")] { if let p = r[k] as? String { let n = ((try? FileManager.default.attributesOfItem(atPath: p))?[.size] as? Int) ?? 0; t.append(n > 0 && p.contains("ronin-look-") ? "Rendered for you to look at; no file was kept." : n > 0 ? "\(w) \(p), \(n / 1024) KB\(k == "rendered" ? (r["size"] as? [Int]).map { ", \($0[0]) x \($0[1])" } ?? "" : "")." : "\(w) \(p) was asked for, but no such file is there. It did NOT work.") } }
        if code.trimmed.isEmpty || new, let s = r["scene"] as? [String: Any] { t.append("The scene now:\n" + brief(s)) }
        if let p = r["rendered"] as? String, p.hasSuffix(".png"), let d = small(p) { if b.sees { b.picture = d; t.append("The picture with this is that render.") }; if p.contains("ronin-look-") { try? FileManager.default.removeItem(atPath: p) } }
        else if !wrong.isEmpty, !new {}
        else if let l = r["sheet"] as? [String], l.count == 4 { if let d = four(l) { b.picture = d; t.append("The picture with this shows the objects from the front, the right, the top and a corner, in plain colours without the scene's light.") }; for f in l { try? FileManager.default.removeItem(atPath: f) } }
        else { try? await Task.sleep(for: .milliseconds(250)); if await Screen.photo(b, id) { t.append("The picture with this shows Blender's window as it is now.") } }
        #if RONIN_TEST
        if ProcessInfo.processInfo.environment["RONIN_TRAIL"] != nil { Swift.print("  >>>>\n\(code)\n  <<<<\n\(t.filter { !$0.isEmpty }.joined(separator: "\n"))\n  ====") }
        #endif
        return t.filter { !$0.isEmpty }.joined(separator: "\n")
    }
    /// Files he made himself may be replaced by him without a new question.
    @MainActor private static var mine: Set<String> = []
    private static func small(_ p: String) -> Data? {
        guard let i = NSImage(contentsOfFile: p)?.cgImage(forProposedRect: nil, context: nil, hints: nil) else { return nil }; let k = min(1, 1100 / Double(i.width)), w = Int(Double(i.width) * k), h = Int(Double(i.height) * k)
        guard let c = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        c.interpolationQuality = .high; c.draw(i, in: CGRect(x: 0, y: 0, width: w, height: h)); return c.makeImage().flatMap { NSBitmapImageRep(cgImage: $0).representation(using: .jpeg, properties: [.compressionFactor: 0.8]) }
    }
    private static func four(_ l: [String]) -> Data? {
        let i = NSImage(size: NSSize(width: 1100, height: 880), flipped: true) { _ in
            for (n, f) in l.enumerated() { let r = NSRect(x: n % 2 * 550, y: n / 2 * 440, width: 550, height: 440); NSColor(white: 0.22, alpha: 1).setFill(); r.insetBy(dx: 1, dy: 1).fill()
                NSImage(contentsOfFile: f)?.draw(in: r.insetBy(dx: 1, dy: 1), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
                (["front", "right", "top", "corner"][n] as NSString).draw(at: NSPoint(x: r.minX + 10, y: r.minY + 8), withAttributes: [.font: NSFont.systemFont(ofSize: 18, weight: .semibold), .foregroundColor: NSColor.white]) }
            return true
        }
        guard let c = CGContext(data: nil, width: 1100, height: 880, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue), let g = i.cgImage(forProposedRect: nil, context: nil, hints: nil) else { return nil }
        c.draw(g, in: CGRect(x: 0, y: 0, width: 1100, height: 880)); return c.makeImage().flatMap { NSBitmapImageRep(cgImage: $0).representation(using: .jpeg, properties: [.compressionFactor: 0.8]) }
    }
    private static func brief(_ s: [String: Any]) -> String {
        let l = (s["objects"] as? [String: [String: Any]] ?? [:]).sorted { $0.key < $1.key }
        func flat(_ d: [String: Any]) -> String { d.filter { $0.key != "shape" && !($0.key == "hidden" && $0.value as? Bool != true) }.sorted { $0.key < $1.key }.map { k, v in "\(k) \((v as? [Any]).map { $0.map { "\($0)" }.joined(separator: " ") } ?? "\(v)")" }.joined(separator: ", ") }
        return (l.prefix(60).map { "\($0.key): \(flat($0.value))" } + (l.count > 60 ? ["and \(l.count - 60) more"] : []) + [flat(s.filter { $0.key != "objects" })]).joined(separator: "\n")
    }
    /// One question, one answer. Nil when nobody listens.
    private static func say(_ q: [String: Any]) async -> [String: Any]? {
        guard let d = try? JSONSerialization.data(withJSONObject: q) else { return nil }; let p = line
        let got: Data? = await Task.detached {
            let f = socket(AF_UNIX, SOCK_STREAM, 0); guard f >= 0 else { return nil }; defer { close(f) }
            var on: Int32 = 1; setsockopt(f, SOL_SOCKET, SO_NOSIGPIPE, &on, 4); var t = timeval(tv_sec: q.isEmpty ? 5 : 900, tv_usec: 0); setsockopt(f, SOL_SOCKET, SO_RCVTIMEO, &t, socklen_t(MemoryLayout<timeval>.size))
            var a = sockaddr_un(); a.sun_family = sa_family_t(AF_UNIX); guard p.utf8.count < 104 else { return nil }; withUnsafeMutableBytes(of: &a.sun_path) { b in for (i, c) in p.utf8.enumerated() { b[i] = c } }
            guard withUnsafePointer(to: &a, { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { connect(f, $0, socklen_t(MemoryLayout<sockaddr_un>.size)) } }) == 0 else { return nil }
            var out = d + Data([10]); while !out.isEmpty { let n = out.withUnsafeBytes { write(f, $0.baseAddress, $0.count) }; if n <= 0 { return nil }; out.removeFirst(n) }
            var r = Data(), b = [UInt8](repeating: 0, count: 65536); while r.last != 10 { let n = read(f, &b, b.count); if n <= 0 { return nil }; r.append(contentsOf: b[0..<n]) }; return r
        }.value
        return got.flatMap { (try? JSONSerialization.jsonObject(with: $0)) as? [String: Any] }
    }
}
