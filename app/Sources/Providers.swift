import Foundation

/// One brain Ronin can think with: a server that speaks the OpenAI way, Anthropic's own service, or a program on this Mac that is signed in already.
struct Mind: Codable, Identifiable, Hashable, Sendable {
    enum Kind: String, Codable, Sendable { case server, anthropic, claude, codex, here }
    var id = UUID().uuidString, kind = Kind.server, name = "", on = true
    var url = "", model = ""
    /// Which account: one from T3 Code, the normal login, or one added in Settings, see Logins.
    var account = ""
    /// A key was put into the Keychain for it. The key itself is never here.
    var locked = false
    /// When he asks for a Yes while this one answers: "never", "serious" (delete, send, buy, unusual commands) or "always".
    var ask = "serious"
    /// Your own server or somebody else's; nil means: go by the address.
    var own: Bool?
    /// Whether it can see pictures; nil means: find out.
    var eyes: Bool?
    /// Whether it can point at a spot in a picture. Many miss by a hand's width, so they click by number only.
    var aims = false

    init() {}
    init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self), z = Mind()
        id = try c.decodeIfPresent(String.self, forKey: .id) ?? z.id; kind = (try? c.decode(Kind.self, forKey: .kind)) ?? .server
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? ""; on = try c.decodeIfPresent(Bool.self, forKey: .on) ?? true
        url = try c.decodeIfPresent(String.self, forKey: .url) ?? ""; model = try c.decodeIfPresent(String.self, forKey: .model) ?? ""
        account = try c.decodeIfPresent(String.self, forKey: .account) ?? ""; locked = try c.decodeIfPresent(Bool.self, forKey: .locked) ?? false
        ask = try c.decodeIfPresent(String.self, forKey: .ask) ?? "serious"; own = try c.decodeIfPresent(Bool.self, forKey: .own)
        eyes = try c.decodeIfPresent(Bool.self, forKey: .eyes); aims = try c.decodeIfPresent(Bool.self, forKey: .aims) ?? false
    }
    /// The two brains Ronin always had.
    static func deepseek(_ url: String, _ model: String = Bundle.main.object(forInfoDictionaryKey: "RoninModel") as? String ?? "") -> Mind { var m = Mind(); m.id = "deepseek"; m.name = "DeepSeek"; m.url = url; m.model = model; m.own = true; return m }
    static func claude(_ account: String = "claudeAgent", _ model: String = "claude-sonnet-5-6") -> Mind { var m = Mind(); m.id = "claude"; m.kind = .claude; m.name = "Claude"; m.account = account; m.model = model; m.aims = true; return m }
    /// The address and the model's name come from brain.local when the app is built. A copy built without one starts with no brain, and Settings helps to pick one.
    static func first(_ url: String = Bundle.main.object(forInfoDictionaryKey: "RoninBrain") as? String ?? "") -> [Mind] { url.isEmpty ? [] : [deepseek(url), claude()] }

    // MARK: where it is and who sees the words
    var host: String { switch kind { case .server, .anthropic: (URL(string: url)?.host() ?? "").lowercased(); case .claude: "claude"; case .codex: "codex"; case .here: "here" } }
    var isLogin: Bool { kind == .claude || kind == .codex }
    /// Runs on something of yours, so nothing you say reaches a company. Ollama's cloud models only look local.
    var mine: Bool { kind == .here || kind == .server && !rented && (own ?? (Address.place(url).map { $0 != .outside } ?? false)) }
    private var rented: Bool { model.groups("[:-]cloud$") != nil }
    /// The company that gets to see the talk, or nil when it is your own machine.
    var maker: String? {
        switch kind {
        case .claude, .anthropic: return "Anthropic"
        case .codex: return "OpenAI"
        case .here: return nil
        case .server: if mine { return nil }; if rented { return "Ollama" }; let h = host; return Service.all.first { !$0.host.isEmpty && (h == $0.host || h.hasSuffix("." + $0.host)) }?.maker ?? (h.isEmpty ? "an unknown server" : h)
        }
    }
    /// As said on the card, always with the company's name in it.
    var by: String { guard let m = maker, !name.localizedCaseInsensitiveContains(m.components(separatedBy: " ")[0]) else { return name }; return "\(name) · \(m)" }
    /// As said in "this goes to…" questions.
    var who: String { if kind == .here { return "nobody: it stays on this Mac" }; if let m = maker { return m == name ? m : "\(m), through \(name)" }; switch Address.place(url) { case .mac: return "\(name), on this Mac"; default: return "\(name), on your own server" } }
    /// One line for Settings.
    var goes: String {
        switch kind {
        case .here: return "Everything stays on this Mac: what you say, what is on the screen, and the thinking."
        case .server where mine: return Address.place(url) == .mac ? "Stays on this Mac." : "What you say and what Ronin reads for you goes to your own server, and to no company."
        case .server where maker == "OpenRouter": return "What you say and what Ronin reads for you goes to OpenRouter, which passes it on to the company that runs the model."
        default: return "What you say and what Ronin reads for you goes to \(maker ?? "") under your account there."
        }
    }
}

/// Well-known services, so nobody has to look up an address. Models are asked from the service itself, so nothing here gets old.
struct Service: Identifiable, Sendable {
    var name: String, maker: String, host: String, url: String, keys: String, kind = Mind.Kind.server, about = ""
    var id: String { name }
    static let all: [Service] = [
        .init(name: "OpenAI", maker: "OpenAI", host: "api.openai.com", url: "https://api.openai.com/v1", keys: "https://platform.openai.com/api-keys"),
        .init(name: "Anthropic", maker: "Anthropic", host: "api.anthropic.com", url: "https://api.anthropic.com/v1", keys: "https://platform.claude.com/settings/keys", kind: .anthropic),
        .init(name: "Google Gemini", maker: "Google", host: "generativelanguage.googleapis.com", url: "https://generativelanguage.googleapis.com/v1beta/openai", keys: "https://aistudio.google.com/apikey", about: "Has a free level. Google may use what you send on the free level to improve its products."),
        .init(name: "OpenRouter", maker: "OpenRouter", host: "openrouter.ai", url: "https://openrouter.ai/api/v1", keys: "https://openrouter.ai/settings/keys", about: "One key for the models of many companies."),
        .init(name: "DeepSeek", maker: "DeepSeek", host: "api.deepseek.com", url: "https://api.deepseek.com/v1", keys: "https://platform.deepseek.com/api_keys"),
        .init(name: "Mistral", maker: "Mistral", host: "api.mistral.ai", url: "https://api.mistral.ai/v1", keys: "https://console.mistral.ai/api-keys"),
        .init(name: "xAI Grok", maker: "xAI", host: "api.x.ai", url: "https://api.x.ai/v1", keys: "https://console.x.ai"),
        .init(name: "Groq", maker: "Groq", host: "api.groq.com", url: "https://api.groq.com/openai/v1", keys: "https://console.groq.com/keys"),
        .init(name: "Together", maker: "Together AI", host: "api.together.xyz", url: "https://api.together.xyz/v1", keys: "https://api.together.ai/settings/api-keys"),
    ]
    func mind() -> Mind { var m = Mind(); m.kind = kind; m.name = name; m.url = url; m.ask = "serious"; m.aims = kind == .anthropic; return m }
}

/// Which computer an address means, and whether a key may travel there.
enum Address {
    enum Place { case mac, lan, tailscale, outside }
    static func place(_ s: String) -> Place? {
        guard let u = URL(string: s), ["http", "https"].contains(u.scheme?.lowercased()), var h = u.host()?.lowercased(), !h.isEmpty else { return nil }
        h = h.trimmingCharacters(in: CharacterSet(charactersIn: "[].")); if h == "localhost" { return .mac }
        var a = in_addr(), b = in6_addr()
        // Only a full number address counts, so "10.0.0.1.evil.com" does not pass for one at home.
        if h.split(separator: ".").count == 4, inet_pton(AF_INET, h, &a) == 1 {
            let n = UInt32(bigEndian: a.s_addr), x = (n >> 24, (n >> 16) & 255)
            return switch x { case (127, _): .mac; case (10, _), (192, 168), (172, 16...31): .lan; case (100, 64...127): .tailscale; default: .outside }
        }
        if h.contains(":"), inet_pton(AF_INET6, h.components(separatedBy: "%")[0], &b) == 1 {
            let v = withUnsafeBytes(of: &b) { Array($0) }
            if v.dropLast().allSatisfy({ $0 == 0 }), v[15] == 1 { return .mac }; if Array(v.prefix(6)) == [0xfd, 0x7a, 0x11, 0x5c, 0xa1, 0xe0] { return .tailscale }
            return v[0] & 0xfe == 0xfc || v[0] == 0xfe && v[1] & 0xc0 == 0x80 ? .lan : .outside
        }
        return h.hasSuffix(".ts.net") ? .tailscale : .outside
    }
    /// A key goes over https, or over plain http to a computer of yours. Tailscale scrambles that by itself.
    static func mayCarryKey(_ s: String) -> Bool { guard let p = place(s) else { return false }; return URL(string: s)?.scheme?.lowercased() == "https" || p != .outside }
    static let refused = "I only send a key over https, or to this Mac, a number address in your own network, or Tailscale. This address is none of these."
    /// Makes a server address out of what somebody typed or pasted. Nil when it can't be one.
    static func tidy(_ raw: String) -> String? {
        var s = raw.trimmed.replacing(regex: "/+$", with: "").replacing(regex: "/(?:chat/completions|completions|models|messages)$", with: ""); guard !s.isEmpty else { return nil }
        if s.groups("^[a-z]+://") == nil { let p = place("http://" + s); s = (p == .outside && !s.contains(":") ? "https://" : "http://") + s }
        // A name or password inside the address would end up in the settings file.
        guard let u = URL(string: s), u.user() == nil, u.password() == nil, u.query() == nil, u.fragment() == nil, place(s) != nil else { return nil }
        return u.path().isEmpty || u.path() == "/" ? s.replacing(regex: "/+$", with: "") + "/v1" : s
    }
}

/// What a server turned out to be like. Learned from its own answers and kept, so each surprise costs one try only once.
struct Quirks: Codable, Equatable {
    var limit = "max_tokens", words: Int?, heat = true, think = true
    /// How hard to think: "ask" sends it, "omit" leaves it out, "none" is what some need to use tools at all.
    var effort = "ask"
    /// The field in which it takes back its own thoughts; empty when it has no use for them, nil when nobody asked yet.
    var why: String?
    var eyes: Bool?, tools: Bool?
    @MainActor private static var all: [String: Quirks]? = nil
    /// The test mode neither reads nor writes the file.
    @MainActor static var off = false
    private static var file: URL { Config.dir.appending(path: "brains.json") }
    private static func key(_ m: Mind) -> String { "\(m.kind.rawValue)|\(m.url)|\(m.model)" }
    @MainActor static func of(_ m: Mind) -> Quirks {
        if all == nil { all = off ? [:] : (try? JSONDecoder().decode([String: Quirks].self, from: Data(contentsOf: file))) ?? [:] }
        if let q = all?[key(m)] { return q }
        var q = Quirks(); if m.host == "api.openai.com" { q.limit = "max_completion_tokens" }
        // DeepSeek reads its thoughts back while a job is going on. Measured, so there is no need to try it out.
        if m.model.lowercased().contains("deepseek"), m.kind == .server { q.why = "reasoning_content" }; if !m.mine { q.heat = false }
        return q
    }
    @MainActor static func set(_ q: Quirks, _ m: Mind) { guard q != of(m) else { return }; all?[key(m)] = q; if !off { try? JSONEncoder().encode(all).write(to: file, options: .atomic) } }

    /// Reads a refusal and changes what caused it. False when it says nothing I know. `sent` is how many words were asked for.
    mutating func learn(_ t: String, sent: Int) -> Bool {
        let was = self, l = t.lowercased()
        func number(_ p: String) -> Int? { l.groups(p).flatMap { Int($0[1].replacingOccurrences(of: ",", with: "")) } }
        if l.contains("max_completion_tokens"), limit == "max_tokens", l.groups("unsupported|not supported|instead|use '?max_completion") != nil { limit = "max_completion_tokens" }
        else if l.contains("reasoning_effort") || l.contains("effort") { effort = effort == "ask" ? "omit" : "none" }
        else if l.contains("does not support thinking") || l.groups("thinking|adaptive|anthropic-beta") != nil { if think { think = false } else { effort = "omit" } }
        else if l.groups("reasoning_content|\\breasoning\\b") != nil { if why?.isEmpty ?? true, l.groups("must|missing|required") != nil { why = "reasoning_content" } else { why = "" } }
        else if l.contains("temperature") { heat = false }
        else if l.groups("max_(?:completion_)?tokens|max_output_tokens|completion tokens|context length|context window|context size|context_length") != nil {
            let most = number("(?:at most|less than or equal to|<=|maximum (?:value )?(?:for .{0,40} )?is|up to|\\bto) ?`?([0-9][0-9,]{2,})(?! ?(?:tokens? )?(?:context|in the))")
            let next = most.map { $0 < sent ? $0 : sent / 2 } ?? sent / 2
            if next >= 1000 { words = next }
        }
        return self != was
    }
}
