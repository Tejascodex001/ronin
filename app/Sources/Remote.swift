import AppKit
import Combine
import CryptoKit
import IOKit.pwr_mgt
import Network

/// Your phone as a remote control. The phone talks straight to this Mac over Tailscale; there is no server of anybody in between.
///
/// Who gets in: he listens only on this Mac's Tailscale address, and only while the switch in Settings is on. Being in the same Tailscale network is not enough.
/// A phone needs a key of its own. It gets one with a code that is shown in Settings, works once and only for five minutes. The Mac keeps just a print of the key.
/// The way there is encrypted by Tailscale itself, so plain http is fine on it.
@MainActor final class Remote: ObservableObject {
    static let shared = Remote()
    struct Device: Codable, Identifiable { var id: String, name: String, print: String, added: Date, seen: Date }
    struct Kept: Codable { var on = false, awake = false, port: UInt16 = 47610, devices: [Device] = [] }
    struct Code { let text: String, until: Date; var tries = 0 }
    @Published private(set) var kept = Kept()
    /// Where he listens right now, "100.x.y.z:47610".
    @Published private(set) var place: String?
    @Published private(set) var trouble = ""
    @Published private(set) var code: Code?
    /// The phone that was connected last with the code on the screen.
    @Published private(set) var fresh: String?

    private weak var r: Ronin?
    private var folder = Config.dir, only: (ip: String, port: UInt16)?   // `only`: for the tests
    private var listener: NWListener?, aim: String?, path: NWPathMonitor?, watch: AnyCancellable?, beat: Timer?, lines: [ObjectIdentifier: Line] = [:], due = false, awake: IOPMAssertionID?
    private var recent: [String] = []
    private static let life: TimeInterval = 30 * 86400, most = 40, body = 32 * 1024
    private var file: URL { folder.appending(path: "remote.json") }

    // MARK: on and off
    func start(_ r: Ronin) {
        self.r = r; if let d = try? Data(contentsOf: file), let k = try? JSONDecoder().decode(Kept.self, from: d) { kept = k }
        watch = r.objectWillChange.sink { [weak self] in self?.soon() }
        // Tailscale comes and goes, and so does its address.
        let p = NWPathMonitor(); p.pathUpdateHandler = { [weak self] _ in MainActor.assumeIsolated { self?.settle() } }; p.start(queue: .main); path = p
        beat = Timer.scheduledTimer(withTimeInterval: 15, repeats: true) { [weak self] _ in MainActor.assumeIsolated { self?.pulse() } }
        settle()
    }
    func turn(_ on: Bool) { kept.on = on; if !on { code = nil }; save(); settle() }
    func keepAwake(_ on: Bool) { kept.awake = on; save(); settle() }
    func remove(_ id: String) { kept.devices.removeAll { $0.id == id }; save(); for l in lines.values where l.device == id { drop(l) } }
    func quit() { listener?.cancel(); listener = nil; for l in lines.values { l.c.cancel() }; lines = [:]; rest(false) }
    private func save() {
        guard only == nil || folder != Config.dir else { return }; Config.lock()
        let e = JSONEncoder(); e.outputFormatting = [.prettyPrinted, .sortedKeys]; guard let d = try? e.encode(kept) else { return }
        try? d.write(to: file, options: .atomic); try? FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: file.path)
    }
    /// Listens where he should, and nowhere else.
    private func settle() {
        rest(kept.on && (kept.awake || r?.far == true && r?.working == true))
        let ip = kept.on ? only?.ip ?? Remote.tailnet() : nil, port = only?.port ?? kept.port, want = ip.map { "\($0):\(port)" }
        if want == nil { trouble = kept.on ? "Tailscale isn't connected on this Mac. Open Tailscale and sign in, then this starts by itself." : "" }
        if want == aim, listener != nil || want == nil { return }   // it is there, or on its way
        listener?.cancel(); listener = nil; place = nil; aim = want; for l in lines.values { drop(l) }
        guard let ip, let want, let n = NWEndpoint.Port(rawValue: port), let a = IPv4Address(ip) else { return }
        let t = NWParameters.tcp; t.requiredLocalEndpoint = .hostPort(host: .ipv4(a), port: n); t.allowLocalEndpointReuse = true; t.includePeerToPeer = false
        guard let l = try? NWListener(using: t) else { trouble = "macOS didn't let me listen on \(want)."; return }
        l.newConnectionHandler = { [weak self] c in MainActor.assumeIsolated { self?.take(c) } }
        l.stateUpdateHandler = { [weak self, weak l] s in MainActor.assumeIsolated {
            guard let self, let l, self.listener === l else { return }
            switch s {
            case .ready: self.place = want; self.trouble = ""
            case .failed(let e), .waiting(let e): l.cancel(); self.listener = nil; self.place = nil; self.trouble = e == .posix(.EADDRINUSE) ? "Another program on this Mac uses port \(port)." : "I can't listen for your phone: \(e.localizedDescription)"   // the next beat tries again
            default: break
            }
        } }
        listener = l; l.start(queue: .main)
    }
    /// Every 15 seconds: a sign of life for the phones, and another look at whether all is well.
    private func pulse() {
        if let c = code, c.until < Date() { code = nil }
        settle(); for l in lines.values { if l.streaming { if l.dirty == nil, !l.sending { write(l, Data("\n".utf8)) } } else if Date().timeIntervalSince(l.born) > 12 { drop(l) } }
    }
    private func rest(_ up: Bool) {
        if up, awake == nil { var i = IOPMAssertionID(0); if IOPMAssertionCreateWithName(kIOPMAssertPreventUserIdleSystemSleep as CFString, IOPMAssertionLevel(kIOPMAssertionLevelOn), "Ronin listens for your phone" as CFString, &i) == kIOReturnSuccess { awake = i } }
        else if !up, let i = awake { IOPMAssertionRelease(i); awake = nil }
    }
    /// This Mac's own Tailscale address. Other networks use numbers from the same range, so the interface must also carry Tailscale's own kind of IPv6 address.
    nonisolated static func tailnet() -> String? {
        var head: UnsafeMutablePointer<ifaddrs>?; guard getifaddrs(&head) == 0 else { return nil }; defer { freeifaddrs(head) }
        var four: [String: String] = [:], six: Set<String> = []
        for p in sequence(first: head, next: { $0?.pointee.ifa_next }).compactMap({ $0 }) {
            guard let s = p.pointee.ifa_addr, p.pointee.ifa_flags & UInt32(IFF_UP) != 0 else { continue }; let name = String(cString: p.pointee.ifa_name)
            var h = [CChar](repeating: 0, count: Int(NI_MAXHOST)); guard [AF_INET, AF_INET6].contains(Int32(s.pointee.sa_family)), getnameinfo(s, socklen_t(s.pointee.sa_len), &h, socklen_t(h.count), nil, 0, NI_NUMERICHOST) == 0 else { continue }
            let a = String(cString: h); if s.pointee.sa_family == UInt8(AF_INET) { if inside(a) { four[name] = a } } else if a.lowercased().hasPrefix("fd7a:115c:a1e0:") { six.insert(name) }
        }
        return four.first { six.contains($0.key) }?.value
    }
    /// 100.64.0.0/10, the range Tailscale gives out.
    nonisolated static func inside(_ a: String) -> Bool { guard let b = IPv4Address(a)?.rawValue else { return false }; return b[b.startIndex] == 100 && b[b.startIndex + 1] & 0xC0 == 64 }

    // MARK: letting a phone in
    /// Letters and digits that can't be mixed up, 60 bits of chance.
    func newCode() { fresh = nil; let a = Array("23456789ABCDEFGHJKLMNPQRSTUVWXYZ"); code = Code(text: String(Remote.chance(12).map { a[Int($0 & 31)] }), until: Date() + 300) }
    func endCode() { code = nil; fresh = nil }
    /// What the picture says. The code stands behind the #, so no browser sends it anywhere by itself.
    var link: String? { place.flatMap { p in code.map { "http://\(p)/#\($0.text)" } } }
    private static func chance(_ n: Int) -> Data { var g = SystemRandomNumberGenerator(); return Data((0..<n).map { _ in UInt8.random(in: 0...255, using: &g) }) }
    private static func hex(_ d: some Sequence<UInt8>) -> String { d.map { String(format: "%02x", $0) }.joined() }
    private static func bytes(_ s: String) -> Data { var d = Data(), i = s.startIndex; while let j = s.index(i, offsetBy: 2, limitedBy: s.endIndex), i < j { d.append(UInt8(s[i..<j], radix: 16) ?? 0); i = j }; return d }
    /// Takes the same time whether the first letter is wrong or the last.
    private static func same(_ a: String, _ b: String) -> Bool { let x = Array(a.utf8), y = Array(b.utf8); return x.count == y.count && zip(x, y).reduce(0) { $0 | ($1.0 ^ $1.1) } == 0 }
    private func pair(_ j: [String: Any]) -> Answer {
        guard let c = code, c.until > Date() else { return .no(403, "There is no code open. On the Mac, open Ronin's Settings, Phone, and press Connect a phone.") }
        let said = (j["code"] as? String ?? "").uppercased().filter { $0.isLetter || $0.isNumber }
        guard Remote.same(said, c.text) else {
            code?.tries += 1; if c.tries >= 6 { code = nil; Trail.add("PHONE too many wrong codes, the code is gone") }
            return .no(403, "That code isn't right.")
        }
        guard kept.devices.count < 12 else { return .no(403, "Twelve phones are connected already. Remove one in Settings, Phone.") }
        let name = String((j["name"] as? String ?? "").unicodeScalars.filter { !CharacterSet.controlCharacters.contains($0) }.map(Character.init)).trimmed.prefix(40), secret = Remote.hex(Remote.chance(32))
        let d = Device(id: Remote.hex(Remote.chance(8)), name: name.isEmpty ? "Phone" : String(name), print: Remote.hex(SHA256.hash(data: Data(secret.utf8))), added: Date(), seen: Date())
        code = nil; kept.devices.append(d); save(); fresh = d.name; Trail.add("PHONE connected: \(d.name)")
        return .ok(["key": "\(d.id).\(secret)", "mac": Remote.mac])
    }
    private static let mac = Host.current().localizedName ?? "Mac"
    /// The phone asks for this before it shows its key, so a stranger at the same address can't collect it. The address is part of the answer, so it can't be passed on from another one either.
    private func hello(_ j: [String: Any]) -> Answer {
        guard let id = j["id"] as? String, let n = j["nonce"] as? String, (16...128).contains(n.count), let d = kept.devices.first(where: { $0.id == id }), let place else { return .no(404, "I don't know this phone.") }
        return .ok(["proof": Remote.hex(HMAC<SHA256>.authenticationCode(for: Data("\(n)|\(place)".utf8), using: SymmetricKey(data: Remote.bytes(d.print)))), "mac": Remote.mac])
    }
    /// The phone this key belongs to. A phone that wasn't used for 30 days has to be connected again.
    private func owner(_ h: String?) -> Device? {
        guard let p = h?.components(separatedBy: " "), p.count == 2, p[0] == "Bearer", let dot = p[1].firstIndex(of: ".") else { return nil }
        let id = p[1][..<dot], print = Remote.hex(SHA256.hash(data: Data(p[1][p[1].index(after: dot)...].utf8)))
        guard let i = kept.devices.firstIndex(where: { $0.id == id }), Remote.same(print, kept.devices[i].print) else { return nil }
        guard Date().timeIntervalSince(kept.devices[i].seen) < Remote.life else { remove(kept.devices[i].id); return nil }
        if Date().timeIntervalSince(kept.devices[i].seen) > 600 { kept.devices[i].seen = Date(); save() }
        return kept.devices[i]
    }

    // MARK: what a phone may do
    /// The same as you at the panel: say something, stop, Yes, No, choose. Settings stay on the Mac.
    private func act(_ j: [String: Any], _ d: Device) -> Answer {
        guard let r, let key = j["key"] as? String, (8...64).contains(key.count) else { return .no(400, "That isn't a message I know.") }
        // A phone on a bad line sends twice. The job is done once.
        if recent.contains(d.id + key) { return .ok([:]) }
        let about = j["about"] as? String ?? "", open = r.ask?.id.uuidString ?? r.choice?.id.uuidString
        // "Yes" counts only for the question the phone was showing, never for one that came up meanwhile.
        let old = Answer.no(409, "That question is gone. Look at what he asks now.")
        switch j["do"] as? String {
        case "say":
            let t = (j["text"] as? String ?? "").trimmed; guard !t.isEmpty, t.count <= 8000 else { return .no(400, t.isEmpty ? "There was no text." : "That is too long. 8000 letters at most.") }
            if let open, open != about { return old }
            Trail.add("PHONE \(d.name):"); r.handle(t, far: true)
        case "stop": Trail.add("PHONE \(d.name): stop"); r.stop()
        case "yes", "no": guard let a = r.ask, a.id.uuidString == about else { return old }; Trail.add("PHONE \(d.name): \(j["do"] as? String ?? "") to \(a.title)"); r.decide(j["do"] as? String == "yes")
        case "pick": guard let c = r.choice, c.id.uuidString == about else { return old }; let id = j["id"] as? String; guard id == nil || c.options.contains(where: { $0.id == id }) else { return .no(400, "That isn't in the list.") }; r.pick(id)
        default: return .no(400, "That isn't a message I know.")
        }
        recent.append(d.id + key); if recent.count > 200 { recent.removeFirst(100) }; soon(); return .ok([:])
    }

    // MARK: what a phone sees
    private struct Turn { var n = 0, you = "", reply = "", by = "", steps: [String] = [], hits: [String] = []
        var json: [String: Any] { ["n": n, "you": you, "reply": reply, "by": by, "steps": steps, "hits": hits] } }
    private var now = Turn(), past: [Turn] = []
    /// "Clear the chat": the phones forget it too.
    func forget() { past = []; for l in lines.values where l.streaming { send(l, whole: true) } }
    /// He changes many times a second while an answer streams in. The phone gets the newest state at most eight times a second.
    private func soon() { guard !due, kept.on else { return }; due = true; Task { try? await Task.sleep(for: .milliseconds(120)); due = false; look(); settle() } }
    private func look() {
        guard let r else { return }
        if r.turn != now.n { if now.n > 0 { past.append(now); if past.count > 20 { past.removeFirst() } }; now = Turn(n: r.turn) }
        // Until the new job has begun, the old answer is still on the panel.
        let begun = r.begun == r.turn || !r.busy
        now.you = r.you; now.by = r.by; now.reply = begun ? String(r.reply.prefix(20_000)) : ""; now.steps = begun ? r.steps.suffix(30).map { String($0.prefix(200)) } : []; now.hits = begun ? r.hits.prefix(8).map(\.title) : []
        if !r.busy, !now.you.isEmpty, now.reply.isEmpty, now.hits.isEmpty { now.reply = "Stopped." }
        for l in lines.values where l.streaming { send(l) }
    }
    private func state(whole: Bool) -> Data {
        guard let r else { return Data() }; var j: [String: Any] = ["now": now.json, "mood": r.mood.rawValue, "busy": r.busy, "overdrive": r.cfg.overdrive, "locked": Remote.locked]
        if let a = r.ask { j["ask"] = ["id": a.id.uuidString, "title": a.title, "detail": a.detail.count > 6000 ? a.detail.prefix(6000) + "…\n\n(\(a.detail.count - 6000) more characters. Read the rest on the computer before you say Yes.)" : a.detail] }
        if let c = r.choice { j["choice"] = ["id": c.id.uuidString, "title": c.title, "detail": c.detail, "options": c.options.prefix(80).map { ["id": $0.id, "title": $0.title, "note": $0.note] }] }
        if whole { j["mac"] = Remote.mac; j["past"] = past.map(\.json) }
        return (try? JSONSerialization.data(withJSONObject: j, options: [.sortedKeys, .withoutEscapingSlashes])) ?? Data()
    }
    private static var locked: Bool { (CGSessionCopyCurrentDictionary() as? [String: Any])?["CGSSessionScreenIsLocked"] as? Bool == true }
    /// Only the newest state waits for a slow phone, never a queue of old ones.
    private func send(_ l: Line, whole: Bool = false) {
        let d = state(whole: whole); guard whole || d != l.last else { return }; l.last = d
        if l.sending { l.dirty = d } else { write(l, d + Data("\n".utf8)) }
    }
    private func write(_ l: Line, _ d: Data) {
        l.sending = true
        l.c.send(content: d, completion: .contentProcessed { [weak self, weak l] e in MainActor.assumeIsolated {
            guard let self, let l else { return }; l.sending = false; if e != nil { return self.drop(l) }; if let d = l.dirty { l.dirty = nil; self.write(l, d + Data("\n".utf8)) }
        } })
    }

    // MARK: the small web server
    private final class Line { let c: NWConnection, born = Date(); var got = Data(), device = "", streaming = false, sending = false, last = Data(), dirty: Data?; init(_ c: NWConnection) { self.c = c } }
    private enum Answer { case ok([String: Any]), no(Int, String), page(Data, String) }
    private func drop(_ l: Line) { l.c.cancel(); lines[ObjectIdentifier(l)] = nil }
    private func take(_ c: NWConnection) {
        // Only from inside the Tailscale network, whatever way the packet found.
        guard case .hostPort(.ipv4(let a), _) = c.endpoint, only != nil || Remote.inside("\(a)".components(separatedBy: "%")[0]), lines.count < Remote.most else { return c.cancel() }
        let l = Line(c); lines[ObjectIdentifier(l)] = l
        c.stateUpdateHandler = { [weak self, weak l] s in MainActor.assumeIsolated { guard let self, let l else { return }; switch s { case .failed, .cancelled: self.drop(l); default: break } } }
        c.start(queue: .main); read(l)
    }
    private func read(_ l: Line) {
        l.c.receive(minimumIncompleteLength: 1, maximumLength: 16384) { [weak self, weak l] d, _, end, e in MainActor.assumeIsolated {
            guard let self, let l else { return }
            if e != nil || end { return self.drop(l) }
            if l.streaming { return self.read(l) }   // nothing more is expected; this only notices when the phone goes away
            l.got.append(d ?? Data()); guard l.got.count <= Remote.body + 8192 else { return self.drop(l) }
            switch Request.parse(l.got) { case .more: self.read(l); case .bad: self.answer(l, .no(400, "I didn't understand that.")); case .whole(let q): self.serve(l, q) }
        } }
    }
    enum Parsed { case more, bad, whole(Request) }
    struct Request { var way = "", path = "", head: [String: String] = [:], body = Data()
        static func parse(_ d: Data) -> Parsed {
            guard let cut = d.range(of: Data("\r\n\r\n".utf8)) else { return d.count > 8192 ? .bad : .more }
            guard cut.lowerBound - d.startIndex <= 8192, let t = String(data: d[..<cut.lowerBound], encoding: .utf8) else { return .bad }
            let l = t.components(separatedBy: "\r\n"), f = l[0].components(separatedBy: " "); guard f.count == 3, f[2].hasPrefix("HTTP/1."), f[1].hasPrefix("/") else { return .bad }
            var q = Request(way: f[0], path: f[1].components(separatedBy: "?")[0])
            for x in l.dropFirst() { guard let c = x.firstIndex(of: ":") else { return .bad }; let k = x[..<c].lowercased(); guard q.head[k] == nil else { return .bad }; q.head[k] = x[x.index(after: c)...].trimmingCharacters(in: .whitespaces) }
            guard q.head["transfer-encoding"] == nil else { return .bad }
            let n = q.head["content-length"].map { Int($0) ?? -1 } ?? 0; guard (0...Remote.body).contains(n) else { return .bad }
            let b = d[cut.upperBound...]; if b.count < n { return .more }; q.body = Data(b.prefix(n)); return .whole(q)
        }
    }
    private func serve(_ l: Line, _ q: Request) {
        // Another website open on the phone can't get in: the name in the request must be this address, and a message must come from this page.
        guard q.head["host"] == place, q.head["origin"].map({ $0 == "http://" + (place ?? "") }) ?? true else { return answer(l, .no(403, "Wrong address.")) }
        let j = q.way == "POST" ? (try? JSONSerialization.jsonObject(with: q.body)) as? [String: Any] ?? [:] : [:]
        switch (q.way, q.path) {
        case ("GET", "/"): return page(l)
        case ("GET", "/icon.png"): return file(l, "phone.png", "image/png")
        case ("GET", "/ronin.apk"): return file(l, "ronin.apk", "application/vnd.android.package-archive")
        case ("GET", "/app.json"): return answer(l, .page((try? JSONSerialization.data(withJSONObject: ["name": "Ronin", "short_name": "Ronin", "display": "standalone", "start_url": "/", "background_color": "#140C0F", "theme_color": "#140C0F", "icons": [["src": "/icon.png", "sizes": "512x512", "type": "image/png"]]])) ?? Data(), "application/manifest+json"))
        case ("POST", "/pair"): return answer(l, pair(j))
        case ("POST", "/hello"): return answer(l, hello(j))
        case ("GET", "/events"), ("POST", "/do"):
            guard let d = owner(q.head["authorization"]) else { return answer(l, .no(401, "This phone isn't connected any more.")) }
            if q.path == "/do" { return answer(l, act(j, d)) }
            // One phone needs few lines. The oldest go first, in case it lost them without saying so.
            let mine = lines.values.filter { $0.streaming && $0.device == d.id }.sorted { $0.born < $1.born }; for x in mine.dropLast(2) { drop(x) }
            l.device = d.id; l.streaming = true; l.got = Data(); l.sending = true; look()
            l.c.send(content: Data(("HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\n" + Remote.safe + "Connection: close\r\n\r\n").utf8), completion: .contentProcessed { [weak self, weak l] e in MainActor.assumeIsolated { guard let self, let l else { return }; l.sending = false; l.dirty = nil; e == nil ? self.send(l, whole: true) : self.drop(l) } }); read(l)
        default: answer(l, .no(404, "Nothing here."))
        }
    }
    private static let safe = "Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n"
    private func file(_ l: Line, _ n: String, _ t: String) { if let u = Bundle.main.resourceURL?.appending(path: n), let d = try? Data(contentsOf: u) { answer(l, .page(d, t)) } else { answer(l, .no(404, "Nothing here.")) } }
    /// Only the script that is in the page itself may run, and it can only talk to this Mac.
    private func page(_ l: Line) {
        guard let u = Bundle.main.resourceURL?.appending(path: "phone.html"), let t = try? String(contentsOf: u, encoding: .utf8) else { return answer(l, .no(500, "The page is missing from this Ronin.")) }
        let n = Remote.hex(Remote.chance(16)), app = FileManager.default.fileExists(atPath: Bundle.main.resourceURL!.appending(path: "ronin.apk").path)
        let rules = "Content-Security-Policy: default-src 'none'; script-src 'nonce-\(n)'; style-src 'nonce-\(n)'; connect-src 'self'; img-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n"
        answer(l, .page(Data(t.replacingOccurrences(of: "NONCE", with: n).replacingOccurrences(of: "HAS_APP", with: app ? "true" : "false").utf8), "text/html; charset=utf-8"), rules)
    }
    private func answer(_ l: Line, _ a: Answer, _ extra: String = "") {
        let s: Int, d: Data, t: String
        switch a {
        case .ok(let j): (s, d, t) = (200, (try? JSONSerialization.data(withJSONObject: j)) ?? Data("{}".utf8), "application/json")
        case .no(let c, let w): (s, d, t) = (c, (try? JSONSerialization.data(withJSONObject: ["error": w])) ?? Data(), "application/json")
        case .page(let b, let k): (s, d, t) = (200, b, k)
        }
        let words = [200: "OK", 400: "Bad Request", 401: "Unauthorized", 403: "Forbidden", 404: "Not Found", 409: "Conflict", 500: "Internal Server Error"][s] ?? "OK"
        l.c.send(content: Data("HTTP/1.1 \(s) \(words)\r\nContent-Type: \(t)\r\nContent-Length: \(d.count)\r\n\(Remote.safe)\(extra)Connection: close\r\n\r\n".utf8) + d, contentContext: .finalMessage, isComplete: true, completion: .contentProcessed { [weak self, weak l] _ in
            // A moment, so the last bytes arrive before the line is cut.
            Task { @MainActor in try? await Task.sleep(for: .seconds(1)); if let l { self?.drop(l) } } })
    }

    #if RONIN_TEST
    /// Listens on this Mac alone, with a folder of its own, for bench/remote.
    func trial(_ r: Ronin, _ port: UInt16, _ dir: URL) { folder = dir; only = ("127.0.0.1", port); start(r); if !kept.on { turn(true) } }
    func say(_ s: String) { switch s { case "code": newCode(); print("CODE", code!.text); case "late": code = code.map { Code(text: $0.text, until: Date() - 1) }; print("LATE"); case "old": for i in kept.devices.indices { kept.devices[i].seen = Date() - Remote.life - 1 }; print("OLD")
        case "forget": for d in kept.devices { remove(d.id) }; print("FORGOT"); case "off": turn(false); print("OFF"); case "on": turn(true); print("ON"); default: break } }
    #endif
}
