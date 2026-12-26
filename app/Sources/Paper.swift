import AppKit
import PDFKit

/// Letters, invoices, reports: a Word file or a PDF from plain marked-up text, a document turned into a PDF, and small changes in a Word file that keep its looks.
enum Paper {
    @MainActor static let tool = Tool("write_document", """
        Make a Word file (.docx) or a PDF: a letter, an invoice, a report, an offer, minutes. Always use this for them, not a program and not clicks in Word or Pages. Three ways, one per call:
        text: the whole document. To change one you made, send the whole text again with the change.
        changes: replace words in a .docx that is there, somebody else's too. Its looks stay.
        from: turn a document that is there into this one, such as a Word file into a PDF.
        Work out sums yourself first and check them. What the user must still fill in stands in [square brackets]. The answer is read back from the finished file.
        """, [
        Tools.need("path", "Full path, ending in .docx or .pdf"),
        Tools.need("text", "# Title, ## Heading, normal lines (each line is its own line, an empty line makes a gap), - point, 1. numbered, **bold**, --- for a line across. A line that begins with >> stands on the right, such as a date. Tables: | Item | Amount | per row, the first row is the head, numbers go to the right by themselves. A line with only === begins a new page", optional: true, blank: true),
        .init(name: "changes", type: "array", about: "For a .docx that is there", optional: true, items: [
            Tools.need("old", "Words as they stand in it, inside one line or one table cell"), Tools.need("new", "What stands there instead", optional: true, blank: true), Tools.need("whole", "true to take out the whole line or table row in which old stands", "boolean", optional: true)]),
        Tools.need("from", "Full path of the document to turn into this one: Word, RTF, HTML, Markdown or text", optional: true),
        Tools.need("pdf", "true to save a PDF beside the Word file too", "boolean", optional: true)]) { a, b in await write(a, b) }

    enum Block { case title(String), head(String), line(String, right: Bool), gap, point(String), number(String, String), table([[String]]), rule, page }

    @MainActor static func write(_ a: Args, _ b: Brain) async -> String {
        let u = Mac.path(a.text("path")), old = Tools.exists(u), kind = u.pathExtension.lowercased(), text = a.body("text").trimmingCharacters(in: .newlines), l = a.list("changes"), source = a.text("from")
        guard Mac.mayChange(u) else { return Tools.settings }; guard ["docx", "pdf"].contains(kind), !Mac.isFolder(u) else { return "Nothing was done: the path has to end in .docx or .pdf." }
        guard [!text.isEmpty, !l.isEmpty, !source.isEmpty].filter({ $0 }).count == 1 else { return "Nothing was done: give one of text, changes or from." }
        // Work somebody did in that file since is not written over.
        if old, l.isEmpty, let t = Slides.stamp(u), abs(t - Slides.changed(u)) > 2 { return "Nothing was done: \(u.lastPathComponent) was changed by somebody after I made it, and writing it again would lose that. Read it, then use changes, or take another name." }
        let m = FileManager.default, dir = m.temporaryDirectory.appending(path: "ronin-paper-\(UUID().uuidString.prefix(8))"); defer { try? m.removeItem(at: dir) }
        do {
            try m.createDirectory(at: dir, withIntermediateDirectories: true); let word = dir.appending(path: "a.docx"); var notes: [String] = []
            if !l.isEmpty {
                guard kind == "docx", old, Files.open(u.path) != nil else { return old ? "Nothing was done: changes only work in a .docx. For a PDF, make it again from its Word file or its text." : "That file isn't there." }
                let (n, trouble) = try await change(u, l, to: word); guard trouble.isEmpty else { return "Nothing was changed. " + trouble.joined(separator: " ") }; notes.append("Changed \(n) place\(n == 1 ? "" : "s"), the looks stayed.")
            } else if !source.isEmpty {
                let f = Mac.path(source); guard let r = Files.open(f.path), Tools.exists(f) else { return Tools.exists(f) ? Tools.settings : "\(f.path) isn't there." }
                switch f.pathExtension.lowercased() {
                case "docx": try m.copyItem(at: r, to: word)
                case "md", "markdown", "txt": try await pack(blocks(Files.text(r) ?? ""), title: f.deletingPathExtension().lastPathComponent, to: word)
                case "doc", "rtf", "odt", "html", "htm": let x = await run("/usr/bin/textutil", ["-convert", "docx", "-output", word.path, r.path], timeout: 60, clean: true); guard x.code == 0 else { return "Nothing was made: \(f.lastPathComponent) can't be read." }
                default: return "Nothing was made: I can turn Word, RTF, HTML, Markdown and text files into another kind, not .\(f.pathExtension)."
                }
            } else { let p = blocks(text); try await pack(p, title: p.lazy.compactMap { if case .title(let t) = $0 { return t }; return nil }.first ?? u.deletingPathExtension().lastPathComponent, to: word) }
            if Task.isCancelled { return "Stopped by the user. Nothing was made." }
            let side = u.deletingPathExtension().appendingPathExtension("pdf"), both = kind == "docx" && a.yes("pdf"), pdf = dir.appending(path: "a.pdf"); let pages = try await press(word, to: pdf)
            let show = !text.isEmpty ? text : !l.isEmpty ? l.map { "− \($0.text("old"))\n+ \($0.yes("whole") ? "(taken out)" : $0.text("new"))" }.joined(separator: "\n\n") : "From \(Mac.path(source).path)"
            guard await b.ronin.confirm(!l.isEmpty ? "Change \(u.lastPathComponent)?" : old ? "Replace \(u.lastPathComponent)?" : "Make \(u.lastPathComponent)?", "\(u.path)\(both ? " and \(side.lastPathComponent)" : "")\n\n\(show)", serious: old && Slides.stamp(u) == nil && !Files.kept.contains(u.path)) else { return Tools.no }
            b.ronin.step(old ? "Changing \(u.lastPathComponent)" : "Making \(u.lastPathComponent)"); try m.createDirectory(at: u.deletingLastPathComponent(), withIntermediateDirectories: true)
            func save(_ f: URL, _ t: URL) throws { let was = Tools.exists(t), mine = Slides.stamp(t) != nil; if was, try Files.keep(t) { notes.append("The old \(t.lastPathComponent) is in the Trash.") }; try Files.put(Data(contentsOf: f), t); if l.isEmpty || mine { Slides.seal(t) }; Files.kept.insert(t.path) }
            if both, Tools.exists(side), !Mac.mayChange(side) { return Tools.settings }
            try save(kind == "pdf" ? pdf : word, u); if both { try save(pdf, side) }
            if !both, kind == "docx", old, Tools.exists(side) { notes.append("\(side.lastPathComponent) beside it still has the OLD text. If it belongs to this one, make it again with from.") }
            // Read back what truly stands in the file.
            let now = kind == "pdf" ? PDFDocument(url: u)?.string ?? "" : await run("/usr/bin/textutil", ["-convert", "txt", "-stdout", u.path], timeout: 30, cap: 2_000_000, clean: true).out; guard !now.trimmed.isEmpty else { return "A file was written, but nothing can be read back from it. It did NOT work." }
            if !text.isEmpty, now.contains("**") || now.groups("(?m)^#{1,4} ") != nil { notes.append("Some ** or # stand in it as signs. Look at the text you sent.") }
            if old { notes.append("If it is open in an app, that still shows the old one: close it there without saving and open it again.") }
            return "Saved \(u.path)\(both ? " and \(side.path)" : ""), \(pages) page\(pages == 1 ? "" : "s"). \(notes.joined(separator: " ")) READ BACK from the file, so no need to read or check it again:\n" + now.replacing(regex: "\\n{3,}", with: "\n\n").prefix(6000)
        } catch { return "Nothing was made: \(error.localizedDescription)" }
    }

    // MARK: from marked-up text
    static func blocks(_ s: String) -> [Block] {
        var out: [Block] = [], rows: [[String]] = []; func flush() { if !rows.isEmpty { let n = rows.map(\.count).max() ?? 1; out.append(.table(rows.map { $0 + Array(repeating: "", count: n - $0.count) })); rows = [] } }
        for raw in Files.split(s) {
            let t = raw.trimmed
            if t.hasPrefix("|"), t.count > 1 { var c = t.dropFirst(); if c.hasSuffix("|") { c = c.dropLast() }; let cells = c.replacingOccurrences(of: "\\|", with: "\u{1}").components(separatedBy: "|").map { $0.replacingOccurrences(of: "\u{1}", with: "|").trimmed }; if !cells.allSatisfy({ $0.groups("^:?-{2,}:?$") != nil }) { rows.append(cells) }; continue }
            flush()
            if t.isEmpty { out.append(.gap) } else if t.groups("^={3,}$") != nil { out.append(.page) } else if t.groups("^(-{3,}|\\*{3,}|_{3,})$") != nil { out.append(.rule) }
            else if let g = t.groups("^(#{1,6})\\s+(.+?)\\s*#*$") { out.append(g[1].count == 1 ? .title(g[2]) : .head(g[2])) } else if let g = t.groups("^[-*•]\\s+(.+)$") { out.append(.point(g[1])) }
            else if let g = t.groups("^(\\d{1,3}[.)])\\s+(.+)$") { out.append(.number(g[1], g[2])) } else if let g = t.groups("^>>\\s*(.+)$") { out.append(.line(g[1], right: true)) } else { out.append(.line(t, right: false)) }
        }
        flush(); return out
    }
    private static func safe(_ s: String) -> String { String(s.unicodeScalars.filter { $0.value >= 32 || $0 == "\t" }).replacingOccurrences(of: "&", with: "&amp;").replacingOccurrences(of: "<", with: "&lt;").replacingOccurrences(of: ">", with: "&gt;").replacingOccurrences(of: "\"", with: "&quot;") }
    /// Words with **bold** in them as runs.
    private static func runs(_ s: String, bold: Bool = false, size: Int = 22, colour: String = "1B1F27") -> String {
        s.components(separatedBy: "**").enumerated().filter { !$1.isEmpty }.map { i, t in
            let b = bold || (i % 2 == 1), clean = t.replacing(regex: "\\[([^\\]]+)\\]\\((https?://[^)]+)\\)", with: "$1 ($2)").replacing(regex: "`([^`]+)`", with: "$1")
            return "<w:r><w:rPr><w:rFonts w:ascii=\"Arial\" w:hAnsi=\"Arial\" w:cs=\"Arial\"/>\(b ? "<w:b/>" : "")<w:color w:val=\"\(colour)\"/><w:sz w:val=\"\(size)\"/></w:rPr><w:t xml:space=\"preserve\">\(safe(clean))</w:t></w:r>" }.joined()
    }
    private static func para(_ r: String, style: String = "", before: Int = 0, after: Int = 60, right: Bool = false, more: String = "") -> String { "<w:p><w:pPr>\(style.isEmpty ? "" : "<w:pStyle w:val=\"\(style)\"/>")\(more)<w:spacing w:before=\"\(before)\" w:after=\"\(after)\" w:line=\"276\" w:lineRule=\"auto\"/>\(style == "Point" ? "<w:ind w:left=\"400\" w:hanging=\"280\"/>" : "")\(right ? "<w:jc w:val=\"right\"/>" : "")</w:pPr>\(r)</w:p>" }
    private static func amount(_ s: String) -> Bool { s.replacingOccurrences(of: "**", with: "").groups("^\\s*(?:(?:Rs\\.?|INR|EUR|USD|GBP)\\s*)?[-−+₹$€£]?\\s*(?:Rs\\.?\\s*)?\\d[\\d,. ]*\\s*(?:%|[a-zA-Z€]{1,3})?\\s*$") != nil }
    private static let wide = 9638   // the width between the margins of an A4 page, in twentieths of a point
    private static func table(_ rows: [[String]]) -> String {
        let n = rows[0].count, longest = (0..<n).map { j in Double(min(46, max(7, rows.map { $0[j].replacingOccurrences(of: "**", with: "").count }.max() ?? 7))) }, all = longest.reduce(0, +), w = longest.map { Int($0 / all * Double(wide)) }
        let right = (0..<n).map { j in let c = rows.dropFirst().map { $0[j] }.filter { !$0.isEmpty }; return !c.isEmpty && c.allSatisfy(amount) }
        func edge(_ s: String, _ z: Int, _ c: String) -> String { "<w:\(s) w:val=\"single\" w:sz=\"\(z)\" w:space=\"0\" w:color=\"\(c)\"/>" }
        var x = "<w:tbl><w:tblPr><w:tblW w:w=\"\(w.reduce(0, +))\" w:type=\"dxa\"/><w:tblBorders>\(edge("top", 4, "9AA3B0"))\(edge("bottom", 4, "9AA3B0"))\(edge("insideH", 4, "D8DCE3"))</w:tblBorders><w:tblLayout w:type=\"fixed\"/><w:tblCellMar><w:top w:w=\"60\" w:type=\"dxa\"/><w:left w:w=\"100\" w:type=\"dxa\"/><w:bottom w:w=\"60\" w:type=\"dxa\"/><w:right w:w=\"100\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr><w:tblGrid>" + w.map { "<w:gridCol w:w=\"\($0)\"/>" }.joined() + "</w:tblGrid>"
        for (i, r) in rows.enumerated() {
            let last = r.first { !$0.isEmpty }?.groups("^\\**\\s*(?:grand |sub)?total\\b") != nil && r.contains { $0.groups("^\\**\\s*sub") != nil } == false
            x += "<w:tr><w:trPr><w:cantSplit/>\(i == 0 ? "<w:tblHeader/>" : "")</w:trPr>" + r.enumerated().map { j, c in "<w:tc><w:tcPr><w:tcW w:w=\"\(w[j])\" w:type=\"dxa\"/>\(i == 0 ? "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"EEF1F5\"/>" : "")<w:vAlign w:val=\"center\"/></w:tcPr>\(para(runs(c, bold: i == 0 || last, size: 20), after: 0, right: right[j]))</w:tc>" }.joined() + "</w:tr>"
        }
        return x + "</w:tbl>" + para("", after: 60)
    }
    private static let names = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"", first = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n"
    static func pack(_ l: [Block], title: String, to out: URL) async throws {
        var x = "", was = true
        for b in l {
            switch b {
            case .title(let t): x += para(runs(t, bold: true, size: 40), style: "Title", after: 160)
            case .head(let t): x += para(runs(t, bold: true, size: 26), style: "Heading1", before: 240, after: 100, more: "<w:keepNext/>")
            case .line(let t, let r): x += para(runs(t), right: r)
            case .gap: if !was { x += para("", after: 0) }
            case .point(let t): x += para(runs("•\t" + t), style: "Point", more: "<w:tabs><w:tab w:val=\"left\" w:pos=\"400\"/></w:tabs>")
            case .number(let n, let t): x += para(runs(n + "\t" + t), style: "Point", more: "<w:tabs><w:tab w:val=\"left\" w:pos=\"400\"/></w:tabs>")
            case .table(let r): x += table(r)
            case .rule: x += para("", before: 60, after: 120, more: "<w:pBdr><w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"1\" w:color=\"9AA3B0\"/></w:pBdr>")
            case .page: x += "<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>"
            }
            switch b { case .gap, .title, .head, .table, .page: was = true; default: was = false }   // these bring their own room
        }
        let dir = out.deletingLastPathComponent().appending(path: "in"), m = FileManager.default; defer { try? m.removeItem(at: dir) }
        func put(_ n: String, _ s: String) throws { let f = dir.appending(path: n); try m.createDirectory(at: f.deletingLastPathComponent(), withIntermediateDirectories: true); try Data((first + s).utf8).write(to: f) }
        let part = "application/vnd.openxmlformats-officedocument.wordprocessingml.", rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/", pack = "http://schemas.openxmlformats.org/package/2006/"
        try put("[Content_Types].xml", "<Types xmlns=\"\(pack)content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"\(part)document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"\(part)styles+xml\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/></Types>")
        try put("_rels/.rels", "<Relationships xmlns=\"\(pack)relationships\"><Relationship Id=\"rId1\" Type=\"\(rel)officeDocument\" Target=\"word/document.xml\"/><Relationship Id=\"rId2\" Type=\"\(pack)relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/></Relationships>")
        try put("docProps/core.xml", "<cp:coreProperties xmlns:cp=\"\(pack)metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>\(safe(title.replacingOccurrences(of: "**", with: "")))</dc:title></cp:coreProperties>")
        try put("word/_rels/document.xml.rels", "<Relationships xmlns=\"\(pack)relationships\"><Relationship Id=\"rId1\" Type=\"\(rel)styles\" Target=\"styles.xml\"/></Relationships>")
        func style(_ id: String, _ n: String, _ size: Int, _ b: Bool, _ level: Int?) -> String { "<w:style w:type=\"paragraph\" w:styleId=\"\(id)\"><w:name w:val=\"\(n)\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr>\(level.map { "<w:keepNext/><w:outlineLvl w:val=\"\($0)\"/>" } ?? "")</w:pPr><w:rPr>\(b ? "<w:b/>" : "")<w:sz w:val=\"\(size)\"/></w:rPr></w:style>" }
        try put("word/styles.xml", "<w:styles \(names)><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Arial\" w:hAnsi=\"Arial\" w:cs=\"Arial\"/><w:sz w:val=\"22\"/></w:rPr></w:rPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>\(style("Title", "Title", 40, true, nil))\(style("Heading1", "heading 1", 26, true, 0))\(style("Point", "List Paragraph", 22, false, nil))</w:styles>")
        try put("word/document.xml", "<w:document \(names)><w:body>\(x)<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"600\" w:footer=\"600\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>")
        try await fold(dir, to: out)
    }
    private static func fold(_ dir: URL, to out: URL) async throws { let z = await run("/bin/sh", ["-c", "cd \"$1\" && exec /usr/bin/zip -q -X -r \"$2\" '[Content_Types].xml' .", "sh", dir.path, out.path], timeout: 120, clean: true); guard z.code == 0 else { throw Slides.Trouble(text: "the file could not be packed: \(z.out.prefix(200))") } }

    // MARK: to a PDF
    /// Lays a Word file out on A4 pages and saves them. Answers with how many there are.
    @MainActor static func press(_ word: URL, to pdf: URL) async throws -> Int {
        let s = try NSAttributedString(url: word, options: [.documentType: NSAttributedString.DocumentType.officeOpenXML], documentAttributes: nil), edge = 56.7
        // macOS makes all columns of a Word table equally wide. How wide they really are stands in the file.
        let x = await run("/usr/bin/unzip", ["-p", word.path, "word/document.xml"], timeout: 30, cap: 20_000_000, clean: true).out, grids = x.components(separatedBy: "<w:tblGrid>").dropFirst().map { $0.components(separatedBy: "</w:tblGrid>")[0].components(separatedBy: "w:w=\"").dropFirst().compactMap { Double($0.prefix { $0.isNumber }) } }
        var seen: [NSTextTable] = []
        s.enumerateAttribute(.paragraphStyle, in: NSRange(location: 0, length: s.length)) { v, _, _ in
            for case let c as NSTextTableBlock in (v as? NSParagraphStyle)?.textBlocks ?? [] {
                let i = seen.firstIndex { $0 === c.table } ?? { seen.append(c.table); return seen.count - 1 }(); for e in [NSRectEdge.minY, .maxY] { c.setWidth(max(3, c.width(for: .padding, edge: e)), type: .absoluteValueType, for: .padding, edge: e) }
                guard i < grids.count, grids[i].count == c.table.numberOfColumns, c.startingColumn + c.columnSpan <= grids[i].count else { continue }; let g = grids[i], all = g.reduce(0, +); if all > 0 { c.setContentWidth(g[c.startingColumn..<c.startingColumn + c.columnSpan].reduce(0, +) / all * 100, type: .percentageValueType) }
            }
        }
        let i = NSPrintInfo(); i.paperSize = NSSize(width: 595.3, height: 841.9); i.leftMargin = edge; i.rightMargin = edge; i.topMargin = edge; i.bottomMargin = edge; i.isHorizontallyCentered = false; i.isVerticallyCentered = false; i.horizontalPagination = .fit; i.jobDisposition = .save; i.dictionary()[NSPrintInfo.AttributeKey.jobSavingURL] = pdf
        let v = NSTextView(usingTextLayoutManager: false); v.frame = NSRect(x: 0, y: 0, width: i.paperSize.width - 2 * edge, height: 100); v.appearance = NSAppearance(named: .aqua); v.textContainerInset = .zero; v.textContainer?.lineFragmentPadding = 0; v.isVerticallyResizable = true; v.textStorage?.setAttributedString(s); v.sizeToFit()
        let o = NSPrintOperation(view: v, printInfo: i); o.showsPrintPanel = false; o.showsProgressPanel = false; o.canSpawnSeparateThread = false
        guard o.run(), let n = PDFDocument(url: pdf)?.pageCount, n > 0 else { throw Slides.Trouble(text: "the pages could not be laid out.") }; return n
    }

    // MARK: small changes in somebody's Word file
    private static func clear(_ s: String) -> String { s.replacingOccurrences(of: "&lt;", with: "<").replacingOccurrences(of: "&gt;", with: ">").replacingOccurrences(of: "&quot;", with: "\"").replacingOccurrences(of: "&apos;", with: "'").replacingOccurrences(of: "&amp;", with: "&") }
    /// Word writes curly quotes and hard spaces, people and models write straight ones. Every sign stays one sign.
    private static func even(_ s: String) -> [Character] { s.map { switch $0 { case "’", "‘": return "'"; case "“", "”": return "\""; case "–", "—", "−": return "-"; case "\u{A0}", "\u{202F}": return " "; default: return $0 } } }
    static func change(_ u: URL, _ l: [Args], to out: URL) async throws -> (Int, [String]) {
        let dir = out.deletingLastPathComponent().appending(path: "in"), m = FileManager.default; defer { try? m.removeItem(at: dir) }
        let z = await run("/usr/bin/ditto", ["-x", "-k", u.path, dir.path], timeout: 60, clean: true); guard z.code == 0, let all = try? m.contentsOfDirectory(at: dir.appending(path: "word"), includingPropertiesForKeys: nil) else { throw Slides.Trouble(text: "\(u.lastPathComponent) can't be opened. It may be damaged or have a password.") }
        let parts = all.filter { $0.lastPathComponent.groups("^(document|header\\d*|footer\\d*|footnotes)\\.xml$") != nil }.sorted { $0.lastPathComponent < $1.lastPathComponent }
        var texts = try parts.map { try String(contentsOf: $0, encoding: .utf8) }, count = 0, trouble: [String] = []
        for c in l {
            let old = c.body("old").trimmingCharacters(in: .newlines); guard !old.isEmpty else { trouble.append("One change has no old words."); continue }
            if old.contains("\n") { trouble.append("\"\(old.prefix(60))\" goes over more than one line: give one change for each line."); continue }
            var n = 0; for i in texts.indices { let r = swap(texts[i], old, c.body("new"), whole: c.yes("whole")); texts[i] = r.0; n += r.1 }
            if n == 0 { trouble.append("\"\(old.prefix(80))\" does not stand in it like that. Read the file and copy the words exactly.") }; count += n
        }
        guard trouble.isEmpty else { return (0, trouble) }; for (p, t) in zip(parts, texts) { try Data(t.utf8).write(to: p) }; try await fold(dir, to: out); return (count, [])
    }
    /// Replaces words in each paragraph, also when Word has cut them into several runs. The new words look like the place where the old ones began.
    static func swap(_ xml: String, _ old: String, _ new: String, whole: Bool) -> (String, Int) {
        let s = xml as NSString, want = even(old), paras = try! NSRegularExpression(pattern: "<w:p(?: [^>]*)?>(?:(?!<w:p[ >]).)*?</w:p>", options: .dotMatchesLineSeparators), bits = try! NSRegularExpression(pattern: "<w:t(?: [^>]*)?>([^<]*)</w:t>"); var out = xml, n = 0
        for p in paras.matches(in: xml, range: NSRange(location: 0, length: s.length)).reversed() {
            let body = s.substring(with: p.range), b = body as NSString, runs = bits.matches(in: body, range: NSRange(location: 0, length: b.length)); guard !runs.isEmpty else { continue }
            var texts = runs.map { Array(clear(b.substring(with: $0.range(at: 1)))) }; let line = even(String(texts.flatMap { $0 })); var spots: [Int] = [], i = 0
            while i + want.count <= line.count { if line[i] == want[0], Array(line[i..<i + want.count]) == want { spots.append(i); i += want.count } else { i += 1 } }
            if spots.isEmpty { continue }; n += whole ? 1 : spots.count; var r = p.range
            if whole {   // the row of a table goes as one, a line on its own too
                let up = NSRange(location: 0, length: r.location), a = ["<w:tr>", "<w:tr "].map { s.range(of: $0, options: .backwards, range: up) }.filter { $0.location != NSNotFound }.max { $0.location < $1.location } ?? NSRange(location: NSNotFound, length: 0), shut = s.range(of: "</w:tr>", options: .backwards, range: NSRange(location: 0, length: r.location)), end = s.range(of: "</w:tr>", range: NSRange(location: r.location, length: s.length - r.location))
                if a.location != NSNotFound, end.location != NSNotFound, shut.location == NSNotFound || shut.location < a.location { r = NSRange(location: a.location, length: end.location + end.length - a.location) }
                let o = out as NSString; if r.location + r.length <= o.length, o.substring(with: r) == s.substring(with: r) { out = o.replacingCharacters(in: r, with: "") }; continue
            }
            for at in spots.reversed() {
                var from = at, left = want.count, put = false, start = 0
                for k in texts.indices { let size = texts[k].count; defer { start += size }; guard left > 0, from < start + size else { continue }; let x = from - start, take = min(left, size - x); texts[k].replaceSubrange(x..<x + take, with: put ? [] : Array(new)); put = true; from += take; left -= take }
            }
            var x = body; for (k, m) in runs.enumerated().reversed() { x = (x as NSString).replacingCharacters(in: m.range, with: "<w:t xml:space=\"preserve\">\(safe(String(texts[k])))</w:t>") }
            out = (out as NSString).replacingCharacters(in: r, with: x)
        }
        return (out, n)
    }
}
