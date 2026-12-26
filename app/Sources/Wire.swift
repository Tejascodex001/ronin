import Foundation

/// Refuses to follow a server to another address: the key and the talk would go along.
final class NoDetour: NSObject, URLSessionTaskDelegate, Sendable {
    static let one = NoDetour()
    func urlSession(_ s: URLSession, task: URLSessionTask, willPerformHTTPRedirection r: HTTPURLResponse, newRequest: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) { completionHandler(nil) }
}

/// The line to a server: asks, listens while the answer comes in, and learns what this server does not like.
@MainActor enum Wire {
    struct Reply { var text = "", calls: [Brain.Call] = [], long = false, whole = false, why = "", blocks: [[String: Any]] = [], garbled = false, lost = false, markup = "", spent = 0, wait = 0.0, letters = 0 }
    enum Trouble: LocalizedError {
        case status(Int, String, Mind), noTools(Mind), noKey(Mind), badAddress(Mind), small(Mind), declined(Mind)
        /// Plain words, and never the server's own text where that could hold a key.
        var errorDescription: String? {
            switch self {
            case .noTools(let m): "The model \(m.model) can't use tools, so it can't be Ronin's brain. Pick another model for \(m.name) in Settings, Brain."
            case .noKey(let m): "The key for \(m.name) is missing, or macOS didn't let me read it. Put it in again in Settings, Brain."
            case .badAddress(let m): Address.place(m.url) == nil ? "The address of \(m.name) is not valid. Check it in Settings, Brain." : Address.refused
            case .small(let m): "The model \(m.model) can't hold enough text at once for Ronin. Give it a bigger context size, or pick another model in Settings, Brain."
            case .declined(let m): "\(m.name) declined to answer that."
            case .status(let c, let t, let m):
                switch c {
                case 300...399: "\(m.name) sent me on to another address. I don't follow that, because your key and your words would go there too. Check the address in Settings, Brain."
                case 401, 403: "\(m.name) didn't accept the key. Check it in Settings, Brain."
                case 402: "\(m.name) says there is no credit left."
                case 404: "\(m.name) doesn't know the model \(m.model), or the address is wrong. Check both in Settings, Brain."
                case 429: t.groups("credit|billing|insufficient|quota") != nil ? "\(m.name) says your credit or limit is used up." : "\(m.name) is getting too many requests right now. Try again in a moment."
                case 500...: "\(m.name) has a problem right now (error \(c))."
                default: "\(m.name) answered with error \(c). \(t.prefix(160))"
                }
            }
        }
        /// Another brain may do better.
        var passOn: Bool { switch self { case .status(let c, _, _): c >= 500 || [401, 402, 403, 404, 408, 429].contains(c) || 300..<400 ~= c; case .noTools, .noKey, .badAddress, .small: true; case .declined: false } }
    }

    #if RONIN_TEST
    /// The tests don't sit out the whole wait.
    private static let haste = ProcessInfo.processInfo.environment["RONIN_HASTE"].flatMap(Double.init) ?? 1
    #else
    private static let haste = 1.0
    #endif

    // MARK: asking
    static func head(_ m: Mind, _ path: String, wait: Double, key: String? = nil) throws -> URLRequest {
        guard Address.place(m.url) != nil, let u = URL(string: m.url + path) else { throw Trouble.badAddress(m) }
        var q = URLRequest(url: u, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: wait); q.httpShouldHandleCookies = false
        if m.kind == .anthropic { q.setValue("2026-10-21", forHTTPHeaderField: "anthropic-version") }
        if m.locked || key != nil {
            guard Address.mayCarryKey(m.url) else { throw Trouble.badAddress(m) }; guard let k = key ?? Keys.read(m) else { throw Trouble.noKey(m) }
            m.kind == .anthropic ? q.setValue(k, forHTTPHeaderField: "x-api-key") : q.setValue("Bearer " + k, forHTTPHeaderField: "Authorization")
        }
        return q
    }
    /// The question as this kind of server wants it. The order of everything in it must stay the same from one question to the next, or the server reads it all again.
    static func ask(_ m: Mind, _ q: Quirks, system: String, talk: [[String: Any]], tools: [Tool], use: Bool, words: Int, effort: String, stream: Bool, key: String? = nil) throws -> URLRequest {
        var r = try head(m, m.kind == .anthropic ? "/messages" : "/chat/completions", wait: 240, key: key); r.httpMethod = "POST"; r.setValue("application/json", forHTTPHeaderField: "Content-Type")
        var body: [String: Any] = ["model": m.model, "stream": stream]
        if m.kind == .anthropic {
            body["max_tokens"] = min(words * 2, q.words ?? .max); body["system"] = system; body["messages"] = claude(talk, q); body["cache_control"] = ["type": "ephemeral"]
            body["tools"] = tools.map { t -> [String: Any] in var d = t.mcp; d["input_schema"] = d.removeValue(forKey: "inputSchema"); if stream { d["eager_input_streaming"] = true }; return d }; if !use { body["tool_choice"] = ["type": "none"] }
            if q.effort == "ask" { body["output_config"] = ["effort": effort] }
            // Old window lists are shortened during a long job. Thoughts that came before such a change are then dropped by the service, not refused.
            if q.think { body["thinking"] = ["type": "adaptive", "block_binding": ["prefix_mismatch_behavior": "drop_block"]] as [String: Any]; r.setValue("thinking-binding-controls-2026-08-01", forHTTPHeaderField: "anthropic-beta") }
        } else {
            if q.heat { body["temperature"] = 0.4 }; if q.effort != "omit" { body["reasoning_effort"] = q.effort == "none" ? "none" : effort }; body[q.limit] = min(words, q.words ?? .max)
            body["messages"] = [["role": "system", "content": system]] + plain(talk, q, short: m.host.hasSuffix("mistral.ai"))
            body["tools"] = tools.map(\.schema); if !use { body["tool_choice"] = "none" }   // the list itself must stay, or DeepSeek reads everything again
        }
        r.httpBody = try JSONSerialization.data(withJSONObject: body, options: .sortedKeys); return r
    }
    /// The model's thoughts ride along under a name of our own; here they get the name this server knows, or are left out.
    private static func plain(_ talk: [[String: Any]], _ q: Quirks, short: Bool) -> [[String: Any]] {
        // Mistral takes only names of nine letters for calls, also for those another brain made earlier.
        func nine(_ s: String) -> String { if s.groups("^[a-z0-9]{9}$") != nil { return s }; let n = String(s.utf8.reduce(UInt64(14695981039346656037)) { ($0 ^ UInt64($1)) &* 1099511628211 }, radix: 36); return String(("000000000" + n).suffix(9)) }
        return talk.map { m in
            var m = m; let w = m.removeValue(forKey: "why"); m["blocks"] = nil; if let w, let f = q.why, !f.isEmpty { m[f] = w }; guard short else { return m }
            if let i = m["tool_call_id"] as? String { m["tool_call_id"] = nine(i) }; if let l = m["tool_calls"] as? [[String: Any]] { m["tool_calls"] = l.map { c in var c = c; c["id"] = nine(c["id"] as? String ?? ""); return c } }; return m
        }
    }
    /// The same talk in Anthropic's form: tool results belong to the user, and two messages of one side become one.
    private static func claude(_ talk: [[String: Any]], _ q: Quirks) -> [[String: Any]] {
        var out: [(String, [[String: Any]])] = []
        for m in talk {
            let role = m["role"] as? String ?? "user", text = m["content"] as? String ?? ""; var l: [[String: Any]] = []
            if role == "tool" { l = [["type": "tool_result", "tool_use_id": m["tool_call_id"] ?? "", "content": text.isEmpty ? "(nothing)" : text]] }
            else if let parts = m["content"] as? [[String: Any]] {
                l = parts.compactMap { p in
                    if let t = p["text"] as? String { return ["type": "text", "text": t] }
                    guard let u = (p["image_url"] as? [String: Any])?["url"] as? String, let c = u.range(of: ";base64,") else { return nil }
                    return ["type": "image", "source": ["type": "base64", "media_type": String(u[..<c.lowerBound].dropFirst(5)), "data": String(u[c.upperBound...])]]
                }
            } else {
                let calls = (m["tool_calls"] as? [[String: Any]] ?? []).map { c -> [String: Any] in let f = c["function"] as? [String: Any] ?? [:]; return ["type": "tool_use", "id": c["id"] ?? "", "name": f["name"] ?? "", "input": Args(f["arguments"] as? String ?? "")?.raw ?? [:]] }
                // Its own pieces go back in the order they came, or it can't use its thoughts again.
                if q.think, let b = m["blocks"] as? [[String: Any]] { l = b.compactMap { x in x["type"] as? String == "tool_use" ? calls.first { $0["id"] as? String == x["id"] as? String } : x } }
                else { if !text.trimmed.isEmpty { l = [["type": "text", "text": text]] }; l += calls }
            }
            guard !l.isEmpty else { continue }; let side = role == "assistant" ? role : "user"
            if out.last?.0 == side { out[out.count - 1].1 += l } else { out.append((side, l)) }
        }
        return out.map { ["role": $0.0, "content": $0.1] }
    }

    // MARK: listening
    /// Asks and listens. A refusal that says what was wrong is answered by asking again without that; nothing has happened yet at that point.
    static func say(_ m: Mind, system: String, talk: [[String: Any]], tools: [Tool], use: Bool, words: Int = 16_000, effort: String, patience: Int = 0, ponder: Double = 0, key: String? = nil, dump: ((Data) -> Void)? = nil, stumbled: (() -> Void)? = nil, _ chunk: (String) -> Void) async throws -> Reply {
        var q = Quirks.of(m), tries = 0, waits = 0, effort = effort, ponder = ponder, lost = false, talk = talk
        // In the middle of a job, or when there is no other brain, nobody else can take over from here, and an hour of work may hang on it. So a line that breaks, or a server that stumbles or starts again, gets about three minutes.
        // Not when part of the answer was already shown: it would come twice.
        var shown = false; let chunk: (String) -> Void = { shown = true; chunk($0) }
        func hold(_ why: String, _ s: Double? = nil, most: Int = 8) async throws -> Bool {
            guard !shown, waits < min(most, patience) else { return false }; waits += 1; stumbled?(); Trail.add("  \(m.name) stumbled, trying again (\(waits)): \(why.prefix(120))"); try await Task.sleep(for: .seconds(min(30, s ?? 1.5 * pow(2, Double(waits))) * haste)); return true
        }
        while true {
            let r = try ask(m, q, system: system, talk: talk, tools: tools, use: use, words: words, effort: effort, stream: true, key: key); if let b = r.httpBody { dump?(b) }
            do { var a = try await listen(r, m, tools, use, q.effort == "omit" ? 0 : ponder * haste, chunk); if tries > 0 { q.why = q.why ?? Quirks.of(m).why; Quirks.set(q, m) }; a.lost = lost; return a }
            // It only thinks and thinks: asked again without thinking, it acts. Nothing was said or done yet.
            // What it thought so far goes along, or it would act on nothing and make careless mistakes.
            catch let l as Lost {
                Trail.add("  \(m.name) thought for \(Int(ponder)) s without a word, asked again without thinking"); effort = "none"; ponder = 0; lost = true
                talk.append(["role": "user", "content": "(The app: you have thought long enough, the user is waiting. These were your thoughts so far, only you see them:\n\(l.why.suffix(5000))\nGo on from there: call the next tool now, or give the answer if it is certain.)"])
            }
            catch let e as URLError where e.code != .cancelled { try Task.checkCancellation(); guard try await hold("line \(e.code.rawValue)", most: e.code == .timedOut ? 2 : 8) else { throw e } }
            catch Trouble.status(let c, let t, _) where [400, 404, 413, 422].contains(c) {
                let l = t.lowercased()
                // The question itself did not arrive whole. That is the line's fault, so the same question goes out again, also the first one of a job.
                if c == 400, l.groups("incomplete|truncated|unexpected (?:end|eof)|premature|connection (?:reset|closed)|(?:reading|read) (?:the )?(?:request )?body") != nil {
                    if try await hold(l) { continue }; if patience == 0, !shown, waits == 0 { waits = 1; try await Task.sleep(for: .milliseconds(500)); continue }; throw Trouble.status(502, t, m)
                }
                if l.groups("tool|function.?call") != nil, l.groups("(?:does ?n[o']t|not|no endpoints? found that|unable to|requires?).{0,40}(?:support|enable|--enable|tool use)") != nil, l.groups("effort") == nil { q.tools = false; Quirks.set(q, m); throw Trouble.noTools(m) }
                tries += 1; let sent = min(words, q.words ?? .max)
                guard c != 404, tries < 7, q.learn(t, sent: sent) else { throw l.groups("context.{0,10}(?:length|window|size)") != nil ? Trouble.small(m) : Trouble.status(c, t, m) }
            } catch Trouble.status(let c, let t, _) where c == 408 || c == 429 && t.groups("credit|billing|insufficient|quota") == nil || c >= 500 {
                guard try await hold("error \(c)", Double(t.groups("^\\[wait (\\d+)\\]")?[1] ?? "")) else { throw Trouble.status(c, t, m) }
            }
        }
    }
    private struct Lost: Error { let why: String }
    private static func listen(_ r: URLRequest, _ m: Mind, _ tools: [Tool], _ use: Bool, _ ponder: Double, _ chunk: (String) -> Void) async throws -> Reply {
        let sent = r.value(forHTTPHeaderField: "x-api-key") ?? r.value(forHTTPHeaderField: "Authorization")?.replacingOccurrences(of: "Bearer ", with: "")
        let (bytes, h) = try await URLSession.shared.bytes(for: r, delegate: NoDetour.one)
        if let h = h as? HTTPURLResponse, h.statusCode != 200 {
            var t = ""; for try await l in bytes.lines { t += l; if t.count > 1500 { break } }
            if let j = (try? JSONSerialization.jsonObject(with: Data(t.utf8))) { t = said(j) ?? t }
            throw Trouble.status(h.statusCode, (h.value(forHTTPHeaderField: "retry-after").flatMap(Int.init).map { "[wait \($0)] " } ?? "") + Keys.scrub(t, sent), m)
        }
        let t0 = Date(); var since: Date?, a = Reply(), calls: [Int: Brain.Call] = [:], sieve = Sieve(), blocks: [Int: [String: Any]] = [:]
        func words(_ s: String) { let w = sieve.add(s); if !w.isEmpty { a.text += w; chunk(w) } }
        // Now and then a model falls into saying the same lines over and over, for minutes. Then what came so far is taken as cut off.
        var got = 0, looked = 0
        func circles(_ s: String) -> Bool { let t = String(s.suffix(5000)); guard t.count == 5000 else { return false }; let end = String(t.suffix(150)); return Set(end).count > 6 && t.components(separatedBy: end).count > 6 }
        do { for try await line in bytes.lines {
            guard line.hasPrefix("data:") else { continue }
            let d = line.dropFirst(5).trimmingCharacters(in: .whitespaces); if d == "[DONE]" { a.whole = true; break }
            guard let j = try? JSONSerialization.jsonObject(with: Data(d.utf8)) as? [String: Any] else { continue }
            if a.wait == 0 { a.wait = Date().timeIntervalSince(t0) }
            if let e = j["error"], !(e is NSNull) { throw Trouble.status((e as? [String: Any])?["code"] as? Int ?? 500, Keys.scrub(said(j) ?? "", sent), m) }
            if let u = j["usage"] as? [String: Any] { a.spent = u["prompt_tokens"] as? Int ?? a.spent }
            if m.kind == .anthropic { let w = try piece(j, &a, &blocks, m); if !w.isEmpty { words(w) }; continue }
            guard let one = (j["choices"] as? [[String: Any]])?.first else { continue }
            if let f = one["finish_reason"] as? String { a.whole = true; if f == "length" { a.long = true } }; guard let delta = one["delta"] as? [String: Any] else { continue }
            if let w = delta["reasoning_content"] as? String ?? delta["reasoning"] as? String { a.why += w; if since == nil, !w.isEmpty { since = Date() }; if ponder > 0, a.text.isEmpty, calls.isEmpty, let s = since, Date().timeIntervalSince(s) > (a.why.count > 4000 ? ponder : ponder * 3) { throw Lost(why: a.why) } }
            if let c = delta["content"] as? String, !c.isEmpty { words(c) }
            for t in delta["tool_calls"] as? [[String: Any]] ?? [] {
                let i = t["index"] as? Int ?? calls.count; var c = calls[i] ?? Brain.Call()
                if let s = t["id"] as? String, !s.isEmpty { c.id = s }; if let x = t["extra_content"] as? [String: Any] { c.extra = x }
                if let f = t["function"] as? [String: Any] { c.name += f["name"] as? String ?? ""; c.args += f["arguments"] as? String ?? "" }
                calls[i] = c
            }
            got += 1; if got - looked > 400 { looked = got; if circles(a.text) || calls.values.contains(where: { circles($0.args) }) || circles(a.why) && a.text.isEmpty && calls.isEmpty { Trail.add("  \(m.name) went round in circles after \(got) pieces and was cut off"); break } }
        } } catch let e as URLError where e.code != .cancelled && !a.text.isEmpty { Trail.add("  \(m.name) broke off in the middle of an answer: \(e.code.rawValue)") }   // what came is kept, and he is asked to go on from there
        // An answer that simply stops was cut off on the way, whatever it looks like.
        if !a.whole { a.long = true }
        a.letters = a.text.count + a.why.count + calls.values.reduce(0) { $0 + $1.args.count }
        a.calls = calls.sorted { $0.key < $1.key }.map { var c = $0.value; if c.id.isEmpty { c.id = "call_\($0.key)" }; return c }
        for (i, b) in blocks.sorted(by: { $0.key < $1.key }) {
            var b = b; if b["type"] as? String == "tool_use" { a.calls.append(.init(id: b["id"] as? String ?? "call_\(i)", name: b["name"] as? String ?? "", args: b.removeValue(forKey: "json") as? String ?? "")) }
            if b["type"] as? String == "text", (b["text"] as? String ?? "").trimmed.isEmpty { continue }; a.blocks.append(b)
        }
        let rest = sieve.end(); if !rest.isEmpty { a.text += rest; chunk(rest) }
        if !sieve.held.isEmpty {
            let kinds = Dictionary(tools.map { t in (t.name, Dictionary(t.needs.map { ($0.name, $0.type) }) { x, _ in x }) }) { x, _ in x }
            switch a.long ? Repair.Found.garbled : Repair.markup(sieve.held, tools.map(\.name), { kinds[$0]?[$1] }) {
            case .prose: let p = sieve.release(); a.text += p; chunk(p)
            case .calls(let l) where use && a.calls.isEmpty: a.calls = l; a.markup = sieve.held
            default: a.garbled = a.calls.isEmpty
            }
        }
        // What is only half there is never mended.
        if !a.long { for i in a.calls.indices { a.calls[i].name = Repair.name(a.calls[i].name, tools.map(\.name)); a.calls[i].args = Repair.json(a.calls[i].args) ?? a.calls[i].args } }
        return a
    }
    private static func said(_ j: Any) -> String? {
        let o = (j as? [Any])?.first as? [String: Any] ?? j as? [String: Any], e = o?["error"]; let t = (e as? [String: Any])?["message"] as? String ?? e as? String ?? o?["message"] as? String ?? (o?["detail"].map { "\($0)" })
        // OpenRouter keeps what the real company said one level deeper.
        let raw = ((e as? [String: Any])?["metadata"] as? [String: Any])?["raw"] as? String; return t.map { $0 + (raw.map { " " + $0 } ?? "") }
    }
    /// Takes in one piece of an answer in Anthropic's form and gives back the words in it.
    private static func piece(_ j: [String: Any], _ a: inout Reply, _ blocks: inout [Int: [String: Any]], _ m: Mind) throws -> String {
        let i = j["index"] as? Int ?? 0, d = j["delta"] as? [String: Any] ?? [:]
        switch j["type"] as? String ?? "" {
        case "content_block_start": if var b = j["content_block"] as? [String: Any] { if b["type"] as? String == "tool_use" { b["json"] = "" }; blocks[i] = b }
        case "content_block_delta":
            func more(_ k: String, _ s: Any?) { blocks[i, default: [:]][k] = (blocks[i]?[k] as? String ?? "") + (s as? String ?? "") }
            switch d["type"] as? String ?? "" { case "text_delta": more("text", d["text"]); return d["text"] as? String ?? ""; case "input_json_delta": more("json", d["partial_json"]); case "thinking_delta": more("thinking", d["thinking"]); case "signature_delta": more("signature", d["signature"]); default: break }
        case "message_delta":
            guard let s = d["stop_reason"] as? String else { return "" }; a.whole = true
            if s == "refusal" { throw Trouble.declined(m) }; if s == "max_tokens" || s == "model_context_window_exceeded" { a.long = true }
        default: break
        }
        return ""
    }

    // MARK: looking around
    struct Model: Sendable, Equatable { var id: String, name: String, eyes: Bool?, tools: Bool? = nil }
    /// What the server says it can run. Throws when it is not there or says no.
    static func models(_ m: Mind, wait: Double = 5, key: String? = nil) async throws -> [Model] {
        var q = try head(m, "/models" + (m.kind == .anthropic ? "?limit=200" : ""), wait: wait, key: key); q.httpMethod = "GET"
        let s = URLSessionConfiguration.ephemeral; s.timeoutIntervalForRequest = wait; s.timeoutIntervalForResource = wait; let web = URLSession(configuration: s); defer { web.finishTasksAndInvalidate() }
        let (d, h) = try await web.data(for: q, delegate: NoDetour.one)
        if let c = (h as? HTTPURLResponse)?.statusCode, c != 200 { throw Trouble.status(c, "", m) }
        let j = try? JSONSerialization.jsonObject(with: d), l = (j as? [String: Any])?["data"] as? [[String: Any]] ?? j as? [[String: Any]] ?? []
        return l.compactMap { x in
            guard let id = x["id"] as? String else { return nil }; let id1 = id.hasPrefix("models/") ? String(id.dropFirst(7)) : id
            return Model(id: id1, name: x["display_name"] as? String ?? x["name"] as? String ?? id1, eyes: sees(x), tools: (x["supported_parameters"] as? [String]).map { $0.contains("tools") } ?? ((x["capabilities"] as? [String: Any])?["function_calling"] as? Bool))
        }
    }
    /// Every service writes it down in its own way.
    private static func sees(_ x: [String: Any]) -> Bool? {
        let c = x["capabilities"] as? [String: Any]; if let v = x["vision"] as? Bool ?? c?["vision"] as? Bool ?? c?["pictures"] as? Bool ?? (c?["image_input"] as? [String: Any])?["supported"] as? Bool { return v }
        if let l = (x["architecture"] as? [String: Any])?["input_modalities"] as? [String] ?? x["input_modalities"] as? [String] { return l.contains("image") }; if let t = x["type"] as? String, ["vlm", "llm"].contains(t) { return t == "vlm" }; return nil
    }
    /// Whether the server takes its own thoughts back: with them, the question must have become longer.
    static func thoughts(_ m: Mind) async {
        var q = Quirks.of(m); guard m.kind == .server, q.why == nil else { return }
        let call: [String: Any] = ["role": "assistant", "content": "", "tool_calls": [["id": "call00001", "type": "function", "function": ["name": "ready", "arguments": "{}"]] as [String: Any]]]
        func size(_ f: String?) async -> Int? {
            var c = call; if let f { c[f] = String(repeating: "I am thinking about seven different cities and the weather in each of them. ", count: 6) }
            var x = q; x.why = nil; guard var r = try? ask(m, x, system: "Be brief.", talk: [["role": "user", "content": "Are you ready?"], c, ["role": "tool", "tool_call_id": "call00001", "content": "Yes."]], tools: [ready], use: true, words: 16, effort: "low", stream: false) else { return nil }
            r.timeoutInterval = 60; guard let (d, h) = try? await URLSession.shared.data(for: r, delegate: NoDetour.one), (h as? HTTPURLResponse)?.statusCode == 200 else { return nil }
            return (((try? JSONSerialization.jsonObject(with: d)) as? [String: Any])?["usage"] as? [String: Any])?["prompt_tokens"] as? Int
        }
        guard let bare = await size(nil) else { return }; q.why = ""
        for f in ["reasoning_content", "reasoning"] { if let n = await size(f), n > bare + 30 { q.why = f; break } }
        if !Task.isCancelled { var now = Quirks.of(m); now.why = q.why; Quirks.set(now, m) }
    }
    static let ready = Tool("ready", "Tells the app that you are ready.") { _, _ in "Yes." }

    struct Checkup { var ok = false, text = "", models: [Model] = [], notes: [String] = [] }
    /// Tries a brain out the way Ronin will use it: is it there, does it take the key, can it use a tool, can it see.
    static func check(_ m: Mind, key: String? = nil) async -> Checkup {
        var c = Checkup(); let t = Date(); var there = false
        do { c.models = try await models(m, key: key); there = true } catch Trouble.status(let s, _, _) where [404, 405, 501].contains(s) {} catch let e as URLError where e.code != .cancelled {
            c.text = "Can't be reached. " + (e.code == .timedOut ? "It didn't answer in time." : e.code == .cannotFindHost ? "There is no computer with that address." : e.code == .secureConnectionFailed || e.code == .serverCertificateUntrusted ? "The secure connection didn't work. If it is your own server, try http://." : "Is the server running, and is the address right?"); return c
        } catch { c.text = error.localizedDescription; return c }
        let ms = Int(Date().timeIntervalSince(t) * 1000)
        guard !m.model.trimmed.isEmpty else { c.text = there ? "Connected. Now pick a model." : "Connected, but it has no list of models. Type the name of one."; return c }
        let about = c.models.first { $0.id == m.model }; if about?.tools == false { c.text = Trouble.noTools(m).localizedDescription; return c }
        do {
            var a = Reply(); for _ in 0..<2 where a.calls.isEmpty { a = try await say(m, system: "You are a helper that works with tools.", talk: [["role": "user", "content": "Call the tool \"ready\" now. Say nothing else."]], tools: [ready], use: true, words: 2000, effort: "low", patience: 8, key: key) { _ in } }
            var q = Quirks.of(m); guard a.calls.first?.name == "ready" else { c.text = "It answers, but it didn't use the tool I gave it, so it can't be Ronin's brain. Pick another model."; q.tools = false; Quirks.set(q, m); return c }
            q.tools = true; if let e = about?.eyes { q.eyes = e } else if m.eyes == nil {
                let red = "iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAS0lEQVR42u3PQQkAAAgAsetfWiP4FgYrsKZeS0BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEDgsqnc8OJg6Ln3AAAAAElFTkSuQmCC"
                let talk: [[String: Any]] = [["role": "user", "content": [["type": "text", "text": "Which colour fills this picture? Answer with one word."], ["type": "image_url", "image_url": ["url": "data:image/png;base64," + red]]] as [[String: Any]]]]
                q.eyes = ((try? await say(m, system: "Be brief.", talk: talk, tools: [ready], use: false, words: 2000, effort: "low", key: key) { _ in })?.text.lowercased().contains("red")) ?? false
                let kept = q.eyes; q = Quirks.of(m); q.eyes = kept; q.tools = true
            }
            Quirks.set(q, m); c.ok = true; c.text = "Works, answers in \(ms) ms. " + (m.eyes ?? q.eyes == true ? "It can see pictures." : "It can't see pictures, so he works from the words on the screen.")
            if let n = await ollama(m), n < 24_000 { c.notes.append("Ollama gives this model room for only \(n) tokens, and quietly forgets the rest. Set the context length to 32,000 or more in Ollama's settings.") }
        } catch let e as URLError { c.text = e.code == .timedOut ? "Connected, but no answer came in time." : "The connection broke off."
        } catch { c.text = error.localizedDescription }
        return c
    }
    /// Ollama cuts off a long talk without a word, so its room is worth a look.
    private static func ollama(_ m: Mind) async -> Int? {
        guard m.mine, URL(string: m.url)?.port == 11434, let u = URL(string: m.url.replacing(regex: "/v1$", with: "") + "/api/ps"), let (d, _) = try? await URLSession.shared.data(for: URLRequest(url: u, timeoutInterval: 3), delegate: NoDetour.one) else { return nil }
        return ((try? JSONSerialization.jsonObject(with: d)) as? [String: Any])?["models"].flatMap { ($0 as? [[String: Any]])?.first { ($0["model"] as? String ?? $0["name"] as? String)?.replacing(regex: ":latest$", with: "") == m.model.replacing(regex: ":latest$", with: "") }?["context_length"] as? Int }
    }
}

/// Looks for model servers on this Mac and on your own Tailscale computers. Only when you click, only on the usual ports, and nowhere else.
@MainActor enum Near {
    struct Found: Identifiable, Sendable { var url: String, name: String, place: String, models: [String]; var id: String { url } }
    static var ports = [(11434, "Ollama"), (1234, "LM Studio"), (8080, "llama.cpp"), (8000, "vLLM"), (8888, "Model server")]
    nonisolated(unsafe) static var tailscale = ["/Applications/Tailscale.app/Contents/MacOS/Tailscale", "/opt/homebrew/bin/tailscale", "/usr/local/bin/tailscale"]
    static func look() async -> [Found] {
        let homes = [("127.0.0.1", "This Mac")] + (await mates()), ports = ports
        return await withTaskGroup(of: (Int, Found?).self) { g in
            var i = 0; for (h, n) in homes { for (p, kind) in ports { let k = i; i += 1; g.addTask {
                var m = Mind(); m.url = "http://\(h):\(p)/v1"; m.name = kind; guard let l = try? await Wire.models(m, wait: 2), !l.isEmpty else { return (k, nil) }
                return (k, Found(url: m.url, name: kind, place: n, models: l.map(\.id)))
            } } }
            var out: [(Int, Found)] = []; for await (k, f) in g { if let f { out.append((k, f)) } }; return out.sorted { $0.0 < $1.0 }.map(\.1)
        }
    }
    /// Your own computers that are online in Tailscale. Those of other people, and phones, are left alone.
    static func mates() async -> [(String, String)] {
        guard let exe = tailscale.first(where: { FileManager.default.isExecutableFile(atPath: $0) }) else { return [] }
        let r = await run(exe, ["status", "--json"], timeout: 5, cap: 8_000_000, clean: true)
        guard r.code == 0, let j = (try? JSONSerialization.jsonObject(with: Data(r.out.utf8))) as? [String: Any], j["BackendState"] as? String == "Running", let me = (j["Self"] as? [String: Any])?["UserID"] as? Int else { return [] }
        return (j["Peer"] as? [String: [String: Any]] ?? [:]).values.compactMap { p in
            guard p["UserID"] as? Int == me, p["Online"] as? Bool == true, !["iOS", "android", "tvOS"].contains(p["OS"] as? String ?? ""), let ip = (p["TailscaleIPs"] as? [String])?.first(where: { !$0.contains(":") }), Address.place("http://\(ip)") == .tailscale else { return nil }
            return (ip, p["HostName"] as? String ?? ip)
        }.sorted { $0.1 < $1.1 }
    }
}
