import Foundation

/// Which name was meant when a word was misheard: "new time" is "new tab", "audio browser" is the browser called Ardia, "design sink" the entry "Design sync" in the window.
/// Compares how words sound, not how they are written. Everything here is only a guess, so what is replaced on the spot is held small; the rest goes to the brain as a hint.
enum Sound {
    /// Roughly how it sounds: consonants by their sound, every vowel as V. "Ardia" is VrdV, "audio" VdV.
    static func of(_ s: String) -> [Character] {
        var t = ""
        for w in s.split(whereSeparator: { !$0.isLetter && !$0.isNumber && $0 != "'" && $0 != "’" }).map(String.init) {
            // "RDR" is said letter by letter, and "2" is said "to".
            if let n = numbers[w] { t += n + " " }
            else if w.count >= 2, w.count <= 4, w == w.uppercased(), w.contains(where: \.isLetter), !w.dropFirst().dropLast().contains(where: { "AEIOU".contains($0) }) { t += w.lowercased().map { letters[$0] ?? String($0) }.joined() + " " }
            else { t += w.lowercased().filter(\.isLetter) + " " }
        }
        for (a, b) in spelling { t = t.replacing(regex: a, with: b) }
        var out: [Character] = []; for c in t where c != " " { let x: Character = "aeiouy".contains(c) ? "V" : c; if out.last != x { out.append(x) } }; return out
    }
    private static let numbers = ["0": "zero", "1": "won", "2": "to", "3": "three", "4": "for", "5": "five", "6": "six", "7": "seven", "8": "ate", "9": "nine", "10": "ten", "11": "eleven", "12": "twelve"]
    private static let letters: [Character: String] = ["a": "ay", "b": "bee", "c": "see", "d": "dee", "e": "ee", "f": "ef", "g": "jee", "h": "aych", "i": "iy", "j": "jay", "k": "kay", "l": "el", "m": "em", "n": "en", "o": "oh", "p": "pee", "q": "kew", "r": "ar", "s": "es", "t": "tee", "u": "yoo", "v": "vee", "w": "dabelyoo", "x": "eks", "y": "wiy", "z": "zed"]
    private static let spelling = [("tion\\b", "Sn"), ("ph", "f"), ("tch|ch", "C"), ("sh", "S"), ("\\bkn", "n"), ("\\bwr", "r"), ("wh", "w"), ("igh", "i"), ("ough", "o"), ("augh", "o"), ("th", "T"), ("ck", "k"), ("qu", "kw"), ("x", "ks"), ("ng\\b", "N"), ("c(?=[eiy])", "s"), ("c", "k"), ("dg", "j"), ("(?<=[bcdfgklmnprstvzCST])e\\b", ""), ("\\by", "Y"), ("mb\\b", "m"), ("z", "s")]
    private static let near: [String: Double] = {
        var d: [String: Double] = [:]
        for (p, c) in [("bp", 0.2), ("bm", 0.5), ("pm", 0.6), ("fv", 0.2), ("bv", 0.3), ("pf", 0.4), ("bf", 0.5), ("vw", 0.3), ("td", 0.2), ("tT", 0.3), ("dT", 0.3), ("sS", 0.3), ("sT", 0.4), ("fT", 0.4), ("CS", 0.3), ("Cj", 0.2), ("tC", 0.4), ("Sj", 0.4), ("sC", 0.5), ("kg", 0.2), ("nm", 0.3), ("nN", 0.2), ("lr", 0.5), ("lw", 0.4), ("rw", 0.5), ("Vr", 0.4), ("Vh", 0.3), ("Vw", 0.4), ("VY", 0.3), ("Vl", 0.6), ("td", 0.2), ("kt", 0.7), ("pt", 0.7), ("pk", 0.7), ("gd", 0.7), ("bd", 0.7), ("dn", 0.7)] { let c0 = p.first!, c1 = p.last!; d[String([c0, c1])] = c; d[String([c1, c0])] = c }
        return d
    }()
    private static func swap(_ a: Character, _ b: Character) -> Double { a == b ? 0 : near[String([a, b])] ?? 1 }
    private static func drop(_ c: Character) -> Double { switch c { case "V": 0.25; case "h": 0.25; case "r": 0.4; case "w", "Y", "l": 0.6; default: 0.8 } }
    /// 0 is the same sound, 1 has nothing in common.
    static func gap(_ a: [Character], _ b: [Character]) -> Double {
        guard !a.isEmpty, !b.isEmpty else { return 1 }
        var row = [0.0]; for c in b { row.append(row.last! + drop(c)) }
        for x in a { var next = [row[0] + drop(x)]; for (j, y) in b.enumerated() { next.append(min(row[j] + swap(x, y), row[j + 1] + drop(x), next[j] + drop(y))) }; row = next }
        let full = max(a.reduce(0) { $0 + drop($1) }, b.reduce(0) { $0 + drop($1) }); return min(1, row[b.count] / full)
    }
    static func gap(_ a: String, _ b: String) -> Double { gap(of(a), of(b)) }

    private static func key(_ s: String) -> String { s.lowercased().filter { $0.isLetter || $0.isNumber } }
    /// The words of a sentence and where they stand.
    private static func split(_ s: String) -> [Range<String.Index>] {
        guard let r = try? NSRegularExpression(pattern: "[\\p{L}\\p{N}]+(?:['’][\\p{L}]+)?") else { return [] }
        return r.matches(in: s, range: NSRange(s.startIndex..., in: s)).compactMap { Range($0.range, in: s) }
    }
    /// Names worth listening for: said in one to five words, no sentences, no bare numbers.
    static func names(_ l: [String], most: Int = 150) -> [String] {
        var seen: Set<String> = [], out: [String] = []
        for x in l { let n = x.replacing(regex: "\\s*[(\\[|•·–—:].*$|[^\\p{L}\\p{N} '&.+-]", with: "").replacing(regex: "\\s+", with: " ").trimmed, k = key(n); guard k.filter(\.isLetter).count >= 3, n.count <= 40, n.split(separator: " ").count <= 5, seen.insert(k).inserted else { continue }; out.append(n); if out.count == most { break } }
        return out
    }

    /// Takes a name from the second hearing, which knew what to expect, into the first, which is the better one for plain sentences.
    static func borrow(_ second: String, into first: String, _ names: [String]) -> String {
        let a = split(first), b = split(second); guard !a.isEmpty, !b.isEmpty, a.count * b.count < 90_000 else { return first }
        let x = a.map { key(String(first[$0])) }, y = b.map { key(String(second[$0])) }, known = Dictionary(names.map { (key($0), $0) }, uniquingKeysWith: { l, _ in l })
        var out = first, swaps: [(Range<String.Index>, String)] = [], j = 0
        while j < y.count {
            guard let n = (1...5).reversed().first(where: { j + $0 <= y.count && known[y[j..<j + $0].joined()] != nil }), let name = known[y[j..<j + n].joined()], key(name).count >= 4 else { j += 1; continue }
            // Where the same place is in the first: the run of words there that sounds most like it, near the same spot. What is a name already stays.
            let want = of(name), alike = x.first == y.first && j == 1 && j + n == y.count; var best: (Range<Int>, Double)?
            if alike, x.count <= 5, known[x.dropFirst().joined()] == nil { let g = gap(of(a.dropFirst().map { String(first[$0]) }.joined(separator: " ")), want); if g < 0.62 { best = (1..<x.count, g) } }
            for i in max(0, j - 3)..<max(max(0, j - 3), min(x.count, j + 4)) { for m in 1...max(1, n + 2) where i + m <= x.count { let g = gap(of(a[i..<i + m].map { String(first[$0]) }.joined(separator: " ")), want); if g < min(0.45, best?.1 ?? 1) - 0.0001 { best = (i..<i + m, g) } } }
            if let (r, _) = best, !same(x[r], y[j..<j + n]), !(known[x[r].joined()] != nil && x[r].joined() != key(name)), !x[r].contains(where: Words.steers), swaps.last.map({ $0.0.upperBound <= a[r.lowerBound].lowerBound }) ?? true { swaps.append((a[r.lowerBound].lowerBound..<a[r.upperBound - 1].upperBound, name)) }
            j += n
        }
        for (r, n) in swaps.reversed() { out.replaceSubrange(r, with: n) }; return out
    }

    /// The same words, give or take an "a" or "the".
    private static func same(_ a: ArraySlice<String>, _ b: ArraySlice<String>) -> Bool { let l: Set = ["a", "an", "the", "my"]; return a.filter { !l.contains($0) } == b.filter { !l.contains($0) } }
    private static let point = "^(?:(?:can|could|will|would|please|just|now|okay|ok|you|so|and|then|hey|ronin)[, ]+)*(?:click|press|tap|select|choose|pick|hit|open|show|launch|start|close|quit|go to|goto|switch to|click on|tap on|press on)(?: me)?(?: on)? (?:(?:the|my|a|an|on|to) )*"
    /// "Open my audio browser": what comes right after a word that points at something is a name, and when no such name is there, the one that sounds like it was meant.
    /// `there` are the names in the window, `apps` the programs on this Mac.
    static func point(_ s: String, there: [String], apps: [String]) -> String {
        guard let r = s.range(of: point, options: [.regularExpression, .caseInsensitive]), r.upperBound < s.endIndex else { return s }
        let verb = s[r].lowercased(), rest = String(s[r.upperBound...]), w = split(rest); guard !w.isEmpty else { return s }
        let opens = verb.contains("open") || verb.contains("launch") || verb.contains("start") || verb.contains("go") || verb.contains("switch") || verb.contains("quit") || verb.contains("close")
        if rest.groups("^(?:\\S+ ){1,2}browser\\b") != nil { return s }   // the user has one of those, see Ronin.one
        let all = there + (opens ? apps : []), keys = Set(all.map(key)); var best: (Int, String, Double)?, second = 1.0
        // How many of the words are the name: up to the end, or to where the sentence goes on.
        for m in 1...min(5, w.count) {
            let said = String(rest[w[0].lowerBound..<w[m - 1].upperBound]); if keys.contains(key(said)) { return s }   // it is there, just as it was said
            let end = m == w.count || rest[w[m]].lowercased().groups("^(?:and|then|for|please|browser|app|button|tab|page|menu|icon|on|in|at|to|now)$") != nil; guard end else { continue }
            let v = of(said); guard v.filter({ $0 != "V" }).count >= 1 else { continue }
            for n in all where key(n).count >= 4 { let g = gap(v, of(n)); if g < (best?.2 ?? 1) { if best.map({ key($0.1) != key(n) }) ?? false { second = best!.2 }; best = (m, n, g) } else if g < second, key(n) != key(best?.1 ?? "") { second = g } }
        }
        // A button that sends, deletes or pays is never put there: that is for the brain to think about.
        guard let (m, n, g) = best, g <= (n.groups("\\b(?:send|delete|remove|buy|pay|order|post|publish|submit|check ?out|erase|sign out|log out|quit)\\b") == nil ? verb.contains("start") ? 0.12 : 0.3 : -1), second - g > 0.08 || g < 0.1 else { return s }
        let said = rest[w[0].lowerBound..<w[m - 1].upperBound]; if Words.steers(key(String(said))) { return s }
        // "Audio" and "Ardia" are close, but an app is only put there when nothing else is called so.
        if Mac.site(String(said)) != nil { return s }
        return String(s[..<r.upperBound]) + n + rest[w[m - 1].upperBound...]
    }
    /// Everything together: the better sentence, and what else may have been meant.
    static func mend(_ first: String, _ second: String, there: [String], apps: [String]) -> String {
        // "To... can you": a scrap from the cut between two sentences.
        let first = first.replacing(regex: "^(?i:to|a|an|the|and|so|of|in|on|at|is|it|i|uh|um)\\s*(?:\\.{2,}|…)[.\\s]*(?=\\w)", with: "").replacing(regex: "^(?i:to|a|an|the|and|so|of|in|on|at|is|it|you|uh|um)\\. +(?=[A-Z])", with: "")
        var t = borrow(second, into: first, there + apps)
        // The first one sometimes loses the word a sentence starts with: "a screenshot", where the other heard "take a screenshot". A "to" in front is only left over from the sentence before.
        let a = split(t).map { key(String(t[$0])) }, r = split(second), b = r.map { key(String(second[$0])) }
        if a.count >= 2, b.count > a.count, b.count - a.count <= 2, Array(b.suffix(a.count)) == a, b[0].groups("^(?:take|make|open|play|show|find|tell|read|send|write|turn|move|close|click|press|type|start|stop|pause|save|copy|call|look|search|scroll|switch|create|delete|draft|remind|book|check|go|add|put|set|run|get|ask|fix)$") != nil { t = second[..<r[b.count - a.count].lowerBound] + t.prefix(1).lowercased() + t.dropFirst() }
        // "Quick checkout", "big compose": a click on something that is there.
        if let g = t.groups("^(?:quick|big|clip|clique|quit|cleek|lick) (?:on )?(?:the )?(.+?)[.!?]*$") { let k = key(g[1]), v = of(g[1]); if let n = there.first(where: { key($0) == k }) ?? there.first(where: { key($0).count >= 5 && gap(v, of($0)) < 0.2 }), !(t.lowercased().hasPrefix("quit") && apps.contains { key($0) == k }) { t = "Click " + n } }
        return point(t, there: there, apps: apps)
    }
    private static func words(_ s: String) -> [String] { split(s).map { key(String(s[$0])) } }
    /// Whether the other hearing says something else, and not only the same with a small word more or less.
    static func differs(_ a: String, _ b: String) -> Bool { let x = words(a), y = words(b); return y.count >= 2 && x.filter { $0.count > 2 } != y.filter { $0.count > 2 } }
    /// How many words of `t` he didn't say himself.
    static func strange(_ t: String, _ said: String) -> Int { let b = Set(words(said)); return words(t).filter { !b.contains($0) }.count }
    /// He was still talking when you began: his words come first, then yours. This is your part, or nil when there is none.
    static func after(_ t: String, _ said: String) -> String? {
        let b = Set(words(said)), at = split(t), w = words(t); guard w.count >= 3 else { return nil }
        for k in w.indices where !b.contains(w[k]) && w.count - k >= 2 { let n = w[k...].filter { !b.contains($0) }.count; if n >= 2, Double(n) >= Double(w.count - k) * 0.5 { return String(t[at[k].lowerBound...]) } }
        return nil
    }
    /// Whether nearly all words of `t` stand in `said`, in that order: then it is an echo.
    static func within(_ t: String, _ said: String) -> Bool {
        let a = words(t), b = words(said); guard !a.isEmpty, !b.isEmpty else { return false }; var row = Array(repeating: 0, count: b.count + 1)
        for x in a { var before = 0; for j in b.indices { let k = row[j + 1]; row[j + 1] = x == b[j] || x.count > 3 && gap(x, b[j]) < 0.2 ? before + 1 : max(k, row[j]); before = k } }
        return Double(row[b.count]) >= Double(a.count) * (a.count < 4 ? 1 : 0.75)
    }
    /// Names in the window that sound like something in the sentence without being in it: a hint for the brain.
    static func maybe(_ s: String, _ there: [String]) -> [String] {
        let w = split(s), have = key(s); guard !w.isEmpty, w.count < 60 else { return [] }; var out: [(String, Double)] = []
        for n in there where key(n).count >= 5 && !have.contains(key(n)) {
            let want = of(n), k = n.split(separator: " ").count; guard want.filter({ $0 != "V" }).count >= 3 else { continue }; var g = 1.0
            for i in w.indices { for m in max(1, k - 1)...(k + 1) where i + m <= w.count { g = min(g, gap(of(String(s[w[i].lowerBound..<w[i + m - 1].upperBound])), want)) } }
            if g <= (k > 1 ? 0.34 : 0.26) { out.append((n, g)) }
        }
        return out.sorted { $0.1 < $1.1 }.prefix(4).map(\.0)
    }
    /// A short command with one word misheard, such as "new time". `fits` says whether a sentence is a command.
    static func command(_ s: String, _ fits: (String) -> Bool) -> String? {
        let w = s.split(separator: " ").map(String.init); guard w.count >= 2, w.count <= 6, !fits(s) else { return nil }; var best: (String, Double)?
        for i in w.indices { let v = of(w[i]); if v.count < 2 { continue }
            for x in ["tab", "page", "scroll", "zoom", "refresh", "reload", "next", "previous", "new", "down", "up", "back", "forward", "top", "bottom"] where x != w[i].lowercased() {
                let g = gap(v, of(x)); guard g <= 0.34, g < (best?.1 ?? 1) else { continue }; var t = w; t[i] = x; let c = t.joined(separator: " "); if fits(c) { best = (c, g) }
            } }
        return best?.0
    }
}
