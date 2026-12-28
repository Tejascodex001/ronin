import AppKit

/// What only some people use: Blender, T3 Code, Obsidian, coding agents, phone apps in the making. The program itself knows nothing about them.
/// Each has one plain text file in the folder `packs`: when it counts (its program is on this Mac), which tools come with it, how those are used, and what he should know.
/// On a Mac without that program neither the tools nor the text exist for him. What has no file here he learns by himself, see Learn.swift.
@MainActor enum Packs {
    struct Pack { var name = "", here: [String] = [], tools: [String: String] = [:], text = "" }
    /// name, here and tools at the top; then a part for each tool, "# blender", and "# always" for what goes with his instructions.
    static let all: [Pack] = {
        guard let d = Bundle.main.resourceURL?.appending(path: "packs") else { return [] }
        return ((try? FileManager.default.contentsOfDirectory(atPath: d.path)) ?? []).filter { $0.hasSuffix(".md") }.sorted().compactMap { (try? String(contentsOf: d.appending(path: $0), encoding: .utf8)).map(read) }
    }()
    static func read(_ t: String) -> Pack {
        var p = Pack(), part = "", body: [String: [String]] = [:]
        for l in t.components(separatedBy: "\n") {
            if l.hasPrefix("# ") { part = String(l.dropFirst(2)).trimmed; body[part] = [] } else if !part.isEmpty { body[part]!.append(l) }
            else if let m = l.groups("^(name|here|tools): *(.+)$") {
                switch m[1] { case "name": p.name = m[2]; case "here": p.here = m[2].components(separatedBy: "|").map(\.trimmed); default: for n in m[2].components(separatedBy: ",") { p.tools[n.trimmed] = "" } }
            }
        }
        for (k, v) in body { let t = v.joined(separator: "\n").trimmed; if k == "always" { p.text = t } else { p.tools[k] = t } }; return p
    }
    /// Looked up once for each talk, so his instructions stay the same within one.
    static var here: [Pack] { if let h = found { return h }; let h = all.filter(there); found = h; return h }
    private static var found: [Pack]?
    static func again() { found = nil }
    static func has(_ name: String) -> Bool { here.contains { $0.name == name } }
    private static func there(_ p: Pack) -> Bool {
        #if RONIN_TEST
        if let w = ProcessInfo.processInfo.environment["RONIN_WITHOUT"], w.components(separatedBy: ",").contains(p.name) { return false }
        #endif
        return p.here.contains { h in
            if h.hasPrefix("app ") { return NSWorkspace.shared.urlForApplication(withBundleIdentifier: String(h.dropFirst(4)).trimmed) != nil }
            return h.hasPrefix("file ") && FileManager.default.fileExists(atPath: (String(h.dropFirst(5)).trimmed as NSString).expandingTildeInPath)
        }
    }
    /// The tools as they are for this Mac: those of programs that aren't here are gone, the others know how they are used.
    static func fit(_ l: [Tool]) -> [Tool] {
        let mine = Set(all.flatMap(\.tools.keys)); var about: [String: String] = [:]; for p in here { about.merge(p.tools) { a, _ in a } }
        return l.compactMap { t in guard mine.contains(t.name) else { return t }; guard let a = about[t.name] else { return nil }; var t = t; if !a.isEmpty { t.about = a }; return t }
    }
    static var text: String { here.map(\.text).filter { !$0.isEmpty }.map { "\n" + $0.replacingOccurrences(of: "{vaults}", with: Mac.vaults.joined(separator: " and ")) }.joined() }
}
