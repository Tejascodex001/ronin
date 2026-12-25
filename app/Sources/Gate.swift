import Foundation
import Network

/// The way out to the internet for commands. The sandbox closes the network for them, except to this small gate on this Mac.
/// It lets through the usual places for packages and code, sites the user named, and after one question a site it doesn't know.
/// So a command that was tricked can't quietly carry a file to a stranger, and an ordinary `npm install` notices nothing.
final class Gate: @unchecked Sendable {
    static let shared = Gate()
    private let q = DispatchQueue(label: "ronin.gate"), lock = NSLock()
    private var listener: NWListener?, port: UInt16 = 0, open = 0

    /// The port to use, or nil when it can't be opened; then commands simply have no network.
    func start() async -> UInt16? {
        if let p = lock.withLock({ port > 0 ? port : nil }) { return p }
        let t = NWParameters.tcp; t.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any); t.allowLocalEndpointReuse = true
        guard let l = try? NWListener(using: t) else { return nil }; let once = Once()
        l.newConnectionHandler = { [weak self] c in self?.take(c) }
        return await withCheckedContinuation { k in
            l.stateUpdateHandler = { [self] s in
                switch s {
                case .ready: let p = l.port?.rawValue ?? 0; lock.withLock { listener = l; port = p }; if once.first() { k.resume(returning: p > 0 ? p : nil) }
                case .failed, .cancelled: lock.withLock { listener = nil; port = 0 }; if once.first() { k.resume(returning: nil) }
                default: break
                }
            }
            l.start(queue: q)
        }
    }
    static func surroundings(_ port: UInt16) -> [String: String] {
        let u = "http://127.0.0.1:\(port)", no = "localhost,127.0.0.1,::1"
        return ["http_proxy": u, "https_proxy": u, "HTTP_PROXY": u, "HTTPS_PROXY": u, "ALL_PROXY": u, "all_proxy": u, "no_proxy": no, "NO_PROXY": no, "NODE_USE_ENV_PROXY": "1",
                "GIT_SSH_COMMAND": "ssh -o BatchMode=yes -o ProxyCommand='/usr/bin/nc -X connect -x 127.0.0.1:\(port) %h %p'"]
    }

    // MARK: one connection
    private func take(_ c: NWConnection) {
        guard lock.withLock({ if open >= 200 { return false }; open += 1; return true }) else { return c.cancel() }
        c.stateUpdateHandler = { [weak self] s in switch s { case .cancelled: self?.lock.withLock { self?.open -= 1 }; c.stateUpdateHandler = nil; case .failed: c.cancel(); default: break } }
        c.start(queue: q); head(c, Data())
    }
    private func head(_ c: NWConnection, _ had: Data) {
        c.receive(minimumIncompleteLength: 1, maximumLength: 16_384) { [weak self] d, _, over, e in
            guard let self else { return c.cancel() }; let all = had + (d ?? Data())
            if let r = all.range(of: Data("\r\n\r\n".utf8)) { return self.request(c, String(decoding: all[..<r.lowerBound], as: UTF8.self), all[r.upperBound...]) }
            if over || e != nil || all.count > 65_536 { return c.cancel() }; self.head(c, all)
        }
    }
    private func request(_ c: NWConnection, _ head: String, _ rest: Data) {
        var lines = head.components(separatedBy: "\r\n"); let one = lines[0].split(separator: " ").map(String.init); guard one.count == 3 else { return no(c, "400 Bad Request", "That is no request.") }
        let tunnel = one[0] == "CONNECT"; guard let u = URLComponents(string: tunnel ? "https://" + one[1] : one[1]), let h = Gate.tidy(u.host ?? "") else { return no(c, "400 Bad Request", "That is no address.") }
        guard tunnel || u.scheme == "http" else { return no(c, "400 Bad Request", "Only http goes this way.") }
        let to = u.port ?? (tunnel ? 443 : 80); guard let p = NWEndpoint.Port(rawValue: UInt16(clamping: to)), to > 0 else { return no(c, "400 Bad Request", "That is no port.") }
        var first = Data()
        if !tunnel {   // the same request, the way the site itself expects it, and only one for each connection
            var x = u; x.scheme = nil; x.host = nil; x.port = nil; x.user = nil; x.password = nil; let path = x.string ?? "/"
            lines[0] = "\(one[0]) \(path.isEmpty ? "/" : path) \(one[2])"
            lines = [lines[0]] + lines.dropFirst().filter { l in !["proxy-", "connection:", "host:"].contains { l.lowercased().hasPrefix($0) } } + ["Host: \(h)\(to == 80 ? "" : ":\(to)")", "Connection: close"]
            first = Data((lines.joined(separator: "\r\n") + "\r\n\r\n").utf8) + rest
        }
        Task { [first] in
            guard await Gate.may(h, to) else { return self.no(c, "403 Forbidden", "Ronin: this command may not talk to \(h). Read web pages with read_page, or tell the user.") }
            let s = NWConnection(host: NWEndpoint.Host(h), port: p, using: .tcp), once = Once()
            s.stateUpdateHandler = { st in
                switch st {
                case .ready:
                    guard once.first() else { return }
                    if tunnel { c.send(content: Data("HTTP/1.1 200 Connection established\r\n\r\n".utf8), completion: .contentProcessed { _ in }); if !rest.isEmpty { s.send(content: rest, completion: .contentProcessed { _ in }) } } else { s.send(content: first, completion: .contentProcessed { _ in }) }
                    self.pump(c, s); self.pump(s, c)
                // On a phone's hotspot the first way to a site is often closed and the next one opens a moment later.
                case .waiting: self.q.asyncAfter(deadline: .now() + 6) { if once.first() { self.no(c, "502 Bad Gateway", "\(h) can't be reached."); s.cancel() } }
                case .failed: if once.first() { self.no(c, "502 Bad Gateway", "\(h) can't be reached.") }; s.cancel()
                case .cancelled: s.stateUpdateHandler = nil
                default: break
                }
            }
            s.start(queue: self.q)
        }
    }
    private func pump(_ a: NWConnection, _ b: NWConnection) {
        a.receive(minimumIncompleteLength: 1, maximumLength: 262_144) { [weak self] d, _, over, e in
            let end = over || e != nil
            b.send(content: d, contentContext: end ? .finalMessage : .defaultMessage, isComplete: end, completion: .contentProcessed { x in
                if x != nil || e != nil { a.cancel(); b.cancel() } else if !end { self?.pump(a, b) } else { self?.half(a, b) }
            })
        }
    }
    /// One side is done. The other may still send, but not for ever.
    private func half(_ a: NWConnection, _ b: NWConnection) { q.asyncAfter(deadline: .now() + 20) { a.cancel(); b.cancel() } }
    private func no(_ c: NWConnection, _ code: String, _ why: String) {
        c.send(content: Data("HTTP/1.1 \(code)\r\nContent-Type: text/plain\r\nContent-Length: \(why.utf8.count + 1)\r\nConnection: close\r\n\r\n\(why)\n".utf8), contentContext: .finalMessage, isComplete: true, completion: .contentProcessed { _ in c.cancel() })
    }

    // MARK: who may be talked to
    static func tidy(_ h: String) -> String? { let t = h.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: "[].")); return t.count < 254 && t.groups("^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$|^[0-9a-f:]+$") != nil ? t : nil }
    /// Where packages, tools and code come from. The GitHub API is not in it: anybody can put a file there.
    static func usual(_ h: String, _ port: Int) -> Bool {
        if port == 22 { return ["github.com", "gitlab.com", "bitbucket.org"].contains(h) }; guard port == 443 || port == 80 else { return false }
        return places.contains(h)
    }
    private static let places: Set<String> = ["registry.npmjs.org", "registry.yarnpkg.com", "nodejs.org", "pypi.org", "files.pythonhosted.org", "crates.io", "index.crates.io", "static.crates.io", "static.rust-lang.org", "proxy.golang.org", "sum.golang.org", "go.dev", "dl.google.com", "rubygems.org", "index.rubygems.org",
        "repo.maven.apache.org", "repo1.maven.org", "plugins.gradle.org", "services.gradle.org", "maven.google.com", "repo.packagist.org", "packagist.org", "formulae.brew.sh", "swift.org", "download.swift.org", "cdn.playwright.dev", "bun.sh", "deno.land", "jsr.io",
        "github.com", "codeload.github.com", "raw.githubusercontent.com", "objects.githubusercontent.com", "release-assets.githubusercontent.com", "gitlab.com", "bitbucket.org"]
    @MainActor private static weak var brain: Brain?
    @MainActor private static var asked: [String: Task<Bool, Never>] = [:], last: Task<Bool, Never>?, running = 0
    @MainActor static func begin(_ b: Brain) { brain = b; running += 1 }
    @MainActor static func end() { running -= 1 }
    /// A new talk starts without the answers of the old one.
    @MainActor static func forget() { asked = [:]; last = nil }
    /// One question for each site in a talk, and one card at a time.
    @MainActor static func may(_ h: String, _ port: Int) async -> Bool {
        if Overdrive.on || usual(h, port) { return true }; guard running > 0, let b = brain else { return false }
        if [80, 443].contains(port), b.named(h) { return true }; let key = "\(h):\(port)"; if let t = asked[key] { return await t.value }
        let before = last
        let t = Task { @MainActor in _ = await before?.value; return await b.ronin.confirm("Let commands talk to \(h)?", "A command wants to reach \(h)\([80, 443].contains(port) ? "" : ", port \(port)"). Say yes only if you know this site: a command can also send things there.", always: true) }
        asked[key] = t; last = t; return await t.value
    }
}
