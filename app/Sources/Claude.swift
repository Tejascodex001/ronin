import Foundation

/// Claude Code kept running in the background, using one of the accounts already signed in on this Mac. Ronin never sees that login.
/// It gets none of Claude Code's own tools, only Ronin's, so every Yes/No rule stays the same as with the others.
@MainActor final class Claude {
    struct Trouble: LocalizedError { let text: String; var errorDescription: String? { text } }
    nonisolated(unsafe) static var fake: String?   // the test mode puts a stand-in here
    static var exe: String { fake ?? ([NSHomeDirectory() + "/.local/bin"] + searchPath.components(separatedBy: ":")).map { $0 + "/claude" }.first { FileManager.default.isExecutableFile(atPath: $0) } ?? NSHomeDirectory() + "/.local/bin/claude" }
    static var here: Bool { FileManager.default.isExecutableFile(atPath: exe) }
    /// Shown until the program itself was asked, which knows the newest ones.
    static let models = [("claude-haiku-5-5", "Haiku 5.5, fastest"), ("claude-sonnet-5-6", "Sonnet 5.6"), ("claude-opus-5-6", "Opus 5.6"), ("claude-fable-5-2", "Fable 5.2")]
    static func modelName(_ id: String) -> String { models.first { $0.0 == id }?.1.components(separatedBy: ",")[0] ?? id }

    /// One message and its answer. Whatever arrives for an answer that was cut off is thrown away.
    private final class Turn {
        let words: AsyncThrowingStream<String, Error>, out: AsyncThrowingStream<String, Error>.Continuation, brain: Brain
        var picture: Data?, said: String?, tools: [Task<Void, Never>] = [], running = 0, any = false
        init(_ b: Brain, _ s: String) { brain = b; said = s; (words, out) = AsyncThrowingStream.makeStream() }
    }
    private var p: Process?, input: FileHandle?, reader: Task<Void, Never>?, key = "", idle: Task<Void, Never>?, errors = Buffer()
    private var turn: Turn?, heard = Date(), ready = false, winding = false, name = ""
    var pid: Int32? { p?.isRunning == true ? p?.processIdentifier : nil }

    func quit() {
        idle?.cancel(); idle = nil; reader?.cancel(); reader = nil; try? input?.close(); input = nil; key = ""; ready = false; winding = false
        if let t = turn { turn = nil; t.tools.forEach { $0.cancel() }; t.out.finish(throwing: CancellationError()) }
        if let q = p, q.isRunning { q.terminate(); DispatchQueue.global().asyncAfter(deadline: .now() + 2) { if q.isRunning { kill(q.processIdentifier, SIGKILL) } } }
        p = nil
    }

    /// Nothing was said in this session yet.
    private var blank = false
    /// Whether there is a stronger brain it can hand a job to.
    var asks = false
    /// Starts the session while the user is still talking. No question is asked, so it costs nothing; it saves most of a second.
    func wake(account: Account, model: String, effort: String, system: String) {
        let k = account.id + "|" + model + "|" + effort + "|" + Connect.mark + (asks ? "|asks" : ""); guard turn == nil, !winding else { return }
        if k != key || pid == nil { quit(); guard (try? start(account, model, effort, system)) != nil else { return }; key = k; blank = true; send(["type": "control_request", "request_id": "start", "request": ["subtype": "initialize"]]) }
        rest()
    }
    /// Answers one message. `earlier` is the talk so far, used only when a new session has to start.
    /// Cancelling the task cuts the answer off but keeps the session, so Claude still knows what was said and done.
    func ask(_ text: String, earlier: String, account: Account, model: String, effort: String = "low", system: String, brain: Brain, picture: Data? = nil, chunk: @escaping (String) -> Void) async throws {
        idle?.cancel()
        // The answer before this one was cut off: Claude needs a moment to put it down.
        let since = Date(), k = account.id + "|" + model + "|" + effort + "|" + Connect.mark + (asks ? "|asks" : ""); while winding, k == key, pid != nil, Date().timeIntervalSince(since) < 4 { try await Task.sleep(for: .milliseconds(15)) }
        try Task.checkCancellation()
        let early = blank && k == key && pid != nil && !winding, fresh = !early && (k != key || pid == nil || winding); blank = false; if fresh { quit(); try start(account, model, effort, system); key = k }
        let f = DateFormatter(); f.dateFormat = "EEEE d MMMM yyyy, h:mm a"
        let t = Turn(brain, "[Now: \(f.string(from: Date()))]\n" + ((fresh || early) && !earlier.isEmpty ? "[Earlier in this conversation]\n\(earlier)\n[New message]\n" : "") + text)
        t.picture = picture; turn = t; heard = Date()
        if fresh { send(["type": "control_request", "request_id": "start", "request": ["subtype": "initialize"]]) } else if ready { speak(t) }
        let guardDog = Task { while !Task.isCancelled { try? await Task.sleep(for: .seconds(1)); if !Task.isCancelled, turn === t, t.running == 0, Date().timeIntervalSince(heard) > 90 { t.out.finish(throwing: Trouble(text: "\(account.name) went quiet, so I stopped waiting.")); return } } }
        defer { guardDog.cancel() }
        do {
            for try await c in t.words { try Task.checkCancellation(); chunk(c) }
            try Task.checkCancellation()
        } catch {
            if turn === t { if Task.isCancelled { interrupt() } else { quit() } }
            rest(); throw Task.isCancelled ? CancellationError() : error
        }
        rest()
    }
    private func rest() { idle?.cancel(); idle = Task { try? await Task.sleep(for: .seconds(120)); if !Task.isCancelled, turn == nil { quit() } } }
    private func speak(_ t: Turn) {
        guard let s = t.said else { return }; t.said = nil; var c: Any = s; if let p = t.picture { c = [["type": "image", "source": ["type": "base64", "media_type": "image/jpeg", "data": p.base64EncodedString()]], ["type": "text", "text": s]] as [[String: Any]] }
        send(["type": "user", "message": ["role": "user", "content": c], "parent_tool_use_id": NSNull(), "session_id": ""])
    }
    /// Cuts the current answer off, including a tool that is still running.
    func interrupt() {
        guard let t = turn else { return }; turn = nil; t.tools.forEach { $0.cancel() }; t.out.finish()
        guard t.said == nil else { return }   // Claude never got the message, so there is nothing to stop
        winding = true; send(["type": "control_request", "request_id": "cut-\(UUID().uuidString)", "request": ["subtype": "interrupt"]])
    }
    static func explain(_ t: String, _ name: String) -> Trouble {
        if t.groups("log ?in|logged out|sign|authenticat|\\b401\\b|api key|oauth") != nil { return Trouble(text: "\(name) is signed out. Sign it in again, or pick another one in Settings, Brain.") }
        if t.groups("limit|quota|\\b429\\b") != nil { return Trouble(text: "\(name) has hit its usage limit. Pick another one in Settings, Brain. \(t.prefix(120))") }
        return Trouble(text: "\(name) had a problem: \(t.isEmpty ? "it stopped without saying why." : String(t.prefix(200)))")
    }

    /// Whether Claude Code is there and signed in, and which models this login may use. No question is asked, so it costs nothing.
    static func look(_ a: Account) async -> (trouble: String?, models: [Wire.Model]) {
        guard here else { return ("Claude Code isn't installed on this Mac.", []) }
        let s = await run(exe, ["auth", "status"], timeout: 15, clean: true, env: a.home.map { ["CLAUDE_CONFIG_DIR": $0] } ?? [:])
        if let j = (try? JSONSerialization.jsonObject(with: Data(s.out.utf8))) as? [String: Any], j["loggedIn"] as? Bool == false { return ("\(a.name) is signed out. Sign in under \"Your accounts\" in Settings, Brain, or type \"claude\" in Terminal.", []) }
        let r = await run(exe, ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--tools", "", "--strict-mcp-config", "--setting-sources", "", "--no-session-persistence"], cwd: FileManager.default.temporaryDirectory, timeout: 20, cap: 2_000_000,
                          input: #"{"type":"control_request","request_id":"look","request":{"subtype":"initialize"}}"# + "\n", clean: true, env: a.home.map { ["CLAUDE_CONFIG_DIR": $0] } ?? [:])
        for l in r.out.components(separatedBy: "\n") {
            guard let j = (try? JSONSerialization.jsonObject(with: Data(l.utf8))) as? [String: Any], let a = (j["response"] as? [String: Any])?["response"] as? [String: Any], let m = a["models"] as? [[String: Any]] else { continue }
            var seen: Set<String> = []; let l = m.compactMap { x -> Wire.Model? in guard x["value"] as? String != "default", let id = x["resolvedModel"] as? String ?? x["value"] as? String, seen.insert(id).inserted else { return nil }; return Wire.Model(id: id, name: x["displayName"] as? String ?? id, eyes: true) }
            return (nil, l)
        }
        return (r.err.trimmed.isEmpty ? nil : explain(r.err.trimmed, a.name).text, [])
    }
    private func start(_ a: Account, _ model: String, _ effort: String, _ system: String) throws {
        guard FileManager.default.isExecutableFile(atPath: Claude.exe) else { throw Trouble(text: "Claude Code isn't installed on this Mac. Get it from Anthropic, sign in there once, and try again.") }
        let room = Config.dir.appending(path: "empty"); try? FileManager.default.createDirectory(at: room, withIntermediateDirectories: true)
        let q = Process(), i = Pipe(), o = Pipe(), e = Pipe(), errs = Buffer(); errors = errs
        // What he knows about you is in there, so it goes by way of a file only you can read, gone again once Claude has it. A command line can be seen by every program.
        let words = Config.dir.appending(path: "words-for-claude-\(UUID().uuidString)"); guard FileManager.default.createFile(atPath: words.path, contents: Data(system.utf8), attributes: [.posixPermissions: 0o600]) else { throw Trouble(text: "I could not write to my own folder.") }
        q.executableURL = URL(filePath: Claude.exe); q.currentDirectoryURL = room
        q.arguments = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--tools", "", "--strict-mcp-config",
                       "--mcp-config", #"{"mcpServers":{"ronin":{"type":"sdk","name":"ronin"}}}"#, "--allowedTools", "mcp__ronin", "--setting-sources", "", "--no-session-persistence", "--disable-slash-commands",
                       "--effort", effort, "--model", model, "--system-prompt-file", words.path]
        var env = cleanEnvironment(); env["ENABLE_TOOL_SEARCH"] = "false"; env["MCP_TOOL_TIMEOUT"] = "3600000"   // you may take a while to answer a Yes/No card
        if let h = a.home { env["CLAUDE_CONFIG_DIR"] = h }   // the first account must have this unset
        q.environment = env; q.standardInput = i; q.standardOutput = o; q.standardError = e
        let (s, c) = AsyncStream.makeStream(of: Data.self); let cut = Lines()
        o.fileHandleForReading.readabilityHandler = { h in let d = h.availableData; if d.isEmpty { h.readabilityHandler = nil; c.finish() } else { for l in cut.add(d) { c.yield(l) } } }
        e.fileHandleForReading.readabilityHandler = { h in let d = h.availableData; if d.isEmpty { h.readabilityHandler = nil } else { errs.add(d, cap: 4000) } }
        _ = fcntl(i.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
        do { try q.run() } catch { try? FileManager.default.removeItem(at: words); throw error }; p = q; input = i.fileHandleForWriting; heard = Date(); name = a.name
        // Reads what Claude sends, in order, for as long as the session lives.
        reader = Task { [weak self] in
            defer { try? FileManager.default.removeItem(at: words) }
            for await d in s { try? FileManager.default.removeItem(at: words); guard let self, !Task.isCancelled else { return }; if let j = (try? JSONSerialization.jsonObject(with: d)) as? [String: Any] { self.take(j) } }
            try? await Task.sleep(for: .milliseconds(100)); guard let self, !Task.isCancelled else { return }
            let t = self.turn; self.turn = nil; self.quit(); t?.tools.forEach { $0.cancel() }; t?.out.finish(throwing: Claude.explain(errs.text.trimmed, a.name))
        }
    }
    private func send(_ o: [String: Any]) { if let d = try? JSONSerialization.data(withJSONObject: o) { try? input?.write(contentsOf: d + Data([10])) } }

    private func take(_ j: [String: Any]) {
        heard = Date()
        switch j["type"] as? String ?? "" {
        case "control_request": control(j)
        case "stream_event":
            if let t = turn, let x = (j["event"] as? [String: Any])?["delta"] as? [String: Any], x["type"] as? String == "text_delta", let w = x["text"] as? String { t.any = true; t.out.yield(w) }
        case "system" where j["subtype"] as? String == "api_retry": turn?.brain.ronin.step("\(name) doesn't answer, trying again\((j["attempt"] as? Int).map { " (\($0))" } ?? "")", quiet: true); Trail.add("  \(name) tries again: \("\(j["error_status"] ?? j["error"] ?? "")".prefix(80))")
        case "result":
            if winding { winding = false; return }
            guard let t = turn else { return }; turn = nil; let r = j["result"] as? String ?? ""
            if j["is_error"] as? Bool == true { t.out.finish(throwing: Claude.explain(r, name)); quit(); return }
            if !t.any { t.out.yield(r) }; t.out.finish()
        default: break
        }
    }
    private func control(_ j: [String: Any]) {
        let id = j["request_id"] ?? "", r = j["request"] as? [String: Any] ?? [:]
        guard r["subtype"] as? String == "mcp_message", let m = r["message"] as? [String: Any] else {
            return send(["type": "control_response", "response": ["subtype": "error", "request_id": id, "error": "not supported"] as [String: Any]])
        }
        func reply(_ x: [String: Any]) {
            let a: [String: Any] = ["mcp_response": ["jsonrpc": "2.0", "id": m["id"] ?? 0, "result": x] as [String: Any]]
            send(["type": "control_response", "response": ["subtype": "success", "request_id": id, "response": a] as [String: Any]])
        }
        let q = m["params"] as? [String: Any] ?? [:]
        switch m["method"] as? String ?? "" {
        case "initialize": reply(["protocolVersion": q["protocolVersion"] ?? "2025-06-18", "capabilities": ["tools": [String: Any]()], "serverInfo": ["name": "ronin", "version": "1"]])
        case "tools/list": reply(["tools": Tools.all.filter { asks || $0.name != "stronger_brain" }.map(\.mcp)]); ready = true; if let t = turn { speak(t) }
        case "tools/call":
            func answer(_ s: String, _ picture: Data? = nil) { reply(["content": [["type": "text", "text": String(s.prefix(Tools.room(q["name"] as? String ?? "")))]] + (picture.map { [["type": "image", "data": $0.base64EncodedString(), "mimeType": "image/jpeg"]] } ?? [])]) }
            guard let t = turn else { return answer("Stopped by the user.") }
            t.out.yield("\n"); t.running += 1; t.brain.calling()
            let args = (try? JSONSerialization.data(withJSONObject: q["arguments"] ?? [String: Any]())).map { String(decoding: $0, as: UTF8.self) } ?? "{}", before = t.tools.last, tool = q["name"] as? String ?? ""
            // One at a time, so only one Yes/No card can ever be open, and apart from the reader, so a slow tool can be cut off.
            t.tools.append(Task { [weak self] in
                await before?.value
                let s = await Tools.call(tool, args, t.brain), pic = t.brain.picture; t.brain.picture = nil; t.running -= 1
                guard let self, self.turn === t, !Task.isCancelled else { return }
                if t.brain.next != nil { return t.out.finish(throwing: Switch.Handed()) }
                // Sent before the tool's answer, so that Claude finds both at its next step.
                if let w = t.brain.between() { self.send(["type": "user", "message": ["role": "user", "content": w], "parent_tool_use_id": NSNull(), "session_id": ""]) }
                self.heard = Date(); answer(s, pic)
            })
        default: reply([:])
        }
    }
}

/// Cuts a stream of bytes into whole lines. Used from one queue only.
final class Lines: @unchecked Sendable {
    private var rest = Data()
    func add(_ d: Data) -> [Data] { rest.append(d); var out: [Data] = []; while let i = rest.firstIndex(of: 10) { out.append(Data(rest[rest.startIndex..<i])); rest = Data(rest[(i + 1)...]) }; return out }
}
