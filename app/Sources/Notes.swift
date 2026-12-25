import Foundation

/// The to-dos in your notes, in one go. "What do I have to do?" and "I did the first two" used to take twenty small looks and edits, with a thought before each.
/// Works in any folder of Markdown notes, such as an Obsidian vault. The notes' own rules (AGENTS.md) come along, so nobody has to go and look for them.
enum Notes {
    struct Todo: Sendable { var file: String, line: Int, raw: String, text: String, more: String, date: String, who: String, mine: Bool }
    private struct Note: Sendable { var path: String, rel: String, changed: Date, open: [Todo] }
    /// The numbers he was given, so "done: 3 and 7" is all he has to write. The same to-do keeps its number for the whole talk.
    @MainActor private static var seen: [Todo] = []
    @MainActor private static var given: Set<Int> = []
    private static let item = try! NSRegularExpression(pattern: "^([ \\t>]*)(?:[-*+]|\\d+[.)]) \\[[ /]\\] (\\S.*)$")
    private static func parts(_ l: String) -> (lead: String, text: String)? {
        let n = l as NSString; guard let m = item.firstMatch(in: l, range: NSRange(location: 0, length: n.length)) else { return nil }; return (n.substring(with: m.range(at: 1)), n.substring(with: m.range(at: 2)))
    }

    // MARK: reading
    /// The line after the last one that belongs to the to-do in line `i`: what is set further in below it, or the fold right under it.
    static func end(_ l: [String], _ i: Int) -> Int {
        guard let lead = parts(l[i])?.lead else { return i + 1 }; var j = i + 1
        while j < l.count {
            let x = l[j]; if x.trimmed.isEmpty || x.trimmed == ">" { break }
            if !lead.contains(">"), x.hasPrefix(">") { j += 1; continue }
            guard x.hasPrefix(lead), let c = x.dropFirst(lead.count).first, c == " " || c == "\t" else { break }; j += 1
        }
        return j
    }
    /// The open to-dos of a text. Examples in code blocks are none.
    static func open(_ t: String, file: String, rel: String, day: String, me: String) -> [Todo] {
        let l = Files.split(t); var out: [Todo] = [], code = false; let inbox = (rel as NSString).lastPathComponent.groups("\\b(?:inbox|to-?dos?|tasks?|needs)\\b\(me.isEmpty ? "" : "|\\b" + NSRegularExpression.escapedPattern(for: me) + "\\b")") != nil
        for (i, x) in l.enumerated() {
            if x.trimmed.replacing(regex: "^[> ]+", with: "").hasPrefix("```") { code.toggle(); continue }; guard !code, let p = parts(x) else { continue }
            let more = l[(i + 1)..<end(l, i)].filter { $0.groups("^[> \\t]*\\[!") == nil }.map { $0.replacing(regex: "^[> \\t]+", with: "") }.joined(separator: " ")
            // "Anna Berg / Tom: call them" belongs to Anna and Tom. A sentence with a colon in it belongs to nobody.
            let who = p.text.range(of: "^\\**\\p{Lu}[\\p{L}\\d.]*(?:(?:,? and |,? & | ?/ ?|, ?| )(?:\\p{Lu}[\\p{L}\\d.]*)){0,7}\\**:", options: .regularExpression).map { String(p.text[$0]).trimmingCharacters(in: CharacterSet(charactersIn: "*:")) } ?? ""
            let dates = Self.dates(p.text + " " + more), mine = who.isEmpty ? inbox : !me.isEmpty && who.groups("\\b\(NSRegularExpression.escapedPattern(for: me))\\b") != nil || who.lowercased() == "me"
            out.append(Todo(file: file, line: i, raw: x, text: p.text, more: more, date: dates.max() ?? Self.dates(rel).max() ?? day, who: who, mine: mine))
        }
        return out
    }
    private static let date = try! NSRegularExpression(pattern: "\\b20\\d\\d-[01]\\d-[0-3]\\d\\b")
    private static func dates(_ t: String) -> [String] { let n = t as NSString; return date.matches(in: t, range: NSRange(location: 0, length: n.length)).map { n.substring(with: $0.range) } }
    private static func day(_ d: Date) -> String { let f = DateFormatter(); f.locale = Locale(identifier: "en_US_POSIX"); f.dateFormat = "yyyy-MM-dd"; return f.string(from: d) }
    /// Every note of the folder with its open to-dos. Templates and the program's own folders are left out.
    private static func all(_ dir: URL, me: String) -> [Note] {
        var out: [Note] = [], n = 0; let root = dir.path + "/"
        guard let e = FileManager.default.enumerator(at: dir, includingPropertiesForKeys: [.contentModificationDateKey, .fileSizeKey, .isRegularFileKey], options: [.skipsHiddenFiles, .skipsPackageDescendants]) else { return [] }
        for case let u as URL in e {
            if ["node_modules", "Templates", "templates", "Archive", "archive"].contains(u.lastPathComponent) { e.skipDescendants(); continue }
            guard u.pathExtension.lowercased() == "md", u.path.hasPrefix(root), !Mac.hiddenFromModel(u.path), let v = try? u.resourceValues(forKeys: [.contentModificationDateKey, .fileSizeKey, .isRegularFileKey]), v.isRegularFile == true, v.fileSize ?? 0 < 3_000_000 else { continue }
            n += 1; if n > 20_000 || Task.isCancelled { break }; let rel = String(u.path.dropFirst(root.count)), when = v.contentModificationDate ?? .distantPast
            out.append(Note(path: u.path, rel: rel, changed: when, open: Files.text(u).map { open($0, file: u.path, rel: rel, day: day(when), me: me) } ?? []))
        }
        return out
    }
    /// The folder he named, or the vault you have open.
    private static func folder(_ a: Args) -> URL? { a.has("folder") ? Mac.path(a.text("folder")) : Mac.vaults.first.map { Mac.path($0) } }
    private static let nowhere = "I see no Obsidian vault on this Mac. Give the folder of the user's notes in folder."

    @MainActor static func list(_ a: Args, _ b: Brain) async -> String {
        guard let dir = folder(a) else { return nowhere }; guard Mac.isFolder(dir) else { return "That folder isn't there." }; guard !Mac.hiddenFromModel(dir.path) else { return Tools.locked }
        guard dir.path != NSHomeDirectory(), dir.path.hasPrefix(NSHomeDirectory() + "/") || dir.path.hasPrefix("/Volumes/") else { return "Give the folder of the notes themselves." }
        b.ronin.step("Going through your notes"); b.sawPrivate = true; b.sawOutside = true
        let me = NSFullUserName().components(separatedBy: " ").first ?? "", words = a.text("words").lowercased().components(separatedBy: .whitespaces).filter { !$0.isEmpty }
        let notes = await Task.detached { all(dir, me: me) }.value, every = notes.flatMap(\.open); let rel = Dictionary(notes.map { ($0.path, $0.rel) }, uniquingKeysWith: { x, _ in x })
        func has(_ t: Todo) -> Bool { let s = (t.text + " " + t.more + " " + (rel[t.file] ?? "")).lowercased(); return words.allSatisfy { s.contains($0) } }
        let hits = every.filter(has), others = words.isEmpty ? hits.filter { !$0.mine && !$0.who.isEmpty } : []
        var out = "\(every.count) open to-dos in \(notes.count) notes of \(dir.path). Today is \(day(Date()))." + (words.isEmpty ? "" : " \(hits.count) of them fit \"\(words.joined(separator: " "))\".")
        if hits.isEmpty { return out }
        out += " Each has a number for notes_done, then its date, its line, and what is noted under it."; var left: [String: Int] = [:], room = 15_000; given = []
        /// Notes with the newest to-dos first; inside a note the order stays as it was written.
        func show(_ title: String, _ l: [Todo], _ cut: Int) {
            guard !l.isEmpty else { return }; out += "\n\n" + title
            let by = Dictionary(grouping: l, by: \.file).sorted { let x = $0.value.map(\.date).max()!, y = $1.value.map(\.date).max()!; return x == y ? $0.key < $1.key : x > y }
            for (f, t) in by {
                guard room > 400 else { left[rel[f] ?? f, default: 0] += t.count; continue }; let head = "\n" + (rel[f] ?? f); out += head; room -= head.count
                for x in t {
                    guard room > 0 else { left[rel[f] ?? f, default: 0] += 1; continue }
                    let s = "\n  \(number(x)). \(x.date) \(x.text.prefix(260))" + (x.more.isEmpty || cut == 0 ? "" : "\n     \(x.more.prefix(cut))"); out += s; room -= s.count
                }
            }
        }
        if words.isEmpty {
            let mine = hits.filter(\.mine), open = hits.filter { !$0.mine && $0.who.isEmpty }
            show("The user's own:", mine, mine.count > 60 ? 90 : 170); room = 7500; show("For nobody by name:", open, 0)
            if !others.isEmpty { out += "\n\nOf other people, not listed: " + Dictionary(grouping: others, by: \.who).sorted { ($0.value.count, $1.key) > ($1.value.count, $0.key) }.prefix(15).map { "\($0.key) \($0.value.count)" }.joined(separator: ", ") + ". Give the name in words to see them." }
        } else { show("Found:", hits, hits.count > 25 ? 170 : 600) }
        if !left.isEmpty { out += "\n\nLeft out for want of room: " + left.sorted { $0.value > $1.value }.prefix(12).map { "\($0.key) \($0.value)" }.joined(separator: ", ") + (left.count > 12 ? " and \(left.count - 12) more notes" : "") + ". Give words, such as a name or a project, to see them." }
        if words.isEmpty { out += "\n\nNotes changed last: " + notes.sorted { $0.changed > $1.changed }.prefix(10).map { "\($0.rel) (\(day($0.changed)))" }.joined(separator: ", ") }
        if let r = rules(dir) { out += "\n\nHow these notes want to be changed, from their own \(r.name). It counts for notes_done and any other change here:\n" + r.text }
        return out
    }
    private static func rules(_ dir: URL) -> (name: String, text: String)? {
        for n in ["AGENTS.md", "CLAUDE.md"] { let u = dir.appending(path: n); if let t = Files.text(u), t.trimmed.count > 1 { return (n, t.count > 10_000 ? t.prefix(10_000) + "\n[It goes on: read_file \(u.path)]" : t) } }; return nil
    }
    @MainActor private static func number(_ t: Todo) -> Int {
        // Two lines that read the same are still two to-dos.
        let same = seen.indices.filter { seen[$0].file == t.file && seen[$0].raw == t.raw && !given.contains($0) }
        if let i = same.first(where: { seen[$0].line == t.line }) ?? same.first { seen[i].line = t.line; given.insert(i); return i + 1 }; seen.append(t); given.insert(seen.count - 1); return seen.count
    }

    // MARK: changing
    private struct Page { var lines: [String], win: Bool, end: Bool, said: [String] = [] }
    private static func page(_ u: URL) -> Page? {
        guard let d = try? Data(contentsOf: u), d.count < 20_000_000, !d.contains(0), let t = String(data: d, encoding: .utf8) else { return nil }
        let win = t.utf8.contains(13); return Page(lines: Files.split(t), win: win, end: t.isEmpty || t.utf8.last == 10)
    }
    /// Ticks one to-do. When the note has a part for what is done, the to-do goes to the top of it, with everything that belongs to it.
    static func tick(_ l: [String], _ i: Int, stamp: String, note: String) -> (lines: [String], at: Int, moved: String?) {
        var l = l; let e = end(l, i), fold = e > i + 1 && l[i + 1].groups("^>[ >]*\\[!") != nil
        var block = Array(l[i..<e]); if let r = block[0].range(of: "\\[[ /]\\]", options: .regularExpression) { block[0].replaceSubrange(r, with: "[x]") }
        while block[0].last == " " { block[0].removeLast() }
        if !stamp.isEmpty { block[0] += " " + stamp }; if !note.isEmpty { if fold { block.append("> - \(stamp.isEmpty ? "" : stamp + " ")\(note)") } else { block[0] += " (\(note))" } }
        guard parts(l[i])?.lead.isEmpty == true, let h = l.firstIndex(where: { $0.groups("^#{1,6} +(?:\\S{1,2} +)?(?:done|completed|finished|solved|erledigt)\\W*$") != nil }), h > i || !l[h..<i].allSatisfy({ !$0.hasPrefix("#") || $0 == l[h] }) else { l.replaceSubrange(i..<e, with: block); return (l, i, nil) }
        l.removeSubrange(i..<e); var at = h > i ? h - (e - i) : h; let name = l[at].replacing(regex: "^#+ +", with: ""); at += 1
        if at < l.count, l[at].trimmed.isEmpty { at += 1 }
        l.insert(contentsOf: block, at: at); return (l, at, name)
    }
    @MainActor static func done(_ a: Args, _ b: Brain) async -> String {
        guard let dir = folder(a) else { return nowhere }; let root = dir.path + "/", today = day(Date())
        var bad: [String] = [], picks: [(Todo, String)] = [], pages: [String: Page] = [:]
        let list = (a.raw["done"] as? [Any])?.map { Args(raw: $0 as? [String: Any] ?? ["number": $0]) } ?? a.list("done")
        for x in list {
            guard let n = x.int("number"), n > 0, n <= seen.count else { bad.append("There is no to-do number \(x.text("number")). List them with notes_todo first, and take the numbers from there."); continue }
            // A number alone is easily mixed up with the place in his own answer. The words show which to-do he means.
            let want = bits(x.text("text")), it = bits(seen[n - 1].text + " " + seen[n - 1].more)
            if want.isEmpty { bad.append("Say with number \(n) which to-do you mean: put its first words in text."); continue }
            if want.intersection(it).count * 3 < want.count * 2 {
                let best = seen.indices.max { bits(seen[$0].text).intersection(want).count < bits(seen[$1].text).intersection(want).count }
                bad.append("Number \(n) is not \"\(x.text("text").prefix(80))\" but: \(seen[n - 1].text.prefix(120))." + (best.map { bits(seen[$0].text).intersection(want).count * 2 > want.count ? " Number \($0 + 1) fits: \(seen[$0].text.prefix(120))" : "" } ?? "")); continue
            }
            if !picks.contains(where: { $0.0.file == seen[n - 1].file && $0.0.raw == seen[n - 1].raw && $0.0.line == seen[n - 1].line }) { picks.append((seen[n - 1], x.text("note").replacing(regex: "\\s*\\n\\s*", with: " "))) }
        }
        func load(_ p: String) -> Bool { if pages[p] == nil { pages[p] = page(URL(filePath: p)) }; return pages[p] != nil }
        var adds: [(path: String, under: String, text: String)] = []
        for x in a.list("add") {
            let f = x.text("file"), u = f.hasPrefix("/") || f.hasPrefix("~") ? Mac.path(f) : Mac.path(root + f), t = x.body("text").trimmingCharacters(in: .newlines); if t.trimmed.isEmpty { continue }
            guard u.path.hasPrefix(root) || picks.contains(where: { $0.0.file == u.path }), u.pathExtension.lowercased() == "md", Mac.mayChange(u) else { bad.append("\(f) is not a note in \(dir.path) that I may change."); continue }
            guard Tools.exists(u), load(u.path) else { bad.append("There is no note \(f). Make new ones with write_file."); continue }; adds.append((u.path, x.text("under"), t))
        }
        picks = picks.filter { let u = URL(filePath: $0.0.file); if Mac.mayChange(u), load(u.path) { return true }; bad.append("\(u.lastPathComponent) can't be changed."); return false }
        guard !picks.isEmpty || !adds.isEmpty else { return "Nothing changed. " + (bad.isEmpty ? "Give the numbers of the to-dos in done." : bad.joined(separator: " ")) }
        let ask = picks.map { "✓ " + $0.0.text + ($0.1.isEmpty ? "" : " (\($0.1))") } + adds.map { "+ \(($0.path as NSString).lastPathComponent): \($0.text)" }
        guard await b.ronin.confirm(picks.isEmpty ? "Add this to your notes?" : picks.count == 1 ? "Mark this as done?" : "Mark these \(picks.count) as done?", ask.joined(separator: "\n\n")) else { return Tools.no }
        b.ronin.step(picks.isEmpty ? "Adding to your notes" : "Ticking off \(picks.count)"); let stamps = picks.isEmpty ? false : await Task.detached { stamped(dir) }.value, stamp = stamps ? "✅ " + today : ""
        // The question may have been open for a while, and other programs write notes too: read everything afresh.
        for p in pages.keys { pages[p] = page(URL(filePath: p)) }; var ticked: [Todo] = []
        for (t, note) in picks {
            guard var g = pages[t.file] else { continue }; let name = (t.file as NSString).lastPathComponent, at = g.lines.indices.filter { g.lines[$0] == t.raw }
            guard let i = at.min(by: { abs($0 - t.line) < abs($1 - t.line) }) else { bad.append("Not ticked, because it is no longer open like that in \(name): \(t.text.prefix(120))"); continue }
            let r = tick(g.lines, i, stamp: stamp, note: note); g.lines = r.lines
            let subs = r.lines[(r.at + 1)..<min(r.lines.count, r.at + max(1, end(r.lines.enumerated().map { $0.offset == r.at ? $0.element.replacing(regex: "\\[x\\]", with: "[ ]") : $0.element }, r.at) - r.at))].filter { parts($0) != nil }.count
            g.said.append((r.moved.map { "moved to \"\($0)\"" } ?? "ticked where it was") + (subs == 0 ? "" : ", \(subs) smaller to-dos under it are still open") + ": " + r.lines[r.at].prefix(300)); pages[t.file] = g; ticked.append(t)
        }
        for x in adds {
            guard var g = pages[x.path] else { continue }; let name = (x.path as NSString).lastPathComponent, want = x.under.replacing(regex: "^#+ *", with: "").lowercased(), new = x.text.components(separatedBy: "\n")
            func plain(_ s: String) -> String { s.trimmed.replacing(regex: "^#+ *", with: "").lowercased() }
            if want.isEmpty { g.lines += new } else {
                guard let i = g.lines.firstIndex(where: { plain($0) == want }) ?? g.lines.firstIndex(where: { plain($0).contains(want) }) else { bad.append("Not added: \(name) has no line \"\(x.under)\"."); continue }
                g.lines.insert(contentsOf: new, at: i + 1)
            }
            g.said.append("added\(want.isEmpty ? " at the end" : " under \"\(x.under)\""): " + x.text.prefix(300)); pages[x.path] = g
        }
        var out: [String] = []
        for (p, g) in pages.sorted(by: { $0.key < $1.key }) where !g.said.isEmpty {
            let u = URL(filePath: p); do { _ = try Files.keep(u); try Data((g.lines.joined(separator: g.win ? "\r\n" : "\n") + (g.end ? g.win ? "\r\n" : "\n" : "")).utf8).write(to: u); out.append(u.lastPathComponent + "\n  " + g.said.joined(separator: "\n  ")) } catch { bad.append("Could not write \(u.lastPathComponent): \(error.localizedDescription)"); ticked.removeAll { $0.file == p } }
        }
        guard !out.isEmpty else { return "Nothing changed. " + bad.joined(separator: "\n") }
        // The same thing is often noted twice, in the minutes and in the list.
        let me = NSFullUserName().components(separatedBy: " ").first ?? "", open = await Task.detached { all(dir, me: me) }.value.flatMap(\.open), twins = open.filter { o in ticked.contains { bare($0.text) == bare(o.text) } }
        given = []
        return "Changed \(out.count == 1 ? "1 note" : "\(out.count) notes"), the old versions are in the Trash. This is how it stands now:\n" + out.joined(separator: "\n") + (twins.isEmpty ? "" : "\nThe same to-do is still open here:\n" + twins.prefix(8).map { "  \(number($0)). \(($0.file as NSString).lastPathComponent)" }.joined(separator: "\n"))
            + (bad.isEmpty ? "\nEverything asked for in this call is done, no need to look again." : "\nNot done:\n" + bad.joined(separator: "\n")) + (adds.isEmpty && rules(dir) != nil ? " If the rules of these notes also want a line in a log, send it with add." : "")
    }
    private static func bits(_ t: String) -> Set<String> { Set(bare(t).components(separatedBy: " ").filter { $0.count > 1 }) }
    private static func bare(_ t: String) -> String { t.lowercased().replacing(regex: "[^\\p{L}\\d]+", with: " ").trimmed }
    /// Whether these notes write the day behind what is done, as the Tasks add-on does.
    private static func stamped(_ dir: URL) -> Bool {
        guard let e = FileManager.default.enumerator(at: dir, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles]) else { return false }; var n = 0
        for case let u as URL in e where u.pathExtension.lowercased() == "md" { n += 1; if n > 5000 { break }; if let d = try? Data(contentsOf: u, options: .mappedIfSafe), d.range(of: Data("✅ 20".utf8)) != nil { return true } }; return false
    }
}
