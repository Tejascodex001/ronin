import AppKit

/// Your own words: names and terms that speech recognition gets wrong, and how it usually mishears them.
/// They help in three places: the recogniser is told to expect them, wrong spellings are put right before he acts, and the brain knows them.
/// Kept as plain text, one per line, so it can be edited by hand: `Kubernetes: cooper netties`
enum Words {
    struct Word: Equatable { var write: String, heard: [String] = [] }
    static var file = Config.dir.appending(path: "words.txt")
    private static let most = 300
    /// Words that steer him. Turning one of these into something else could make "stop" stop working, so they are never replaced.
    private static let kept: Set<String> = ["yes", "yeah", "yep", "no", "nope", "ok", "okay", "stop", "wait", "cancel", "sure", "don't", "do it", "go ahead", "hold on", "never mind", "delete", "send", "ronin"]
    static func steers(_ w: String) -> Bool { kept.contains(w) }

    // Read again only when the file has changed.
    private static let lock = NSLock(); nonisolated(unsafe) private static var known: [Word] = [], read: Date?
    static var all: [Word] {
        let at = (try? FileManager.default.attributesOfItem(atPath: file.path))?[.modificationDate] as? Date
        return lock.withLock { if at != read { read = at; known = at == nil ? [] : parse((try? String(contentsOf: file, encoding: .utf8)) ?? "") }; return known }
    }
    static func parse(_ s: String) -> [Word] {
        var out: [Word] = []
        for l in s.components(separatedBy: .newlines) where !l.trimmed.hasPrefix("#") {
            let p = l.split(separator: ":", maxSplits: 1).map(String.init); guard let w = p.first.map(clean), !w.isEmpty, out.count < most else { continue }
            join(&out, w, p.count > 1 ? p[1].components(separatedBy: ",") : [])
        }
        return out
    }
    private static func clean(_ s: String) -> String { String(s.split(whereSeparator: \.isWhitespace).joined(separator: " ").filter { !$0.isNewline && $0 != ":" && $0 != "," }.prefix(60)) }
    private static func usable(_ h: String, for w: String) -> Bool { h.filter(\.isLetter).count >= 3 && !kept.contains(h.lowercased()) && h != w }
    private static func join(_ l: inout [Word], _ w: String, _ heard: [String]) {
        let h = heard.map(clean).filter { usable($0, for: w) }, i = l.firstIndex { $0.write.lowercased() == w.lowercased() } ?? l.count
        if i == l.count { l.append(Word(write: w)) } else { l[i].write = w }
        for x in h where !l[i].heard.contains(where: { $0.lowercased() == x.lowercased() }) && l[i].heard.count < 20 { l[i].heard.append(x) }
    }
    /// Adds a word, or new ways it is misheard. Says what was wrong if it could not.
    static func add(_ write: String, heard: [String]) -> String? {
        let w = clean(write); guard w.filter({ $0.isLetter || $0.isNumber }).count >= 2 else { return "A word needs at least two letters." }
        if let bad = heard.map(clean).first(where: { !$0.isEmpty && !usable($0, for: w) && $0 != w }) { return "\"\(bad)\" can't be replaced: it is too short, or a word that steers Ronin." }
        var l = all; if l.count >= most, !l.contains(where: { $0.write.lowercased() == w.lowercased() }) { return "The list is full (\(most) words)." }
        join(&l, w, heard); return save(l)
    }
    static func remove(_ w: String) -> String? { save(all.filter { $0.write != w }) }
    private static func save(_ l: [Word]) -> String? {
        do { try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try (l.map { $0.write + ($0.heard.isEmpty ? "" : ": " + $0.heard.joined(separator: ", ")) }.joined(separator: "\n") + "\n").write(to: file, atomically: true, encoding: .utf8); lock.withLock { read = nil }; return nil
        } catch { return "The word list could not be saved: \(error.localizedDescription)" }
    }

    /// What the recogniser is told to expect.
    static var hints: [String] { all.prefix(100).map(\.write) }
    /// For the brain, which can guess the rest: "cooper netties cluster" next to Kubernetes is clear enough.
    static var note: String { let l = all.prefix(100); return l.isEmpty ? "" : "Names and terms the user uses. Speech recognition may have spelled them wrongly, so read words that sound like one of them that way: " + l.map(\.write).joined(separator: ", ") + "." }

    /// Without the dots, commas and dashes that are left over at the start.
    static func tidy(_ s: String) -> String { s.trimmed.replacing(regex: "^[\\s.,;:!?…-]+(?=\\S)", with: "").trimmed.replacing(regex: "^[.,;:!?…-]+$", with: "") }
    /// Whether a sentence sounds as if more is coming.
    static func unfinished(_ s: String) -> Bool {
        // The recogniser puts a dot or a question mark also where somebody only takes a breath: "list the?", "the current window has...", "type the text called?"
        if s.groups("(?:\\.{2,}|…)$") != nil || s.groups("\\b(?:the|an|my|your|and|or|but|because)[.?!]$") != nil || s.groups("\\b(?:called|named|titled|saying)[.?!]?$") != nil && s.groups("\\b(?:what|how|who)\\b") == nil { return true }
        return s.groups("\\b(?:claude|clause|claud|clot|clod|cloud) (?:to|for)$") == nil && s.groups("[a-z]$|,$") != nil && s.groups("(?:\\b(?:and|or|but|so|to|the|a|an|my|your|in|on|of|for|with|from|like|that|if|because|then|is|are|was|i|you|it|can|could|please|want|also|um|uh)|,)$") != nil
    }
    /// A short command that is complete as it stands, so there is no need to wait for more.
    static func whole(_ s: String) -> Bool { s.groups("^(?:(?:hey|ok|okay|ronin|please|now|just)[, ]+)*(?:scroll (?:up|down)(?: a (?:bit|little)| more)?|(?:a (?:bit|little) )?more|(?:open (?:a )?)?new tab|(?:next|previous) tab|go (?:back|forward)|reload|refresh|zoom (?:in|out)|stop|cancel|never ?mind|yes|no|yeah|nope|pause|resume|mute|unmute|play it|pause it|louder|quieter|go ahead|do it|hello|thanks?|thank you|(?:turn )?(?:the )?volume (?:up|down))[.!?]*$") != nil }
    /// Puts misheard words right in something that was said. Whole words only, everything in one pass, so a fix is never fixed again.
    static func fix(_ s: String, _ words: [Word] = all, common: (String) -> Bool = english) -> String {
        guard !words.isEmpty, !s.isEmpty else { return s }
        // Every way a word may turn up, and what it becomes. The first rule for a spelling wins.
        var to: [String: String] = [:], shapes: [String] = []
        func key(_ x: Substring) -> String { String(x.lowercased().filter { $0.isLetter || $0.isNumber }) }
        func rule(_ from: String, _ w: String, _ shape: String) { let k = key(from[...]); if !k.isEmpty, to[k] == nil { to[k] = w; shapes.append(shape) } }
        func plain(_ x: String) -> String { NSRegularExpression.escapedPattern(for: x).replacingOccurrences(of: " ", with: "[\\s-]+") }
        for w in words { for h in w.heard { rule(h, w.write, plain(h)) } }
        for w in words where !w.write.contains(" ") {
            let l = w.write.filter { $0.isLetter || $0.isNumber }
            // "tail scale" and "anti-gravity": the same letters, only cut up. Short words are left alone, those turn up by chance.
            if l.count >= 6 { rule(w.write, w.write, l.map { NSRegularExpression.escapedPattern(for: String($0)) }.joined(separator: "[\\s-]?")) }
            else if l.count >= 3, !common(w.write.lowercased()) { rule(w.write, w.write, plain(w.write)) }
        }
        guard !shapes.isEmpty else { return s }
        let p = shapes.sorted { $0.count > $1.count }.joined(separator: "|")
        guard let r = try? NSRegularExpression(pattern: "(?<![\\p{L}\\p{N}_@./-])(?:\(p))(?![\\p{L}\\p{N}_@/-]|\\.[\\p{L}\\p{N}])", options: .caseInsensitive) else { return s }
        var out = s
        for m in r.matches(in: s, range: NSRange(s.startIndex..., in: s)).reversed() {
            guard let a = Range(m.range, in: out), let w = to[key(out[a])] else { continue }
            // One ordinary word that only looks like the term, such as "slack", stays as it was said.
            if out[a].lowercased() == w.lowercased(), common(w.lowercased()) { continue }
            out.replaceSubrange(a, with: w)
        }
        return out
    }
    /// Two recognisers heard the same sentence. Where they differ, and the second heard one of `names` in a place that sounds alike, that name goes into the first.
    static func borrow(_ second: String, into first: String, _ names: [String]) -> String {
        guard !second.isEmpty, !first.isEmpty, !names.isEmpty, let r = try? NSRegularExpression(pattern: "[\\p{L}\\p{N}]+(?:['’][\\p{L}]+)?") else { return first }
        func split(_ s: String) -> [(key: String, at: Range<String.Index>)] { r.matches(in: s, range: NSRange(s.startIndex..., in: s)).compactMap { Range($0.range, in: s) }.map { (s[$0].lowercased(), $0) } }
        let a = split(first), b = split(second); guard !a.isEmpty, !b.isEmpty, a.count * b.count < 250_000 else { return first }
        var same = Array(repeating: Array(repeating: 0, count: b.count + 1), count: a.count + 1)
        for i in a.indices.reversed() { for j in b.indices.reversed() { same[i][j] = a[i].key == b[j].key ? same[i + 1][j + 1] + 1 : max(same[i + 1][j], same[i][j + 1]) } }
        var known: [String: String] = [:]; for n in names { let k = n.lowercased().filter { $0.isLetter || $0.isNumber }; if k.count >= 4, known[k] == nil { known[k] = n } }
        var i = 0, j = 0, swaps: [(Range<String.Index>, String)] = []
        while i < a.count || j < b.count {
            if i < a.count, j < b.count, a[i].key == b[j].key { i += 1; j += 1; continue }
            let i0 = i, j0 = j
            while i < a.count || j < b.count, !(i < a.count && j < b.count && a[i].key == b[j].key) { if j >= b.count || i < a.count && same[i + 1][j] >= same[i][j + 1] { i += 1 } else { j += 1 } }
            guard i > i0, j > j0, i - i0 <= 4 else { continue }
            let was = a[i0..<i].map(\.key).joined(), new = b[j0..<j].map(\.key).joined()
            if let n = known[new], alike(was, new) { swaps.append((a[i0].at.lowerBound..<a[i - 1].at.upperBound, n)) }
        }
        var out = first; for (at, n) in swaps.reversed() { out.replaceSubrange(at, with: n) }; return out
    }
    /// At least half of the letters are the same and in the same order.
    private static func alike(_ x: String, _ y: String) -> Bool {
        let a = Array(x), b = Array(y); var row = Array(repeating: 0, count: b.count + 1)
        for c in a { var before = 0; for j in b.indices { let t = row[j + 1]; row[j + 1] = c == b[j] ? before + 1 : max(t, row[j]); before = t } }
        return row[b.count] * 2 >= max(a.count, b.count)
    }
    /// An ordinary English word, which must not be turned into a name each time it is said.
    static func english(_ w: String) -> Bool { NSSpellChecker.shared.checkSpelling(of: w, startingAt: 0, language: "en", wrap: false, inSpellDocumentWithTag: 0, wordCount: nil).location == NSNotFound }
}
