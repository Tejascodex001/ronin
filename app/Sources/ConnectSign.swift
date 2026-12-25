import CryptoKit
import Foundation
import Network
import Security

/// Where sign-ins live: in the macOS Keychain and nowhere else. The address is kept with them, so a token can never be sent to a changed address.
/// All of them share one item, so if macOS ever asks after an update, it asks once.
@MainActor enum Vault {
    struct Secret: Codable, Equatable {
        var url: String?, command: [String]?, env: [String: String]?
        var token: String?, refresh: String?, expires: Date?
        /// The client is what the service knows Ronin as. `own` when the user made it there himself.
        var client: String?, pass: String?, how: String?, own: Bool?, port: UInt16?
        var issuer: String?, renew: String?, revoke: String?, resource: String?, scope: String?
        /// Everything that must never be seen.
        var hidden: [String] { [token, refresh, pass].compactMap { $0 } + (env.map { Array($0.values) } ?? []) }
    }
    /// The tests use a keychain file of their own and never touch yours.
    static var box: SecKeychain?
    private static var seen: [String: Secret]?
    private static var item: [String: Any] { [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: "Ronin connections", kSecAttrAccount as String: "sign-ins"] }
    private static func query() -> [String: Any] { var q = item; if let box { q[kSecMatchSearchList as String] = [box] }; return q }
    private static func why(_ s: OSStatus) -> Snag { .text("The Keychain said no: \(SecCopyErrorMessageString(s, nil) as String? ?? "error \(s)").") }

    static func all() throws -> [String: Secret] {
        if let seen { return seen }
        var q = query(), out: CFTypeRef?; q[kSecReturnData as String] = true
        let s = SecItemCopyMatching(q as CFDictionary, &out); if s == errSecItemNotFound { seen = [:]; return [:] }
        // Anything else is an error, never "nothing there": otherwise the next save would wipe the other sign-ins.
        guard s == errSecSuccess, let d = out as? Data else { throw why(s) }
        guard let l = try? JSONDecoder().decode([String: Secret].self, from: d) else { throw Snag.text("The saved sign-ins can't be read.") }; seen = l; return l
    }
    static func write(_ id: String, _ x: Secret?) throws {
        var l = try all(); l[id] = x; let d = try JSONEncoder().encode(l); var s: OSStatus
        if l.isEmpty { s = SecItemDelete(query() as CFDictionary); if s == errSecItemNotFound { s = errSecSuccess } } else {
            s = SecItemUpdate(query() as CFDictionary, [kSecValueData as String: d] as CFDictionary)
            if s == errSecItemNotFound { var q = item; q[kSecValueData as String] = d; q[kSecAttrLabel as String] = "Ronin: connected services"; if let box { q[kSecUseKeychain as String] = box }; s = SecItemAdd(q as CFDictionary, nil) }
        }
        guard s == errSecSuccess else { throw why(s) }; seen = l
    }
    static func reset() { seen = nil }
}

/// Signing in to a service: OAuth 2.1 the way MCP describes it. The user signs in on the service's own page in his own browser; Ronin only gets a token.
@MainActor enum Sign {
    /// Opens the browser. The tests put their own here.
    static var open: (URL) -> Void = { _ = Mac.openURL($0) }
    /// A public page that says who Ronin is, for services that want an address instead of a registration. Ronin has none yet, so this stays empty and he registers himself.
    static var card = ""

    static func random() -> String { var b = [UInt8](repeating: 0, count: 32); guard SecRandomCopyBytes(kSecRandomDefault, 32, &b) == errSecSuccess else { fatalError("no random numbers") }; return url(Data(b)) }
    private static func url(_ d: Data) -> String { d.base64EncodedString().replacingOccurrences(of: "+", with: "-").replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "") }
    /// One value out of a WWW-Authenticate header.
    static func value(_ k: String, in h: String) -> String? { h.groups("(?:^|[\\s,])\(k)\\s*=\\s*(?:\"([^\"]*)\"|([^\\s,\"]+))").map { $0[1].isEmpty ? $0[2] : $0[1] } }
    private static func get(_ u: URL) async -> [String: Any]? {
        var q = URLRequest(url: u); q.setValue("application/json", forHTTPHeaderField: "Accept"); q.setValue(Peer.version, forHTTPHeaderField: "MCP-Protocol-Version")
        guard let r = try? await Road.fetch(q), r.status == 200 else { return nil }; return r.json
    }
    private static func form(_ l: [(String, String?)]) -> String {
        let ok = CharacterSet(charactersIn: "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~")
        return l.compactMap { k, v in v.map { "\(k)=\($0.addingPercentEncoding(withAllowedCharacters: ok) ?? "")" } }.joined(separator: "&")
    }

    /// Which server signs people in for this service, and what it calls itself.
    private static func resource(_ s: URL, _ header: String) async throws -> (resource: String, issuers: [String], scopes: [String]) {
        var root = URLComponents(url: s, resolvingAgainstBaseURL: false)!; root.query = nil; let path = root.path.hasSuffix("/") ? String(root.path.dropLast()) : root.path
        func known(_ p: String) -> URL? { var c = root; c.path = "/.well-known/oauth-protected-resource" + p; return c.url }
        let named = value("resource_metadata", in: header).flatMap(URL.init(string:))
        for u in [named, known(path), known("")].compactMap({ $0 }) where Road.fine(u, by: s) {
            guard let j = await get(u), let l = j["authorization_servers"] as? [String], !l.isEmpty else { continue }
            // It must speak for this very server, or a token for another one could be fetched in its name.
            let r = j["resource"] as? String ?? ""; guard let x = URL(string: r), Road.same(x, s), path == "" || (path + "/").hasPrefix(x.path.hasSuffix("/") ? x.path : x.path + "/") else { throw Snag.text("Its sign-in page belongs to another service (\(Clean.line(r, 80))), so I stopped.") }
            return (r, l, j["scopes_supported"] as? [String] ?? [])
        }
        var c = root; c.path = ""; return (s.absoluteString, [c.url!.absoluteString], [])   // servers from before this rule sign people in themselves
    }
    private static func about(_ issuer: String, _ s: URL) async -> [String: Any]? {
        guard let i = URL(string: issuer), Road.fine(i, by: s), let c = URLComponents(url: i, resolvingAgainstBaseURL: false) else { return nil }
        let p = c.path.hasSuffix("/") ? String(c.path.dropLast()) : c.path
        for (n, x) in [("/.well-known/oauth-authorization-server" + p, 0), ("/.well-known/openid-configuration" + p, 0), (p + "/.well-known/openid-configuration", 1)] where x == 0 || !p.isEmpty {
            var u = c; u.path = n; guard let u = u.url, let j = await get(u), j["authorization_endpoint"] is String, let me = j["issuer"] as? String else { continue }
            // It must be who it was said to be. Google writes itself with and without a slash at the end; that much is let through.
            func bare(_ s: String) -> String { s.hasSuffix("/") ? String(s.dropLast()) : s }
            if bare(me) == bare(issuer) { return j }
        }
        return nil
    }

    /// The whole sign-in. Opens the browser once and waits until the user is done there.
    static func start(_ was: Vault.Secret, _ header: String, scopes: String?) async throws -> Vault.Secret {
        guard let s = was.url.flatMap(URL.init(string:)), Road.fine(s) else { throw Snag.text("The address must start with https://.") }
        let r = try await resource(s, header); var found: [String: Any]?
        for i in r.issuers.prefix(3) { if let j = await about(i, s) { found = j; break } }
        guard let a = found, let issuer = a["issuer"] as? String else { throw Snag.text("It doesn't say how to sign in. It may need a key instead.") }
        func place(_ k: String) -> URL? { (a[k] as? String).flatMap(URL.init(string:)).flatMap { Road.fine($0, by: s) ? $0 : nil } }
        guard let page = place("authorization_endpoint"), let tokens = place("token_endpoint") else { throw Snag.text("Its sign-in address is not safe, so I stopped.") }
        guard (a["code_challenge_methods_supported"] as? [String])?.contains("S256") == true else { throw Snag.text("Its sign-in misses a protection that Ronin insists on (PKCE), so I stopped.") }

        let door = Door(); let port = try await door.open(was.port); defer { door.close() }
        let back = "http://127.0.0.1:\(port)/callback", hows = a["token_endpoint_auth_methods_supported"] as? [String]
        var x = was; x.token = nil; x.refresh = nil; x.expires = nil
        if x.own == true { // made for one sign-in server, and good for no other
            if let i = was.issuer, i != issuer { throw Snag.text("It moved its sign-in to another server (\(Clean.line(issuer, 80))). Disconnect it and set it up again.") }
            x.how = x.pass == nil ? "none" : hows?.contains("client_secret_post") != false ? "client_secret_post" : "client_secret_basic"
        } else if a["client_id_metadata_document_supported"] as? Bool == true, !card.isEmpty { x.client = card; x.pass = nil; x.how = "none" }
        else if let u = place("registration_endpoint") { (x.client, x.pass, x.how) = try await register(u, back, hows) }
        else { throw Snag.text("It doesn't let apps introduce themselves. You need a client ID that you make in its own settings.") }

        // What it asked for just now, together with what was agreed before, so signing in again never takes rights away.
        var want = scopes.map { $0.components(separatedBy: " ") } ?? value("scope", in: header)?.components(separatedBy: " ") ?? r.scopes
        if scopes != nil, header.contains("insufficient_scope"), let m = value("scope", in: header) { want += m.components(separatedBy: " ") }
        if let o = was.scope { want += o.components(separatedBy: " ") }
        if (a["scopes_supported"] as? [String])?.contains("offline_access") == true { want.append("offline_access") }
        var once: Set<String> = []; want = want.filter { !$0.isEmpty && once.insert($0).inserted }

        let state = random(), check = random(), hash = url(Data(SHA256.hash(data: Data(check.utf8))))
        guard var go = URLComponents(url: page, resolvingAgainstBaseURL: false) else { throw Snag.text("Its sign-in address makes no sense.") }
        let q = form([("response_type", "code"), ("client_id", x.client), ("redirect_uri", back), ("scope", want.isEmpty ? nil : want.joined(separator: " ")), ("state", state), ("code_challenge", hash), ("code_challenge_method", "S256"), ("resource", r.resource)])
        go.percentEncodedQuery = [go.percentEncodedQuery, q].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: "&"); guard let u = go.url else { throw Snag.text("Its sign-in address makes no sense.") }
        open(u); let got = try await atMost(300) { try await door.wait(state) }

        // Another sign-in server may try to slip its answer in here. The name must fit letter by letter, before anything else of it is believed.
        if let i = got["iss"] { guard i == issuer else { throw Snag.text("The answer came from another sign-in server, so I threw it away.") } } else if a["authorization_response_iss_parameter_supported"] as? Bool == true { throw Snag.text("The answer doesn't say who it is from, so I threw it away.") }
        if let e = got["error"] { throw Snag.text(e == "access_denied" ? "You said no on its page, so nothing was connected." : "It refused the sign-in: \(Clean.line(got["error_description"] ?? e, 160))") }
        guard let code = got["code"], !code.isEmpty else { throw Snag.text("It sent no answer back.") }
        x.issuer = issuer; x.renew = tokens.absoluteString; x.revoke = place("revocation_endpoint")?.absoluteString; x.resource = r.resource; x.scope = want.isEmpty ? nil : want.joined(separator: " ")
        return try await token(x, [("grant_type", "authorization_code"), ("code", code), ("redirect_uri", back), ("code_verifier", check), ("resource", r.resource)])
    }
    /// Ronin introduces himself and gets a client ID of his own on this Mac.
    private static func register(_ u: URL, _ back: String, _ hows: [String]?) async throws -> (String, String?, String) {
        let how = hows == nil || hows!.contains("none") ? "none" : hows!.contains("client_secret_post") ? "client_secret_post" : "client_secret_basic"
        var q = URLRequest(url: u); q.httpMethod = "POST"; q.setValue("application/json", forHTTPHeaderField: "Content-Type"); q.setValue("application/json", forHTTPHeaderField: "Accept")
        q.httpBody = try JSONSerialization.data(withJSONObject: ["client_name": "Ronin", "application_type": "native", "redirect_uris": [back], "grant_types": ["authorization_code", "refresh_token"], "response_types": ["code"], "token_endpoint_auth_method": how] as [String: Any])
        let r = try await Road.fetch(q); guard (200..<300).contains(r.status), let j = r.json, let c = j["client_id"] as? String, !c.isEmpty else { throw Snag.text("It doesn't let Ronin in as an app\((r.json?["error_description"] as? String).map { ": " + Clean.line($0, 160) } ?? " (error \(r.status))."). Some services only allow apps they know.") }
        let p = (j["client_secret"] as? String).flatMap { $0.isEmpty ? nil : $0 }; return (c, p, p == nil ? "none" : j["token_endpoint_auth_method"] as? String ?? how)
    }
    private static func post(_ u: String?, _ x: Vault.Secret, _ l: [(String, String?)]) async throws -> Road.Reply {
        guard let u = u.flatMap(URL.init(string:)), Road.fine(u) else { throw Snag.text("Its sign-in address is not safe, so I stopped.") }
        var q = URLRequest(url: u), l = l; q.httpMethod = "POST"; q.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type"); q.setValue("application/json", forHTTPHeaderField: "Accept")
        if x.how == "client_secret_basic", let p = x.pass { let f = { (s: String) in form([("", s)]).dropFirst() }; q.setValue("Basic " + Data("\(f(x.client ?? "")):\(f(p))".utf8).base64EncodedString(), forHTTPHeaderField: "Authorization") } else { l.append(("client_id", x.client)); if x.how == "client_secret_post" { l.append(("client_secret", x.pass)) } }
        q.httpBody = Data(form(l).utf8); return try await Road.fetch(q, seconds: 25)
    }
    private static func token(_ x: Vault.Secret, _ l: [(String, String?)]) async throws -> Vault.Secret {
        let r = try await post(x.renew, x, l), j = r.json ?? [:]
        guard (200..<300).contains(r.status), let t = j["access_token"] as? String, !t.isEmpty, t.unicodeScalars.allSatisfy({ $0.value > 32 && $0.value < 127 }), (j["token_type"] as? String ?? "bearer").lowercased() != "dpop" else {
            // Only the short code is repeated: the rest of the answer could hold a piece of a token.
            let e = Clean.line(j["error"] as? String ?? "", 60); if ["invalid_grant", "invalid_client", "unauthorized_client"].contains(e) || r.status == 401 { throw Snag.sign("") }
            throw Snag.text("The sign-in didn't work" + (e.isEmpty ? " (error \(r.status))." : ": \(e)."))
        }
        var x = x; x.token = t; if let n = j["refresh_token"] as? String, !n.isEmpty { x.refresh = n }   // no new one means the old one stays good
        x.expires = ((j["expires_in"] as? NSNumber)?.doubleValue ?? Double(j["expires_in"] as? String ?? "")).map { Date() + $0 }; if let s = j["scope"] as? String, !s.isEmpty, x.scope == nil { x.scope = s }; return x
    }
    static func refresh(_ x: Vault.Secret) async throws -> Vault.Secret {
        guard let r = x.refresh else { throw Snag.sign("") }; return try await token(x, [("grant_type", "refresh_token"), ("refresh_token", r), ("resource", x.resource)])
    }
    /// Tells the service that the tokens are no longer good. False when it can't be told, or didn't listen.
    static func revoke(_ x: Vault.Secret) async -> Bool {
        guard x.revoke != nil, x.issuer != nil else { return false }; var ok = true
        for (t, k) in [(x.refresh, "refresh_token"), (x.token, "access_token")] where t != nil { let r = try? await atMost(6, { try await post(x.revoke, x, [("token", t), ("token_type_hint", k)]) }); ok = ok && (200..<300).contains(r?.status ?? 0) }
        return ok
    }
}

/// Waits on this Mac only, at a random port, for the browser to come back from the sign-in page.
final class Door: @unchecked Sendable {
    private var l: NWListener?; private let q = DispatchQueue(label: "ronin.connect.door"), (answers, put) = AsyncStream.makeStream(of: [String: String].self); private var state = ""
    func open(_ port: UInt16?) async throws -> UInt16 {
        let p = NWParameters.tcp; p.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: port.flatMap(NWEndpoint.Port.init(rawValue:)) ?? .any); p.allowLocalEndpointReuse = true
        let l = try NWListener(using: p), once = Once(); self.l = l; l.newConnectionHandler = { [weak self] c in guard let self else { return c.cancel() }; c.start(queue: self.q); self.read(c, Data()) }
        return try await withCheckedThrowingContinuation { c in
            l.stateUpdateHandler = { s in
                switch s { case .ready: if once.first() { c.resume(returning: l.port?.rawValue ?? 0) }
                case .failed, .cancelled, .waiting: if once.first() { c.resume(throwing: Snag.text("I can't open the small door on this Mac that the sign-in comes back through.")) }
                default: break }
            }
            l.start(queue: q)
        }
    }
    func close() { l?.cancel(); l = nil; put.finish() }
    /// Only an answer with exactly this secret word counts. Anything else that knocks is sent away, and the waiting goes on.
    func wait(_ s: String) async throws -> [String: String] { q.sync { state = s }; for await a in answers { return a }; throw CancellationError() }
    private func read(_ c: NWConnection, _ had: Data) {
        c.receive(minimumIncompleteLength: 1, maximumLength: 16_384) { [weak self] d, _, end, e in
            guard let self else { return c.cancel() }; let all = had + (d ?? Data())
            guard let stop = all.range(of: Data("\r\n".utf8)) else { return e != nil || end || all.count > 16_384 ? c.cancel() : self.read(c, all) }
            let w = String(decoding: all[..<stop.lowerBound], as: UTF8.self).components(separatedBy: " "); let u = w.count == 3 && w[0] == "GET" ? URLComponents(string: "http://127.0.0.1" + w[1]) : nil
            var a: [String: String] = [:], twice = false
            for i in (u?.percentEncodedQuery ?? "").components(separatedBy: "&") where !i.isEmpty { let p = i.split(separator: "=", maxSplits: 1, omittingEmptySubsequences: false).map { String($0).replacingOccurrences(of: "+", with: " ").removingPercentEncoding ?? "" }; if a[p[0]] != nil { twice = true }; a[p[0]] = p.count > 1 ? p[1] : "" }
            let ok = u?.path == "/callback" && !twice && !self.state.isEmpty && a["state"] == self.state
            self.say(c, ok ? 200 : 400, !ok ? "This page is not for you." : a["error"] == nil ? "Done. You can close this page and go back to Ronin." : "Nothing was connected. You can close this page and go back to Ronin."); if ok { self.state = ""; self.put.yield(a) }
        }
    }
    private func say(_ c: NWConnection, _ n: Int, _ t: String) {
        let b = "<!doctype html><meta charset=utf-8><title>Ronin</title><body style=\"font:17px -apple-system;display:grid;place-items:center;height:90vh;color-scheme:light dark\"><p>\(t)</p>"
        c.send(content: Data("HTTP/1.1 \(n) \(n == 200 ? "OK" : "Bad Request")\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: \(b.utf8.count)\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n\(b)".utf8), completion: .contentProcessed { _ in c.cancel() })
    }
}
