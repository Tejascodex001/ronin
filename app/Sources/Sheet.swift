import Foundation

/// Reads Excel sheets and PowerPoint slides without any other program. Both are zip files with XML inside.
enum Sheet {
    private static let most = 40_000_000   // a tiny zip can unpack to something huge, so there is a limit
    private static func part(_ u: URL, _ name: String) async -> Data? {
        let plain = name.reduce(into: "") { if "[]*?\\".contains($1) { $0 += "\\" }; $0.append($1) }
        let r = await run("/usr/bin/unzip", ["-p", u.path, plain], timeout: 30, cap: most, clean: true); return r.code == 0 && !r.out.isEmpty ? Data(r.out.utf8) : nil
    }
    /// Walks through XML and hands over each start and end. Nothing outside the file is ever loaded.
    private final class Walk: NSObject, XMLParserDelegate {
        var start: (String, [String: String]) -> Void = { _, _ in }, end: (String) -> Void = { _ in }, text = ""
        private func short(_ n: String) -> String { n.split(separator: ":").last.map(String.init) ?? n }
        func parser(_ p: XMLParser, didStartElement n: String, namespaceURI: String?, qualifiedName: String?, attributes a: [String: String]) { start(short(n), a) }
        func parser(_ p: XMLParser, didEndElement n: String, namespaceURI: String?, qualifiedName: String?) { end(short(n)) }
        func parser(_ p: XMLParser, foundCharacters s: String) { text += s }
        func go(_ d: Data) { let p = XMLParser(data: d); p.shouldResolveExternalEntities = false; p.delegate = self; p.parse() }
    }

    /// Every sheet as rows with a tab between the cells, or nil when it is no Excel file.
    static func excel(_ u: URL) async -> String? {
        guard let book = await part(u, "xl/workbook.xml"), let links = await part(u, "xl/_rels/workbook.xml.rels") else { return nil }
        var sheets: [(name: String, id: String, hidden: Bool)] = [], files: [String: String] = [:], from1904 = false
        let w = Walk(); w.start = { n, a in
            if n == "sheet" { sheets.append((a["name"] ?? "?", a.first { $0.key == "id" || $0.key.hasSuffix(":id") }?.value ?? "", a["state"].map { $0 != "visible" } ?? false)) }
            if n == "workbookPr" { from1904 = ["1", "true"].contains(a["date1904"] ?? "") } }; w.go(book)
        let l = Walk(); l.start = { n, a in if n == "Relationship", let i = a["Id"], let t = a["Target"] { files[i] = t.hasPrefix("/") ? String(t.dropFirst()) : "xl/" + t } }; l.go(links)
        var shared: [String] = []
        if let d = await part(u, "xl/sharedStrings.xml") {
            // The small reading aids above Japanese words are no part of the text.
            let s = Walk(); var one = "", aid = false; s.start = { n, _ in if n == "si" { one = "" }; if n == "rPh" { aid = true }; if n == "t" { s.text = "" } }
            s.end = { n in if n == "t", !aid { one += s.text }; if n == "rPh" { aid = false }; if n == "si" { shared.append(one) } }; s.go(d)
        }
        var looks: [Int] = [], own: [Int: String] = [:]
        if let d = await part(u, "xl/styles.xml") { let s = Walk(); var inside = false
            s.start = { n, a in if n == "cellXfs" { inside = true }; if n == "xf", inside { looks.append(Int(a["numFmtId"] ?? "") ?? 0) }; if n == "numFmt", let i = Int(a["numFmtId"] ?? "") { own[i] = a["formatCode"] ?? "" } }; s.end = { if $0 == "cellXfs" { inside = false } }; s.go(d) }
        let day = looks.map { i in (14...22).contains(i) || (45...47).contains(i) || own[i].map(isDate) ?? false }

        var out: [String] = []
        for (n, sheet) in sheets.enumerated() {
            guard let f = files[sheet.id], f.contains("worksheets/"), let d = await part(u, f) else { out.append("Sheet \(n + 1) of \(sheets.count): \"\(sheet.name)\" (a chart, or it can't be read)"); continue }
            var rows: [String] = [], cells: [String] = [], row = 0, col = 0, kind = "", style = 0, value = "", formula = "", formulas = 0, wide = 0
            let s = Walk()
            s.start = { n, a in switch n {
                case "row": row = Int(a["r"] ?? "") ?? row + 1; cells = []
                case "c": col = a["r"].map(column) ?? cells.count; kind = a["t"] ?? ""; style = Int(a["s"] ?? "") ?? 0; value = ""; formula = ""
                case "v", "t", "f": s.text = ""
                default: break } }
            s.end = { n in switch n {
                case "v": value = s.text
                case "t": value += s.text
                case "f": formula = s.text; formulas += 1
                case "c":
                    var v = value
                    switch kind {
                    case "s": v = Int(value).flatMap { shared.indices.contains($0) ? shared[$0] : nil } ?? ""
                    case "b": v = value == "1" ? "TRUE" : value.isEmpty ? "" : "FALSE"
                    case "", "n": if let x = Double(value) { v = day.indices.contains(style) && day[style] ? date(x, from1904) : number(x, value) }
                    default: break }
                    if v.isEmpty, !formula.isEmpty { v = "=" + formula }   // never worked out by Excel yet
                    guard !v.isEmpty, col < 2000 else { return }
                    while cells.count < col { cells.append("") }
                    cells.append(v.replacingOccurrences(of: "\t", with: " ").replacingOccurrences(of: "\r", with: "").replacingOccurrences(of: "\n", with: " / ")); wide = max(wide, cells.count)
                case "row": if !cells.isEmpty { rows.append("\(row)\t" + cells.joined(separator: "\t")) }
                default: break } }
            s.go(d)
            out.append("Sheet \(n + 1) of \(sheets.count): \"\(sheet.name)\"\(sheet.hidden ? " (hidden)" : ""), \(rows.count) rows with something in them, columns A to \(letters(max(1, wide)))\(formulas > 0 ? ", \(formulas) cells are worked out by formulas" : ""). Each line starts with the row number.")
            out += rows; if d.count >= most - 10 { out.append("[This sheet is too big to read whole: more rows follow in the file. Use a program through run_command for all of it.]") }; out.append("")
        }
        return out.isEmpty ? nil : out.joined(separator: "\n")
    }

    /// The words on every slide, in order, with the speaker's notes.
    static func slides(_ u: URL) async -> String? {
        guard let show = await part(u, "ppt/presentation.xml"), let links = await part(u, "ppt/_rels/presentation.xml.rels") else { return nil }
        var ids: [String] = [], files: [String: String] = [:]
        let w = Walk(); w.start = { n, a in if n == "sldId", let i = a.first(where: { $0.key.hasSuffix(":id") })?.value { ids.append(i) } }; w.go(show)
        let l = Walk(); l.start = { n, a in if n == "Relationship", let i = a["Id"], let t = a["Target"] { files[i] = t.hasPrefix("/") ? String(t.dropFirst()) : "ppt/" + t } }; l.go(links)
        func words(_ d: Data) -> String { var out = "", line = ""; let s = Walk(); s.start = { n, _ in if n == "t" { s.text = "" }; if n == "br" { line += " " } }; s.end = { n in if n == "t" { line += s.text }; if n == "p" { if !line.trimmed.isEmpty { out += line.trimmed + "\n" }; line = "" } }; s.go(d); return out }
        var out = ""
        for (n, i) in ids.enumerated() {
            guard let f = files[i], let d = await part(u, f) else { continue }; out += "[Slide \(n + 1) of \(ids.count)]\n" + words(d)
            // Which notes belong to a slide is written next to it; their numbers often differ.
            let name = (f as NSString).lastPathComponent; var notes: String?
            if let r = await part(u, "ppt/slides/_rels/\(name).rels") { let x = Walk(); x.start = { n, a in if n == "Relationship", a["Type"]?.hasSuffix("/notesSlide") == true, let t = a["Target"] { notes = "ppt/notesSlides/" + (t as NSString).lastPathComponent } }; x.go(r) }
            if let notes, let d = await part(u, notes) { let t = words(d).components(separatedBy: "\n").filter { !$0.isEmpty && Int($0) == nil }.joined(separator: "\n"); if !t.isEmpty { out += "Notes: \(t)\n" } }
        }
        return out.isEmpty ? nil : out
    }

    // MARK: small parts
    /// "AB12" is column 27, counting from 0.
    static func column(_ ref: String) -> Int { var n = 0; for c in ref.uppercased().unicodeScalars { guard (65...90).contains(c.value), n < 20_000 else { break }; n = n * 26 + Int(c.value) - 64 }; return max(0, n - 1) }
    static func letters(_ n: Int) -> String { var n = n, s = ""; while n > 0 { n -= 1; s = String(UnicodeScalar(UInt8(65 + n % 26))) + s; n /= 26 }; return s }
    /// A number format is a date when it has day, month, year or hour letters outside of quotes and [colours].
    static func isDate(_ f: String) -> Bool { let bare = f.replacingOccurrences(of: "\"[^\"]*\"|\\[(?!h|m|s)[^\\]]*\\]|\\\\.|_.|\\*.", with: "", options: [.regularExpression, .caseInsensitive]); return bare.lowercased().contains { "ymdhs".contains($0) } && !bare.lowercased().contains("general") }
    /// Excel saves 0.1 + 0.2 as 0.30000000000000004; nobody wants to read that.
    private static func number(_ x: Double, _ raw: String) -> String { abs(x) < 1e15 && x == x.rounded() ? String(Int64(x)) : raw.count > 15 ? String(format: "%.12g", x) : raw }
    private static func date(_ x: Double, _ from1904: Bool) -> String {
        guard x >= 0, x < 2_958_466 else { return "\(x)" }
        let secs = (x * 86_400).rounded(), days = Int(secs / 86_400), rest = Int(secs) - days * 86_400, time = String(format: rest % 60 == 0 ? "%02d:%02d" : "%02d:%02d:%02d", rest / 3600, rest / 60 % 60, rest % 60)
        if days == 0, !from1904 { return time }
        // Excel believes that 1900 had a 29 February, so the days before March 1900 are one off.
        var c = Calendar(identifier: .gregorian); c.timeZone = TimeZone(secondsFromGMT: 0)!
        let zero = c.date(from: DateComponents(year: from1904 ? 1904 : 1899, month: from1904 ? 1 : 12, day: from1904 ? 1 : days < 60 ? 31 : 30))!, d = c.dateComponents([.year, .month, .day], from: zero.addingTimeInterval(Double(days) * 86_400))
        return String(format: "%04d-%02d-%02d", d.year!, d.month!, d.day!) + (rest == 0 ? "" : " " + time)
    }
}
