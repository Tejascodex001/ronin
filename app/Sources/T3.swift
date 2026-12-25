import Foundation
import SQLite3

/// Hands coding jobs to the T3 Code app through its own `t3` command. Reading its lists changes nothing there.
enum T3 {
    struct Account: Identifiable, Hashable, Sendable { var id: String, name: String, home: String? }
    struct Project: Sendable { var id: String, title: String, path: String }
    struct Thread: Sendable { var id: String, title: String, status: String, account: String, model: String, waiting: Bool, settled: Bool, when: Date }
    struct Trouble: LocalizedError { let text: String; var errorDescription: String? { text } }
    nonisolated(unsafe) static var cli = NSHomeDirectory() + "/.local/bin/t3"   // the test mode puts a stand-in here
    private static let data = NSHomeDirectory() + "/.t3/userdata/"

    /// The Claudes set up in T3 Code. The first one has no name of its own there.
    static func accounts() -> [Account] { accounts("claudeAgent", "Claude 1") }
    /// The same for another program, such as "codex". Without T3 Code there is one account: the normal login of that program.
    static func accounts(_ driver: String, _ plain: String) -> [Account] {
        guard let d = FileManager.default.contents(atPath: data + "settings.json"), let j = (try? JSONSerialization.jsonObject(with: d)) as? [String: Any], let all = j["providerInstances"] as? [String: [String: Any]] else { return [Account(id: driver, name: plain, home: nil)] }
        let l = all.filter { $0.value["driver"] as? String == driver && $0.value["enabled"] as? Bool != false }.map { k, v in
            Account(id: k, name: v["displayName"] as? String ?? (k == driver ? plain : k), home: ((v["config"] as? [String: Any])?["homePath"] as? String).flatMap { $0.isEmpty ? nil : ($0 as NSString).expandingTildeInPath })
        }.sorted { $0.name < $1.name }
        return l.isEmpty ? [Account(id: driver, name: plain, home: nil)] : l
    }
    static func account(_ id: String) -> Account? { accounts().first { $0.id == id } }

    /// Projects, the one used last first. T3's command has no list of them, so this reads its database without writing.
    static func projects() -> [Project] {
        var db: OpaquePointer?, q: OpaquePointer?, out: [Project] = []
        guard sqlite3_open_v2(data + "statev2.sqlite", &db, SQLITE_OPEN_READONLY, nil) == SQLITE_OK else { sqlite3_close(db); return [] }
        defer { sqlite3_finalize(q); sqlite3_close(db) }; sqlite3_busy_timeout(db, 2000)
        let sql = "select p.project_id,p.title,p.workspace_root from projection_projects p left join orchestration_v2_projection_threads t on t.project_id=p.project_id where p.deleted_at is null and p.archived_at is null group by p.project_id order by coalesce(max(t.updated_at),p.updated_at) desc"
        guard sqlite3_prepare_v2(db, sql, -1, &q, nil) == SQLITE_OK else { return [] }
        func s(_ i: Int32) -> String { sqlite3_column_text(q, i).map { String(cString: $0) } ?? "" }
        while sqlite3_step(q) == SQLITE_ROW { out.append(Project(id: s(0), title: s(1), path: s(2))) }
        return out
    }
    /// Open threads, newest first, then the last few that were settled. Helper threads that agents started are left out.
    static func threads(_ p: Project) async throws -> [Thread] {
        let r = await run(cli, ["thread", "list", "--project", p.id, "--json"], timeout: 20, cap: 8_000_000, clean: true)
        guard r.code == 0, let l = (try? JSONSerialization.jsonObject(with: Data(r.out.utf8))) as? [[String: Any]] else { throw Trouble(text: problem(r)) }
        let f = ISO8601DateFormatter(); f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        let all = l.filter { !($0["parentThreadId"] is String) }.compactMap { t -> Thread? in
            guard let id = t["threadId"] as? String else { return nil }
            return Thread(id: id, title: t["title"] as? String ?? "Untitled", status: t["status"] as? String ?? "", account: t["providerInstanceId"] as? String ?? "", model: t["model"] as? String ?? "", waiting: t["waitingForInput"] as? Bool ?? false, settled: t["settled"] as? Bool ?? false, when: f.date(from: t["updatedAt"] as? String ?? "") ?? .distantPast)
        }.sorted { $0.when > $1.when }
        return all.filter { !$0.settled } + all.filter(\.settled).prefix(6)
    }
    static func problem(_ r: Ran) -> String {
        if r.timedOut { return "T3 Code didn't answer in time." }
        let e = (r.err.trimmed.isEmpty ? r.out : r.err).trimmed
        return "T3 Code didn't take it. Is the app open? " + e.prefix(200)
    }
    /// The task goes in as input, never as part of the command, so nothing in it can be read as an option.
    static func start(_ p: Project, _ a: Account, _ model: String, _ task: String) async -> Ran { await run(cli, ["thread", "start", "--provider", a.id, "--model", model, "--json", p.id, "-"], timeout: 60, input: task, clean: true) }
    static func send(_ t: Thread, _ task: String) async -> Ran { await run(cli, ["thread", "send", "--json", t.id, "-"], timeout: 60, input: task, clean: true) }
    static func show(_ path: String) async -> Ran { await run(cli, ["app", path], timeout: 20, clean: true) }

    /// Asks which project, then which thread, then shows the whole task for a last OK.
    @MainActor static func hand(_ task: String, project guess: String, _ b: Brain) async -> String {
        let r = b.ronin; r.step("Looking at your T3 projects")
        var ps = projects(); guard !ps.isEmpty else { return "I could not read the project list from T3 Code." }
        let g = Mac.key((guess as NSString).lastPathComponent)
        if !g.isEmpty { let hit = { (p: Project) in [Mac.key(p.title), Mac.key((p.path as NSString).lastPathComponent)].contains { $0 == g || $0.contains(g) } }; ps = ps.filter(hit) + ps.filter { !hit($0) } }
        guard let pid = await r.choose("Which project?", ps.map { .init(id: $0.id, title: $0.title, note: ($0.path as NSString).abbreviatingWithTildeInPath) }), let p = ps.first(where: { $0.id == pid }) else { return Tools.no }
        let ts: [Thread]; do { ts = try await threads(p) } catch { return error.localizedDescription }
        let ago = RelativeDateTimeFormatter(), names = Dictionary(accounts().map { ($0.id, $0.name) }, uniquingKeysWith: { a, _ in a })
        func note(_ t: Thread) -> String { [t.waiting ? "waiting for your answer" : t.status == "running" ? "working now" : t.settled ? "settled" : t.status, names[t.account] ?? t.account, ago.localizedString(for: t.when, relativeTo: Date())].filter { !$0.isEmpty }.joined(separator: " · ") }
        let coder = account(r.cfg.coder) ?? accounts()[0], model = Claude.modelName(r.cfg.coderModel)
        guard let tid = await r.choose("Which thread in \(p.title)?", [.init(id: "new", title: "New thread", note: "\(coder.name) · \(model)")] + ts.map { .init(id: $0.id, title: $0.title, note: note($0)) }, detail: "The task: " + task.prefix(400) + (task.count > 400 ? "…" : "")) else { return Tools.no }
        let old = ts.first { $0.id == tid }; guard tid == "new" || old != nil else { return Tools.no }
        let how = old.map { "Thread: \($0.title)\nClaude: \(names[$0.account] ?? $0.account)" + ($0.waiting ? "\nThis thread is waiting for an answer, so your text becomes that answer." : $0.status == "running" ? "\nIt is busy, so this runs next." : "") } ?? "New thread\nClaude: \(coder.name), \(model)"
        guard await r.confirm("Send this to T3 Code?", "Project: \(p.title)\n\(how)\n\n\(task)") else { return Tools.no }
        if Task.isCancelled { return Tools.no }
        r.step("Sending it to T3 Code"); b.sawPrivate = true
        let done = old == nil ? await start(p, coder, r.cfg.coderModel, task) : await send(old!, task)
        guard done.code == 0 else { return problem(done) + (done.timedOut ? " It may still have arrived, so check T3 Code before sending again." : "") }
        if let id = old?.id ?? (((try? JSONSerialization.jsonObject(with: Data(done.out.utf8))) as? [String: Any])?["threadId"] as? String) { remember(id, p.title) }
        r.found([Hit(title: "Open \(p.title) in T3 Code", target: "t3app:" + p.path, note: old?.title ?? "New thread")])
        return "Sent to \(old.map { "the thread \"\($0.title)\"" } ?? "a new thread") in \(p.title). The work has only started. code_status shows how it is going, when the user asks."
    }

    // MARK: how it is going
    private static var note: URL { Config.memory.deletingLastPathComponent().appending(path: "t3-jobs.json") }
    private static func jobs() -> [[String]] { (try? JSONDecoder().decode([[String]].self, from: Data(contentsOf: note))) ?? [] }
    /// The last ten threads Ronin sent work to, newest first.
    private static func remember(_ id: String, _ project: String) { try? JSONEncoder().encode(Array(([[id, project]] + jobs().filter { $0.first != id }).prefix(10))).write(to: note, options: .atomic) }
    @MainActor static func status(_ project: String, _ b: Brain) async -> String {
        b.ronin.step("Looking at T3 Code"); var ids = jobs().filter { $0.count == 2 }.prefix(3).map { ($0[0], $0[1]) }
        let g = Mac.key(project)
        if !g.isEmpty {
            guard let p = projects().first(where: { Mac.key($0.title) == g }) ?? projects().first(where: { Mac.key($0.title).contains(g) || Mac.key(($0.path as NSString).lastPathComponent).contains(g) }) else { return "There is no project called \(project) in T3 Code." }
            do { ids = try await threads(p).prefix(1).map { ($0.id, p.title) } } catch { return error.localizedDescription }
        }
        guard !ids.isEmpty else { return g.isEmpty ? "You have not handed over any coding work yet. Give a project name to look at its newest thread." : "That project has no threads." }
        b.sawPrivate = true; var out: [String] = []
        for (id, name) in ids {
            let r = await run(cli, ["thread", "show", "--json", "--messages", "6", id], timeout: 20, cap: 4_000_000, clean: true)
            guard r.code == 0, let j = (try? JSONSerialization.jsonObject(with: Data(r.out.utf8))) as? [String: Any], let t = j["thread"] as? [String: Any] else { out.append("\(name): \(problem(r))"); continue }
            let s = t["status"] as? String ?? "", asks = (t["pendingRequestCount"] as? Int ?? 0) > 0
            let last = (j["messages"] as? [[String: Any]])?.last { $0["role"] as? String == "assistant" }?["text"] as? String ?? ""
            out.append("\(name), thread \"\(t["title"] as? String ?? "Untitled")\": " + (asks ? "waiting for the user's answer in T3 Code" : s == "running" ? "still working" : s == "completed" ? "finished its last turn" : s) + "." + (last.trimmed.isEmpty ? "" : "\nIt said last: " + last.trimmed.suffix(1500)))
        }
        return out.joined(separator: "\n\n")
    }
}
