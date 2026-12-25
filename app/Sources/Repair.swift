import Foundation

/// Mends what a model wrote nearly right, and finds tool calls it wrote as plain text. Only for answers that arrived whole:
/// half a command that is made to look complete could do something else than was meant.
enum Repair {
    /// Arguments as valid JSON, or nil when they can't be saved.
    static func json(_ s: String) -> String? {
        // Apple's reader lets a comma too many pass, but the server that gets the call back may not. So everything goes through the mending; what was right comes out unchanged.
        if let m = mend(s) { return m == s.trimmed ? s : m }; return Args(s) != nil ? s : nil
    }
    private static func mend(_ s: String) -> String? {
        // The whole set written as one text.
        if let t = (try? JSONSerialization.jsonObject(with: Data(s.trimmed.utf8), options: .fragmentsAllowed)) as? String { return Args(t) != nil ? t : nil }
        var out: [Character] = [], open: [Character] = [], text = false, skip = false, comma: Int?
        for c in s.trimmed {
            if text {
                if skip { skip = false; out.append(c); continue }
                switch c { case "\\": skip = true; out.append(c); case "\"": text = false; out.append(c); case "\n": out += Array("\\n"); case "\r\n": out += Array("\\r\\n"); case "\r": out += Array("\\r"); case "\t": out += Array("\\t"); default: out.append(c) }
                continue
            }
            if "}]".contains(c) { guard open.last == (c == "}" ? "{" : "[") else { return nil }; open.removeLast(); if let k = comma { out.remove(at: k) }; comma = nil }
            else if !c.isWhitespace { comma = nil; if c == "," { comma = out.count } }
            if "{[".contains(c) { open.append(c) }; if c == "\"" { text = true }; out.append(c)
        }
        // A text that never ended was cut off somewhere, and nobody knows what is missing.
        // The same goes for a comma with nothing after it.
        guard !text, comma == nil, open.count <= 2 else { return nil }
        for c in open.reversed() { out.append(c == "{" ? "}" : "]") }
        let whole = String(out); return Args(whole) != nil ? whole : nil
    }
    /// The real name behind "functions.Read-File" or "read_fil". What fits no tool, or two of them, stays as it is.
    static func name(_ raw: String, _ real: [String]) -> String {
        if real.contains(raw) { return raw }
        let n = raw.trimmed.replacing(regex: "^(?:functions?|tools?|ronin|mcp__ronin_?)[._:/]+", with: "").replacing(regex: ":\\d+$", with: "").replacingOccurrences(of: "([a-z])([A-Z])", with: "$1_$2", options: .regularExpression).lowercased().replacing(regex: "[^a-z0-9]+", with: "_")
        if real.contains(n) { return n }; guard n.count > 4 else { return raw }
        let near = real.filter { Mac.distance($0, n) <= (n.count > 9 ? 2 : 1) }; return near.count == 1 ? near[0] : raw
    }

    // MARK: calls written as text
    static let marks = ["<｜DSML｜", "<|DSML|", "<｜｜DSML｜｜", "<tool_call>", "<function_calls>"]
    enum Found { case prose, calls([Brain.Call]), garbled }
    /// What `s` holds, starting at one of the marks. `type` says of which type an argument of a tool is.
    static func markup(_ s: String, _ real: [String], _ type: (String, String) -> String?) -> Found {
        let t = s.replacing(regex: "[｜|]{1,2}DSML[｜|]{1,2}", with: "").trimmed, dsml = t != s.trimmed
        guard dsml || t.groups("^<tool_call>\\s*(?:\\{|<function=|[\\w.-]+\\s*<arg_key>)|^<function_calls>\\s*<invoke\\b") != nil else { return .prose }
        var calls: [Brain.Call] = [], rest = t
        func add(_ name: String, _ args: String?) -> Bool {
            let n = Repair.name(name, real); guard real.contains(n), let args, let j = json(args) else { return false }
            calls.append(.init(id: "text_\(calls.count)", name: n, args: j)); return true
        }
        /// Text stays text, everything else must be a value.
        func pack(_ tool: String, _ l: [(String, String, String)]) -> String? {
            let n = Repair.name(tool, real); var o: [String: Any] = [:]
            for (k, kind, v) in l {
                if kind == "true" || kind.isEmpty && (type(n, k) ?? "string") == "string" { o[k] = v; continue }
                if let x = try? JSONSerialization.jsonObject(with: Data(v.trimmed.utf8), options: .fragmentsAllowed) { o[k] = x } else if kind.isEmpty { o[k] = v } else { return nil }
            }
            return (try? JSONSerialization.data(withJSONObject: o, options: [.sortedKeys, .withoutEscapingSlashes])).map { String(decoding: $0, as: UTF8.self) }
        }
        for m in all("<invoke\\s+name=\"([^\"]+)\"\\s*>([\\s\\S]*?)</invoke>", t) {
            guard add(m[1], pack(m[1], all("<parameter\\s+name=\"([^\"]+)\"(?:\\s+string=\"(true|false)\")?\\s*>([\\s\\S]*?)</parameter>", m[2]).map { ($0[1], $0[2], $0[3]) })) else { return .garbled }
            rest = rest.replacingOccurrences(of: m[0], with: "")
        }
        for m in all("<tool_call>([\\s\\S]*?)(?:</tool_call>|$)", t) {
            let b = m[1].trimmed; var ok = false
            if b.hasPrefix("{") {
                if let j = json(b), let a = Args(j) { let v = a.raw["arguments"] ?? a.raw["parameters"] ?? [String: Any](); ok = add(a.text("name"), v as? String ?? (try? JSONSerialization.data(withJSONObject: v, options: [.sortedKeys, .withoutEscapingSlashes])).map { String(decoding: $0, as: UTF8.self) }) }
            } else if let f = b.groups("^<function=([^>]+)>([\\s\\S]*)</function>$") {
                ok = add(f[1], pack(f[1], all("<parameter=([^>]+)>\\n?([\\s\\S]*?)\\n?</parameter>", f[2]).map { ($0[1], "", $0[2]) }))
            } else if m[0].hasSuffix("</tool_call>"), let f = b.groups("^([\\w.-]+)\\s*(<arg_key>[\\s\\S]*)$") {
                ok = add(f[1], pack(f[1], all("<arg_key>([\\s\\S]*?)</arg_key>\\s*<arg_value>([\\s\\S]*?)</arg_value>", f[2]).map { ($0[1].trimmed, "", $0[2]) }))
            }
            guard ok else { return .garbled }; rest = rest.replacingOccurrences(of: m[0], with: "")
        }
        rest = rest.replacing(regex: "</?(?:function_calls|tool_calls|tool_call)>", with: "")
        // A call is the last thing a model says. With words after it, it was more likely a quote.
        return calls.isEmpty || !rest.trimmed.isEmpty ? .garbled : .calls(calls)
    }
    private static func all(_ p: String, _ s: String) -> [[String]] {
        guard let r = try? NSRegularExpression(pattern: p) else { return [] }
        return r.matches(in: s, range: NSRange(s.startIndex..., in: s)).map { m in (0..<m.numberOfRanges).map { Range(m.range(at: $0), in: s).map { String(s[$0]) } ?? "" } }
    }
}

/// Sits between the server and your eyes and ears: lets words through, and holds back thoughts and anything that may be a tool call written as text.
struct Sieve {
    private(set) var held = "", said = "", thoughts = ""
    private var wait = "", thinking = false, holding = false
    /// The words that may be shown now.
    mutating func add(_ s: String) -> String {
        if holding { held += s; return "" }; wait += s; var out = ""
        while !wait.isEmpty {
            if thinking {
                if let e = wait.range(of: "</think>") { thoughts += wait[..<e.lowerBound]; wait = String(wait[e.upperBound...]); thinking = false; continue }
                let keep = tail(["</think>"]); thoughts += wait.dropLast(keep); wait = String(wait.suffix(keep)); break
            }
            if (said + out).trimmed.isEmpty, wait.trimmed.hasPrefix("<think>") { wait = String(wait[wait.range(of: "<think>")!.upperBound...]); thinking = true; continue }
            if let m = Repair.marks.compactMap({ wait.range(of: $0)?.lowerBound }).min() {
                let before = said + out + wait[..<m]
                // Between backticks it is an example somebody asked for.
                if before.last == "`" || before.components(separatedBy: "```").count % 2 == 0 { let e = wait.index(after: m); out += wait[..<e]; wait = String(wait[e...]); continue }
                out += wait[..<m]; held = String(wait[m...]); wait = ""; holding = true; break
            }
            let keep = tail(Repair.marks + ((said + out).trimmed.isEmpty ? ["<think>"] : [])); out += wait.dropLast(keep); wait = String(wait.suffix(keep)); break
        }
        said += out; return out
    }
    /// The answer is over: what was only waiting for its next letter is let through.
    mutating func end() -> String { guard !thinking else { thoughts += wait; wait = ""; return "" }; let w = wait; wait = ""; said += w; return w }
    /// It was no call after all.
    mutating func release() -> String { let h = held; held = ""; holding = false; said += h; return h }
    mutating func drop() { held = "" }
    /// How many letters at the end could be the start of one of these.
    private func tail(_ l: [String]) -> Int { l.map { m in (1..<m.count).reversed().first { wait.hasSuffix(m.prefix($0)) } ?? 0 }.max() ?? 0 }
}
