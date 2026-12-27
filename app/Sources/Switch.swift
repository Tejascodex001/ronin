import Foundation

/// Which brain does what. You can say it ("switch to Claude 2", "use DeepSeek for this"), and the everyday brain hands real programming over by itself.
/// Understood here and not by a brain, so it works at once, and also when the brain you want to leave is slow or gone.
@MainActor enum Switch {
    struct Door { var title: String, note: String, mind: Mind }
    struct Wish { var kind: Kind, job = "", once = false, front = false; enum Kind { case to(String), any, back, coding(String) } }
    /// Goes to the coding brain. Thrown to leave the one that is answering.
    struct Handed: Error {}

    /// Everything that can be switched to: the brains in Settings, and each Claude login by itself.
    static func doors(_ cfg: Config) -> [Door] {
        let l = cfg.minds.filter { $0.kind != .claude }.sorted { $0.on && !$1.on }.map { Door(title: $0.name, note: !$0.on ? "switched off in Settings" : $0.isLogin ? $0.maker ?? "" : $0.mine ? "your own server" : $0.maker ?? "", mind: $0) }
        return l + claudes(cfg)
    }
    static func claudes(_ cfg: Config) -> [Door] {
        let set = cfg.minds.first { $0.kind == .claude }; guard Claude.here, set != nil || cfg.minds.isEmpty == false else { return [] }
        return T3.accounts().map { a in
            var m = Mind.claude(a.id, cfg.coderModel.hasPrefix("claude") ? cfg.coderModel : Config().coderModel); m.id = "claude:" + a.id; m.name = a.name.groups("claude") == nil ? "Claude, \(a.name)" : a.name; m.ask = (set ?? cfg.minds.first(where: \.on))?.ask ?? "serious"
            return Door(title: m.name, note: Claude.modelName(m.model), mind: m)
        }
    }
    static func same(_ a: Mind, _ b: Mind) -> Bool { a.id == b.id || a.kind == .claude && b.kind == .claude && a.account == b.account }

    // MARK: what was said
    private static let claude = "(?:claude|clause|claud|clawed|clod|clot|cloth|plot(?= ?(?:\\d|one|two|three|four)\\b)|cloud(?= ?(?:\\d|one|two|three|four)\\b|$|[.!,]))(?: code)?(?: ?(?:number |c ?)?(\\d|one|two|three|four|(?:to|too|for|won|tree|free)(?=[.!?, ]*$))\\b)?", deepseek = "(?:deep|dip|deap) ?-?(?:seek|sea|sick+|seak|si[kc]|see|seeks|seat|sync)\\b", models = "(?:claude,? )?(opus|sonnet|haiku|fable)(?: \\d(?:[. ]\\d)?)?"
    static func hear(_ text: String, names: [String]) -> Wish? {
        guard var w = wish(text, names) else {
            // "No, I mean the default model. I want to change to Claude 2.": the last sentence says it all.
            let l = text.trimmed.replacing(regex: "([.!?])\\s+", with: "$1\u{1}").components(separatedBy: "\u{1}"); guard l.count > 1, text.count < 300, let w = wish(l.last!, names), w.job.isEmpty, text.groups("\\b(?:model|brain|claude|deep ?seek)\\b") != nil else { return nil }; return w
        }
        if w.job.isEmpty { return w }
        // The job is given on exactly as written, with its lines and spaces: it may hold code.
        var all: [Range<String.Index>] = [], at = text.startIndex
        while let a = text[at...].firstIndex(where: { !$0.isWhitespace }) { let e = text[a...].firstIndex(where: \.isWhitespace) ?? text.endIndex; all.append(a..<e); at = e }
        let n = w.job.split(separator: " ").count; guard n <= all.count else { return w }
        w.job = w.front ? String(text[all[0].lowerBound..<all[n - 1].upperBound]).replacing(regex: "[,.;]$", with: "") : String(text[all[all.count - n].lowerBound...]).trimmed; return w
    }
    private static func wish(_ text: String, _ names: [String]) -> Wish? {
        let t = Words.tidy(text).replacing(regex: "\\s+", with: " ")
        let one = "claude ?(?:\\d|one|two|three|four)", kind = "(?:claude,? )?(?:opus|sonnet|haiku|fable)(?: \\d(?:[. ]\\d)?)?"
        let name = "((?:the )?(?:" + (["\(one),? (?:with|on|and|using) \(kind)", "\(kind) (?:on|with|in|of|from) \(one)", models, claude, deepseek, "chat ?gpt|codex|gemini|ollama|mistral|open ?router|lm studio"] + names.filter { $0.count > 2 }.map(NSRegularExpression.escapedPattern)).joined(separator: "|") + "))"
        let pre = "^(?:(?:ok|okay|hey|hi|please|now|ronin|so|then|and|no|or|like|i mean|(?:can|could|will|would),? you|(?:can|could|may),? (?:i|we)|stop|wait|sorry|actually|can(?=,| (?:switch|change|use)\\b)|let['’]?s|i want(?:ed)?(?: you)? to|you can|you should|just|to|i (?:told|asked) you(?: to)?|i said)[,. ]+)*", post = "(?: (?:model|brain|again|now|please|instead|then|from now on|for now|always|by default|as (?:the |my )?default|for good|permanently))*(?:,? (?:right|okay|ok|man|bro|already)(?=[.!?]*$))*"
        func last(_ g: [String]) -> String { (g.last ?? "").trimmed }
        // "use Claude 3 for coding": a setting, not a job.
        if let g = t.groups(pre + "(?:use|take|switch to|set) " + name + " (?:model )?(?:for|to do) (?:all |any |my |the )*(?:coding|code|programming)(?: jobs?| tasks?| work| things)?(?: from now on| always| please)*[.!]?$") { return Wish(kind: .coding(g[1])) }
        if t.groups(pre + "(?:switch|go|change) back(?: to (?:normal|the (?:usual|normal|old|first)(?: one| model| brain)?))?[.! ]*$") != nil { return Wish(kind: .back) }
        if t.groups(pre + "(?:switch|change)(?: (?:the|your|to|a|another|different|other))* (?:model|brain|ai)s?(?: to (?:something|another|a different|some other|the other)\\b[\\w ]*)?(?: please)?[.!? ]*$") != nil { return Wish(kind: .any) }
        // "switch to Claude 2 and fix the tests": from now on. "use DeepSeek to read my mail": for this one.
        let tail = "(?:[.!?]*$|\\s*[,.:;]\\s+(?:and |then )?(.+)$| (?:to|and|then) (.+)$)"
        if let g = t.groups(pre + "(?:switch|change|go|move)(?: (?:back|over|the|your|my|default|usual|model|brain|this|it|yourself|from (?:claude|clot|deep ?seek)(?: (?:\\d|one|two|three|four))?|(?:claude|clause|claud|clot|clod) ?(?:\\d|one|two|three|four)?))* (?:to|into|with) " + name + post + tail) { return Wish(kind: .to(g[1]), job: [g[g.count - 2], last(g)].first { !$0.trimmed.isEmpty } ?? "") }
        if let g = t.groups(pre + "(?:use|take|try|continue with|go on with|work with) " + name + post + "(?: for (?:this|it|that)(?: one| job| task)?)?" + tail) { let j = [g[g.count - 2], last(g)].first { !$0.trimmed.isEmpty } ?? ""; return Wish(kind: .to(g[1]), job: j, once: !j.isEmpty) }
        if let g = t.groups(pre + "(?:ask|let) (?!(?:claude|clause) (?:code|app)\\b)" + name + " (.+)$"), last(g).count > 3 { return Wish(kind: .to(g[1]), job: last(g), once: true) }
        if let g = t.groups("^([\\s\\S]+?)[,.;]? (?:use|using|with) " + name + " for (?:this|it|that)(?: one| job| task)?(?: please)?[.!]?$") ?? t.groups("^([\\s\\S]+?)[,.;] ?(?:and |but |please )*use " + name + "(?: please)?[.!]?$") { return Wish(kind: .to(g[2]), job: g[1], once: true, front: true) }
        return nil
    }
    /// Which of them a name can mean, and the model when one was named.
    static func find(_ said: String, _ l: [Door]) -> (doors: [Door], model: String?) {
        let s = said.lowercased().replacing(regex: "^the ", with: ""), cl = l.filter { $0.mind.kind == .claude }
        // "Haiku on Claude 2", "Claude 2 with Haiku".
        if let g = s.groups("\\b(opus|sonnet|haiku|fable)\\b"), let c = s.groups("\\b(claude ?(?:\\d|one|two|three|four))\\b(?![. ]\\d)"), let id = Claude.models.first(where: { $0.0.contains(g[1]) })?.0 { let d = find(c[1], l).doors; if d.count == 1 { var d = d[0]; d.mind.model = id; d.note = Claude.modelName(id); return ([d], nil) } }
        if let g = s.groups("^\(models)$") { let id = Claude.models.first { $0.0.contains(g[1]) }?.0; return (cl.map { d in var d = d; if let id { d.mind.model = id; d.note = Claude.modelName(id) }; return d }, id) }
        if let d = l.first(where: { $0.title.lowercased() == s }) { return ([d], nil) }
        if let g = s.groups("^\(claude)$") {
            guard let n = ["one": 1, "won": 1, "two": 2, "to": 2, "too": 2, "three": 3, "tree": 3, "free": 3, "four": 4, "for": 4][g[1]] ?? Int(g[1]) else { return (cl, nil) }
            let hit = cl.filter { $0.title.groups("\\b\(n)\\b") != nil }; return (hit.isEmpty ? (cl.indices.contains(n - 1) ? [cl[n - 1]] : cl) : hit, nil)
        }
        if s.groups("^\(deepseek)") != nil { return (l.filter { ($0.title + $0.mind.model).groups("deep ?seek") != nil }, nil) }
        if s.groups("^(?:chat ?gpt|codex)$") != nil { return (l.filter { $0.mind.kind == .codex || $0.mind.maker == "OpenAI" }, nil) }
        let k = s.replacingOccurrences(of: " ", with: ""); return (l.filter { ($0.title + $0.mind.model + ($0.mind.maker ?? "")).lowercased().replacingOccurrences(of: " ", with: "").contains(k) }, nil)
    }
}

extension Brain {
    /// A switch in what you just said. Gives back what to say when that was all, or the job that is left to do.
    func turn(_ text: String, _ cfg: Config) async -> (say: String?, job: String) {
        let all = Switch.doors(cfg); guard let w = Switch.hear(text, names: all.map(\.title)) else { return (nil, text) }
        let now = (chosen ?? cfg.minds.first(where: \.on))?.name ?? "this one"
        func one(_ l: [Switch.Door], _ title: String) async -> Switch.Door? {
            if l.count == 1 { return l[0] }; guard let id = await ronin.choose(title, l.map { .init(id: $0.mind.id, title: $0.title, note: $0.note) }) else { return nil }; return l.first { $0.mind.id == id }
        }
        switch w.kind {
        // Nobody was switched: then "go back" means the page.
        case .back where chosen == nil && text.groups("(?i)\\bgo back[.! ]*$") != nil: return (nil, text)
        case .back: chosen = nil; ronin.by = cfg.minds.first(where: \.on)?.by ?? ""; return ("Back to \(cfg.minds.first(where: \.on)?.name ?? "the usual brain").", "")
        case .any:
            guard all.count > 1 else { return ("\(now) is the only brain I have. You can add more in Settings, Brain.", "") }
            guard let d = await one(all, "Which brain?") else { return ("I stay with \(now).", "") }; chosen = d.mind; ronin.by = d.mind.by; return (await arrive(d), "")
        case .coding(let n):
            let (l, _) = Switch.find(n, all); guard !l.isEmpty else { return (Brain.none(n), "") }
            guard let d = await one(l, "Which Claude for coding?") else { return ("Nothing changed.", "") }
            let first = cfg.minds.first(where: \.on).map { Switch.same($0, d.mind) } ?? false; ronin.cfg.coding = first ? "same" : d.mind.id; coder = first ? nil : d.mind; mine = first   // the settings save themselves
            return ("From now on \(d.title) does the coding. You can change it in Settings, Coding.", "")
        case .to(let n):
            var (l, model) = Switch.find(n, all); if model != nil { l = alike(l) }; guard !l.isEmpty else { return w.job.isEmpty ? (Brain.none(n), "") : (nil, text) }
            guard let d = await one(l, "Which Claude?") else { return ("I stay with \(now).", "") }
            // "The default model", "from now on", "always": this one is asked first from now on, also tomorrow.
            if !w.once, text.groups("\\b(?:default|always|from now on|permanently|for good)\\b") != nil { return (first(d), w.job) }
            if w.once { once = d.mind } else { chosen = d.mind }; ronin.by = d.mind.by; return w.job.isEmpty ? (await arrive(d), "") : (nil, w.job)
        }
    }
    /// "Switch to Haiku" names a model and no login: the login that answers now stays, or else the first one in Settings.
    private func alike(_ l: [Switch.Door]) -> [Switch.Door] {
        let now = chosen ?? ronin.cfg.minds.first(where: \.on); guard l.count > 1 else { return l }
        for m in [now].compactMap({ $0 }) + ronin.cfg.minds.filter({ $0.on }) where m.kind == .claude { if let a = account(m)?.id, let d = l.first(where: { $0.mind.account == a }) { return [d] } }; return [l[0]]
    }
    /// Puts a brain at the top of the list in Settings.
    private func first(_ d: Switch.Door) -> String {
        chosen = nil; var l = ronin.cfg.minds, m = d.mind
        if let i = l.firstIndex(where: { Switch.same($0, m) }) { m = l.remove(at: i) } else if m.kind == .claude { m.id = UUID().uuidString; if let c = l.first(where: { $0.kind == .claude }) { m.model = c.model } }
        m.on = true; l.insert(m, at: 0); ronin.cfg.minds = l; ronin.by = m.by; return "From now on I ask \(d.title) first. You can change it in Settings, Brain."
    }
    /// The same when a brain understood what you want and the rules above didn't. It counts from your next message on.
    func change(to name: String, always: Bool) async -> String {
        guard asked.groups("\\b(?:switch|change|use|using|model|brain|claude|clot|deep ?seek|gemini|gpt|codex)\\b") != nil, ronin.quietBrain == nil else { return "The user did not ask for another brain, so nothing changed." }
        let all = Switch.doors(ronin.cfg), hit = Switch.find(name, all), l = hit.model == nil ? hit.doors : alike(hit.doors); guard !l.isEmpty else { return "There is no brain called \(name). There are: \(all.map(\.title).joined(separator: ", "))." }
        var d = l[0]; if l.count > 1 { guard let id = await ronin.choose("Which one?", l.map { .init(id: $0.mind.id, title: $0.title, note: $0.note) }), let x = l.first(where: { $0.mind.id == id }) else { return "The user picked none, so nothing changed." }; d = x }
        if always { return first(d) }; chosen = d.mind; return await greet(d.mind) ? "Done: from the next message on \(d.title) answers, until this talk ends." : "\(d.title) is picked for this talk, but it can't be reached at this moment. It is tried again with every message, and until it answers another brain does. Tell the user."
    }
    /// Says that a brain is there only after it has been seen there.
    private func arrive(_ d: Switch.Door) async -> String { await greet(d.mind) ? Brain.now(d) : "I can't reach \(d.title) right now. I try it again with everything you ask, and until it is back another brain answers. Say \"switch back\" to stop that." }
    private static func now(_ d: Switch.Door) -> String { "\(d.title) is answering now" + (d.mind.kind == .claude ? ", with \(Claude.modelName(d.mind.model))" : "") + ". It stays like this until this talk ends or you switch again." }
    private static func none(_ n: String) -> String { "I have no brain called \(n). You can add one in Settings, Brain." }

    /// The everyday brain found out that this is real programming. You pick who does it, once in each talk.
    func handOver(_ found: String) async -> String {
        let cfg = ronin.cfg, go = "Do it yourself, and go on now."
        if mine || handed || cfg.coding == "same" || ronin.quietBrain != nil || chosen != nil || mind?.isLogin == true { return "You are the one for this job. " + go }
        if coder == nil {
            let all = Switch.doors(cfg).filter { d in mind.map { !Switch.same($0, d.mind) } ?? true }, fixed = all.first { $0.mind.id == cfg.coding }
            let l = fixed.map { [$0] } ?? all.filter { $0.mind.kind == .claude }; guard !l.isEmpty else { mine = true; return "There is no other brain for coding. " + go }
            if l.count == 1 { coder = l[0].mind } else {
                let me = mind?.name ?? "This one"
                guard let id = await ronin.choose("Which Claude for this coding job?", l.map { .init(id: $0.mind.id, title: $0.title, note: $0.note) } + [.init(id: "", title: "Stay with \(me)", note: "slower with code")]), let d = l.first(where: { $0.mind.id == id }) else { mine = true; return "The user wants you to do it. " + go }
                coder = d.mind
            }
        }
        handing = found.trimmed; next = coder; return "Handed over."
    }
}
