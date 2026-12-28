import Foundation

/// ChatGPT as a brain, through OpenAI's own Codex program and the login it already has. Ronin never sees that login.
/// It runs as Codex's "app server", which can start a talk that has only the tools given to it. Codex's own shell and file tools stay off, so every Yes/No rule is the same as with the others.
@MainActor final class Codex {
    typealias Trouble = Claude.Trouble
    nonisolated(unsafe) static var fake: String?   // the test mode puts a stand-in here
    static var exe: String? { if let fake { return fake }; return (searchPath.components(separatedBy: ":") + ["/Applications/Codex.app/Contents/Resources", "/Applications/ChatGPT.app/Contents/Resources"]).map { $0 + "/codex" }.first { FileManager.default.isExecutableFile(atPath: $0) } }
    /// The accounts set up in T3 Code, or the one normal login, and those added in Settings.
    static func accounts() -> [Account] { Logins.more(.codex, T3.accounts("codex", "ChatGPT")) }

    private final class Turn {
        let words: AsyncThrowingStream<String, Error>, out: AsyncThrowingStream<String, Error>.Continuation, brain: Brain
        var tools: [Task<Void, Never>] = [], running = 0, item = "", id = ""
        init(_ b: Brain) { brain = b; (words, out) = AsyncThrowingStream.makeStream() }
    }
    private var p: Process?, input: FileHandle?, reader: Task<Void, Never>?, key = "", thread = "", idle: Task<Void, Never>?, errors = Buffer()
    private var turn: Turn?, heard = Date(), winding = false, name = "", count = 0, open: [Int: CheckedContinuation<[String: Any], Error>] = [:]
    var pid: Int32? { p?.isRunning == true ? p?.processIdentifier : nil }

    func quit() {
        idle?.cancel(); idle = nil; reader?.cancel(); reader = nil; try? input?.close(); input = nil; key = ""; thread = ""; winding = false
        if let t = turn { turn = nil; t.tools.forEach { $0.cancel() }; t.out.finish(throwing: CancellationError()) }
        let o = open; open = [:]; o.values.forEach { $0.resume(throwing: Trouble(text: "\(name.isEmpty ? "Codex" : name) stopped.")) }
        if let q = p, q.isRunning { q.terminate(); DispatchQueue.global().asyncAfter(deadline: .now() + 2) { if q.isRunning { kill(q.processIdentifier, SIGKILL) } } }
        p = nil
    }

    /// Whether there is a stronger brain it can hand a job to.
    var asks = false
    /// Answers one message. `earlier` is the talk so far, used only when a new session has to start.
    func ask(_ text: String, earlier: String, account: Account, model: String, system: String, brain: Brain, chunk: @escaping (String) -> Void) async throws {
        idle?.cancel()
        let since = Date(); while winding, pid != nil, Date().timeIntervalSince(since) < 4 { try await Task.sleep(for: .milliseconds(15)) }
        try Task.checkCancellation()
        let k = account.id + "|" + model + "|" + Connect.mark + (asks ? "|asks" : ""), fresh = k != key || pid == nil || winding || thread.isEmpty
        if fresh { quit(); do { try await start(account); try await begin(model, system); key = k } catch { quit(); throw error } }
        let f = DateFormatter(); f.dateFormat = "EEEE d MMMM yyyy, h:mm a"
        let t = Turn(brain); turn = t; heard = Date()
        let guardDog = Task { while !Task.isCancelled { try? await Task.sleep(for: .seconds(1)); if !Task.isCancelled, turn === t, t.running == 0, Date().timeIntervalSince(heard) > 120 { t.out.finish(throwing: Trouble(text: "\(account.name) went quiet, so I stopped waiting.")); return } } }
        defer { guardDog.cancel() }
        do {
            let said = "[Now: \(f.string(from: Date()))]\n" + (fresh && !earlier.isEmpty ? "[Earlier in this conversation]\n\(earlier)\n[New message]\n" : "") + text
            let r = try await call("turn/start", ["threadId": thread, "input": [["type": "text", "text": said]], "effort": "low"]); t.id = (r["turn"] as? [String: Any])?["id"] as? String ?? ""
            for try await c in t.words { try Task.checkCancellation(); chunk(c) }
            try Task.checkCancellation()
        } catch {
            if turn === t { if Task.isCancelled { interrupt() } else { quit() } }
            rest(); throw Task.isCancelled ? CancellationError() : error
        }
        rest()
    }
    private func rest() { idle?.cancel(); idle = Task { try? await Task.sleep(for: .seconds(120)); if !Task.isCancelled, turn == nil { quit() } } }
    /// Cuts the current answer off, including a tool that is still running.
    private func interrupt() {
        guard let t = turn else { return }; turn = nil; t.tools.forEach { $0.cancel() }; t.out.finish(); guard !t.id.isEmpty else { return quit() }
        winding = true; count += 1; send(["id": count, "method": "turn/interrupt", "params": ["threadId": thread, "turnId": t.id]])
    }

    /// Whether Codex is there and signed in, and which models this login may use. Costs nothing.
    static func look(_ a: Account) async -> (trouble: String?, models: [Wire.Model]) {
        let c = Codex(); defer { c.quit() }
        do {
            try await c.start(a); let r = try await c.call("model/list", [:])
            return (nil, (r["data"] as? [[String: Any]] ?? []).filter { $0["hidden"] as? Bool != true }.sorted { ($0["isDefault"] as? Bool ?? false) && !($1["isDefault"] as? Bool ?? false) }.compactMap { m in (m["model"] as? String).map { Wire.Model(id: $0, name: m["displayName"] as? String ?? $0, eyes: (m["inputModalities"] as? [String])?.contains("image")) } })
        } catch { return (error.localizedDescription, []) }
    }

    private func start(_ a: Account) async throws {
        guard let exe = Codex.exe else { throw Trouble(text: "Codex isn't installed on this Mac. Get it from OpenAI, sign in there once with your ChatGPT account, and try again.") }
        let room = Config.dir.appending(path: "empty"); try? FileManager.default.createDirectory(at: room, withIntermediateDirectories: true)
        let q = Process(), i = Pipe(), o = Pipe(), e = Pipe(), errs = Buffer(); errors = errs; name = a.name
        q.executableURL = URL(filePath: exe); q.currentDirectoryURL = room
        // The talk is fenced in below. These switch the same things off once more, for the whole program.
        q.arguments = ["app-server", "-c", "features.shell_tool=false", "-c", "web_search=\"disabled\"", "-c", "mcp_servers={}"]
        var env = cleanEnvironment(); if let h = a.home { env["CODEX_HOME"] = h }
        q.environment = env; q.standardInput = i; q.standardOutput = o; q.standardError = e
        let (s, c) = AsyncStream.makeStream(of: Data.self); let cut = Lines()
        o.fileHandleForReading.readabilityHandler = { h in let d = h.availableData; if d.isEmpty { h.readabilityHandler = nil; c.finish() } else { for l in cut.add(d) { c.yield(l) } } }
        e.fileHandleForReading.readabilityHandler = { h in let d = h.availableData; if d.isEmpty { h.readabilityHandler = nil } else { errs.add(d, cap: 4000) } }
        _ = fcntl(i.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
        try q.run(); p = q; input = i.fileHandleForWriting; heard = Date()
        reader = Task { [weak self] in
            for await d in s { guard let self, !Task.isCancelled else { return }; if let j = (try? JSONSerialization.jsonObject(with: d)) as? [String: Any] { self.take(j) } }
            try? await Task.sleep(for: .milliseconds(100)); guard let self, !Task.isCancelled else { return }
            let t = self.turn; self.turn = nil; t?.tools.forEach { $0.cancel() }; t?.out.finish(throwing: Trouble(text: "\(self.name) stopped without saying why.")); self.quit()
        }
        _ = try await call("initialize", ["clientInfo": ["name": "ronin_assistant", "title": "Ronin", "version": Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "1"], "capabilities": ["experimentalApi": true]]); send(["method": "initialized"])
        let who = try await call("account/read", [:]); guard who["account"] is [String: Any] else { throw Trouble(text: "Codex isn't signed in. Add your ChatGPT account in Settings, Brain, or type \"codex login\" in Terminal.") }
    }
    /// A fenced-in talk. An older Codex does not know the fence and would quietly hand out its shell, so first comes a request that only a Codex with the fence refuses.
    private func begin(_ model: String, _ system: String) async throws {
        var q: [String: Any] = ["cwd": Config.dir.appending(path: "empty").path, "ephemeral": true, "isolatedDynamicTools": true, "environments": [String](), "sandbox": "read-only", "approvalPolicy": "untrusted",
                                "dynamicTools": Tools.all.filter { asks || $0.name != "stronger_brain" }.map { t -> [String: Any] in var d = t.mcp; d["type"] = "function"; return d }]
        if !model.isEmpty { q["model"] = model }
        do { _ = try await call("thread/start", q); throw Trouble(text: "This Codex can't switch off its own tools, so I don't use it as a brain. Update Codex and try again.") } catch let e as Trouble { guard e.text.contains("isolated dynamic tools") else { throw e } }
        q["baseInstructions"] = system; q["developerInstructions"] = "Use only the tools you were given."
        let r = try await call("thread/start", q); guard let id = (r["thread"] as? [String: Any])?["id"] as? String else { throw Trouble(text: "Codex didn't start.") }; thread = id
    }
    private func send(_ o: [String: Any]) { if let d = try? JSONSerialization.data(withJSONObject: o) { try? input?.write(contentsOf: d + Data([10])) } }
    private func call(_ method: String, _ params: [String: Any]) async throws -> [String: Any] {
        count += 1; let n = count
        let late = Task { [weak self] in try? await Task.sleep(for: .seconds(30)); if !Task.isCancelled { self?.open.removeValue(forKey: n)?.resume(throwing: Trouble(text: "\(self?.name ?? "Codex") didn't answer in time.")) } }; defer { late.cancel() }
        return try await withCheckedThrowingContinuation { open[n] = $0; send(["id": n, "method": method, "params": params]) }
    }

    private func take(_ j: [String: Any]) {
        heard = Date(); let q = j["params"] as? [String: Any] ?? [:]
        guard let m = j["method"] as? String else {
            guard let n = j["id"] as? Int, let c = open.removeValue(forKey: n) else { return }
            if let e = j["error"] as? [String: Any] { c.resume(throwing: explain(e["message"] as? String ?? "")) } else { c.resume(returning: j["result"] as? [String: Any] ?? [:]) }; return
        }
        if let id = j["id"] { return asked(id, m, q) }
        switch m {
        case "item/agentMessage/delta":
            guard let t = turn, let w = q["delta"] as? String else { return }
            if let i = q["itemId"] as? String, i != t.item { if !t.item.isEmpty { t.out.yield("\n") }; t.item = i }; t.out.yield(w)
        case "item/started":
            // The second wall: if it ever starts something of its own, the program is ended at once.
            let kind = (q["item"] as? [String: Any])?["type"] as? String ?? ""
            if ["commandExecution", "fileChange", "mcpToolCall", "webSearch", "collabAgentToolCall", "imageGeneration", "imageView"].contains(kind) { breach() }
        case "turn/completed":
            let u = q["turn"] as? [String: Any] ?? [:]; if winding { winding = false; return }
            guard let t = turn else { return }; turn = nil
            if u["status"] as? String == "completed" { t.out.finish() } else { t.out.finish(throwing: explain((u["error"] as? [String: Any])?["message"] as? String ?? "")) }
        default: break
        }
    }
    private func breach() { let t = turn; turn = nil; t?.tools.forEach { $0.cancel() }; t?.out.finish(throwing: Trouble(text: "Codex tried to use a tool of its own, so I stopped it.")); quit() }
    private func explain(_ s: String) -> Trouble {
        if s.contains("isolated dynamic tools") { return Trouble(text: s) }
        let l = Keys.scrub(((try? JSONSerialization.jsonObject(with: Data(s.utf8))) as? [String: Any])?["detail"] as? String ?? s, nil)
        if l.groups("usage limit|quota|rate.?limit|\\b429\\b|credits") != nil { return Trouble(text: "\(name) has hit its usage limit. \(l.prefix(120))") }
        if l.groups("log ?in|logged out|sign ?in|unauthorized|\\b401\\b|token") != nil { return Trouble(text: "\(name) is signed out. Type \"codex login\" in Terminal to sign in again.") }
        return Trouble(text: "\(name) had a problem: \(l.trimmed.isEmpty ? "it stopped without saying why." : String(l.prefix(200)))")
    }
    /// Codex wants something from the app: one of Ronin's tools, or a permission, which it never gets.
    private func asked(_ id: Any, _ m: String, _ q: [String: Any]) {
        guard m == "item/tool/call" else {
            send(["id": id, "error": ["code": -32601, "message": "not supported"] as [String: Any]]); if m.contains("requestApproval") || m.hasSuffix("Approval") { breach() }; return
        }
        func answer(_ s: String, _ picture: Data? = nil) { send(["id": id, "result": ["success": true, "contentItems": [["type": "inputText", "text": String(s.prefix(Tools.room(q["tool"] as? String ?? "")))]] + (picture.map { [["type": "inputImage", "imageUrl": "data:image/jpeg;base64," + $0.base64EncodedString()]] } ?? [])] as [String: Any]]) }
        guard let t = turn else { return answer("Stopped by the user.") }
        t.out.yield("\n"); t.running += 1; t.brain.calling()
        let args = q["arguments"] as? String ?? (try? JSONSerialization.data(withJSONObject: q["arguments"] ?? [String: Any]())).map { String(decoding: $0, as: UTF8.self) } ?? "{}", before = t.tools.last, tool = q["tool"] as? String ?? ""
        // One at a time, so only one Yes/No card can ever be open, and apart from the reader, so a slow tool can be cut off.
        t.tools.append(Task { [weak self] in
            await before?.value
            let s = await Tools.call(tool, args, t.brain), pic = t.brain.picture; t.brain.picture = nil; t.running -= 1
            guard let self, self.turn === t, !Task.isCancelled else { return }
            if t.brain.next != nil { return t.out.finish(throwing: Switch.Handed()) }
            if let w = t.brain.between() { self.count += 1; self.send(["id": self.count, "method": "turn/steer", "params": ["threadId": self.thread, "expectedTurnId": t.id, "input": [["type": "text", "text": w]]] as [String: Any]]) }
            self.heard = Date(); answer(s, pic)
        })
    }
}
