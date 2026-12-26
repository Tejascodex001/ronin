import AppKit

/// Makes whole presentations in one go, as a PowerPoint file that Keynote, PowerPoint and Google Slides open, or as a Keynote file.
/// The same boxes are written to the file and drawn for his eyes, and every text is measured, so nothing runs over an edge.
enum Slides {
    @MainActor static let tool = Tool("write_slides", """
        Make a presentation, .pptx or .key. Always use this for slides, not a program and not clicks in Keynote or PowerPoint. The whole deck goes in one call; to change something later, send the whole deck again with the change. First gather the facts, then write little per slide: a title that says the point, and at most five short lines. Each slide lays itself out by what you give it.
        The answer is read back from the finished file. If it says a text had to become small, shorten that text and send it again.
        """, [
        Tools.need("path", "Full path, ending in .pptx or .key"),
        .init(name: "slides", type: "array", about: "In their order. The first is the title slide: a title and a short line in text", items: [
            Tools.need("title", "The title"), Tools.need("text", "Its lines, one per line; they become points. Leave out where there are none", optional: true, blank: true),
            Tools.need("picture", "Full path of a picture, or in two to four words what it has to show, such as: Hogenakkal Falls. Then a free one comes from Wikimedia Commons, with its maker named on the slide", optional: true),
            Tools.need("number", "One big number to stand out, such as 805 km", optional: true), Tools.need("chart", "Bars, one per line: name: number", optional: true, blank: true), Tools.need("table", "Rows, one per line, cells separated by |, the first row is the head", optional: true, blank: true)]),
        Tools.need("look", "dark (the default) or light", optional: true), Tools.need("colour", "The accent colour, such as #4FB3BF", optional: true)]) { a, b in await write(a, b) }

    struct Pic { var data: Data, kind: String, size: CGSize, credit = "" }
    /// One thing on a slide. Sizes are in points on a slide of 960 x 540.
    struct Box { var at: CGRect, text: [String] = [], size = 0.0, bold = false, colour = "", points = false, fill = "", pic: Pic? = nil, cells: [[String]] = [], middle = false, role = "" }
    private static let wide = CGSize(width: 960, height: 540), face = "Helvetica Neue"
    private static let mark = "local.ronin.slides"

    @MainActor static func write(_ a: Args, _ b: Brain) async -> String {
        let u = Mac.path(a.text("path")), old = Tools.exists(u), kind = u.pathExtension.lowercased(); guard Mac.mayChange(u) else { return Tools.settings }
        guard ["pptx", "key"].contains(kind), !Mac.isFolder(u) || kind == "key" else { return "Nothing was done: the path has to end in .pptx or .key." }
        let l = a.list("slides"); guard !l.isEmpty, l.count <= 80 else { return "Nothing was done: give between 1 and 80 slides." }
        // Work somebody did in that file since is not written over.
        if old, let t = stamp(u), abs(t - changed(u)) > 2 { return "Nothing was done: \(u.lastPathComponent) was changed by somebody after I made it, and writing it again would lose that. Tell the user, and offer another name or to change it in the app." }
        guard await b.ronin.confirm(old ? "Replace \(u.lastPathComponent)?" : "Make \(u.lastPathComponent)?", "\(u.path)\n\n" + l.enumerated().map { "\($0 + 1). \($1.text("title"))" }.joined(separator: "\n"), serious: old && stamp(u) == nil) else { return Tools.no }
        b.ronin.step("Looking for pictures", quiet: true); var pics: [Int: Pic] = [:], notes: [String] = [], mine: [(Int, String)] = []
        for (i, s) in l.enumerated() where !s.text("picture").isEmpty {
            let p = s.text("picture"); if p.hasPrefix("/") || p.hasPrefix("~") { let f = Mac.path(p); if Files.open(f.path) != nil, let d = try? Data(contentsOf: f), let q = ready(d) { pics[i] = q } else { notes.append("Slide \(i + 1) has NO picture: \(f.path) can't be read as one.") } } else { mine.append((i, p)) }
        }
        let found = await withTaskGroup(of: (Int, Pic?).self) { g in for (i, p) in mine { g.addTask { (i, await search(p)) } }; var r: [Int: Pic] = [:]; for await (i, p) in g { r[i] = p }; return r }
        for (i, p) in mine { if let q = found[i] { pics[i] = q; notes.append("Slide \(i + 1): picture from Wikimedia Commons, \(q.credit).") } else { notes.append("Slide \(i + 1) has NO picture: nothing free was found for \"\(p)\". Try other words, or leave it.") } }
        if Task.isCancelled { return "Stopped by the user. Nothing was made." }
        b.ronin.step("Making \(u.lastPathComponent)"); let light = a.text("look").lowercased().hasPrefix("l"), hue = a.text("colour").groups("([0-9A-Fa-f]{6})")?[1].uppercased() ?? (light ? "2563EB" : "4FB3BF")
        let c = (back: light ? "FFFFFF" : "14171F", text: light ? "1B1F27" : "F2F3F5", dim: light ? "5B6472" : "A9B0BC", hue: hue); var small: [String] = []
        let deck = l.enumerated().map { i, s in lay(s, pics[i], i, l.count, c, &small) }
        do {
            let p = FileManager.default.temporaryDirectory.appending(path: "ronin-\(UUID().uuidString.prefix(8)).pptx"); defer { try? FileManager.default.removeItem(at: p) }
            try await pack(deck, l.map { $0.text("title") }, c, light, to: p); try FileManager.default.createDirectory(at: u.deletingLastPathComponent(), withIntermediateDirectories: true)
            if kind == "key" { if let wrong = await keynote(p, u) { return "Nothing was made: \(wrong)" } } else { if old { _ = try? Files.keep(u) }; try Files.put(Data(contentsOf: p), u) }
            seal(u); Files.kept.insert(u.path)
            // Read back what truly stands in the file.
            let now = await Sheet.slides(p) ?? "", n = now.components(separatedBy: "[Slide ").count - 1; guard n == l.count, Tools.exists(u) else { return "A file was written, but only \(n) of \(l.count) slides can be read back. It did NOT work." }
            var t = ["Saved \(u.path): \(n) slides, \(pics.count) with a picture. READ BACK from the file:", String(now.prefix(5000))]; t += notes; t += small
            if old { t.append("If it is open in an app, that still shows the old one: close it there without saving and open it again.") }
            if b.sees, let d = sheet(deck, c.back) { b.picture = d; t.append("The picture with this shows all slides.") }; return t.joined(separator: "\n")
        } catch { return "Nothing was made: \(error.localizedDescription)" }
    }

    // MARK: where things stand
    typealias Colours = (back: String, text: String, dim: String, hue: String)
    private static func height(_ t: [String], _ size: Double, _ w: Double, bold: Bool, points: Bool) -> Double {
        t.reduce(0) { $0 + Double((($1.isEmpty ? " " : $1) as NSString).boundingRect(with: CGSize(width: w - (points ? size * 1.1 : 0) - 2, height: 9999), options: [.usesLineFragmentOrigin, .usesFontLeading], attributes: [.font: font(size, bold)]).height) * 1.06 + (points ? size * 0.45 : 0) }
    }
    private static func font(_ s: Double, _ bold: Bool) -> NSFont { NSFont(name: bold ? "HelveticaNeue-Bold" : "HelveticaNeue", size: s) ?? .systemFont(ofSize: s, weight: bold ? .bold : .regular) }
    /// The biggest size at which it fits, also its longest word.
    private static func fit(_ t: [String], _ r: CGRect, from: Double, to: Double, bold: Bool = false, points: Bool = false) -> Double {
        var s = from; let long = t.flatMap { $0.split(separator: " ") }.map(String.init)
        while s > to, height(t, s, r.width, bold: bold, points: points) > r.height || long.contains(where: { ($0 as NSString).size(withAttributes: [.font: font(s, bold)]).width > r.width - (points ? s * 1.1 : 0) - 4 }) { s -= 1 }; return s
    }
    private static func lay(_ s: Args, _ pic: Pic?, _ i: Int, _ n: Int, _ c: Colours, _ small: inout [String]) -> [Box] {
        let title = s.text("title"), lines = s.body("text").components(separatedBy: "\n").map { $0.replacing(regex: "^\\s*(?:[-•*–]|\\d+[.)])\\s+", with: "").trimmed }.filter { !$0.isEmpty }
        let bars = s.body("chart").components(separatedBy: "\n").compactMap { x -> (String, Double, String)? in guard let g = x.groups("^\\s*[-•]?\\s*(.+?)\\s*[:|=]\\s*([^:|=]*?(-?[\\d][\\d,. ]*)[^:|=]*)$"), let v = Double(g[3].replacingOccurrences(of: ",", with: "").replacingOccurrences(of: " ", with: "")) else { return nil }; return (g[1], v, g[2].trimmed) }
        let rows = s.body("table").components(separatedBy: "\n").map { $0.split(separator: "|", omittingEmptySubsequences: false).map { String($0).trimmed } }.filter { $0.contains { !$0.isEmpty } }, big = s.text("number"); var out: [Box] = []
        func note(_ size: Double, _ least: Double, _ what: String, _ r: CGRect, _ t: [String], points: Bool) { if size <= least, height(t, size, r.width, bold: false, points: points) > r.height { small.append("Slide \(i + 1): TOO MUCH TEXT, \(what) doesn't fit even in small letters. Shorten it.") } else if size < 17 { small.append("Slide \(i + 1): \(what) had to become small (\(Int(size)) points). Shorten it or split the slide.") } }
        // The first slide, and every one that has only a title and a line.
        if i == 0 || lines.count <= 1 && pic == nil && bars.isEmpty && rows.isEmpty && big.isEmpty {
            let w = pic == nil ? 820.0 : 470.0; if let pic { out.append(Box(at: CGRect(x: 560, y: 0, width: 400, height: 540), pic: pic)) }
            let r = CGRect(x: 64, y: 130, width: w, height: 170), z = fit([title], r, from: 60, to: 26, bold: true), h = height([title], z, w, bold: true, points: false)
            out.append(Box(at: CGRect(x: 64, y: 300 - h - 22, width: 64, height: 5), fill: c.hue)); out.append(Box(at: CGRect(x: 64, y: 300 - h, width: w, height: h + 4), text: [title], size: z, bold: true, colour: c.text, role: "ctrTitle"))
            if !lines.isEmpty { let q = CGRect(x: 64, y: 318, width: w, height: 140), z = fit(lines, q, from: 24, to: 13); note(z, 13, "the text", q, lines, points: false); out.append(Box(at: q, text: lines, size: z, colour: c.dim, role: "subTitle")) }
            if let pic, !pic.credit.isEmpty { out.append(Box(at: CGRect(x: 64, y: 508, width: w, height: 16), text: ["Picture: " + pic.credit], size: 9, colour: c.dim)) }; return out
        }
        let alone = pic != nil && lines.isEmpty && bars.isEmpty && rows.isEmpty && big.isEmpty, side = pic != nil && !alone, w = side ? 470.0 : 848.0
        if let pic, alone {   // the picture is the slide
            out.append(Box(at: CGRect(origin: .zero, size: wide), pic: pic)); out.append(Box(at: CGRect(x: 0, y: 440, width: 960, height: 100), fill: "101216")); let r = CGRect(x: 56, y: 454, width: 848, height: 50)
            out.append(Box(at: r, text: [title], size: fit([title], r, from: 32, to: 18, bold: true), bold: true, colour: "FFFFFF", role: "title")); if !pic.credit.isEmpty { out.append(Box(at: CGRect(x: 56, y: 512, width: 848, height: 16), text: ["Picture: " + pic.credit], size: 9, colour: "B9BEC8")) }; return out
        }
        if side, let pic { out.append(Box(at: CGRect(x: 576, y: 0, width: 384, height: 540), pic: pic)) }
        let tr = CGRect(x: 56, y: 40, width: w, height: 84), tz = fit([title], tr, from: 36, to: 20, bold: true), th = height([title], tz, w, bold: true, points: false)
        out.append(Box(at: CGRect(x: 56, y: 40, width: w, height: th + 4), text: [title], size: tz, bold: true, colour: c.text, role: "title")); out.append(Box(at: CGRect(x: 56, y: 40 + th + 10, width: 48, height: 4), fill: c.hue))
        var y = 40 + th + 34, room = CGRect(x: 56, y: y, width: w, height: 540 - y - 52)
        if !big.isEmpty { let r = CGRect(x: 56, y: y, width: w, height: 120), z = fit([big], r, from: 96, to: 30, bold: true), h = height([big], z, w, bold: true, points: false); out.append(Box(at: CGRect(x: 56, y: y, width: w, height: h + 4), text: [big], size: z, bold: true, colour: c.hue)); y += h + 18; room = CGRect(x: 56, y: y, width: w, height: 540 - y - 52) }
        let more = !bars.isEmpty || !rows.isEmpty; if !lines.isEmpty {
            let r = more ? CGRect(x: 56, y: room.minY, width: side ? w : 300, height: side ? room.height * 0.4 : room.height) : room, z = fit(lines, r, from: more ? 20 : 26, to: 12, points: true); note(z, 12, "the text", r, lines, points: true)
            out.append(Box(at: r, text: lines, size: z, colour: c.text, points: true, role: "body")); if more { room = side ? CGRect(x: 56, y: r.maxY + 10, width: w, height: room.maxY - r.maxY - 10) : CGRect(x: 384, y: room.minY, width: 520, height: room.height) }
        }
        if !rows.isEmpty { let k = rows.map(\.count).max()!; let full = rows.map { $0 + Array(repeating: "", count: k - $0.count) }; let one = room.width / Double(k), h = min(44, room.height / Double(rows.count)); var z = 18.0
            while z > 9, full.contains(where: { $0.contains { height([$0], z, one - 16, bold: true, points: false) > h - 6 } }) { z -= 1 }; if z < 12 { small.append("Slide \(i + 1): the table is too big, its letters are only \(Int(z)) points. Fewer rows or columns.") }
            out.append(Box(at: CGRect(x: room.minX, y: room.minY, width: room.width, height: h * Double(rows.count)), size: z, colour: c.text, cells: full))
        } else if !bars.isEmpty { let top = max(bars.map(\.1).max()!, 1e-9), one = room.width / Double(bars.count), h = room.height - 56, z = bars.map { fit([$0.0], CGRect(x: 0, y: 0, width: one - 8, height: 36), from: 15, to: 8) }.min()!
            for (j, x) in bars.enumerated() { let bh = max(2, h * max(0, x.1) / top), bx = room.minX + one * (Double(j) + 0.18), left = room.minX + one * Double(j) + 2
                out.append(Box(at: CGRect(x: bx, y: room.minY + 22 + h - bh, width: one * 0.64, height: bh), fill: c.hue)); out.append(Box(at: CGRect(x: left, y: room.minY + h - bh, width: one - 4, height: 20), text: [x.2], size: min(15, max(9, one / 5.5)), bold: true, colour: c.text, middle: true)); out.append(Box(at: CGRect(x: left, y: room.minY + h + 26, width: one - 4, height: 32), text: [x.0], size: z, colour: c.dim, middle: true)) }
        }
        if let pic, !pic.credit.isEmpty { out.append(Box(at: CGRect(x: 56, y: 508, width: w - 50, height: 16), text: ["Picture: " + pic.credit], size: 9, colour: c.dim)) }
        out.append(Box(at: CGRect(x: side ? 496 : 874, y: 508, width: 30, height: 16), text: ["\(i + 1)"], size: 10, colour: c.dim)); return out
    }

    // MARK: pictures
    private static func ready(_ d: Data, _ credit: String = "") -> Pic? {
        guard let s = CGImageSourceCreateWithData(d as CFData, nil), let i = CGImageSourceCreateThumbnailAtIndex(s, 0, [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true, kCGImageSourceThumbnailMaxPixelSize: 2000] as CFDictionary) else { return nil }
        let clear = ![.none, .noneSkipLast, .noneSkipFirst].contains(i.alphaInfo); guard let o = NSBitmapImageRep(cgImage: i).representation(using: clear ? .png : .jpeg, properties: [.compressionFactor: 0.85]) else { return nil }
        return Pic(data: o, kind: clear ? "png" : "jpeg", size: CGSize(width: i.width, height: i.height), credit: credit)
    }
    /// A free picture from Wikimedia Commons. Only the search words leave the Mac.
    static func search(_ q: String) async -> Pic? {
        var c = URLComponents(string: "https://commons.wikimedia.org/w/api.php")!; c.queryItems = ["action": "query", "format": "json", "generator": "search", "gsrnamespace": "6", "gsrlimit": "8", "gsrsearch": q + " filetype:bitmap", "prop": "imageinfo", "iiprop": "url|size|mime|extmetadata", "iiurlwidth": "1600", "iiextmetadatafilter": "Artist|LicenseShortName"].map { URLQueryItem(name: $0, value: $1) }
        guard let u = c.url, let d = try? await Web.data(u, limit: 2_000_000, seconds: 12), let j = try? JSONSerialization.jsonObject(with: d.bytes) as? [String: Any], let pages = (j["query"] as? [String: Any])?["pages"] as? [String: [String: Any]] else { return nil }
        let l = pages.values.sorted { ($0["index"] as? Int ?? 99) < ($1["index"] as? Int ?? 99) }.compactMap { p -> (URL, String)? in
            guard let i = (p["imageinfo"] as? [[String: Any]])?.first, let w = i["width"] as? Int, let h = i["height"] as? Int, w >= 900, h >= 600, Double(w) / Double(h) < 2.4, let m = i["mime"] as? String, m == "image/jpeg" || m == "image/png", let t = i["thumburl"] as? String, let u = URL(string: t) else { return nil }
            let x = i["extmetadata"] as? [String: [String: Any]] ?? [:]; func plain(_ k: String) -> String { ((x[k]?["value"] as? String) ?? "").replacing(regex: "<[^>]+>", with: "").replacingOccurrences(of: "&amp;", with: "&").replacing(regex: "\\s+", with: " ").trimmed }
            let by = plain("Artist"); return (u, [by.isEmpty ? "Wikimedia Commons" : String(by.prefix(60)), plain("LicenseShortName")].filter { !$0.isEmpty }.joined(separator: ", "))
        }
        for (u, by) in l.prefix(3) { if let d = try? await Web.data(u, limit: 12_000_000, seconds: 15), d.whole, let p = ready(d.bytes, by) { return p } }; return nil
    }

    // MARK: the file
    private static func safe(_ s: String) -> String { String(s.unicodeScalars.filter { $0.value >= 32 }).replacingOccurrences(of: "&", with: "&amp;").replacingOccurrences(of: "<", with: "&lt;").replacingOccurrences(of: ">", with: "&gt;").replacingOccurrences(of: "\"", with: "&quot;") }
    private static let names = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"", first = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n", rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/", none = "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>"
    private static func ink(_ c: String) -> String { "<a:solidFill><a:srgbClr val=\"\(c)\"/></a:solidFill>" }
    private static func typed(_ t: String, _ z: Double, _ bold: Bool, _ c: String) -> String { "<a:r><a:rPr lang=\"en-US\" sz=\"\(Int(z * 100))\" b=\"\(bold ? 1 : 0)\" dirty=\"0\">\(ink(c))<a:latin typeface=\"\(face)\"/></a:rPr><a:t>\(safe(t))</a:t></a:r>" }
    private static func place(_ r: CGRect, _ n: String = "a") -> String { func e(_ x: Double) -> Int { Int((x * 12700).rounded()) }; return "<\(n):xfrm><a:off x=\"\(e(r.minX))\" y=\"\(e(r.minY))\"/><a:ext cx=\"\(e(r.width))\" cy=\"\(e(r.height))\"/></\(n):xfrm>" }
    private static func draw(_ b: Box, _ id: Int, _ pic: String, _ c: Colours) -> String {
        if let p = b.pic { let k = max(b.at.width / p.size.width, b.at.height / p.size.height), x = Int((1 - b.at.width / (p.size.width * k)) / 2 * 100_000), y = Int((1 - b.at.height / (p.size.height * k)) / 2 * 100_000)
            return "<p:pic><p:nvPicPr><p:cNvPr id=\"\(id)\" name=\"Picture \(id)\"/><p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"\(pic)\"/><a:srcRect l=\"\(x)\" t=\"\(y)\" r=\"\(x)\" b=\"\(y)\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>\(place(b.at))<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>" }
        if !b.cells.isEmpty { let n = b.cells[0].count, w = Int(b.at.width / Double(n) * 12700), h = Int(b.at.height / Double(b.cells.count) * 12700); func edge(_ s: String) -> String { ["L", "R", "T"].map { "<a:ln\($0) w=\"0\"><a:noFill/></a:ln\($0)>" }.joined() + "<a:lnB w=\"\(s == "" ? 0 : 9525)\">\(ink(s == "" ? c.back : s))</a:lnB>" }
            return "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"\(id)\" name=\"Table \(id)\"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp=\"1\"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr>\(place(b.at, "p"))<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/table\"><a:tbl><a:tblPr firstRow=\"1\"/><a:tblGrid>" + String(repeating: "<a:gridCol w=\"\(w)\"/>", count: n) + "</a:tblGrid>" + b.cells.enumerated().map { i, r in "<a:tr h=\"\(h)\">" + r.map { "<a:tc><a:txBody><a:bodyPr/><a:lstStyle/><a:p>\(typed($0, b.size, i == 0, i == 0 ? c.hue : b.colour))</a:p></a:txBody><a:tcPr marL=\"101600\" marR=\"101600\" marT=\"38100\" marB=\"38100\" anchor=\"ctr\">\(edge(i == 0 ? c.hue : "7F8794"))<a:noFill/></a:tcPr></a:tc>" }.joined() + "</a:tr>" }.joined() + "</a:tbl></a:graphicData></a:graphic></p:graphicFrame>" }
        let ph = b.role.isEmpty ? "" : "<p:ph type=\"\(b.role)\"\(b.role == "body" || b.role == "subTitle" ? " idx=\"1\"" : "")/>", dot = b.points ? " marL=\"\(Int(b.size * 1.1 * 12700))\" indent=\"-\(Int(b.size * 1.1 * 12700))\"" : " marL=\"0\" indent=\"0\"", gap = b.points ? "<a:spcAft><a:spcPts val=\"\(Int(b.size * 45))\"/></a:spcAft><a:buClr><a:srgbClr val=\"\(c.hue)\"/></a:buClr><a:buFont typeface=\"Arial\"/><a:buChar char=\"•\"/>" : "<a:buNone/>"
        let words = b.text.isEmpty ? "<a:p><a:endParaRPr lang=\"en-US\"/></a:p>" : b.text.map { "<a:p><a:pPr\(dot) algn=\"\(b.middle ? "ctr" : "l")\"><a:lnSpc><a:spcPct val=\"100000\"/></a:lnSpc><a:spcBef><a:spcPts val=\"0\"/></a:spcBef>\(gap)</a:pPr>\(typed($0, b.size, b.bold, b.colour))</a:p>" }.joined()
        return "<p:sp><p:nvSpPr><p:cNvPr id=\"\(id)\" name=\"\(b.role.isEmpty ? b.text.isEmpty ? "Shape" : "Text" : b.role.hasSuffix("itle") ? "Title" : "Text") \(id)\"/><p:cNvSpPr/><p:nvPr>\(ph)</p:nvPr></p:nvSpPr><p:spPr>\(place(b.at))<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\(b.fill.isEmpty ? "<a:noFill/>" : ink(b.fill))<a:ln><a:noFill/></a:ln></p:spPr><p:txBody><a:bodyPr wrap=\"square\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\" anchor=\"t\"><a:noAutofit/></a:bodyPr><a:lstStyle/>\(words)</p:txBody></p:sp>"
    }
    private static func pack(_ deck: [[Box]], _ titles: [String], _ c: Colours, _ light: Bool, to out: URL) async throws {
        let m = FileManager.default, dir = m.temporaryDirectory.appending(path: "ronin-deck-\(UUID().uuidString.prefix(8))"); defer { try? m.removeItem(at: dir) }
        func put(_ n: String, _ d: Data) throws { let f = dir.appending(path: n); try m.createDirectory(at: f.deletingLastPathComponent(), withIntermediateDirectories: true); try d.write(to: f) }
        func put(_ n: String, _ s: String) throws { try put(n, Data((first + s).utf8)) }
        func links(_ l: [(String, String, String)]) -> String { "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">" + l.map { "<Relationship Id=\"\($0.0)\" Type=\"\($0.1.hasPrefix("http") ? $0.1 : rel + $0.1)\" Target=\"\($0.2)\"/>" }.joined() + "</Relationships>" }
        let n = deck.count, type = "application/vnd.openxmlformats-officedocument.presentationml."
        try put("[Content_Types].xml", "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Override PartName=\"/ppt/presentation.xml\" ContentType=\"\(type)presentation.main+xml\"/><Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"\(type)slideMaster+xml\"/><Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"\(type)slideLayout+xml\"/><Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>" + (1...n).map { "<Override PartName=\"/ppt/slides/slide\($0).xml\" ContentType=\"\(type)slide+xml\"/>" }.joined() + "</Types>")
        try put("_rels/.rels", links([("rId1", "officeDocument", "ppt/presentation.xml"), ("rId2", "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties", "docProps/core.xml")]))
        try put("docProps/core.xml", "<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>\(safe(titles.first ?? ""))</dc:title></cp:coreProperties>")
        try put("ppt/presentation.xml", "<p:presentation \(names)><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:sldIdLst>" + (1...n).map { "<p:sldId id=\"\(255 + $0)\" r:id=\"rId\($0 + 1)\"/>" }.joined() + "</p:sldIdLst><p:sldSz cx=\"12192000\" cy=\"6858000\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>")
        try put("ppt/_rels/presentation.xml.rels", links([("rId1", "slideMaster", "slideMasters/slideMaster1.xml")] + (1...n).map { ("rId\($0 + 1)", "slide", "slides/slide\($0).xml") } + [("rId\(n + 2)", "theme", "theme/theme1.xml")]))
        let ground = "<p:bg><p:bgPr>\(ink(c.back))<a:effectLst/></p:bgPr></p:bg>", holders = draw(Box(at: CGRect(x: 56, y: 40, width: 848, height: 60), text: ["Title"], size: 36, bold: true, colour: c.text, role: "title"), 2, "", c) + draw(Box(at: CGRect(x: 56, y: 130, width: 848, height: 350), text: ["Text"], size: 24, colour: c.text, points: true, role: "body"), 3, "", c)
        func level(_ z: Int, _ b: Int) -> String { "<a:lvl1pPr><a:buNone/><a:defRPr sz=\"\(z)\" b=\"\(b)\">\(ink(c.text))<a:latin typeface=\"\(face)\"/></a:defRPr></a:lvl1pPr>" }
        try put("ppt/slideMasters/slideMaster1.xml", "<p:sldMaster \(names)><p:cSld>\(ground)<p:spTree>\(none)\(holders)</p:spTree></p:cSld><p:clrMap bg1=\"\(light ? "lt1" : "dk1")\" tx1=\"\(light ? "dk1" : "lt1")\" bg2=\"\(light ? "lt2" : "dk2")\" tx2=\"\(light ? "dk2" : "lt2")\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle>\(level(3600, 1))</p:titleStyle><p:bodyStyle>\(level(2400, 0))</p:bodyStyle><p:otherStyle/></p:txStyles></p:sldMaster>")
        try put("ppt/slideMasters/_rels/slideMaster1.xml.rels", links([("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"), ("rId2", "theme", "../theme/theme1.xml")]))
        try put("ppt/slideLayouts/slideLayout1.xml", "<p:sldLayout \(names) type=\"obj\"><p:cSld name=\"Title and text\"><p:spTree>\(none)\(holders)</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"); try put("ppt/slideLayouts/_rels/slideLayout1.xml.rels", links([("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")]))
        let dark = light ? c.text : c.back, pale = light ? c.back : c.text, look = String(repeating: "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>", count: 3), line = String(repeating: "<a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln>", count: 3), plain = String(repeating: "<a:effectStyle><a:effectLst/></a:effectStyle>", count: 3), letters = "<a:latin typeface=\"\(face)\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/>"
        try put("ppt/theme/theme1.xml", "<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"Ronin\"><a:themeElements><a:clrScheme name=\"Ronin\">" + [("dk1", dark), ("lt1", pale), ("dk2", "2A303C"), ("lt2", "E7EAEF"), ("accent1", c.hue), ("accent2", "E2A33B"), ("accent3", "D9655B"), ("accent4", "6FAE6A"), ("accent5", "8A78D6"), ("accent6", "7F8794"), ("hlink", c.hue), ("folHlink", c.dim)].map { "<a:\($0.0)><a:srgbClr val=\"\($0.1)\"/></a:\($0.0)>" }.joined() + "</a:clrScheme><a:fontScheme name=\"Ronin\"><a:majorFont>\(letters)</a:majorFont><a:minorFont>\(letters)</a:minorFont></a:fontScheme><a:fmtScheme name=\"Ronin\"><a:fillStyleLst>\(look)</a:fillStyleLst><a:lnStyleLst>\(line)</a:lnStyleLst><a:effectStyleLst>\(plain)</a:effectStyleLst><a:bgFillStyleLst>\(look)</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>")
        for (i, s) in deck.enumerated() {
            var l = [("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml")], x = ""
            for (j, b) in s.enumerated() { let id = "rId\(j + 2)"; if let p = b.pic { let f = "image\(i + 1)-\(j + 1).\(p.kind)"; try put("ppt/media/" + f, p.data); l.append((id, "image", "../media/" + f)) }; x += draw(b, j + 2, id, c) }
            try put("ppt/slides/slide\(i + 1).xml", "<p:sld \(names)><p:cSld>\(ground)<p:spTree>\(none)\(x)</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"); try put("ppt/slides/_rels/slide\(i + 1).xml.rels", links(l))
        }
        let z = await run("/bin/sh", ["-c", "cd \"$1\" && exec /usr/bin/zip -q -X -r \"$2\" '[Content_Types].xml' _rels docProps ppt", "sh", dir.path, out.path], timeout: 120, clean: true); guard z.code == 0 else { throw Trouble(text: "the file could not be packed: \(z.out.prefix(200))") }
    }
    struct Trouble: LocalizedError { var text: String; var errorDescription: String? { text } }

    // MARK: Keynote
    @MainActor private static var app: URL? { ["com.apple.Keynote", "com.apple.iWork.Keynote"].compactMap { NSWorkspace.shared.urlForApplication(withBundleIdentifier: $0) }.first }
    private static func q(_ s: String) -> String { s.replacingOccurrences(of: "\\", with: "\\\\").replacingOccurrences(of: "\"", with: "\\\"") }
    /// The text of a Keynote file. Keynote writes a copy as .pptx, and that is read. What the user has open stays open.
    @MainActor static func read(_ u: URL) async -> Result<String, Trouble> {
        guard let app else { return .failure(Trouble(text: "Only Keynote can read this file, and it isn't on this Mac.")) }
        let was = NSWorkspace.shared.runningApplications.contains { $0.bundleURL == app }, p = FileManager.default.temporaryDirectory.appending(path: "ronin-\(UUID().uuidString.prefix(8)).pptx"); defer { try? FileManager.default.removeItem(at: p) }
        let s = "tell application \"\(q(app.path))\"\nset mine to true\nset d to missing value\nrepeat with x in (get documents)\ntry\nif POSIX path of (file of x as alias) is \"\(q(u.path))\" then\nset d to contents of x\nset mine to false\nend if\nend try\nend repeat\nif mine then set d to open POSIX file \"\(q(u.path))\"\nexport d to POSIX file \"\(q(p.path))\" as Microsoft PowerPoint\nif mine then close d saving no\nend tell"
        let r = await run("/usr/bin/osascript", ["-e", s], timeout: 90); if !was, let k = NSWorkspace.shared.runningApplications.first(where: { $0.bundleURL == app }) { k.terminate() }
        if let t = await Sheet.slides(p) { return .success(t) }; return .failure(Trouble(text: "Keynote couldn't read it: \((r.err + r.out).prefix(200))"))
    }
    /// Keynote itself turns it into its own file. A copy of the same deck that is open and unchanged is closed first.
    @MainActor private static func keynote(_ p: URL, _ u: URL) async -> String? {
        guard let app else { return "Keynote isn't on this Mac. Make a .pptx instead." }
        let was = NSWorkspace.shared.runningApplications.contains { $0.bundleURL == app }
        let s = "tell application \"\(q(app.path))\"\nset shown to false\nrepeat with d in (get documents)\ntry\nif POSIX path of (file of d as alias) is \"\(q(u.path))\" then\nif modified of d then return \"changed\"\nset shown to true\nclose d saving no\nend if\nend try\nend repeat\nset d to open POSIX file \"\(q(p.path))\"\nset n to count slides of d\nsave d in POSIX file \"\(q(u.path))\"\nclose d saving no\nif shown then open POSIX file \"\(q(u.path))\"\nreturn n as text\nend tell"
        let r = await run("/usr/bin/osascript", ["-e", s], timeout: 90); if !was, let k = NSWorkspace.shared.runningApplications.first(where: { $0.bundleURL == app }) { k.terminate() }
        if r.out.trimmed == "changed" { return "it is open in Keynote with changes that aren't saved. Tell the user to save or close it first." }; return r.code == 0 && Int(r.out.trimmed) != nil ? nil : "Keynote didn't make the file: \((r.err + r.out).prefix(200))"
    }
    static func changed(_ u: URL) -> Double { ((try? FileManager.default.attributesOfItem(atPath: u.path))?[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0 }
    static func stamp(_ u: URL) -> Double? { let n = getxattr(u.path, mark, nil, 0, 0, 0); guard n > 0, n < 64 else { return nil }; var d = Data(count: n); _ = d.withUnsafeMutableBytes { getxattr(u.path, mark, $0.baseAddress, n, 0, 0) }; return Double(String(decoding: d, as: UTF8.self)) }
    static func seal(_ u: URL) { let d = Data(String(changed(u)).utf8); _ = d.withUnsafeBytes { setxattr(u.path, mark, $0.baseAddress, d.count, 0, 0) } }

    // MARK: for his eyes
    private static func hue(_ s: String) -> NSColor { let v = Int(s, radix: 16) ?? 0; return NSColor(srgbRed: Double(v >> 16 & 255) / 255, green: Double(v >> 8 & 255) / 255, blue: Double(v & 255) / 255, alpha: 1) }
    private static func sheet(_ deck: [[Box]], _ back: String) -> Data? {
        let l = deck.prefix(12), cols = l.count < 3 ? l.count : 3, k = 0.42, w = 960 * k + 10, h = 540 * k + 10, rows = (l.count + cols - 1) / cols
        guard let r = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(w * Double(cols)), pixelsHigh: Int(h * Double(rows)), bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0), let g = NSGraphicsContext(bitmapImageRep: r) else { return nil }
        NSGraphicsContext.saveGraphicsState(); defer { NSGraphicsContext.restoreGraphicsState() }; let c = g.cgContext; c.translateBy(x: 0, y: h * Double(rows)); c.scaleBy(x: 1, y: -1); NSGraphicsContext.current = NSGraphicsContext(cgContext: c, flipped: true); NSColor.gray.setFill(); CGRect(x: 0, y: 0, width: 9999, height: 9999).fill()
        for (i, s) in l.enumerated() {
            c.saveGState(); c.translateBy(x: Double(i % cols) * w + 5, y: Double(i / cols) * h + 5); c.scaleBy(x: k, y: k); c.clip(to: CGRect(origin: .zero, size: wide)); hue(back).setFill(); CGRect(origin: .zero, size: wide).fill()
            for b in s {
                if let p = b.pic, let i = NSImage(data: p.data) { let q = max(b.at.width / p.size.width, b.at.height / p.size.height), z = CGSize(width: p.size.width * q, height: p.size.height * q); c.saveGState(); c.clip(to: b.at); i.draw(in: CGRect(x: b.at.midX - z.width / 2, y: b.at.midY - z.height / 2, width: z.width, height: z.height), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil); c.restoreGState(); continue }
                if !b.fill.isEmpty { hue(b.fill).setFill(); b.at.fill() }
                for (y, row) in b.cells.enumerated() { let cw = b.at.width / Double(row.count), ch = b.at.height / Double(b.cells.count); for (x, t) in row.enumerated() { (t as NSString).draw(in: CGRect(x: b.at.minX + cw * Double(x) + 8, y: b.at.minY + ch * Double(y) + 6, width: cw - 16, height: ch), withAttributes: [.font: font(b.size, y == 0), .foregroundColor: hue(b.colour)]) } }
                var y = b.at.minY; let para = NSMutableParagraphStyle(); para.alignment = b.middle ? .center : .left
                for t in b.text { let ind = b.points ? b.size * 1.1 : 0, h = height([t], b.size, b.at.width, bold: b.bold, points: b.points); if b.points { ("•" as NSString).draw(at: CGPoint(x: b.at.minX, y: y), withAttributes: [.font: font(b.size, false), .foregroundColor: hue(b.colour)]) }; (t as NSString).draw(with: CGRect(x: b.at.minX + ind, y: y, width: b.at.width - ind, height: 9999), options: [.usesLineFragmentOrigin, .usesFontLeading], attributes: [.font: font(b.size, b.bold), .foregroundColor: hue(b.colour), .paragraphStyle: para]); y += h }
            }
            c.restoreGState()
        }
        return r.representation(using: .jpeg, properties: [.compressionFactor: 0.8])
    }
}
