import Foundation

/// Runs commands for a job: in a folder, for as long as they need, with one question when the wall stopped something the user may want.
@MainActor enum Commands {
    /// The folder a command runs in. A file given there means the folder it is in.
    static func folder(_ s: String) -> URL? { if s.isEmpty { return URL(filePath: NSHomeDirectory()) }; var u = Mac.path(s); if !Mac.isFolder(u), Tools.exists(u) { u = u.deletingLastPathComponent() }; return Mac.isFolder(u) && !Mac.hiddenFromModel(u.path) ? u : nil }
    /// Models miscount long lists, so the number is given with it. Nothing for output that was cut or a few lines.
    static func counted(_ t: String) -> String { let n = t.split(separator: "\n").filter { !$0.allSatisfy(\.isWhitespace) }.count; return n > 9 && t.count < 9000 ? "\n(\(n) lines.)" : "" }
    static func run(_ a: Args, _ b: Brain) async -> String {
        let c = a.body("command"); guard let dir = folder(a.text("folder")) else { return "That folder isn't there." }
        if Servers.starts(c) { return "That starts a server that keeps running, so use local_server for it, with the same command and folder." }
        var agreed = false
        switch Guard.verdict(c) {
        case .block(let why): return "Blocked, because \(why). I never do that, even when asked. Tell the user, and don't look for a way around it."
        case .ask(let why):
            let p = Compose.project(c, dir)
            if !Compose.covered(p) { guard await b.ronin.confirm("Run this command?", "\(why)\n\n\(c)" + (p.map { "\nin \($0.path)\n\n\(Compose.note)" } ?? ""), always: true) else { return Tools.no }; Compose.agree(p) }; agreed = true
        case .run: guard await b.ronin.confirm("Run this command?", c, serious: !Tools.plain(c)) else { return Tools.no }
        }
        b.ronin.step("Running a command"); b.sawPrivate = true; b.sawOutside = true; Gate.begin(b); defer { Gate.end() }
        let t = Double(max(5, min(1800, a.int("seconds") ?? 60))), key = dir.path + "\n" + c, home = dir.path == NSHomeDirectory()
        var r = await Guard.run(c, agreed: agreed, folder: dir, seconds: t, project: Servers.agreed.contains(key) ? dir : nil)
        if !home, !Servers.agreed.contains(key), !Task.isCancelled, r.code != 0, let why = Guard.stopped(r.out) {
            guard await b.ronin.confirm("Run this with more access?", "\(why) Only while it runs, and only for this command.\n\n\(c)\nin \(dir.path)", always: true) else { return "Exit code \(r.code)\n\(r.out)\n(The user said no to giving it more access: \(why))" }
            Servers.agreed.insert(key); r = await Guard.run(c, agreed: agreed, folder: dir, seconds: t, project: dir)
        }
        return "Exit code \(r.code)" + (r.timedOut ? " (stopped after \(Int(t)) seconds. Give more with seconds if it needs longer)" : "") + (r.left ? " (it left something running in the background, which was ended. Use local_server for a server)" : "") + "\n" + (r.out.trimmed.isEmpty ? "(It printed nothing.)" : r.out + counted(r.out))
    }
}

/// Servers on this Mac for trying out websites and apps. Only this Mac can reach them, and they end with the job, the talk or Ronin.
@MainActor enum Servers {
    @MainActor final class One {
        let command: String, folder: URL, p = Process(), log = Buffer(), network: Bool; var ports: [Int] = [], job: Int, over = false
        init(_ c: String, _ f: URL, network n: Bool, job j: Int) { command = c; folder = f; network = n; job = j }
        var alive: Bool { p.isRunning || kill(-p.processIdentifier, 0) == 0 }
    }
    private(set) static var all: [One] = []
    /// What the user already said Yes to: folder and command.
    static var agreed: Set<String> = []
    /// Counts the answers, so stopping one ends only the servers it started.
    static var job = 0

    /// Commands everybody uses to start a server.
    static func starts(_ c: String) -> Bool {
        let at = "(?:^|[;&|(]|\\b(?:npx|bunx|exec|env|time|nohup)\\s(?:-\\S+\\s+)*)\\s*(?:\\w+=\\S*\\s+)*"
        return c.groups(at + "(?:(?:npm|pnpm|yarn|bun)\\s+(?:run\\s+)?(?:dev|start|serve|preview)\\b|(?:next|nuxt|astro|remix|gatsby|vercel|netlify)\\s+(?:dev|start|develop)\\b|vite(?:\\s+(?:dev|serve|preview|-\\S+))*\\s*(?:$|[;&|])|(?:serve|http-server|live-server|json-server|uvicorn|gunicorn|hypercorn)\\s|(?:serve|http-server|live-server)\\s*$|flask\\b.*\\brun\\b|(?:rails|jekyll|hugo|ng)\\s+(?:s|serve|server)\\b|streamlit\\s+run\\b|php\\s+(?:-\\S+\\s+)*-S\\b)") != nil || c.groups("\\bpython[\\d.]*\\s+(-\\w\\s+)*(-m\\s*http\\.server|-m\\s*(uvicorn|flask)\\b|\\S*manage\\.py\\s+runserver)") != nil
    }
    static func use(_ a: Args, _ b: Brain) async -> String {
        let port = a.int("port")
        switch a.text("action").lowercased() {
        case "start": return await start(a, port, b)
        case "log": guard let s = pick(a, port) else { return "No server is running." }; await check(s)
            return "\(s.alive ? "Running\(place(s))" : "It has stopped, exit code \(s.p.isRunning ? 0 : s.p.terminationStatus)"): \(s.command)\n" + tail(s, 9000)
        case "stop": guard let s = pick(a, port) else { return "No server is running." }; finish(s); return "Stopped: \(s.command)."
        default: return "action must be start, log or stop."
        }
    }
    private static func pick(_ a: Args, _ port: Int?) -> One? {
        let c = a.text("command"), f = a.text("folder").isEmpty ? nil : Mac.path(a.text("folder"))
        return all.last { (port == nil || $0.ports.contains(port!)) && (c.isEmpty || $0.command == c) && (f == nil || $0.folder == f) } ?? (port == nil ? all.last : nil)
    }
    private static func place(_ s: One) -> String { s.ports.isEmpty ? "" : " at " + s.ports.map { "http://localhost:\($0)" }.joined(separator: " and ") }
    private static func tail(_ s: One, _ n: Int) -> String { let t = s.log.text.replacing(regex: "\\x1B\\[[0-9;?]*[A-Za-z]", with: "").trimmed; return t.isEmpty ? "(It printed nothing.)" : String(t.suffix(n)) }

    private static func start(_ a: Args, _ port: Int?, _ b: Brain) async -> String {
        let c = a.body("command").trimmed, wide = c.groups("0\\.0\\.0\\.0|--host(?![=\\s]+(127|localhost))|\\s-H\\s+0") != nil, network = a.yes("network") || Overdrive.on && wide; guard !c.isEmpty else { return "Give the command that starts the server." }
        guard !a.text("folder").isEmpty, let dir = Commands.folder(a.text("folder")), dir.path != NSHomeDirectory() else { return "Give the project's folder." }
        all.removeAll { !$0.alive }
        if let s = all.last(where: { $0.command == c && $0.folder == dir && $0.network == network }) { await check(s); return "It is already running\(place(s)). Stop it first if it has to start again." }
        var why = ""
        switch Guard.verdict(c) {
        case .block(let w): return "Blocked, because \(w). I never do that, even when asked. Tell the user, and don't look for a way around it."
        case .ask(let w): if !w.contains("opens a port") { why = w + "\n" }
        case .run: break
        }
        if wide, !network { return "That would let other devices on the network in. Leave the host part out: only this Mac needs to reach it. If the user wants to open it on another device, such as their phone, give network true." }
        let key = dir.path + "\n" + c + (network ? "\nnetwork" : "")
        if !agreed.contains(key) || !why.isEmpty {
            guard await b.ronin.confirm(network ? "Start a server that others can reach?" : "Start this server?", "\(why)\(network ? "Any device on your network could open it while it runs." : "Only this Mac can reach it, and it stops with this talk.") It may read this folder's .env file.\n\n\(c)\nin \(dir.path)", serious: network, always: true) else { return Tools.no }; agreed.insert(key)
        }
        b.ronin.step("Starting a server"); b.sawPrivate = true; b.sawOutside = true
        let s = One(c, dir, network: network, job: job), pipe = Pipe(), log = s.log
        s.p.executableURL = URL(filePath: "/usr/bin/sandbox-exec"); s.p.arguments = ["-p", Overdrive.on ? Overdrive.profile(c) : Guard.profile(agreed: false, project: dir, online: true), "/bin/zsh", "-c", Guard.start + (Overdrive.on ? Overdrive.tame(c) : c)]; s.p.currentDirectoryURL = dir
        var env = cleanEnvironment(); env.merge(Guard.surroundings()) { $1 }; if Overdrive.on { env["RONIN_FREE"] = "1" }; env.merge(["BROWSER": "none", "FORCE_COLOR": "0", "NO_COLOR": "1"]) { $1 }; if let port { env["PORT"] = String(port) }
        if !network { env.merge(home()) { $1 } }
        s.p.environment = env; s.p.standardInput = FileHandle.nullDevice; s.p.standardOutput = pipe; s.p.standardError = pipe
        pipe.fileHandleForReading.readabilityHandler = { h in let d = h.availableData; if d.isEmpty { h.readabilityHandler = nil } else { log.add(d, cap: 6000, tail: 12_000) } }
        do { try s.p.run() } catch { return "It didn't start: \(error.localizedDescription)" }
        all.append(s); let t0 = Date(), wait = Double(max(5, min(180, a.int("seconds") ?? 30)))
        while Date().timeIntervalSince(t0) < wait {
            try? await Task.sleep(for: .milliseconds(300)); if Task.isCancelled { finish(s); return "Stopped by the user." }
            if !s.alive { all.removeAll { $0 === s }; return "It stopped right away, exit code \(s.p.terminationStatus)." + (s.log.text.groups("EADDRINUSE|address already in use") != nil ? " That port is already used by another program: choose another port." : "") + "\n" + tail(s, 6000) }
            await check(s); if s.over { return note(s) }
            if !s.ports.isEmpty { try? await Task.sleep(for: .milliseconds(400)); await check(s); if s.over { return note(s) }; watch(s); return "Running\(place(s)). It keeps running while you work; stop it with action stop when you are done.\n" + tail(s, 2500) }
        }
        watch(s); return "It is running, but has not opened a port after \(Int(wait)) seconds. Look again with action log.\n" + tail(s, 5000)
    }
    private static func note(_ s: One) -> String { "I stopped it, because it let every device on the network in. Set its host to 127.0.0.1 in the command or the code and start it again. Only if the user wants to open it on another device, give network true.\n" + tail(s, 1500) }
    /// Asks macOS which ports a server really has open, and to whom. One that lets the network in without a Yes is ended.
    static func check(_ s: One) async {
        guard s.alive else { return }; let l = [s.p.processIdentifier] + family(s.p.processIdentifier)
        let r = await run("/usr/sbin/lsof", ["-nP", "-a", "-iTCP", "-sTCP:LISTEN", "-p", l.map(String.init).joined(separator: ","), "-Fn"], timeout: 8)
        let open = r.out.components(separatedBy: "\n").filter { $0.hasPrefix("n") }.compactMap { x -> (String, Int)? in guard let g = x.groups("^n(.*):(\\d+)$"), let p = Int(g[2]) else { return nil }; return (g[1], p) }
        if !s.network, open.contains(where: { !["127.0.0.1", "[::1]", "localhost"].contains($0.0) }) { s.over = true; finish(s); return }
        let said = tail(s, 8000).groups("(?:localhost|127\\.0\\.0\\.1|\\[::1?\\]):(\\d{2,5})").flatMap { Int($0[1]) }
        if !open.isEmpty { s.ports = Array(Set(open.map(\.1))).sorted { ($0 == said ? 0 : 1, $0) < ($1 == said ? 0 : 1, $1) } }
    }
    private static func watch(_ s: One) { Task { while all.contains(where: { $0 === s }), s.alive { try? await Task.sleep(for: .seconds(10)); await check(s) } } }
    private static func finish(_ s: One) { end(group: s.p.processIdentifier); all.removeAll { $0 === s } }
    /// Ends the servers of one answer, or all of them. Says what it ended.
    @discardableResult static func stop(job j: Int? = nil) -> [String] { let l = all.filter { j == nil || $0.job == j }; l.forEach(finish); return l.map(\.command) }
    /// For when Ronin himself quits: nothing may be left, and there is no later.
    static func quit() { let l = all.map { $0.p.processIdentifier }.filter { $0 > 1 }; guard !l.isEmpty else { return }; let more = l.flatMap { family($0) }; l.forEach { kill(-$0, SIGTERM) }; more.forEach { kill($0, SIGTERM) }; usleep(400_000); l.forEach { kill(-$0, SIGKILL) }; more.forEach { kill($0, SIGKILL) }; all = [] }
    /// Is this a page of a server that runs here for Ronin?
    static func mine(_ u: URL) -> Bool { ["localhost", "127.0.0.1", "[::1]", "::1"].contains(u.host() ?? "") && all.contains { $0.ports.contains(u.port ?? 80) } }

    /// Most servers let every device in unless told otherwise. These two small files make node and python stay on this Mac by default.
    private static func home() -> [String: String] {
        let d = Guard.bin.appending(path: "home"), m = FileManager.default; try? m.createDirectory(at: d, withIntermediateDirectories: true)
        let js = """
        // Ronin: a server that names no address listens on this Mac only.
        const net = require('net'), listen = net.Server.prototype.listen, wide = h => !h || h === '0.0.0.0' || h === '::', me = '127.0.0.1';
        net.Server.prototype.listen = function (...a) {
          const f = a[0];
          if (a.length === 0) a = [0, me];
          else if (typeof f === 'function') a = [0, me, ...a];
          else if (f && typeof f === 'object') { if (f.port !== undefined && f.fd === undefined && !f._handle && wide(f.host)) a[0] = { ...f, host: me }; }
          else if (f == null || typeof f === 'number' || /^\\d+$/.test(f)) { if (typeof a[1] === 'string') { if (wide(a[1])) a[1] = me; } else a.splice(1, 0, me); }
          return listen.apply(this, a);
        };
        """, py = """
        # Ronin: a server that names no address listens on this Mac only.
        import socket
        _bind = socket.socket.bind
        def bind(self, address):
            if isinstance(address, tuple) and self.type == socket.SOCK_STREAM and address[0] in ("", "0.0.0.0", "::"):
                address = (("::1" if self.family == socket.AF_INET6 else "127.0.0.1"),) + tuple(address[1:])
            return _bind(self, address)
        socket.socket.bind = bind
        """
        for (n, t) in [("local.js", js), ("sitecustomize.py", py)] { let u = d.appending(path: n); if (try? String(contentsOf: u, encoding: .utf8)) != t { try? t.write(to: u, atomically: true, encoding: .utf8) } }
        return ["HOST": "127.0.0.1", "HOSTNAME": "127.0.0.1", "NODE_OPTIONS": "--require \"\(d.path)/local.js\"", "PYTHONPATH": d.path, "PYTHONDONTWRITEBYTECODE": "1"]
    }
}
