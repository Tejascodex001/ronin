import CryptoKit
import Foundation

/// What can go wrong while talking to a connected service.
enum Snag: LocalizedError {
    case text(String)
    case sign(String), more(String)     // it wants a sign-in, or more rights: with what its WWW-Authenticate header said
    case said(Int, String, Any?)        // the service answered with an error of its own
    case status(Int, String)
    var errorDescription: String? {
        switch self {
        case .text(let t): t
        case .sign: "It wants you to sign in."
        case .more: "It wants more rights than it was given."
        case .said(_, let t, _): "It answered with an error: \(Clean.text(t, 300))"
        case .status(let c, let t): "It answered with error \(c)." + (t.isEmpty ? "" : " \(Clean.text(t, 200))")
        }
    }
}

/// Text from a service is outside text. Hidden characters that could turn a line around or hide words are taken out before anyone reads it.
enum Clean {
    static func text(_ s: String, _ max: Int = 4000) -> String {
        let t = String(String.UnicodeScalarView(s.unicodeScalars.prefix(max * 2).filter { c in
            c == "\n" || c == "\t" || !(c.properties.generalCategory == .control || c.properties.generalCategory == .format || c.properties.generalCategory == .privateUse || (0xE0000...0xE0FFF).contains(c.value)) })).trimmed
        return t.count > max ? t.prefix(max) + "…" : t
    }
    static func line(_ s: String, _ max: Int = 200) -> String { text(s.replacing(regex: "\\s+", with: " "), max) }
}

/// Gives up after `s` seconds. Being cut off by the user ends the work too.
func atMost<T>(_ s: Double, _ work: @escaping () async throws -> T) async throws -> T {
    try await withThrowingTaskGroup(of: T.self) { g in
        g.addTask { try await work() }
        g.addTask { try await Task.sleep(for: .seconds(s)); throw Snag.text("It took longer than \(Int(s)) second\(s == 1 ? "" : "s"), so I stopped waiting.") }
        defer { g.cancelAll() }; return try await g.next()!
    }
}

/// All web traffic to services and their sign-in pages goes through here: https only, no cookies, no caches, and never on to another address.
enum Road {
    static func local(_ h: String) -> Bool { ["localhost", "127.0.0.1", "::1", "[::1]"].contains(h.lowercased()) }
    /// https, or a server on this Mac.
    static func fine(_ u: URL?) -> Bool {
        guard let u, let h = u.host(), !h.isEmpty, u.user() == nil, u.password() == nil, u.fragment() == nil else { return false }
        return u.scheme?.lowercased() == "https" || u.scheme?.lowercased() == "http" && local(h)
    }
    /// An address that a server names. One on the internet has no business sending us to this Mac or the home network.
    static func fine(_ u: URL?, by s: URL) -> Bool {
        guard fine(u), let h = u?.host()?.lowercased() else { return false }
        return local(s.host() ?? "") || !(local(h) || h.hasSuffix(".local") || h.groups("^(?:0|10|127|169\\.254|192\\.168|172\\.(?:1[6-9]|2\\d|3[01]))\\.[\\d.]+$") != nil || h.contains(":") && h.groups("^\\[?(?:f[cd]|fe80|::)") != nil)
    }
    static func same(_ a: URL, _ b: URL) -> Bool {
        func port(_ u: URL) -> Int { u.port ?? (u.scheme?.lowercased() == "https" ? 443 : 80) }
        return a.scheme?.lowercased() == b.scheme?.lowercased() && a.host()?.lowercased() == b.host()?.lowercased() && port(a) == port(b)
    }
    /// A redirect is followed only once, only on the same server, and only when it keeps the request as it is. Everything else could carry a token away.
    private final class Stay: NSObject, URLSessionTaskDelegate, @unchecked Sendable {
        private let once = Once()
        func urlSession(_ s: URLSession, task: URLSessionTask, willPerformHTTPRedirection r: HTTPURLResponse, newRequest n: URLRequest) async -> URLRequest? {
            guard [307, 308].contains(r.statusCode), var q = task.originalRequest, let a = q.url, let b = n.url, Road.same(a, b), once.first() else { return nil }; q.url = b; return q
        }
    }
    private static let web: URLSession = {
        let c = URLSessionConfiguration.ephemeral; c.httpShouldSetCookies = false; c.httpCookieAcceptPolicy = .never; c.httpCookieStorage = nil; c.urlCache = nil; c.urlCredentialStorage = nil
        c.timeoutIntervalForRequest = 130; c.httpAdditionalHeaders = ["User-Agent": "Ronin"]; return URLSession(configuration: c)
    }()
    struct Reply { var status: Int, head: [String: String], body: Data
        var json: [String: Any]? { (try? JSONSerialization.jsonObject(with: body)) as? [String: Any] }
        var text: String { Clean.line(String(decoding: body.prefix(2000), as: UTF8.self), 200) } }
    private static func start(_ q: URLRequest) async throws -> (URLSession.AsyncBytes, Reply) {
        guard fine(q.url) else { throw Snag.text("The address must start with https://.") }
        do {
            let (b, r) = try await web.bytes(for: q, delegate: Stay()); guard let r = r as? HTTPURLResponse else { throw Snag.text("That is not a web server.") }
            var h: [String: String] = [:]; for (k, v) in r.allHeaderFields { h["\(k)".lowercased()] = "\(v)" }
            if (300..<400).contains(r.statusCode) { b.task.cancel(); throw Snag.text("It tried to send me on to another address. I don't follow that, because your sign-in could end up there.") }
            return (b, Reply(status: r.statusCode, head: h, body: Data()))
        } catch let e as URLError where e.code != .cancelled { throw Snag.text("I can't reach \(q.url?.host() ?? "it"): \(e.localizedDescription)") }
    }
    /// One small answer, such as a sign-in document.
    static func fetch(_ q: URLRequest, cap: Int = 400_000, seconds: Double = 15) async throws -> Reply {
        try await atMost(seconds) {
            var (b, r) = try await start(q); defer { b.task.cancel() }
            for try await x in b { r.body.append(x); if r.body.count > cap { throw Snag.text("The answer is too big.") } }; return r
        }
    }
    /// One MCP message and its answer, sent as JSON or as a stream of events. `heard` gets everything else the server says meanwhile.
    static func ask(_ q: URLRequest, id: Int?, cap: Int, heard: @escaping ([String: Any]) async -> Void) async throws -> (Reply, [String: Any]?) {
        var (b, r) = try await start(q); defer { b.task.cancel() }   // closing the stream is also how a server hears that the user cut Ronin off
        func mine(_ m: [String: Any]) -> Bool { m["method"] == nil && (m["id"] as? Int) == id && id != nil }
        guard r.head["content-type"]?.lowercased().contains("text/event-stream") == true, r.status < 300 else {
            for try await x in b { r.body.append(x); if r.body.count > cap { throw Snag.text("The answer is too big. Ask for less at once.") } }
            let j = try? JSONSerialization.jsonObject(with: r.body); if let l = j as? [[String: Any]] { return (r, l.first(where: mine)) }
            let m = j as? [String: Any]; return (r, m.flatMap { mine($0) || $0["error"] != nil && $0["jsonrpc"] != nil ? $0 : nil })
        }
        var line = Data(), data = Data(), n = 0
        for try await x in b {
            n += 1; if n > cap { throw Snag.text("The answer is too big. Ask for less at once.") }
            guard x == 10 else { line.append(x); continue }
            if line.last == 13 { line.removeLast() }
            if line.isEmpty {
                if let m = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] { if mine(m) { return (r, m) }; await heard(m) }; data = Data()
            } else if line.starts(with: Data("data:".utf8)) { if !data.isEmpty { data.append(10) }; data.append(line.dropFirst(5)) }
            line = Data()
        }
        throw Snag.text("It hung up before it answered.")
    }
}

/// A server that runs as a program on this Mac and talks over its input and output, one message in each line.
final class Program: @unchecked Sendable {
    private let p = Process(), lock = NSLock(), out = DispatchQueue(label: "ronin.connect.write"), errs = Buffer()
    private var feed: FileHandle?, rest = Data(), waits: [Int: CheckedContinuation<[String: Any], Error>] = [:], over = false
    var heard: (([String: Any]) -> Void)?
    var alive: Bool { p.isRunning && !lock.withLock { over } }
    var pid: Int32 { p.processIdentifier }

    /// No shell: the command is taken apart here, so nothing in it can start something else. Like every command he runs, it lives inside the wall, away from keys and system files.
    init(_ command: [String], _ env: [String: String], cap: Int) throws {
        guard let first = command.first, let exe = Program.find(first) else { throw Snag.text("I can't find the program \"\(command.first ?? "")\" on this Mac.") }
        let room = Config.dir.appending(path: "empty"); try? FileManager.default.createDirectory(at: room, withIntermediateDirectories: true)
        let i = Pipe(), o = Pipe(), e = Pipe(); p.executableURL = URL(filePath: "/usr/bin/sandbox-exec"); p.arguments = ["-p", Guard.profile(agreed: true), exe] + command.dropFirst(); p.currentDirectoryURL = room
        p.environment = cleanEnvironment().filter { $0.key != "SSH_AUTH_SOCK" }.merging(env) { $1 }; p.standardInput = i; p.standardOutput = o; p.standardError = e
        feed = i.fileHandleForWriting; _ = fcntl(i.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
        o.fileHandleForReading.readabilityHandler = { [weak self] h in let d = h.availableData; if d.isEmpty { h.readabilityHandler = nil; self?.fail("It stopped by itself.") } else { self?.take(d, cap) } }
        e.fileHandleForReading.readabilityHandler = { [errs] h in let d = h.availableData; if d.isEmpty { h.readabilityHandler = nil } else { errs.add(d, cap: 1000, tail: 1000) } }
        do { try p.run() } catch { throw Snag.text("It didn't start: \(error.localizedDescription)") }
    }
    static func find(_ s: String) -> String? {
        let s = NSString(string: s).expandingTildeInPath; if s.contains("/") { return FileManager.default.isExecutableFile(atPath: s) ? s : nil }
        return searchPath.components(separatedBy: ":").map { $0 + "/" + s }.first { FileManager.default.isExecutableFile(atPath: $0) }
    }
    /// Cuts a command line into words. Quotes and backslashes work, nothing else has a meaning. NAME=value in front becomes a setting for the program.
    static func words(_ s: String) -> (env: [String: String], command: [String])? {
        var l: [String] = [], w = "", open: Character?, any = false, skip = false
        for c in s { if skip { w.append(c); skip = false; any = true } else if c == "\\", open != "'" { skip = true } else if let q = open { if c == q { open = nil } else { w.append(c) } } else if c == "\"" || c == "'" { open = c; any = true } else if c.isWhitespace { if any { l.append(w) }; w = ""; any = false } else { w.append(c); any = true } }
        guard open == nil, !skip else { return nil }; if any { l.append(w) }
        var env: [String: String] = [:]; while let f = l.first, let g = f.groups("^([A-Za-z_][A-Za-z0-9_]*)=([\\s\\S]*)$") { env[g[1]] = g[2]; l.removeFirst() }
        return l.isEmpty ? nil : (env, l)
    }
    /// The last thing it complained about, for when it doesn't start.
    var complaint: String { Clean.line(String(errs.text.suffix(400)), 300) }

    func send(_ m: [String: Any]) {
        guard let d = try? JSONSerialization.data(withJSONObject: m, options: .withoutEscapingSlashes) else { return }
        out.async { [self] in try? lock.withLock { feed }?.write(contentsOf: d + Data([10])) }   // apart, because a program that doesn't read would hold everything up
    }
    func ask(_ id: Int, _ m: [String: Any]) async throws -> [String: Any] {
        try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { c in
                let bad = lock.withLock { () -> Bool in if over || Task.isCancelled { return true }; waits[id] = c; return false }
                if bad { c.resume(throwing: Task.isCancelled ? CancellationError() : Snag.text("It stopped by itself.")) } else { send(m) }
            }
        } onCancel: { if let c = lock.withLock({ waits.removeValue(forKey: id) }) { send(["jsonrpc": "2.0", "method": "notifications/cancelled", "params": ["requestId": id, "reason": "The user stopped it."]]); c.resume(throwing: CancellationError()) } }
    }
    private func take(_ d: Data, _ cap: Int) {
        rest.append(d)
        while let i = rest.firstIndex(of: 10) {
            let l = Data(rest[rest.startIndex..<i]); rest = Data(rest[(i + 1)...])
            guard let m = (try? JSONSerialization.jsonObject(with: l)) as? [String: Any] else { continue }
            if m["method"] == nil, let id = m["id"] as? Int, let c = lock.withLock({ waits.removeValue(forKey: id) }) { c.resume(returning: m) } else if m["method"] != nil { heard?(m) }
        }
        if rest.count > cap { rest = Data(); fail("The answer is too big. Ask for less at once."); stop() }
    }
    private func fail(_ why: String) {
        let l = lock.withLock { () -> [CheckedContinuation<[String: Any], Error>] in over = true; defer { waits = [:] }; return Array(waits.values) }
        l.forEach { $0.resume(throwing: Snag.text(why)) }
    }
    /// Ends it and everything it started.
    func stop() { let f = lock.withLock { () -> FileHandle? in defer { feed = nil }; return feed }; if p.processIdentifier > 1 { end(group: p.processIdentifier) }; try? f?.close(); fail("It was stopped.") }
}

/// One thing a service can do, as the service describes it. All of it is outside text.
struct Skill {
    var name: String, title: String, about: String, schema: [String: Any], hints: [String: Any]
    /// Changes when the service changes what this is, what it takes or how it is described.
    var print: String
    /// Arguments that also travel as a header, when the service asks for that.
    var heads: [(path: [String], name: String)] = []

    init?(_ j: [String: Any]) {
        guard let n = j["name"] as? String, !n.isEmpty, n.count <= 128, Clean.line(n) == n else { return nil }
        name = n; title = Clean.line(j["title"] as? String ?? "", 80); about = Clean.text(j["description"] as? String ?? "", 6000); schema = j["inputSchema"] as? [String: Any] ?? [:]; hints = j["annotations"] as? [String: Any] ?? [:]
        let core = j.filter { ["name", "title", "description", "inputSchema", "annotations"].contains($0.key) }
        guard let d = try? JSONSerialization.data(withJSONObject: core, options: .sortedKeys), d.count < 200_000 else { return nil }
        print = SHA256.hash(data: d).prefix(16).map { String(format: "%02x", $0) }.joined()
        func walk(_ s: [String: Any], _ path: [String]) {
            for (k, v) in s["properties"] as? [String: Any] ?? [:] { guard let v = v as? [String: Any] else { continue }
                if let h = v["x-mcp-header"] as? String, ["string", "integer", "boolean"].contains(v["type"] as? String ?? "") { heads.append((path + [k], h)) }; walk(v, path + [k]) }
        }
        func count(_ v: Any) -> Int { (v as? [String: Any])?.reduce(0) { $0 + ($1.key == "x-mcp-header" ? 1 : count($1.value)) } ?? (v as? [Any])?.reduce(0) { $0 + count($1) } ?? 0 }
        walk(schema, []); let all = heads.map { $0.name.lowercased() }
        // One that marks its headers in a way the rules don't allow is left out, as the rules say.
        guard count(schema) == heads.count, Set(all).count == all.count, heads.allSatisfy({ $0.name.groups("^[!#$%&'*+.^_`|~0-9A-Za-z-]+$") != nil }) else { return nil }
    }
    func extra(_ args: [String: Any]) -> [String: String] {
        var h: [String: String] = [:]
        for x in heads {
            var v: Any? = args; for k in x.path { v = (v as? [String: Any])?[k] }
            guard let v, !(v is NSNull) else { continue }
            h["Mcp-Param-" + x.name] = Skill.safe(v as? String ?? ((v as? NSNumber).map { CFGetTypeID($0) == CFBooleanGetTypeID() ? ($0.boolValue ? "true" : "false") : $0.stringValue } ?? ""))
        }
        return h
    }
    /// Text that can't stand in a header as it is travels as base64.
    static func safe(_ s: String) -> String {
        s.unicodeScalars.allSatisfy { $0.value >= 32 && $0.value < 127 } && s.trimmed == s && !(s.hasPrefix("=?base64?") && s.hasSuffix("?=")) ? s : "=?base64?\(Data(s.utf8).base64EncodedString())?="
    }
}

/// The talk with one service. Speaks today's MCP, where every message stands by itself, and the older one that starts with a greeting and may keep a session.
@MainActor final class Peer {
    static let version = "2026-07-28", older = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"], cap = 4_000_000
    private enum Era { case now, old(String) }
    let id: String
    var secret: Vault.Secret
    /// Called when the sign-in changed, so the new one is kept.
    var keep: (Vault.Secret) throws -> Void = { _ in }
    private(set) var skills: [Skill] = [], read = Date.distantPast
    private var era: Era?, session: String?, count = 0, program: Program?, idle: Task<Void, Never>?, opening: Task<Void, Error>?, renewing: Task<Void, Error>?
    /// How long a program may sit unused.
    static var rest = 300.0, wait = 120.0   // and how long one call may take
    typealias Question = (String, [String: Any]) async -> [String: Any]?
    /// Answers what the service asks in the middle of a call. Set for the length of that call.
    private var question: Question?
    init(_ i: String, _ s: Vault.Secret) { id = i; secret = s }

    var running: Int32? { program?.alive == true ? program?.pid : nil }
    func stop() {
        idle?.cancel(); program?.stop(); program = nil
        if let s = session, let u = secret.url.flatMap(URL.init(string:)), Road.fine(u) {   // tell an older server that its session is over
            var q = URLRequest(url: u); q.httpMethod = "DELETE"; q.setValue(s, forHTTPHeaderField: "Mcp-Session-Id"); if let t = secret.token { q.setValue("Bearer \(t)", forHTTPHeaderField: "Authorization") }
            Task { _ = try? await Road.fetch(q, seconds: 5) }
        }
        session = nil; era = nil
    }
    private func used() { idle?.cancel(); idle = Task { [weak self] in try? await Task.sleep(for: .seconds(Peer.rest)); if !Task.isCancelled { self?.stop() } } }

    // MARK: what it can do
    func list(fresh: Double = 600) async throws {
        guard Date().timeIntervalSince(read) > fresh else { return }
        var all: [Skill] = [], next: String?, seen: Set<String> = []
        repeat {
            let r = try await ask("tools/list", next.map { ["cursor": $0] } ?? [:], seconds: 30)
            all += (r["tools"] as? [[String: Any]] ?? []).compactMap(Skill.init); next = r["nextCursor"] as? String
        } while next.map { seen.insert($0).inserted } == true && seen.count < 20 && all.count < 1000
        var names: Set<String> = []; skills = all.filter { names.insert($0.name).inserted }; read = Date()
    }
    func use(_ s: Skill, _ args: [String: Any], question q: @escaping Question) async throws -> [String: Any] {
        question = q; defer { question = nil }; var p: [String: Any] = ["name": s.name, "arguments": args], s = s
        for turn in 0..<4 {
            var r: [String: Any]
            do { r = try await ask("tools/call", p, seconds: Peer.wait, more: s.extra(args)) } catch Snag.said(-32020, _, _) where turn == 0 {
                // It was turned away because its headers changed: look again, and send it once more.
                let old = s; try await list(fresh: 0); guard let n = skills.first(where: { $0.name == old.name }), n.about == old.about else { throw Snag.text("It just changed this tool. Look it up again.") }; s = n; continue
            }
            guard r["resultType"] as? String == "input_required" else { return r }
            var a: [String: Any] = [:]
            for (k, v) in r["inputRequests"] as? [String: Any] ?? [:] {
                guard let v = v as? [String: Any], let m = v["method"] as? String, let x = await q(m, v["params"] as? [String: Any] ?? [:]) else { throw Snag.text("It wants something from Ronin that he doesn't offer.") }; a[k] = x
            }
            p["inputResponses"] = a; p["requestState"] = r["requestState"]; r = [:]; try Task.checkCancellation()
        }
        throw Snag.text("It kept asking questions, so I stopped.")
    }

    // MARK: messages
    private static let me: [String: Any] = ["name": "Ronin", "version": "1"], can: [String: Any] = ["elicitation": ["form": [String: Any]()]]
    private func ask(_ method: String, _ p: [String: Any], seconds: Double, more: [String: String] = [:]) async throws -> [String: Any] {
        used(); defer { used() }
        if secret.command != nil, program?.alive != true { era = nil; session = nil }
        if era == nil {   // several questions at once share one greeting
            let t = opening ?? Task { try await self.open() }; opening = t; defer { opening = nil }; try await t.value
        }
        let had = session
        guard let now = era else { throw Snag.text("It was stopped.") }
        do { return try await raw(method, p, now, seconds, more) } catch Snag.status(404, _) where had != nil {
            // An older server forgot the session. It did nothing with the message, so it can be sent again after a new greeting.
            era = nil; session = nil; try await open(); guard let e = era else { throw Snag.text("It was stopped.") }; return try await raw(method, p, e, seconds, more)
        }
    }
    /// Finds out which MCP it speaks.
    private func open() async throws {
        func pick(_ l: [String]) throws { if l.contains(Peer.version) { era = .now } else if !l.contains(where: Peer.older.contains) { throw Snag.text("It speaks a version of MCP that Ronin doesn't know: \(Clean.line(l.joined(separator: ", "), 80)).") } }
        do { if let l = try await raw("server/discover", [:], .now, secret.command == nil ? 20 : 45, [:])["supportedVersions"] as? [String] { try pick(l) } } catch let e as Snag {
            switch e {
            case .said(-32022, _, let d): try pick((d as? [String: Any])?["supported"] as? [String] ?? [])
            case .said(-32020, _, _), .said(-32021, _, _), .sign, .more: throw e
            case .said: break
            case .status(let c, _): if c == 429 || c >= 500 && c != 501 { throw e }
            case .text: throw e
            }
        }
        if era != nil { return }
        let r = try await raw("initialize", ["protocolVersion": Peer.older[0], "capabilities": Peer.can, "clientInfo": Peer.me], .old(""), 30, [:]), v = r["protocolVersion"] as? String ?? ""
        guard Peer.older.contains(v) else { throw Snag.text("It speaks a version of MCP that Ronin doesn't know: \(Clean.line(v, 40)).") }
        era = .old(v); try await tell(["jsonrpc": "2.0", "method": "notifications/initialized"])
    }
    private func raw(_ method: String, _ p: [String: Any], _ era: Era, _ seconds: Double, _ more: [String: String]) async throws -> [String: Any] {
        count += 1; let n = count; var p = p
        if case .now = era { p["_meta"] = ["io.modelcontextprotocol/protocolVersion": Peer.version, "io.modelcontextprotocol/clientInfo": Peer.me, "io.modelcontextprotocol/clientCapabilities": Peer.can] }
        let m: [String: Any] = ["jsonrpc": "2.0", "id": n, "method": method, "params": p], answer: [String: Any]
        if let c = secret.command {
            if program?.alive != true {
                let x = try Program(c, secret.env ?? [:], cap: Peer.cap); program = x
                x.heard = { [weak self, weak x] m in Task { @MainActor [weak self, weak x] in if let a = await self?.heard(m) { x?.send(a) } } }
            }
            let x = program!
            do { answer = try await atMost(seconds) { try await x.ask(n, m) } } catch let e as Snag {
                // A program that says nothing to today's greeting may be an older one, so that is no reason to give up yet.
                if method == "server/discover", x.alive { throw Snag.said(-32601, "", nil) }
                if !x.alive { throw Snag.text(e.localizedDescription + (x.complaint.isEmpty ? "" : " It said: \(x.complaint)")) }; throw e
            }
        } else { answer = try await http(m, method, p, era, seconds, more, n) }
        if let e = answer["error"] as? [String: Any] { throw Snag.said(e["code"] as? Int ?? 0, e["message"] as? String ?? "", e["data"]) }
        guard let r = answer["result"] as? [String: Any] else { throw Snag.text("Its answer makes no sense.") }; return r
    }
    private func post(_ m: [String: Any], _ era: Era) throws -> URLRequest {
        guard let u = secret.url.flatMap(URL.init(string:)), Road.fine(u) else { throw Snag.text("The address must start with https://.") }
        var q = URLRequest(url: u); q.httpMethod = "POST"; q.httpBody = try JSONSerialization.data(withJSONObject: m, options: .withoutEscapingSlashes)
        q.setValue("application/json", forHTTPHeaderField: "Content-Type"); q.setValue("application/json, text/event-stream", forHTTPHeaderField: "Accept")
        switch era { case .now: q.setValue(Peer.version, forHTTPHeaderField: "MCP-Protocol-Version"); case .old(let v): if !v.isEmpty { q.setValue(v, forHTTPHeaderField: "MCP-Protocol-Version") } }
        if let s = session { q.setValue(s, forHTTPHeaderField: "Mcp-Session-Id") }
        if let t = secret.token { q.setValue("Bearer \(t)", forHTTPHeaderField: "Authorization") }; return q
    }
    private func http(_ m: [String: Any], _ method: String, _ p: [String: Any], _ era: Era, _ seconds: Double, _ more: [String: String], _ n: Int) async throws -> [String: Any] {
        if secret.refresh != nil, let e = secret.expires, e.timeIntervalSinceNow < 60 { try await renew(secret.token) }
        for turn in 0..<2 {
            var q = try post(m, era); let sent = secret.token
            if case .now = era { q.setValue(method, forHTTPHeaderField: "Mcp-Method"); if let x = p["name"] as? String { q.setValue(Skill.safe(x), forHTTPHeaderField: "Mcp-Name") }; for (k, v) in more { q.setValue(v, forHTTPHeaderField: k) } }
            let (r, a): (Road.Reply, [String: Any]?)
            do { (r, a) = try await atMost(seconds) { try await Road.ask(q, id: n, cap: Peer.cap) { [weak self] x in if let y = await self?.heard(x) { try? await self?.tell(y) } } } } catch {
                // An older server doesn't take a closed line for a stop, so it is told.
                if case .old(let v) = era, !v.isEmpty { let s = Task { try? await self.tell(["jsonrpc": "2.0", "method": "notifications/cancelled", "params": ["requestId": n, "reason": "The user stopped it."]]) }; _ = s }
                throw error
            }
            let why = r.head["www-authenticate"] ?? ""
            if r.status == 401 { if turn == 0, secret.refresh != nil { try await renew(sent); continue }; throw Snag.sign(why) }
            if r.status == 403, why.contains("insufficient_scope") { throw Snag.more(why) }
            if method == "initialize", let s = r.head["mcp-session-id"], s.count < 1000, s.unicodeScalars.allSatisfy({ $0.value > 32 && $0.value < 127 }) { session = s }
            if let a { return a }; if r.status >= 300 { throw Snag.status(r.status, r.text) }; throw Snag.text("Its answer makes no sense.")
        }
        throw Snag.sign("")
    }
    /// A message that needs no answer.
    private func tell(_ m: [String: Any]) async throws {
        if let x = program, secret.command != nil { return x.send(m) }
        guard let era else { return }; let q = try post(m, era); _ = try await Road.fetch(q, seconds: 15)
    }
    /// The service says something by itself: its tools changed, or, in older versions, it asks something back.
    private func heard(_ m: [String: Any]) async -> [String: Any]? {
        let what = m["method"] as? String ?? ""; if what == "notifications/tools/list_changed" { read = .distantPast }
        guard let n = m["id"] else { return nil }
        if what == "ping" { return ["jsonrpc": "2.0", "id": n, "result": [String: Any]()] }
        if let q = question, let a = await q(what, m["params"] as? [String: Any] ?? [:]) { return ["jsonrpc": "2.0", "id": n, "result": a] }
        return ["jsonrpc": "2.0", "id": n, "error": ["code": -32601, "message": "Not supported"] as [String: Any]]
    }
    /// Gets a new token. Two calls that both find the old one worn out share this, because many services take each refresh token only once.
    private func renew(_ worn: String?) async throws {
        if secret.token != worn { return }
        let t = renewing ?? Task { let s = try await Sign.refresh(self.secret); self.secret = s; try self.keep(s) }; renewing = t; defer { renewing = nil }; try await t.value
    }
    func forget() { read = .distantPast }
}
