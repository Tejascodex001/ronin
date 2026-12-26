import Foundation
import SQLite3

/// What the user worked on in the last days, in one go: what they asked for in T3 Code, and the commits under their own name.
/// Projects are shared. The work of others stands apart, because in a stand-up it would be a false claim.
enum Work {
    static func done(days: Int) async -> String {
        let n = max(1, min(31, days)), from = Date() - Double(n) * 86_400
        let (threads, places) = T3.asked(since: from), folders = repos(places)
        let found = await withTaskGroup(of: (String, Repo)?.self) { g in
            var wait = folders.makeIterator(), out: [(String, Repo)] = []; func next() { if let f = wait.next() { g.addTask { await log(f, from).map { (f, $0) } } } }
            for _ in 0..<8 { next() }; for await r in g { if let r { out.append(r) }; next() }; return out
        }
        // A thread without a project of its own may still have been working on one. Its old title says nothing then.
        let names = Dictionary(found.filter { !$0.1.mine.isEmpty }.map { ($0.0, $0.1.name) }, uniquingKeysWith: { a, _ in a })
        // Copies of one project hold the same commits. Each counts once.
        var seen = Set<String>(), mine: [(String, [Commit])] = [], others: [(String, [String: Int])] = []
        for (_, r) in found.sorted(by: { ($1.1.mine.count, $0.0) < ($0.1.mine.count, $1.0) }) {
            let m = r.mine.filter { seen.insert($0.id).inserted }; if !m.isEmpty { mine.append((r.name, m)) }
            var o: [String: Int] = [:]; for c in r.others where seen.insert(c.id).inserted { o[c.who, default: 0] += 1 }; if !o.isEmpty { others.append((r.name, o)) }
        }
        var out = ["What the user worked on in the last \(n) day\(n == 1 ? "" : "s"). This is all there is, so answer from it, without looking further. Name the biggest first."]
        out.append(threads.isEmpty ? "Nothing asked in T3 Code." : "Asked in T3 Code, the most first. A title is from the first message, and the work may have moved on: go by the last answer.\n" + threads.prefix(12).map { t in "- " + (names[t.place].map { "Work on \($0), the same as its commits below; the thread is still called \"\(t.title)\"" } ?? t.title) + " (\(t.project), \(t.count) request\(t.count == 1 ? "" : "s"), last \(t.last))" + (t.said.isEmpty ? "" : "\n  Last answer: \(t.said)") }.joined(separator: "\n"))
        out.append(mine.isEmpty ? "No commits under the user's own name." : "Commits under the user's own name:\n" + mine.prefix(12).map { p, l in "- \(p), \(l.count): " + l.prefix(8).map(\.what).joined(separator: "; ") + (l.count > 8 ? "; and \(l.count - 8) more" : "") }.joined(separator: "\n"))
        if !others.isEmpty { out.append("Done by OTHERS in the same projects. Not the user's work, never say it was: " + others.prefix(12).map { p, o in "\(p): " + o.sorted { $0.value > $1.value }.prefix(4).map { "\($0.key) \($0.value)" }.joined(separator: ", ") }.joined(separator: "; ") + ".") }
        return out.joined(separator: "\n\n")
    }

    struct Commit: Sendable { var id: String, who: String, what: String }
    struct Repo: Sendable { var name = "", mine: [Commit] = [], others: [Commit] = [] }
    private static func log(_ f: String, _ from: Date) async -> Repo? {
        async let who = run("/usr/bin/git", ["-C", f, "config", "--get-regexp", "^(user\\.(name|email)|remote\\.origin\\.url)$"], timeout: 5, clean: true)
        // Not the snapshots of T3 Code, not what was put aside, no merges. Nothing in the project can start a program here.
        let r = await run("/usr/bin/git", ["-C", f, "-c", "log.showSignature=false", "-c", "core.fsmonitor=false", "log", "--exclude=refs/t3/*", "--exclude=refs/stash", "--all", "--no-merges", "--no-show-signature", "-n", "500", "--since=\(Int(from.timeIntervalSince1970))", "--format=%H%x1f%ae%x1f%an%x1f%s"], timeout: 8, cap: 200_000, clean: true)
        guard r.code == 0 else { _ = await who; return nil }
        let set = await who.out.split(separator: "\n").map { $0.split(separator: " ", maxSplits: 1).map(String.init) }.filter { $0.count == 2 }, me = Set(set.filter { $0[0].hasPrefix("user.") }.map { $0[1].lowercased() })
        // A folder may be called anything. The name on GitHub is what people know it by.
        var o = Repo(name: set.last { $0[0] == "remote.origin.url" }.flatMap { $0[1].groups("([^/:]+?)(?:\\.git)?/?$")?[1] } ?? URL(filePath: f).lastPathComponent)
        for l in r.out.split(separator: "\n") {
            let p = l.split(separator: "\u{1f}", omittingEmptySubsequences: false).map(String.init); guard p.count == 4 else { continue }
            let c = Commit(id: p[0], who: p[2], what: String(Agents.clean(p[3]).prefix(110))); if me.contains(p[1].lowercased()) || me.contains(p[2].lowercased()) { o.mine.append(c) } else { o.others.append(c) }
        }
        return o.mine.isEmpty && o.others.isEmpty ? nil : o
    }
    /// The projects of T3 Code and the usual folders for code, each project once: further checkouts of it share one history.
    /// Never Documents, Desktop or Downloads, for macOS asks the user about those.
    private static func repos(_ places: [String]) -> [String] {
        let fm = FileManager.default, home = Agents.home; var l = places
        for d in ["Projects", "Developer", "Code", "code", "src", "dev", "repos", "work"] { l += ((try? fm.contentsOfDirectory(atPath: "\(home)/\(d)")) ?? []).sorted().filter { $0.first != "." }.map { "\(home)/\(d)/\($0)" } }
        var seen = Set<String>(), out: [String] = []
        for f in l where !["Documents", "Desktop", "Downloads"].contains(where: { f == "\(home)/\($0)" || f.hasPrefix("\(home)/\($0)/") }) {
            var dir: ObjCBool = false; let g = f + "/.git"; guard fm.fileExists(atPath: g, isDirectory: &dir) else { continue }; var key = g
            if !dir.boolValue, let t = try? String(contentsOfFile: g, encoding: .utf8), let p = t.groups("^gitdir: (.+?)(?:/worktrees/[^/\\n]+)?\\s*$")?[1] { key = p }
            if seen.insert(URL(filePath: key).resolvingSymlinksInPath().path.lowercased()).inserted { out.append(f) }
        }
        return Array(out.prefix(200))
    }
}

extension T3 {
    struct Asked { var title: String, project: String, count: Int, last: String, said: String, place = "" }
    /// The threads the user asked something in, and where their files are.
    static func asked(since: Date) -> ([Asked], [String]) {
        var db: OpaquePointer?, out: [Asked] = [], places: [String] = []; let forget = unsafeBitCast(-1, to: sqlite3_destructor_type.self)
        guard sqlite3_open_v2(data + "statev2.sqlite", &db, SQLITE_OPEN_READONLY, nil) == SQLITE_OK else { sqlite3_close(db); return ([], []) }
        defer { sqlite3_close(db) }; sqlite3_busy_timeout(db, 2000)
        func rows(_ sql: String, _ v: [String], _ n: Int32) -> [[String]] {
            var q: OpaquePointer?, l: [[String]] = []; defer { sqlite3_finalize(q) }; guard sqlite3_prepare_v2(db, sql, -1, &q, nil) == SQLITE_OK else { return [] }
            for (i, x) in v.enumerated() { sqlite3_bind_text(q, Int32(i + 1), x, -1, forget) }
            while sqlite3_step(q) == SQLITE_ROW { l.append((0..<n).map { sqlite3_column_text(q, $0).map { String(cString: $0) } ?? "" }) }; return l
        }
        let j = "case when json_valid(t.payload_json) then json_extract(t.payload_json,'$."
        for r in rows("select t.thread_id,t.title,coalesce(p.title,'No project'),count(*),max(r.requested_at),coalesce(\(j)worktreePath') end,''),coalesce(p.workspace_root,'') from orchestration_v2_projection_runs r join orchestration_v2_projection_threads t on t.thread_id=r.thread_id left join projection_projects p on p.project_id=t.project_id where r.requested_at>=? and t.deleted_at is null and \(j)lineage.parentThreadId') end is null group by t.thread_id order by 4 desc", [since.formatted(.iso8601)], 7) {
            places += [r[5], r[6]].filter { !$0.isEmpty }
            // The last answer that was finished: what the work is about now, whatever the title says.
            let said = rows("select json_extract(i.payload_json,'$.text') from orchestration_v2_projection_turn_items i join orchestration_v2_projection_runs r on r.run_id=i.run_id where i.thread_id=? and i.type='assistant_message' and r.status='completed' and instr(i.payload_json,'DSML')=0 order by r.ordinal desc,i.ordinal desc limit 1", [r[0]], 1).first?[0] ?? ""
            out.append(Asked(title: Agents.clean(r[1]), project: r[2], count: Int(r[3]) ?? 0, last: String(r[4].prefix(10)), said: String(Agents.clean(said).replacing(regex: "\\s+", with: " ").trimmed.prefix(420)), place: r[2] == "No project" ? r[5] : ""))
        }
        return (out, places)
    }
}
