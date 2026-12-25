import AppKit
import WebKit

/// A hidden, private browser view for searching and for pages that only show their text to a real browser. It keeps no cookies.
@MainActor final class Browser: NSObject, WKNavigationDelegate {
    private var web: WKWebView?, busy = false, waiting: [CheckedContinuation<Void, Never>] = [], drop: Task<Void, Never>?
    static let shared = Browser()
    /// A few of them, so several searches go at the same time.
    static let lanes = [shared, Browser(), Browser()]
    /// The one with the least to do.
    static var free: Browser { lanes.min { $0.load < $1.load }! }
    private var load: Int { waiting.count + (busy ? 1 : 0) }

    /// Loads a page, waits until `ready` is true (at most `seconds`), and returns what `js` gives.
    func run(_ u: URL, ready: String, js: String, seconds: Double) async -> String? {
        if busy { await withCheckedContinuation { waiting.append($0) } } else { busy = true }
        defer { if waiting.isEmpty { busy = false; rest() } else { waiting.removeFirst().resume() } }
        drop?.cancel()
        let w = web ?? make(); web = w; await Web.wall(w, up: true)
        // the page from before stays until the new one arrives: marked, so its text is never taken for the new page's
        _ = try? await w.evaluateJavaScript("window.__old=true"); w.load(URLRequest(url: u, timeoutInterval: seconds))
        let end = Date() + seconds
        while Date() < end, !Task.isCancelled {
            try? await Task.sleep(for: .milliseconds(200))
            if (try? await w.evaluateJavaScript("!window.__old&&location.protocol!='about:'&&(\(ready))")) as? Bool == true { break }
        }
        return Task.isCancelled ? nil : (try? await w.evaluateJavaScript("window.__old||location.protocol=='about:'?'':" + js)) as? String
    }
    private func make() -> WKWebView {
        let c = WKWebViewConfiguration(); c.websiteDataStore = .nonPersistent(); c.mediaTypesRequiringUserActionForPlayback = .all; c.preferences.javaScriptCanOpenWindowsAutomatically = false
        let w = WKWebView(frame: NSRect(x: 0, y: 0, width: 1200, height: 1600), configuration: c); w.customUserAgent = Web.agent; w.navigationDelegate = self; return w
    }
    /// Frees its memory after a quiet minute.
    private func rest() { web?.load(URLRequest(url: URL(string: "about:blank")!)); drop = Task { try? await Task.sleep(for: .seconds(60)); if !Task.isCancelled { web = nil } } }
    func webView(_ w: WKWebView, decidePolicyFor a: WKNavigationAction) async -> WKNavigationActionPolicy {
        guard let u = a.request.url else { return .cancel }; if u.scheme == "about" { return .allow }
        guard Web.allowed(u) else { return .cancel }
        let host = u.host() ?? "", inside = await Task.detached { Web.isPrivate(host) }.value; return inside ? .cancel : .allow
    }
    func webView(_ w: WKWebView, decidePolicyFor r: WKNavigationResponse) async -> WKNavigationResponsePolicy { r.canShowMIMEType ? .allow : .cancel }

    func search(_ q: String) async -> [Hit] {
        let one = "document.querySelectorAll('article[data-testid=result]')"
        let s = await run(Web.resultsPage(q), ready: "\(one).length>3", js: """
        JSON.stringify([...\(one)].map(a=>{const l=a.querySelector('h2 a'),s=a.querySelector('[data-result=snippet]');return [l?l.innerText:'',l?l.href:'',s?s.innerText:'']}))
        """, seconds: 8)
        guard let s, let l = try? JSONDecoder().decode([[String]].self, from: Data(s.utf8)) else { return [] }
        return l.filter { $0.count == 3 && !$0[0].isEmpty && $0[1].hasPrefix("http") && !$0[1].contains("duckduckgo.com/y.js") }.prefix(10).map { Hit(title: $0[0], target: $0[1], note: $0[2].replacing(regex: "\\s+", with: " ")) }
    }
    func read(_ u: URL) async -> String {
        await run(u, ready: "document.readyState=='complete'&&document.body.innerText.length>1200", js: "document.title+'\\n\\n'+(document.querySelector('article,main')?.innerText.length>800?document.querySelector('article,main'):document.body).innerText", seconds: 9) ?? ""
    }
}

/// Several searches, and the best pages read at the same time.
@MainActor enum Research {
    /// Pages that were really read; a report may link to these only.
    static var read: Set<String> = []
    private static var rounds = 0, parts: [String] = []
    /// The sections of a long report that came so far.
    static var draft = ""
    /// Called for each new message.
    static func begin() { rounds = 0; parts = []; draft = "" }
    /// Starts a full research with its sub-questions.
    static func plan(_ s: String) { parts = split(s); rounds = 0 }
    private static func split(_ s: String) -> [String] { s.components(separatedBy: CharacterSet(charactersIn: "|\n;")).map { $0.trimmed }.filter { !$0.isEmpty } }

    static func words(_ s: String) -> Set<String> {
        Set(s.lowercased().components(separatedBy: CharacterSet.alphanumerics.inverted).filter { $0.count > 2 && !["the", "and", "for", "with", "what", "which", "from", "how", "are", "vs", "best", "latest"].contains($0) })
    }
    /// The passages of a page that are about the question, in the page's own order.
    nonisolated static func passages(_ text: String, about w: Set<String>, limit: Int) -> String {
        let all = text.components(separatedBy: "\n").map(\.trimmed).filter { $0.count > 2 }
        // menus and link lists are long runs of short lines with no figures in them: left out
        func short(_ l: String) -> Bool { l.count < 32 && l.rangeOfCharacter(from: .decimalDigits) == nil }
        var lines: [String] = [], i = 0
        while i < all.count { var j = i; while j < all.count, short(all[j]) { j += 1 }; if j - i < 5 { lines += all[i..<j] }; if j < all.count { lines.append(all[j]) }; i = j + 1 }
        var blocks: [String] = [], b = ""
        for l in lines { if !b.isEmpty, b.count + l.count > 500 { blocks.append(b); b = "" }; b += (b.isEmpty ? "" : "\n") + String(l.prefix(1500)) }
        if !b.isEmpty { blocks.append(b) }
        let scored = blocks.enumerated().map { i, t -> (Int, Double) in let l = t.lowercased(); return (i, Double(w.filter { l.contains($0) }.count) + (t.count > 160 ? 0.5 : 0) + (i < 2 ? 1 : 0)) }
        var used = 0, keep: Set<Int> = []
        for (i, _) in scored.sorted(by: { $0.1 == $1.1 ? $0.0 < $1.0 : $0.1 > $1.1 }) { if used + blocks[i].count > limit { if used > 0 { continue } }; keep.insert(i); used += blocks[i].count; if used > limit - 200 { break } }
        return String(keep.sorted().map { blocks[$0] }.joined(separator: "\n…\n").prefix(limit))
    }

    /// A page that only checks whether a person is there says nothing about the topic.
    nonisolated static func wall(_ t: String) -> Bool { t.count < 2000 && t.lowercased().groups("are you a robot|verify (that )?you are (a )?human|enable javascript and cookies|checking your browser|access denied|unusual traffic") != nil }

    static func gather(_ list: String, _ b: Brain) async -> String {
        let qs = split(list).prefix(6)
        guard !qs.isEmpty else { return "Give me at least one search." }
        let most = parts.isEmpty ? 3 : 7; rounds += 1; guard rounds <= most else { return "That is enough searching. Write the report now from what you have, and list what you could not find as unknown." }
        b.sawOutside = true
        var lists: [[Hit]] = []
        for q in qs { b.ronin.step("Searching: \(q)") }
        let found: [Int: [Hit]] = await withTaskGroup(of: [(Int, [Hit])].self) { g in
            for k in 0..<Browser.lanes.count { let mine = qs.enumerated().filter { $0.offset % Browser.lanes.count == k }.map { ($0.offset, $0.element) }; g.addTask { var r: [(Int, [Hit])] = []; for (i, q) in mine where !Task.isCancelled { r.append((i, await Web.search(q, lane: k))) }; return r } }
            var r: [Int: [Hit]] = [:]; for await l in g { for (i, h) in l { r[i] = h } }; return r
        }
        if Task.isCancelled { return "Stopped." }; lists = qs.indices.map { found[$0 - qs.startIndex] ?? [] }
        b.trust(lists.flatMap { $0.map(\.target) })
        // the best of each search in turn; at most two pages a site, and none that was read before
        var pick: [(Hit, String)] = [], sites: [String: Int] = [:], seen = read
        for i in 0..<10 { for (k, l) in lists.enumerated() where i < l.count && pick.count < 12 {
            let h = l[i], site = URL(string: h.target)?.host()?.replacing(regex: "^www\\.", with: "") ?? ""
            guard !site.isEmpty, sites[site, default: 0] < 2, !["youtube.com", "facebook.com", "instagram.com", "x.com", "pinterest.com"].contains(site), seen.insert(h.target).inserted else { continue }
            sites[site, default: 0] += 1; pick.append((h, qs[qs.startIndex + k]))
        } }
        guard !pick.isEmpty else { return lists.allSatisfy(\.isEmpty) ? "The searches gave nothing, or the search site did not answer. Tell the user." : "Nothing new: those pages were read already. Write the report." }
        b.ronin.step("Reading \(pick.count) pages")
        let texts: [Int: String] = await withTaskGroup(of: (Int, String).self) { g in
            for (i, p) in pick.enumerated() { g.addTask { let t = URL(string: p.0.target) == nil ? "" : (try? await Web.page(URL(string: p.0.target)!, limit: 60_000)) ?? ""; return (i, wall(t) ? "" : t) } }
            // a few slow sites must not hold up the rest: nine good pages are enough, and after 7 seconds six are
            g.addTask { try? await Task.sleep(for: .seconds(7)); return (-1, "") }
            var r: [Int: String] = [:], late = false
            for await (i, t) in g { if i < 0 { late = true } else { r[i] = t }; let good = r.values.filter { $0.count > 500 }.count; if r.count == pick.count || good >= 9 || (late && good >= 6) { g.cancelAll(); break } }
            return r
        }
        if Task.isCancelled { return "Stopped." }
        var out = "", n = 0, missed = "", shown: [Hit] = []
        for (i, p) in pick.enumerated() {
            let t = texts[i] ?? ""
            guard t.count > 500, n < 9 else { if !p.0.note.isEmpty { missed += "- \(p.0.title): \(p.0.note.prefix(220))\n" }; continue }
            n += 1; read.insert(p.0.target); shown.append(p.0)
            out += "PAGE: \(p.0.title)\nLINK: \(p.0.target)\n\(passages(t, about: words(p.1 + " " + p.0.title), limit: 3000))\n\n"
        }
        b.ronin.found(shown)
        let left = parts.isEmpty ? "" : "\n\nThe parts to answer: \(parts.enumerated().map { "\($0 + 1). \($1)" }.joined(separator: " ")) Round \(rounds) of at most \(most). Search again for every part that is still open, thin or rests on one source; stop when all are answered."
        return "Read \(n) pages.\n\n" + out + (missed.isEmpty ? "" : "Only search snippets of these, so do not cite them:\n" + missed) + left
    }
    /// Links to pages nobody read become plain words, so a made-up source cannot look real.
    static func honest(_ md: String) -> (text: String, gone: Int, kept: Int) {
        var gone = 0, kept = 0
        var s = md; guard let r = try? NSRegularExpression(pattern: "\\[([^\\]]+)\\]\\(\\s*<?([^)\\s>]+)>?[^)]*\\)") else { return (md, 0, 0) }
        func key(_ u: String) -> String { u.replacing(regex: "^https?://(www\\.)?|[/#]+$", with: "").lowercased() }
        let ok = Set(read.map(key))
        for m in r.matches(in: s, range: NSRange(s.startIndex..., in: s)).reversed() {
            guard let w = Range(m.range, in: s), let a = Range(m.range(at: 1), in: s), let u = Range(m.range(at: 2), in: s), String(s[u]).hasPrefix("http") else { continue }; if ok.contains(key(String(s[u]))) { kept += 1; continue }; gone += 1; s.replaceSubrange(w, with: String(s[a]))
        }
        return (s, gone, kept)
    }
}
