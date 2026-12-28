import WebKit
import Foundation
import PDFKit

struct Hit: Identifiable, Sendable { let id = UUID(); var title: String; var target: String; var note = ""; var isFile = false }

/// Searching and reading the web directly, so it works whatever browser you use.
enum Web {
    static let agent = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15"

    static func search(_ q: String, lane: Int = 0) async -> [Hit] {
        let a = await Browser.lanes[lane].search(q); if !a.isEmpty { return a }
        let b = await duck(q); if !b.isEmpty { return b }
        // Bing often answers programs with unrelated pages: keep only results about the question
        let w = await Research.words(q), c = await bing(q)
        return c.filter { h in let t = (h.title + " " + h.note).lowercased(); return w.filter { t.contains($0) }.count * 2 >= w.count }
    }
    /// The page with results for the user to look at. What he searches himself doesn't go there.
    static func searchPage(_ q: String) -> URL { var c = URLComponents(string: "https://www.google.com/search")!; c.queryItems = [.init(name: "q", value: q)]; return c.url! }
    /// Sites with a search of their own. A question for one of them goes there, not to Google with "site:" in front.
    private static let finders: [(names: String, link: String)] = [
        ("youtube(?:\\.com)?", "https://www.youtube.com/results?search_query="), ("amazon(?:\\.[a-z.]{2,6})?", amazon + "/s?k="), ("flipkart(?:\\.com)?", "https://www.flipkart.com/search?q="),
        ("github(?:\\.com)?", "https://github.com/search?type=repositories&q="), ("(?:en\\.)?wikipedia(?:\\.org)?", "https://en.wikipedia.org/w/index.php?search="), ("reddit(?:\\.com)?", "https://www.reddit.com/search/?q="),
        ("google maps|maps\\.google\\.com", "https://www.google.com/maps/search/?api=1&query="), ("hugging ?face(?:\\.co)?", "https://huggingface.co/models?search="), ("stack ?overflow(?:\\.com)?", "https://stackoverflow.com/search?q="),
        ("e-?bay(?:\\.com)?", "https://www.ebay.com/sch/i.html?_nkw="), ("spotify(?:\\.com)?", "https://open.spotify.com/search/"), ("google images", "https://www.google.com/search?udm=2&q="), ("google news", "https://news.google.com/search?q=")]
    /// The shop of the country this Mac is in.
    static let amazon: String = {
        let z = TimeZone.current.identifier, l = ["Asia/Kolkata": "in", "Asia/Calcutta": "in", "Europe/London": "co.uk", "Europe/Berlin": "de", "Europe/Paris": "fr", "Europe/Rome": "it", "Europe/Madrid": "es", "Asia/Tokyo": "co.jp", "America/Toronto": "ca", "America/Vancouver": "ca", "America/Sao_Paulo": "com.br", "America/Mexico_City": "com.mx", "Asia/Dubai": "ae", "Asia/Singapore": "sg"]
        return "https://www.amazon." + (l[z] ?? (z.hasPrefix("Australia/") ? "com.au" : "com"))
    }()
    static func finder(_ site: String, _ q: String) -> URL? {
        guard !q.trimmed.isEmpty, let f = finders.first(where: { site.lowercased().trimmed.groups("^(?:https?://)?(?:www\\.)?(?:the )?(?:\($0.names))(?:/.*)?$") != nil }), let w = q.trimmed.addingPercentEncoding(withAllowedCharacters: .alphanumerics) else { return nil }
        return URL(string: f.link + w)
    }
    /// "search YouTube for how to tie a tie", "look for a usb-c cable on Amazon": the site and the words.
    static func onSite(_ t: String) -> URL? {
        let all = finders.map(\.names).joined(separator: "|")
        if let g = t.groups("^(?:please )?(?:search|look) (?:on |in |through )?(\(all)),? (?:for )(?:an? |the |some )?(.+?)[.!?]*$") { return finder(g[1], g[2]) }
        if let g = t.groups("^(?:please )?(?:search(?: up)?(?: for)?|look (?:up|for)) (?:an? |the |some )?(.+?) (?:on|in) (\(all))[.!?]*$") { return finder(g[2], g[1]) }
        return nil
    }
    /// Where a search belongs: the site in the words, the one that is named, or the web.
    static func searchPage(_ q: String, site: String) -> URL {
        if let g = q.groups("(?:^|\\s)site:\\s*(\\S+)"), let u = finder(g[1], q.replacing(regex: "(?:^|\\s)site:\\s*\\S+", with: " ")) { return u }
        if site.trimmed.isEmpty { return searchPage(q) }
        return finder(site, q) ?? searchPage(site.contains(".") ? "site:\(site.trimmed) \(q)" : "\(q) \(site)")
    }
    static func resultsPage(_ q: String) -> URL { var c = URLComponents(string: "https://duckduckgo.com/")!; c.queryItems = [.init(name: "q", value: q)]; return c.url! }

    static func duck(_ q: String) async -> [Hit] {
        var c = URLComponents(string: "https://html.duckduckgo.com/html/")!; c.queryItems = [.init(name: "q", value: q)]
        guard let html = try? await get(c.url!, limit: 1_500_000, seconds: 8).text else { return [] }
        return html.components(separatedBy: "class=\"result__a\"").dropFirst().compactMap { part -> Hit? in
            guard let m = part.groups("^[^>]*href=\"([^\"]+)\"[^>]*>([\\s\\S]*?)</a>") else { return nil }
            var link = plain(m[1]); if link.contains("duckduckgo.com/y.js") { return nil }
            if let u = URLComponents(string: link.hasPrefix("//") ? "https:" + link : link)?.queryItems?.first(where: { $0.name == "uddg" })?.value { link = u }
            guard link.hasPrefix("http"), !link.contains("duckduckgo.com/y.js") else { return nil }
            return Hit(title: plain(m[2]), target: link, note: part.groups("class=\"result__snippet\"[^>]*>([\\s\\S]*?)</a>").map { plain($0[1]) } ?? "")
        }.prefix(8).map { $0 }
    }
    static func bing(_ q: String) async -> [Hit] {
        var c = URLComponents(string: "https://www.bing.com/search")!; c.queryItems = [.init(name: "q", value: q), .init(name: "format", value: "rss")]
        guard let xml = try? await get(c.url!, limit: 1_000_000, seconds: 8).text else { return [] }
        return xml.components(separatedBy: "<item>").dropFirst().prefix(8).compactMap { i in
            guard let t = i.groups("<title>([\\s\\S]*?)</title>"), let l = i.groups("<link>([\\s\\S]*?)</link>") else { return nil }
            return Hit(title: plain(t[1]), target: plain(l[1]), note: i.groups("<description>([\\s\\S]*?)</description>").map { plain(plain($0[1])) } ?? "")
        }
    }

    /// The readable text of a public page.
    static func page(_ url: URL, limit: Int = 9000, from: Int = 1, links: Bool = false) async throws -> String {
        let quick: Result<String, Error>
        do { quick = .success(try await fetched(url, limit, from, links)) } catch { quick = .failure(error) }
        if case .success(let t) = quick, t.components(separatedBy: "\n\nLinks on this page:")[0].count > 700 { return t }
        if case .failure(let e) = quick, case Blocked.link = e { throw e }
        if case .failure(let e) = quick, case Blocked.inside = e { throw e }
        // empty or refused: some sites only show their text to a real browser
        let shown = await Browser.free.read(url); if shown.count > 400 { return String(shown.prefix(limit)) }
        return try quick.get()
    }
    private static func fetched(_ url: URL, _ limit: Int, _ from: Int, _ links: Bool) async throws -> String {
        let d = try await data(url, limit: 3_000_000, seconds: 12); if d.type == "application/pdf" || d.bytes.starts(with: Data("%PDF-".utf8)) {
            guard d.whole else { return "This PDF is too big or came too slowly to read." }
            guard let p = PDFDocument(data: d.bytes), !p.isLocked else { return "This PDF can't be opened." }
            return String(Files.paper(p, from, limit - 200).prefix(limit))
        }
        let r = (text: String(decoding: d.bytes, as: UTF8.self), type: d.type)
        guard r.type.contains("html") || r.type.contains("text") || r.type.contains("json") || r.type.contains("xml") else { return "This link is a \(r.type) file, not a page I can read." }
        let title = r.text.groups("<title[^>]*>([\\s\\S]*?)</title>").map { plain($0[1]) } ?? ""
        let ways = links && r.type.contains("html") ? Web.links(r.text, url) : ""
        return String((title.isEmpty ? "" : title + "\n\n") .appending(r.type.contains("html") ? text(r.text) : r.text).prefix(limit - ways.count)) + ways
    }
    /// Where the longer links of a page lead, so "what is the first story about" needs no guessing. The short ones are mostly menus.
    static func links(_ html: String, _ base: URL) -> String {
        guard let x = try? NSRegularExpression(pattern: "<a\\b[^>]*?\\bhref\\s*=\\s*[\"']([^\"'#][^\"']*)[\"'][^>]*>([\\s\\S]{1,600}?)</a>", options: .caseInsensitive) else { return "" }
        let h = html.replacing(regex: "<(script|style|noscript|svg|nav|footer|template)\\b[\\s\\S]*?</\\1>", with: " "), n = h as NSString; var had: Set<String> = [], out = ""
        for m in x.matches(in: h, range: NSRange(location: 0, length: n.length)) {
            let name = plain(n.substring(with: m.range(at: 2))); guard name.count > 14, let u = URL(string: n.substring(with: m.range(at: 1)).entities.trimmed, relativeTo: base)?.absoluteURL, allowed(u), u.absoluteString.count < 300, had.insert(u.absoluteString).inserted else { continue }
            let l = "\n" + name.prefix(110) + " -> " + u.absoluteString; if out.count + l.count > 3000 { break }; out += l
        }
        return out.isEmpty ? "" : "\n\nLinks on this page:" + out
    }
    static func text(_ html: String) -> String {
        html.replacing(regex: "<(script|style|noscript|svg|nav|header|footer|form|aside|template)\\b[\\s\\S]*?</\\1>", with: " ").replacing(regex: "<!--[\\s\\S]*?-->", with: " ")
            .replacing(regex: "<(br|/p|/div|/li|/h[1-6]|/tr)[^>]*>", with: "\n").replacing(regex: "<[^>]+>", with: " ").entities
            .replacing(regex: "[ \\t\\u00a0]+", with: " ").replacing(regex: " *\\n[ \\n]*", with: "\n").trimmed
    }
    static func plain(_ s: String) -> String { s.replacing(regex: "<!\\[CDATA\\[|\\]\\]>", with: "").replacing(regex: "<[^>]+>", with: "").entities.replacing(regex: "\\s+", with: " ").trimmed }

    enum Blocked: LocalizedError { case link, inside, status(Int); var errorDescription: String? {
        switch self { case .link: "I only open http and https links."; case .inside: "That address doesn't exist or is inside a private network, so I won't fetch it."; case .status(let n): "The site answered with an error (\(n))." } } }

    static func allowed(_ u: URL) -> Bool { ["http", "https"].contains(u.scheme?.lowercased() ?? "") && !(u.host() ?? "").isEmpty }
    /// True when a name points at this Mac, the local network or Tailscale, and also when it can't be looked up: then nobody knows where it leads.
    static func isPrivate(_ host: String) -> Bool {
        var hints = addrinfo(); hints.ai_socktype = SOCK_STREAM; var res: UnsafeMutablePointer<addrinfo>?
        guard getaddrinfo(host.trimmingCharacters(in: ["[", "]"]), nil, &hints, &res) == 0 else { return true }
        defer { freeaddrinfo(res) }
        var p = res
        while let a = p?.pointee {
            if a.ai_family == AF_INET {
                let v = a.ai_addr.withMemoryRebound(to: sockaddr_in.self, capacity: 1) { UInt32(bigEndian: $0.pointee.sin_addr.s_addr) }
                if inside(v) { return true }
            } else if a.ai_family == AF_INET6 {
                let b = a.ai_addr.withMemoryRebound(to: sockaddr_in6.self, capacity: 1) { withUnsafeBytes(of: $0.pointee.sin6_addr) { Array($0) } }
                if b.dropLast().allSatisfy({ $0 == 0 }) || b[0] & 0xfe == 0xfc || (b[0] == 0xfe && b[1] & 0xc0 == 0x80) { return true }
                if b[0..<10].allSatisfy({ $0 == 0 }), b[10] == 0xff, inside(b[12...].reduce(0) { $0 << 8 | UInt32($1) }) { return true }
            }
            p = a.ai_next
        }
        return false
    }
    private static func inside(_ v: UInt32) -> Bool {
        let a = v >> 24, b = v >> 16 & 255
        return a == 0 || a == 10 || a == 127 || a >= 224 || (a == 172 && (16...31).contains(b)) || (a == 192 && b == 168) || (a == 169 && b == 254) || (a == 100 && (64...127).contains(b))
    }

    /// A page in a hidden browser can call addresses by itself. With the wall up, none of them may be on this Mac or in the user's own network.
    @MainActor static func wall(_ w: WKWebView, up: Bool) async {
        let c = w.configuration.userContentController; guard up else { c.removeAllContentRuleLists(); return }
        if rules == nil {
            let n = "[0-9]+", ends = ["127\\.\(n)\\.\(n)\\.\(n)", "0\\.\(n)\\.\(n)\\.\(n)", "10\\.\(n)\\.\(n)\\.\(n)", "192\\.168\\.\(n)\\.\(n)", "169\\.254\\.\(n)\\.\(n)", "172\\.1[6-9]\\.\(n)\\.\(n)", "172\\.2[0-9]\\.\(n)\\.\(n)", "172\\.3[01]\\.\(n)\\.\(n)",
                "100\\.6[4-9]\\.\(n)\\.\(n)", "100\\.[7-9][0-9]\\.\(n)\\.\(n)", "100\\.1[01][0-9]\\.\(n)\\.\(n)", "100\\.12[0-7]\\.\(n)\\.\(n)", "localhost", "[^/:]*\\.localhost", "[^/:]*\\.local", "[^/:]*\\.ts\\.net", "\\[[^/]*\\]"]
            let l = ends.map { ["trigger": ["url-filter": "^[a-z]+://\($0)[:/]"], "action": ["type": "block"]] }
            rules = try? await WKContentRuleListStore.default().compileContentRuleList(forIdentifier: "ronin-wall-1", encodedContentRuleList: String(decoding: JSONSerialization.data(withJSONObject: l), as: UTF8.self))
        }
        if let rules { c.add(rules) }
    }
    @MainActor private static var rules: WKContentRuleList?

    private final class Guard: NSObject, URLSessionTaskDelegate, @unchecked Sendable {
        private let lock = NSLock(); private var met: [String]?
        /// The addresses that really answered. A name can point somewhere else on the second look than it did on the first.
        var addresses: [String]? { lock.withLock { met } }
        func urlSession(_ s: URLSession, task: URLSessionTask, didFinishCollecting m: URLSessionTaskMetrics) { let l = m.transactionMetrics.filter { !$0.isProxyConnection }.compactMap(\.remoteAddress); lock.withLock { met = l } }
        func urlSession(_ s: URLSession, task: URLSessionTask, willPerformHTTPRedirection r: HTTPURLResponse, newRequest q: URLRequest) async -> URLRequest? {
            guard let u = q.url, Web.allowed(u), !Web.isPrivate(u.host() ?? "") else { return nil }; return q
        }
    }
    static func get(_ url: URL, limit: Int, seconds: Double) async throws -> (text: String, type: String) { let d = try await data(url, limit: limit, seconds: seconds); return (String(decoding: d.bytes, as: UTF8.self), d.type) }
    /// The raw answer. A PDF may be much bigger and take longer than a page; `whole` is false when it was cut off.
    static func data(_ url: URL, limit: Int, seconds: Double) async throws -> (bytes: Data, type: String, whole: Bool) {
        guard allowed(url) else { throw Blocked.link }; if Config.trial != nil { throw Blocked.inside }
        let host = url.host() ?? ""
        if await Task.detached(operation: { isPrivate(host) }).value { throw Blocked.inside }
        var q = URLRequest(url: url, timeoutInterval: seconds); q.setValue(agent, forHTTPHeaderField: "User-Agent"); q.setValue("en-IN,en;q=0.8", forHTTPHeaderField: "Accept-Language")
        let door = Guard(), s = URLSession(configuration: .ephemeral); defer { s.finishTasksAndInvalidate() }
        let (bytes, resp) = try await s.bytes(for: q, delegate: door)
        let h = resp as? HTTPURLResponse; if let c = h?.statusCode, !(200..<300).contains(c) { throw Blocked.status(c) }
        let paper = h?.mimeType == "application/pdf", limit = paper ? 25_000_000 : limit, end = Date() + (paper ? seconds * 2 : seconds)
        var d = Data(), whole = true; d.reserveCapacity(200_000)
        for try await b in bytes { d.append(b); if d.count >= limit || (d.count & 0xffff == 0 && Date() > end) { whole = false; break } }
        bytes.task.cancel(); for _ in 0..<50 where door.addresses == nil { try? await Task.sleep(for: .milliseconds(10)) }
        if let l = door.addresses, await Task.detached(operation: { l.contains { isPrivate($0) } }).value { throw Blocked.inside }
        return (d, h?.mimeType ?? "text/html", whole)
    }
}

extension String {
    var entities: String {
        guard contains("&") else { return self }
        var s = self
        for (k, v) in ["&nbsp;": " ", "&lt;": "<", "&gt;": ">", "&quot;": "\"", "&apos;": "'", "&rsquo;": "’", "&lsquo;": "‘", "&ldquo;": "“", "&rdquo;": "”", "&ndash;": "–", "&mdash;": "—", "&hellip;": "…"] { s = s.replacingOccurrences(of: k, with: v) }
        if let r = try? NSRegularExpression(pattern: "&#(x?)([0-9a-fA-F]{1,6});") {
            for m in r.matches(in: s, range: NSRange(s.startIndex..., in: s)).reversed() {
                guard let w = Range(m.range, in: s), let x = Range(m.range(at: 1), in: s), let n = Range(m.range(at: 2), in: s), let v = UInt32(s[n], radix: s[x].isEmpty ? 10 : 16), let u = UnicodeScalar(v) else { continue }
                s.replaceSubrange(w, with: String(Character(u)))
            }
        }
        return s.replacingOccurrences(of: "&amp;", with: "&")
    }
}
