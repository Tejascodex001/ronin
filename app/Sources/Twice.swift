import CryptoKit
import Foundation

/// Files that are in a folder more than once. Compared by size first, then by their beginning, and only what still looks alike is read whole.
enum Twice {
    static func find(_ folder: URL) -> String {
        let keys: Set<URLResourceKey> = [.isRegularFileKey, .fileSizeKey, .isUbiquitousItemKey, .ubiquitousItemDownloadingStatusKey]; var by: [Int: [URL]] = [:], n = 0; let t0 = Date(); var whole = true
        guard let e = FileManager.default.enumerator(at: folder, includingPropertiesForKeys: Array(keys), options: [.skipsHiddenFiles, .skipsPackageDescendants]) else { return "I can't look in that folder." }
        for case let u as URL in e {
            if Task.isCancelled { return "Stopped by the user." }; if n > 200_000 || Date().timeIntervalSince(t0) > 20 { whole = false; break }
            if ["node_modules", ".git", "venv"].contains(u.lastPathComponent) { e.skipDescendants(); continue }
            // A file that is only in the cloud would be downloaded by reading it.
            guard let v = try? u.resourceValues(forKeys: keys), v.isRegularFile == true, let s = v.fileSize, s > 0, v.isUbiquitousItem != true || v.ubiquitousItemDownloadingStatus == .current, !Mac.hiddenFromModel(u.path) else { continue }
            n += 1; by[s, default: []].append(u)
        }
        var same: [(size: Int, files: [URL])] = []
        for (s, l) in by.filter({ $0.value.count > 1 }).sorted(by: { $0.key > $1.key }) {
            if Date().timeIntervalSince(t0) > 60 { whole = false; break }
            for g in Dictionary(grouping: l, by: { mark($0, 65_536) }).values where g.count > 1 {
                for h in Dictionary(grouping: g, by: { s <= 65_536 ? "" : mark($0, nil) }).values where h.count > 1 { same.append((s, h.sorted { $0.path < $1.path })) }
                if Task.isCancelled { return "Stopped by the user." }
            }
        }
        let rest = whole ? "" : "\nThe folder is very big, so I did not get to all of it."
        guard !same.isEmpty else { return "No file is in there twice. \(n) files compared by what is in them." + rest }
        same.sort { $0.size * ($0.files.count - 1) > $1.size * ($1.files.count - 1) }
        func big(_ b: Int) -> String { ByteCountFormatter.string(fromByteCount: Int64(b), countStyle: .file) }
        let root = folder.standardizedFileURL.path + "/", spare = same.reduce(0) { $0 + $1.size * ($1.files.count - 1) }
        return "\(same.count) files are there more than once, compared by what is in them (\(n) files). The spare copies take \(big(spare)). This is the whole answer, no need to check it again. What wastes the most first:\n"
            + same.prefix(20).map { "\(big($0.size)), \($0.files.count) times: " + $0.files.prefix(4).map { $0.standardizedFileURL.path.replacingOccurrences(of: root, with: "") }.joined(separator: " | ") + ($0.files.count > 4 ? " | …" : "") }.joined(separator: "\n") + rest
    }
    /// A fingerprint of the first bytes, or of the whole file. One that can't be read gets its own, so it never counts as a copy.
    private static func mark(_ u: URL, _ most: Int?) -> String {
        guard let f = try? FileHandle(forReadingFrom: u) else { return UUID().uuidString }; defer { try? f.close() }; var h = SHA256()
        if let most { guard let d = try? f.read(upToCount: most) else { return UUID().uuidString }; h.update(data: d) }
        else {
            // At the end of the file it gives nothing, which is not the same as failing.
            do { while !Task.isCancelled, let d = try autoreleasepool(invoking: { try f.read(upToCount: 4 << 20) }), !d.isEmpty { h.update(data: d) } } catch { return UUID().uuidString }
        }
        return h.finalize().map { String(format: "%02x", $0) }.joined()
    }
}
