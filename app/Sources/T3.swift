import Foundation
import SQLite3

/// Hands coding jobs to the T3 Code app through its own `t3` command. Reading its lists changes nothing there.
enum T3 {
    struct Account: Identifiable, Hashable, Sendable { var id: String, name: String, home: String? }
    struct Project: Sendable { var id: String, title: String, path: String }
    struct Thread: Sendable { var id: String, title: String, status: String, account: String, model: String, waiting: Bool, settled: Bool, when: Date }
    struct Trouble: LocalizedError { let text: String; var errorDescription: String? { text } }
    nonisolated(unsafe) static var cli = NSHomeDirectory() + "/.local/bin/t3"   // the test mode puts a stand-in here
    private static let data = Agents.home + "/.t3/userdata/"

    /// The Claudes set up in T3 Code. The first one has no name of its own there.
    @MainActor static func accounts() -> [Account] { pretend ?? Logins.more(.claude, accounts("claudeAgent", "Claude 1")) }
    nonisolated(unsafe) static var pretend: [Account]?   // the test mode puts made-up ones here
    /// The same for another program, such as "codex". Without T3 Code there is one account: the normal login of that program.
    static func accounts(_ driver: String, _ plain: String) -> [Account] {
        guard let d = FileManager.default.contents(atPath: data + "settings.json"), let j = (try? JSONSerialization.jsonObject(with: d)) as? [String: Any], let all = j["providerInstances"] as? [String: [String: Any]] else { return [Account(id: driver, name: plain, home: nil)] }
        let l = all.filter { $0.value["driver"] as? String == driver && $0.value["enabled"] as? Bool != false }.map { k, v in
            Account(id: k, name: v["displayName"] as? String ?? (k == driver ? plain : k), home: ((v["config"] as? [String: Any])?["homePath"] as? String).flatMap { $0.isEmpty ? nil : ($0 as NSString).expandingTildeInPath })
        }.sorted { $0.name < $1.name }
        return l.isEmpty ? [Account(id: driver, name: plain, home: nil)] : l
    }
    /// Everybody T3 Code can give a job to on this Mac: each Claude, ChatGPT, Antigravity, OpenCode, Grok and whatever else is set up there and signed in. Accounts added in Ronin are not among them, because T3 Code doesn't know those.
    struct Worker: Identifiable, Hashable, Sendable { var id: String, name: String, claude: Bool, models: [Model]; struct Model: Hashable, Sendable { var id: String, name: String } }
    static func workers() -> [Worker] {
        func json(_ p: String) -> [String: Any]? { FileManager.default.contents(atPath: p).flatMap { (try? JSONSerialization.jsonObject(with: $0)) as? [String: Any] } }
        guard let all = json(data + "settings.json")?["providerInstances"] as? [String: [String: Any]] else { return [] }
        let l = all.compactMap { id, v -> Worker? in
            guard v["enabled"] as? Bool != false, let driver = v["driver"] as? String, id.groups("^[A-Za-z0-9._-]+$") != nil, id.contains("/") == false else { return nil }
            let c = json(Agents.home + "/.t3/caches/\(id).json"), claude = driver == "claudeAgent"
            // T3 Code looks now and then whether each one is installed and signed in. Without that note only a Claude is taken on trust.
            if let c { guard c["status"] as? String != "error", c["installed"] as? Bool != false, (c["auth"] as? [String: Any])?["status"] as? String != "unauthenticated" else { return nil } } else if !claude { return nil }
            let m = (c?["models"] as? [[String: Any]] ?? []).sorted { $0["isDefault"] as? Bool == true && $1["isDefault"] as? Bool != true }.compactMap { x in (x["slug"] as? String).map { Worker.Model(id: $0, name: x["name"] as? String ?? $0) } }
            guard claude || !m.isEmpty else { return nil }
            return Worker(id: id, name: v["displayName"] as? String ?? (id == "claudeAgent" ? "Claude 1" : c?["displayName"] as? String ?? id), claude: claude, models: m)
        }
        return l.sorted { ($0.claude ? 0 : 1, $0.name) < ($1.claude ? 0 : 1, $1.name) }
    }
    /// A Claude gets the model picked in Settings; the others the one picked for them, or else their usual one.
    @MainActor static func model(_ w: Worker, _ cfg: Config) -> Worker.Model { w.claude ? .init(id: cfg.coderModel, name: Claude.modelName(cfg.coderModel)) : w.models.first { $0.id == cfg.coderModel } ?? w.models[0] }
    @MainActor static func account(_ id: String) -> Account? { accounts().first { $0.id == id } }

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
    /// How much work each project had in the last seven days, the most first. Helpers that agents started are not counted.
    static func week() -> String {
        var db: OpaquePointer?, q: OpaquePointer?, out: [String] = []
        guard sqlite3_open_v2(data + "statev2.sqlite", &db, SQLITE_OPEN_READONLY, nil) == SQLITE_OK else { sqlite3_close(db); return "I could not read the list of work from T3 Code." }
        defer { sqlite3_finalize(q); sqlite3_close(db) }; sqlite3_busy_timeout(db, 2000)
        let sql = "select coalesce(p.title,'No project'),count(*),count(distinct t.thread_id),max(r.requested_at) from orchestration_v2_projection_runs r join orchestration_v2_projection_threads t on t.thread_id=r.thread_id left join projection_projects p on p.project_id=t.project_id where r.requested_at>=? and t.deleted_at is null and case when json_valid(t.payload_json) then json_extract(t.payload_json,'$.lineage.parentThreadId') end is null group by t.project_id order by 2 desc"
        guard sqlite3_prepare_v2(db, sql, -1, &q, nil) == SQLITE_OK else { return "This version of T3 Code keeps its list in another way, so I can't count the work." }
        let from = (Date() - 7 * 86_400).formatted(.iso8601); sqlite3_bind_text(q, 1, from, -1, unsafeBitCast(-1, to: sqlite3_destructor_type.self))
        func s(_ i: Int32) -> String { sqlite3_column_text(q, i).map { String(cString: $0) } ?? "" }
        while sqlite3_step(q) == SQLITE_ROW { out.append("\(s(0)): \(s(1)) requests in \(s(2)) thread\(s(2) == "1" ? "" : "s"), the last on \(s(3).prefix(10))") }
        return out.isEmpty ? "No work in T3 Code in the last seven days." : "Work in T3 Code in the last seven days, the most first. This is the whole count, so answer from it:\n" + out.prefix(15).joined(separator: "\n")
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
    static func start(_ p: Project, _ a: Worker, _ model: String, _ task: String) async -> Ran { await run(cli, ["thread", "start", "--provider", a.id, "--model", model, "--json", p.id, "-"], timeout: 60, input: task, clean: true) }
    static func send(_ t: Thread, _ task: String) async -> Ran { await run(cli, ["thread", "send", "--json", t.id, "-"], timeout: 60, input: task, clean: true) }
    static func show(_ path: String) async -> Ran { await run(cli, ["app", path], timeout: 20, clean: true) }

    /// Asks which project, then which thread, then shows the whole task for a last OK.
    @MainActor static func hand(_ task: String, project guess: String, who: String = "", _ b: Brain) async -> String {
        let r = b.ronin; r.step("Looking at your T3 projects")
        var ps = projects(); guard !ps.isEmpty else { return "I could not read the project list from T3 Code." }
        let g = Mac.key((guess as NSString).lastPathComponent)
        if !g.isEmpty { let hit = { (p: Project) in [Mac.key(p.title), Mac.key((p.path as NSString).lastPathComponent)].contains { $0 == g || $0.contains(g) } }; ps = ps.filter(hit) + ps.filter { !hit($0) } }
        guard let pid = await r.choose("Which project?", ps.map { .init(id: $0.id, title: $0.title, note: ($0.path as NSString).abbreviatingWithTildeInPath) }), let p = ps.first(where: { $0.id == pid }) else { return Tools.no }
        let ts: [Thread]; do { ts = try await threads(p) } catch { return error.localizedDescription }
        let all = workers(); guard !all.isEmpty else { return "No program is signed in in T3 Code. Tell the user to set one up there first." }
        let ago = RelativeDateTimeFormatter(), names = Dictionary(all.map { ($0.id, $0.name) }, uniquingKeysWith: { a, _ in a })
        func note(_ t: Thread) -> String { [t.waiting ? "waiting for your answer" : t.status == "running" ? "working now" : t.settled ? "settled" : t.status, names[t.account] ?? t.account, ago.localizedString(for: t.when, relativeTo: Date())].filter { !$0.isEmpty }.joined(separator: " · ") }
        // "Give it to Antigravity": a name the user said decides, and one that isn't there is said and not replaced.
        let w = Mac.key(who), same = all.filter { Mac.key($0.name) == w || Mac.key($0.id) == w }, fit = w.isEmpty ? [] : !same.isEmpty ? same : all.filter { Mac.key($0.name).contains(w) || w.contains(Mac.key($0.name)) }, named = fit.count == 1 ? fit[0] : nil
        if !w.isEmpty, fit.isEmpty { return "\(who) is not signed in in T3 Code. There are: \(all.map(\.name).joined(separator: ", ")). Ask the user." }
        var coder = named ?? all.first { $0.id == b.coder?.account } ?? all.first { $0.id == r.cfg.coder } ?? all[0]
        guard let tid = await r.choose("Which thread in \(p.title)?", [.init(id: "new", title: "New thread", note: "\(coder.name) · \(model(coder, r.cfg).name)")] + ts.map { .init(id: $0.id, title: $0.title, note: note($0)) }, detail: "The task: " + task.prefix(400) + (task.count > 400 ? "…" : "")) else { return Tools.no }
        if tid == "new", named == nil, !all.contains(where: { $0.id == b.coder?.account }), r.cfg.coding == "ask" || fit.count > 1, all.count > 1 {
            guard let id = await r.choose("Who does it?", (fit.isEmpty ? all : fit).map { .init(id: $0.id, title: $0.name, note: model($0, r.cfg).name) }), let a = all.first(where: { $0.id == id }) else { return Tools.no }; coder = a
        }
        let old = ts.first { $0.id == tid }; guard tid == "new" || old != nil else { return Tools.no }
        let how = old.map { "Thread: \($0.title)\nDone by: \(names[$0.account] ?? $0.account)" + ($0.waiting ? "\nThis thread is waiting for an answer, so your text becomes that answer." : $0.status == "running" ? "\nIt is busy, so this runs next." : "") } ?? "New thread\nDone by: \(coder.name), \(model(coder, r.cfg).name)"
        guard await r.confirm("Send this to T3 Code?", "Project: \(p.title)\n\(how)\n\n\(task)") else { return Tools.no }
        if Task.isCancelled { return Tools.no }
        r.step("Sending it to T3 Code"); b.sawPrivate = true
        let done = old == nil ? await start(p, coder, model(coder, r.cfg).id, task) : await send(old!, task)
        guard done.code == 0 else { return problem(done) + (done.timedOut ? " It may still have arrived, so check T3 Code before sending again." : "") }
        if let id = old?.id ?? (((try? JSONSerialization.jsonObject(with: Data(done.out.utf8))) as? [String: Any])?["threadId"] as? String) { remember(id, p.title) }
        r.found([Hit(title: "Open \(p.title) in T3 Code", target: "t3app:" + p.path, note: old?.title ?? "New thread")])
        return "Sent to \(old.map { "the thread \"\($0.title)\"" } ?? "a new thread") in \(p.title). The work has only started. agents shows how it is going, when the user asks."
    }

    // MARK: what Ronin handed over
    private static var note: URL { Agents.notes.appending(path: "t3-jobs.json") }
    static func jobs() -> [[String]] { (try? JSONDecoder().decode([[String]].self, from: Data(contentsOf: note))) ?? [] }
    /// The last ten threads Ronin sent work to, newest first.
    static func remember(_ id: String, _ project: String) { try? JSONEncoder().encode(Array(([[id, project]] + jobs().filter { $0.first != id }).prefix(10))).write(to: note, options: .atomic) }
}
