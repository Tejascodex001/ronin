import Foundation

/// Turns a research report into a page you can read, in Documents/Ronin Research.
enum Report {
    static func save(_ title: String, _ md: String) -> URL? {
        let dir = FileManager.default.homeDirectoryForCurrentUser.appending(path: "Documents/Ronin Research")
        let f = DateFormatter(); f.dateFormat = "yyyy-MM-dd"; let name = f.string(from: Date()) + " " + String(title.replacing(regex: "[^\\p{L}\\p{N} _-]+", with: " ").replacing(regex: "\\s+", with: " ").trimmed.prefix(70))
        var u = dir.appending(path: name + ".html"), n = 2; while FileManager.default.fileExists(atPath: u.path) { u = dir.appending(path: "\(name) \(n).html"); n += 1 }
        do { try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true); try page(title, md).write(to: u, atomically: true, encoding: .utf8); return u } catch { return nil }
    }
    static func inline(_ s: String) -> String {
        s.replacingOccurrences(of: "&", with: "&amp;").replacingOccurrences(of: "<", with: "&lt;").replacingOccurrences(of: ">", with: "&gt;").replacingOccurrences(of: "\"", with: "&quot;")
            .replacing(regex: "\\[([^\\]]+)\\]\\((https?://[^\\s)]+)\\)", with: "<a href=\"$2\">$1</a>").replacing(regex: "\\*\\*(.+?)\\*\\*", with: "<b>$1</b>").replacing(regex: "`([^`]+)`", with: "<code>$1</code>")
            .replacing(regex: "(?<![\\w*])\\*([^*\\s][^*]*)\\*(?![\\w*])", with: "<i>$1</i>").replacing(regex: "(?<![\"=>])(https?://[^\\s<)&]+)", with: "<a href=\"$1\">$1</a>")
    }
    static func page(_ title: String, _ md: String) -> String {
        var h = "", list = "", para: [String] = [], table = false
        func end() { if !para.isEmpty { h += "<p>" + para.joined(separator: " ") + "</p>\n"; para = [] }; if !list.isEmpty { h += "</\(list)>\n"; list = "" }; if table { h += "</table></div>\n"; table = false } }
        for raw in md.components(separatedBy: "\n") {
            let l = raw.trimmed
            if l.isEmpty || l == "---" { end() }
            else if let g = l.groups("^(#{1,4}) +(.+)$") { end(); if !(g[1] == "#" && Mac.key(g[2]) == Mac.key(title)) { let n = min(4, max(2, g[1].count)); h += "<h\(n)>\(inline(g[2]))</h\(n)>\n" } }
            else if l.hasPrefix("|") {
                if l.groups("^\\|[-:| ]+\\|?$") != nil { continue }
                let c = l.trimmingCharacters(in: CharacterSet(charactersIn: "|")).components(separatedBy: "|").map { inline($0.trimmed) }, first = !table
                if first { end(); h += "<div class=t><table>\n"; table = true }; h += "<tr>" + c.map { first ? "<th>\($0)</th>" : "<td>\($0)</td>" }.joined() + "</tr>\n"
            } else if let g = l.groups("^(?:[-*•]|(\\d+)[.)]) +(.+)$") { let k = g[1].isEmpty ? "ul" : "ol"; if list != k { end(); h += k == "ol" && g[1] != "1" ? "<ol start=\(g[1])>" : "<\(k)>"; list = k }; h += "<li>\(inline(g[2]))</li>\n" }
            else { if !list.isEmpty || table { end() }; para.append(inline(l.replacing(regex: "^> ?", with: ""))) }
        }
        end(); let f = DateFormatter(); f.dateFormat = "d MMMM yyyy, h:mm a"
        return """
        <!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>\(inline(title))</title>
        <style>:root{color-scheme:light dark}body{font:17px/1.6 -apple-system,sans-serif;max-width:44rem;margin:0 auto;padding:3rem 1.25rem 5rem;background:light-dark(#fff,#131417);color:light-dark(#1b1c1f,#e6e6e8)}h1{font-size:2rem;line-height:1.2;margin:0 0 .3rem}h2{font-size:1.3rem;margin:2.2rem 0 .5rem}h3,h4{font-size:1.05rem;margin:1.6rem 0 .3rem}.d{opacity:.6;font-size:.9rem;margin:0 0 2rem}a{color:light-dark(#b3261e,#ff7a68)}li{margin:.3rem 0}.t{overflow-x:auto}table{border-collapse:collapse;font-size:.95rem}th,td{text-align:left;padding:.45rem .8rem .45rem 0;border-bottom:1px solid #8884;vertical-align:top}code{font-size:.9em}</style>
        <h1>\(inline(title))</h1><p class="d">Researched by Ronin, \(f.string(from: Date()))</p>
        \(h)</html>
        """
    }
}
