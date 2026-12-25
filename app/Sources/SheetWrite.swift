import Foundation

/// Makes an Excel file, or changes single cells of one. Everything else in it stays as it was: looks, other sheets, charts.
extension Sheet {
    struct Trouble: Error { let text: String }
    static let kinds: Set<String> = ["xlsx", "xlsm"]

    @MainActor static func write(_ a: Args, _ b: Brain) async -> String {
        let u = Mac.path(a.text("path")), old = Tools.exists(u); guard Mac.mayChange(u), Files.open(a.text("path")) != nil else { return Tools.settings }
        guard kinds.contains(u.pathExtension.lowercased()), !Mac.isFolder(u) else { return "Give the path of an .xlsx file. For .csv use write_file." }
        var want: [(col: Int, row: Int, value: String)] = []; guard let at = spot(a.text("at").isEmpty ? "A1" : a.text("at")) else { return "I don't know the cell \(a.text("at")). Example: B7." }
        let rows = table(a.body("rows").trimmingCharacters(in: .newlines)); for (i, r) in rows.enumerated() { for (j, v) in r.enumerated() where !(v.isEmpty && !old) { want.append((at.col + j, at.row + i, v)) } }
        for c in a.list("cells") { guard let p = spot(c.text("cell")) else { return "I don't know the cell \(c.text("cell")). Example: B7." }; want.append((p.col, p.row, c.body("value").trimmed)) }
        guard !want.isEmpty else { return "Give rows for a table, or cells to change." }; guard want.count <= 100_000 else { return "That is too much for one go. Use a program through run_command." }
        if let bad = want.first(where: { $0.value.hasPrefix("=") && $0.value.groups("\\||\\[|\\b(?:WEBSERVICE|HYPERLINK|IMPORT\\w*|CALL|EXEC|RTD|DDE\\w*)\\s*\\(") != nil }) { return "I don't write formulas that reach outside the sheet: \(bad.value.prefix(80))" }
        let show = rows.isEmpty ? want.prefix(40).map { "\(letters($0.col + 1))\($0.row): \($0.value)" }.joined(separator: "\n") : a.body("rows")
        guard await b.ronin.confirm(old ? "Change \(u.lastPathComponent)?" : "Create \(u.lastPathComponent)?", "\(u.path)\n\n\(show)", serious: old && !Files.kept.contains(u.path)) else { return Tools.no }
        b.ronin.step(old ? "Changing \(u.lastPathComponent)" : "Making \(u.lastPathComponent)")
        do {
            let (data, unknown) = try await made(u, old, a.text("sheet"), want, bold: !rows.isEmpty && at.row == 1); if Task.isCancelled { return "Stopped by the user." }
            try FileManager.default.createDirectory(at: u.deletingLastPathComponent(), withIntermediateDirectories: true); let saved = old ? try Files.keep(u) : false; if !old { Files.kept.insert(u.path) }
            try data.write(to: u, options: old ? [] : .atomic); let now = await excel(u) ?? ""
            return "Saved \(u.path)." + (saved ? " The old version is in the Trash." : "") + (old ? " An app that has it open still shows the old one: close it there and open it again, don't type the change in there too." : "") + (unknown.isEmpty ? "" : " Not worked out until Excel or Numbers opens it: \(unknown.prefix(8).joined(separator: ", ")).") + "\nIt holds now:\n" + now.prefix(3000)
        } catch let t as Trouble { return t.text } catch { return "Could not write it: \(error.localizedDescription)" }
    }
    /// "C12" as column 2 (from 0) and row 12.
    static func spot(_ s: String) -> (col: Int, row: Int)? {
        guard let g = s.uppercased().replacingOccurrences(of: "$", with: "").groups("^([A-Z]{1,3})([1-9][0-9]{0,6})$"), let r = Int(g[2]), r <= 1_048_576 else { return nil }; let c = column(g[1] + g[2]); return c < 16_384 ? (c, r) : nil
    }
    /// Rows with commas between the cells, or tabs when there are any. Quotes work as in every .csv file.
    static func table(_ s: String) -> [[String]] {
        guard !s.isEmpty else { return [] }; let sep: Character = s.contains("\t") ? "\t" : ","; var out: [[String]] = [[]], c = "", q = false, was = false; let t = Array(s.replacingOccurrences(of: "\r\n", with: "\n")); var i = 0
        func cell() { out[out.count - 1].append(was ? c : c.trimmed); c = ""; was = false }
        while i < t.count { let x = t[i]
            if q { if x == "\"" { if i + 1 < t.count, t[i + 1] == "\"" { c.append(x); i += 1 } else { q = false } } else { c.append(x) } }
            // A formula such as =SUM(A1,A2) keeps its commas.
            else if x == "\"", c.trimmed.isEmpty { q = true; was = true; c = "" } else if x == sep, !(c.trimmed.hasPrefix("=") && c.filter { $0 == "(" }.count > c.filter { $0 == ")" }.count) { cell() } else if x == "\n" { cell(); out.append([]) } else { c.append(x) }
            i += 1 }
        cell(); return out
    }
    private static func safe(_ s: String) -> String { String(s.unicodeScalars.filter { $0.value >= 32 || $0 == "\n" || $0 == "\t" }).replacingOccurrences(of: "&", with: "&amp;").replacingOccurrences(of: "<", with: "&lt;").replacingOccurrences(of: ">", with: "&gt;").replacingOccurrences(of: "\"", with: "&quot;") }

    private static func made(_ u: URL, _ old: Bool, _ sheet: String, _ want: [(col: Int, row: Int, value: String)], bold: Bool) async throws -> (Data, [String]) {
        let m = FileManager.default, top = m.temporaryDirectory.appending(path: "ronin-sheet-" + UUID().uuidString), dir = top.appending(path: "in"), out = top.appending(path: "out.xlsx"); try m.createDirectory(at: dir, withIntermediateDirectories: true); defer { try? m.removeItem(at: top) }
        func put(_ name: String, _ s: String) throws { try put(name, Data(s.utf8)) }
        func put(_ name: String, _ d: Data) throws { let f = dir.appending(path: name); try m.createDirectory(at: f.deletingLastPathComponent(), withIntermediateDirectories: true); try d.write(to: f) }
        func open(_ d: Data) throws -> XMLDocument { try XMLDocument(data: d, options: [.nodeLoadExternalEntitiesNever, .nodePreserveWhitespace]) }
        let head = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n", main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main", rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships", pack = "http://schemas.openxmlformats.org/package/2006"
        var file = "xl/worksheets/sheet1.xml", doc: XMLDocument, words: [String] = []
        if old {
            guard let bookData = await part(u, "xl/workbook.xml"), let links = await part(u, "xl/_rels/workbook.xml.rels") else { throw Trouble(text: "I can't open that sheet. It may be damaged or have a password.") }
            let book = try open(bookData), all = (try book.nodes(forXPath: "//*[local-name()='sheet']")).compactMap { $0 as? XMLElement }; func name(_ e: XMLElement) -> String { e.attribute(forName: "name")?.stringValue ?? "" }
            guard let s = sheet.isEmpty ? all.first(where: { ["visible", nil].contains($0.attribute(forName: "state")?.stringValue) }) : all.first(where: { name($0).lowercased() == sheet.lowercased() }) else { throw Trouble(text: "There is no sheet called \(sheet). It has: \(all.map(name).joined(separator: ", ")).") }
            let id = s.attributes?.first { $0.localName == "id" && $0.name != "sheetId" }?.stringValue ?? "", l = try open(links)
            guard let r = (try l.nodes(forXPath: "//*[local-name()='Relationship']")).compactMap({ $0 as? XMLElement }).first(where: { $0.attribute(forName: "Id")?.stringValue == id }), let t = r.attribute(forName: "Target")?.stringValue else { throw Trouble(text: "I can't find that sheet inside the file.") }
            file = t.hasPrefix("/") ? String(t.dropFirst()) : "xl/" + t; guard !file.contains(".."), file.contains("worksheets/"), let d = await part(u, file) else { throw Trouble(text: "That sheet can't be changed: it is a chart, or too big.") }; doc = try open(d)
            if let d = await part(u, "xl/sharedStrings.xml"), let s = try? open(d) { words = ((try? s.nodes(forXPath: "//*[local-name()='si']")) ?? []).map { $0.stringValue ?? "" } }
            // Excel works everything out again when it opens the file.
            if let root = book.rootElement() {
                let calc = root.elements(forLocalName: "calcPr", uri: root.uri).first ?? { let c = XMLElement(name: "calcPr", uri: root.uri); let after = ["fileVersion", "fileSharing", "workbookPr", "workbookProtection", "bookViews", "sheets", "functionGroups", "externalReferences", "definedNames"], k = (root.children ?? []).lastIndex { after.contains($0.localName ?? "") } ?? -1; root.insertChild(c, at: k + 1); return c }()
                calc.removeAttribute(forName: "fullCalcOnLoad"); calc.addAttribute(XMLNode.attribute(withName: "fullCalcOnLoad", stringValue: "1") as! XMLNode); try put("xl/workbook.xml", book.xmlData(options: .nodePreserveWhitespace))
            }
        } else {
            let wide = (0...(want.map(\.col).max() ?? 0)).map { c in "<col min=\"\(c + 1)\" max=\"\(c + 1)\" width=\"\(min(60, max(10, (want.filter { $0.col == c && !$0.value.hasPrefix("=") }.map(\.value.count).max() ?? 0) + 3)))\" customWidth=\"1\"/>" }.joined()
            doc = try open(Data("\(head)<worksheet xmlns=\"\(main)\"><cols>\(wide)</cols><sheetData/></worksheet>".utf8)); let name = String((sheet.isEmpty ? "Sheet1" : sheet).replacing(regex: "[\\[\\]*?/\\\\:]", with: " ").prefix(31)), type = "application/vnd.openxmlformats-officedocument.spreadsheetml."
            try put("[Content_Types].xml", "\(head)<Types xmlns=\"\(pack)/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"\(type)sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"\(type)worksheet+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"\(type)styles+xml\"/></Types>")
            try put("_rels/.rels", "\(head)<Relationships xmlns=\"\(pack)/relationships\"><Relationship Id=\"rId1\" Type=\"\(rel)/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>")
            try put("xl/workbook.xml", "\(head)<workbook xmlns=\"\(main)\" xmlns:r=\"\(rel)\"><sheets><sheet name=\"\(safe(name))\" sheetId=\"1\" r:id=\"rId1\"/></sheets><calcPr calcId=\"191029\" fullCalcOnLoad=\"1\"/></workbook>")
            try put("xl/_rels/workbook.xml.rels", "\(head)<Relationships xmlns=\"\(pack)/relationships\"><Relationship Id=\"rId1\" Type=\"\(rel)/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"\(rel)/styles\" Target=\"styles.xml\"/></Relationships>")
            try put("xl/styles.xml", "\(head)<styleSheet xmlns=\"\(main)\"><fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"2\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/></cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>")
        }
        guard let root = doc.rootElement(), let body = root.elements(forLocalName: "sheetData", uri: root.uri).first else { throw Trouble(text: "That sheet holds no cells I can change.") }
        let uri = root.uri; func new(_ n: String) -> XMLElement { let e = XMLElement(name: (root.prefix.map { $0.isEmpty ? "" : $0 + ":" } ?? "") + n, uri: uri); return e }
        func set(_ e: XMLElement, _ k: String, _ v: String) { e.removeAttribute(forName: k); e.addAttribute(XMLNode.attribute(withName: k, stringValue: v) as! XMLNode) }
        // Every cell by its place. Files may leave the places out: then they count on from the one before.
        var rowAt: [Int: XMLElement] = [:], cellAt: [Int: XMLElement] = [:], lost = false; func key(_ c: Int, _ r: Int) -> Int { r * 16_384 + c }; var r0 = 0
        for r in body.elements(forLocalName: "row", uri: uri) { r0 = Int(r.attribute(forName: "r")?.stringValue ?? "") ?? r0 + 1; set(r, "r", "\(r0)"); rowAt[r0] = r; var c0 = -1; for c in r.elements(forLocalName: "c", uri: uri) { c0 = c.attribute(forName: "r")?.stringValue.map(column) ?? c0 + 1; set(c, "r", letters(c0 + 1) + "\(r0)"); cellAt[key(c0, r0)] = c } }
        for w in want.sorted(by: { ($0.row, $0.col) < ($1.row, $1.col) }) {
            let row = rowAt[w.row] ?? { let e = new("row"); set(e, "r", "\(w.row)"); let all = body.elements(forLocalName: "row", uri: uri)
                if let l = all.last, (Int(l.attribute(forName: "r")?.stringValue ?? "") ?? 0) > w.row, let n = all.first(where: { (Int($0.attribute(forName: "r")?.stringValue ?? "") ?? 0) > w.row }) { body.insertChild(e, at: n.index) } else { body.addChild(e) }; rowAt[w.row] = e; return e }()
            let c = cellAt[key(w.col, w.row)] ?? { let e = new("c"); set(e, "r", letters(w.col + 1) + "\(w.row)"); if bold, !old, w.row == 1 { set(e, "s", "1") }
                if let n = row.elements(forLocalName: "c", uri: uri).first(where: { column($0.attribute(forName: "r")?.stringValue ?? "") > w.col }) { row.insertChild(e, at: n.index) } else { row.addChild(e) }; cellAt[key(w.col, w.row)] = e; row.removeAttribute(forName: "spans"); return e }()
            if let f = c.elements(forLocalName: "f", uri: uri).first { if f.attribute(forName: "ref") != nil { throw Trouble(text: "\(letters(w.col + 1))\(w.row) holds a formula that others lean on, so I left the file as it was. Change it in Excel or Numbers.") }; lost = true }
            c.setChildren(nil); c.removeAttribute(forName: "t")
            if w.value.hasPrefix("="), w.value.count > 1 { let f = new("f"); f.stringValue = String(w.value.dropFirst()); c.addChild(f) }
            else if w.value.groups("^-?(?:0|[1-9][0-9]{0,14})(?:\\.[0-9]{1,14})?$") != nil { let v = new("v"); v.stringValue = w.value; c.addChild(v) }
            else if !w.value.isEmpty { set(c, "t", "inlineStr"); let i = new("is"), t = new("t"); set(t, "xml:space", "preserve"); t.stringValue = String(w.value.prefix(32_000).unicodeScalars.filter { $0.value >= 32 || $0 == "\n" || $0 == "\t" }); i.addChild(t); c.addChild(i) }
        }
        if let d = root.elements(forLocalName: "dimension", uri: uri).first { d.detach() }
        let unknown = work(cellAt, words, uri); try put(file, doc.xmlData(options: .nodePreserveWhitespace))
        if old {
            try m.copyItem(at: u, to: out)
            if lost, let types = await part(out, "[Content_Types].xml"), let links = await part(out, "xl/_rels/workbook.xml.rels") {   // the list of what to work out in which order would no longer fit; Excel makes a new one
                for (n, d, tag, at) in [("[Content_Types].xml", types, "Override", "PartName"), ("xl/_rels/workbook.xml.rels", links, "Relationship", "Target")] { let x = try open(d); for e in try x.nodes(forXPath: "//*[local-name()='\(tag)']") { if (e as? XMLElement)?.attribute(forName: at)?.stringValue?.hasSuffix("calcChain.xml") == true { e.detach() } }; try put(n, x.xmlData(options: .nodePreserveWhitespace)) }
                _ = await run("/usr/bin/zip", ["-q", "-d", out.path, "xl/calcChain.xml"], timeout: 60, clean: true)
            }
        }
        let z = await run("/bin/sh", ["-c", "cd \"$1\" && exec /usr/bin/zip -q -X -r \"$2\" .", "sh", dir.path, out.path], timeout: 120, clean: true); guard z.code == 0 else { throw Trouble(text: "Could not pack the file: \(z.out.prefix(200))") }
        return (try Data(contentsOf: out), unknown)
    }

    /// Works out the simple formulas, so the result shows in every program. Those it doesn't know are left to Excel, without the old and now perhaps wrong result.
    private static func work(_ cells: [Int: XMLElement], _ words: [String], _ uri: String?) -> [String] {
        enum V { case number(Double), text(String), none }; var known: [Int: V?] = [:], busy: Set<Int> = [], unknown: [String] = []
        func child(_ e: XMLElement, _ n: String) -> XMLElement? { e.elements(forLocalName: n, uri: uri).first }
        func value(_ k: Int) -> V? {   // nil: can't be worked out
            if let v = known[k] { return v }; guard let c = cells[k] else { return V.none }; guard busy.insert(k).inserted else { return nil }; defer { busy.remove(k) }
            var v: V?
            if let f = child(c, "f") { v = f.stringValue.flatMap { $0.isEmpty ? nil : formula($0) }.map { .number($0) } }
            else { let s = child(c, "v")?.stringValue ?? ""; switch c.attribute(forName: "t")?.stringValue ?? "" { case "s": v = .text(Int(s).flatMap { words.indices.contains($0) ? words[$0] : nil } ?? ""); case "", "n": v = s.isEmpty ? V.none : Double(s).map { .number($0) }; default: v = .text(child(c, "is")?.stringValue ?? s) } }
            known[k] = .some(v); return v
        }
        func formula(_ s: String) -> Double? {
            let t = Array(s.uppercased().filter { $0 != "$" }); var i = 0, bad = false
            func skip() { while i < t.count, t[i] == " " { i += 1 } }
            func eat(_ c: Character) -> Bool { skip(); if i < t.count, t[i] == c { i += 1; return true }; return false }
            func name() -> String { var w = ""; while i < t.count, t[i].isLetter || t[i].isNumber || t[i] == "." { w.append(t[i]); i += 1 }; return w }
            func cell(_ w: String) -> Int? { spot(w).map { $0.row * 16_384 + $0.col } }
            func list() -> [Double] {   // what stands between the brackets of a function
                var l: [Double] = []
                repeat { skip(); let from = i, w = name()
                    if let a = spot(w), eat(":"), let b = spot({ skip(); return name() }()) {
                        guard (abs(b.row - a.row) + 1) * (abs(b.col - a.col) + 1) <= 200_000 else { bad = true; return [] }
                        for r in min(a.row, b.row)...max(a.row, b.row) { for c in min(a.col, b.col)...max(a.col, b.col) { switch value(r * 16_384 + c) { case .some(.number(let x)): l.append(x); case .some: break; case nil: bad = true } } }
                    } else { i = from; l.append(sum()) }
                } while !bad && eat(","); if !eat(")") { bad = true }; return l
            }
            func one() -> Double {
                skip(); guard i < t.count, !bad else { bad = true; return 0 }
                if eat("-") { return -one() }; if eat("+") { return one() }; if eat("(") { let x = sum(); if !eat(")") { bad = true }; return x }
                if t[i].isNumber || t[i] == "." { var w = ""; while i < t.count, t[i].isNumber || t[i] == "." { w.append(t[i]); i += 1 }; guard var x = Double(w) else { bad = true; return 0 }; while eat("%") { x /= 100 }; return x }
                let w = name(); guard !w.isEmpty else { bad = true; return 0 }
                if eat("(") { let l = list(); if bad { return 0 }
                    switch w { case "SUM": return l.reduce(0, +); case "COUNT": return Double(l.count); case "MIN": return l.min() ?? 0; case "MAX": return l.max() ?? 0; case "ABS" where l.count == 1: return abs(l[0])
                    case "AVERAGE" where !l.isEmpty: return l.reduce(0, +) / Double(l.count); case "ROUND" where l.count == 2 && abs(l[1]) < 12: let p = pow(10, l[1].rounded(.towardZero)); return (l[0] * p).rounded(.toNearestOrAwayFromZero) / p
                    default: bad = true; return 0 } }
                guard let k = cell(w) else { bad = true; return 0 }; switch value(k) { case .some(.number(let x)): return eat("%") ? x / 100 : x; case .some(.none): return 0; default: bad = true; return 0 }
            }
            func times() -> Double { var x = one(); while !bad { if eat("*") { x *= one() } else if eat("/") { let y = one(); if y == 0 { bad = true } else { x /= y } } else { break } }; return x }
            func sum() -> Double { var x = times(); while !bad { if eat("+") { x += times() } else if eat("-") { x -= times() } else { break } }; return x }
            let x = sum(); skip(); return bad || i < t.count || !x.isFinite ? nil : x
        }
        for (k, c) in cells.sorted(by: { $0.key < $1.key }) { guard child(c, "f") != nil else { continue }
            let v = value(k); child(c, "v")?.detach(); c.removeAttribute(forName: "t")
            if case .some(.number(let x)) = v { let e = XMLElement(name: (c.prefix.map { $0.isEmpty ? "" : $0 + ":" } ?? "") + "v", uri: uri); e.stringValue = x == x.rounded() && abs(x) < 1e15 ? String(Int(x)) : "\(x)"; c.addChild(e) } else { unknown.append(letters(k % 16_384 + 1) + "\(k / 16_384)") } }
        return unknown
    }
}
