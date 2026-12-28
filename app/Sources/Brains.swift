import Foundation

/// Which brain a job needs. The everyday brain takes everything first, so small things stay quick and cheap. When it sees that a job is long, is programming, or that it is stuck, a stronger one goes on from there.
/// You are asked once for each kind of job, and your answer is kept. What you say about brains always comes first, see Switch.
@MainActor enum Brains {
    enum Job: String { case code, long, stuck, quick
        var says: String { switch self { case .code: "This is a programming job."; case .long: "This is a long job."; case .stuck: "I am stuck on this."; case .quick: "" } }
        var why: String { switch self { case .code: "it is programming"; case .long: "it is a long job"; default: "it was stuck" } }
    }
    /// From the text file, so a new model needs no new program.
    private static let levels: [(Int, String)] = {
        guard let u = Bundle.main.resourceURL?.appending(path: "packs/brains.txt"), let t = try? String(contentsOf: u, encoding: .utf8) else { return [] }
        return t.components(separatedBy: "\n").compactMap { l in l.groups("^([1-5]) (.+)$").map { (Int($0[1])!, $0[2]) } }
    }()
    /// What long jobs and programming take.
    private static let enough = 4
    static func level(_ m: Mind, _ j: Job = .long) -> Int {
        let n = (m.model.isEmpty ? m.name + " " + m.kind.rawValue : m.model).lowercased(), l = levels.first { n.groups($0.1) != nil }?.0 ?? (m.kind == .here ? 1 : 3)
        // What happened here says more than a name: often wrong at this kind of job makes it a weaker one for it.
        if let s = score[key(m)]?[j.rawValue], s.good + s.bad >= 5, s.bad * 10 >= (s.good + s.bad) * 4 { return l - 1 }; return l
    }
    /// The stronger ones that could take a job over, the best choice first. The account that answers now stays, so nobody is asked which one.
    static func above(_ m: Mind, _ j: Job, _ cfg: Config) -> [Switch.Door] {
        guard m.kind != .here else { return [] }; let now = level(m, j); guard now < enough else { return [] }
        let l = Switch.doors(cfg).filter { $0.mind.on && $0.mind.kind != .here && level($0.mind, j) >= enough && level($0.mind, j) > now }
        if m.kind == .claude, let d = l.first(where: { $0.mind.kind == .claude && $0.mind.account == m.account }) { return [d] }
        let first = cfg.minds.first { $0.kind == .claude }?.account
        return l.enumerated().sorted { a, b in let x = (level(a.element.mind, j), a.element.mind.account == first ? 1 : 0), y = (level(b.element.mind, j), b.element.mind.account == first ? 1 : 0); return x != y ? x > y : a.offset < b.offset }.map(\.element)
    }
    static func set(_ j: Job, _ cfg: Config) -> String { j == .code ? cfg.coding : cfg.long }
    /// The one you fixed for this kind of job, when it is another than the one that answers.
    static func fixed(_ m: Mind, _ j: Job, _ cfg: Config) -> Switch.Door? { let id = set(j, cfg); return ["ask", "same"].contains(id) || m.kind == .here ? nil : Switch.doors(cfg).first { $0.mind.id == id && ($0.mind.model != m.model || !Switch.same($0.mind, m)) } }
    /// Whether there is anybody to hand a job to. If not, the brain doesn't hear of it.
    static func offered(_ m: Mind?, _ cfg: Config) -> Bool { guard let m else { return false }; return [Job.code, .long].contains { set($0, cfg) != "same" && (fixed(m, $0, cfg) != nil || set($0, cfg) == "ask" && !above(m, $0, cfg).isEmpty) } }

    // MARK: how each one did on this Mac
    struct Score: Codable { var good = 0, bad = 0, secs = 0 }
    private static var file: URL? { Knowhow.folder?.appending(path: "brains.json") }
    private static var kept: [String: [String: Score]]?
    private static var score: [String: [String: Score]] { if let k = kept { return k }; let s = file.flatMap { try? Data(contentsOf: $0) }.flatMap { try? JSONDecoder().decode([String: [String: Score]].self, from: $0) } ?? [:]; kept = s; return s }
    private static func key(_ m: Mind) -> String { m.model.isEmpty ? m.kind.rawValue : m.model }
    private static var last: (key: String, job: String, at: Date)?
    /// After an answer: whether it ended well, and how long it took. Only counts, nothing of what was said.
    static func did(_ m: Mind?, _ j: Job, good: Bool, secs: Int) {
        guard let m, file != nil else { return }; last = (key(m), j.rawValue, Date()); put(key(m), j.rawValue) { if good { $0.good += 1 } else { $0.bad += 1 }; $0.secs += secs }
    }
    /// "No, that's wrong": the answer before this one was no good after all.
    static func wrong() { guard let l = last, Date().timeIntervalSince(l.at) < 120 else { return }; last = nil; put(l.key, l.job) { if $0.good > 0 { $0.good -= 1; $0.bad += 1 } } }
    private static func put(_ k: String, _ j: String, _ f: (inout Score) -> Void) {
        var s = score; f(&s[k, default: [:]][j, default: Score()]); kept = s; guard let file, let d = try? JSONEncoder().encode(s) else { return }
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true); try? d.write(to: file, options: .atomic)
    }
}

extension Brain {
    /// The brain that answers found out what kind of job this is. You say once who does that kind.
    func handOver(_ kind: String, _ found: String) async -> String {
        let go = "You are the one for this job. Do it yourself, and go on now.", j = Brains.Job(rawValue: kind) ?? .long; if j != .stuck { job = j }
        guard let m = mind, !handed, !picked, side == nil || Brains.set(j, ronin.cfg) != "ask", Brains.set(j, ronin.cfg) != "same", !stay.contains(j.rawValue) else { return go }
        var to = Brains.fixed(m, j, ronin.cfg)
        if to == nil, Brains.set(j, ronin.cfg) == "ask", ronin.quietBrain == nil {
            let l = Brains.above(m, j, ronin.cfg); guard let best = l.first else { return go }
            let what = j == .code ? "programming" : "long jobs"
            // On the same account only the model changes, so that is the name to say.
            func same(_ x: Mind) -> Bool { x.kind == .claude && m.kind == .claude && x.account == m.account }
            func name(_ d: Switch.Door) -> String { same(d.mind) ? Claude.modelName(d.mind.model) : d.title }; let me = same(best.mind) ? Claude.modelName(m.model) : m.name
            let id = await ronin.choose("\(j.says) I recommend \(name(best)). Shall I use it?", l.enumerated().map { i, d in .init(id: d.mind.id, title: name(d), note: (same(d.mind) ? d.title : d.note) + (i == 0 ? ", recommended" : "")) } + [.init(id: "", title: "Stay with \(me)", note: "")], detail: "I ask this once and remember it for \(what). To change it, say \"use \(me) for \(what)\", or open Settings, Coding.")
            guard let id else { stay.insert(j.rawValue); return "The user picked nobody. " + go }   // closed without an answer: asked again another time
            if j == .code { ronin.cfg.coding = id.isEmpty ? "same" : id } else { ronin.cfg.long = id.isEmpty ? "same" : id }   // the settings save themselves
            to = l.first { $0.mind.id == id }; if to == nil { return "The user wants you to do it. " + go }
        }
        guard let to else { return go }; if j == .code { coder = to.mind }; handing = found.trimmed; next = to.mind; reason = j.why; return "Handed over."
    }
}
