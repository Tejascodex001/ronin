import Foundation

/// One Yes for the Docker work of a project, instead of one for every command. It holds until the talk ends, and only for everyday `docker compose` commands
/// whose files keep to the project's own folder. Everything else with Docker asks each time: Docker works outside the wall that holds other commands.
@MainActor enum Compose {
    private static var agreed: Set<String> = []
    static func forget() { agreed = [] }
    static func covered(_ p: URL?) -> Bool { p.map { agreed.contains($0.path) } ?? false }
    static func agree(_ p: URL?) { if let p { agreed.insert(p.path) } }
    static let note = "Yes also covers the other everyday Docker commands of this project, until this talk ends. I ask again before anything that deletes its data or reaches outside its folder."

    /// The project a command belongs to, or nil when it does anything beyond everyday work in there.
    static func project(_ c: String, _ folder: URL) -> URL? {
        var c = c.replacingOccurrences(of: "\\\n", with: " ").trimmed, dir = folder.standardizedFileURL.resolvingSymlinksInPath()
        if let g = c.groups("^cd\\s+(?:\"([^\"$`\\\\]+)\"|'([^']+)'|([^\\s;&|\"'$`\\\\<>()*?]+))\\s*(?:&&|;|\\n)\\s*") {
            let p = [g[1], g[2], g[3]].first { !$0.isEmpty } ?? ""; dir = (p.hasPrefix("/") || p.hasPrefix("~") ? Mac.path(p) : dir.appending(path: p)).standardizedFileURL.resolvingSymlinksInPath(); c = String(c.dropFirst(g[0].count))
        }
        // Quoted text becomes one sign, another one when it could be a path or a flag. What the shell would still change is not everyday.
        var t = "", l = Array(c), i = 0; l.append(" ")
        while i < l.count {
            let ch = l[i]; guard ch == "'" || ch == "\"" else { t.append(ch); i += 1; continue }
            guard let e = l[(i + 1)...].firstIndex(of: ch) else { return nil }; let s = String(l[(i + 1)..<e]); if ch == "\"", s.contains(where: { "$`\\!".contains($0) }) { return nil }
            t += s.contains("/") || s.contains("~") || s.hasPrefix("-") ? "\u{3}" : "\u{2}"; i = e + 1
        }
        t = t.replacing(regex: "\\s*(?:2>&1|[12&]?>\\s*/dev/null)", with: " ").replacingOccurrences(of: "\n", with: ";")
        if t.contains(where: { "$`\\<>(){}*?[]!#~".contains($0) }) { return nil }
        let bare = t.replacing(regex: "&&|\\|\\||[;|]", with: "\u{1}"); if bare.contains("&") { return nil }
        let word = "(?: [\\w./:=,@%+-]+)", name = " \\w[\\w-]*", compose = "docker(?:-| )compose((?: (?:-f|--file) [\\w][\\w./-]*| --progress \\w+| --profile \\w+)*)"
        let fine = [
            compose + "(?: (?:up|build|create|start|stop|restart|logs|ps|config|pull|images|top|port|wait|version|ls)(?!.* (?:-o|--output)\\b)\(word)*)?",
            compose + " down(?: --remove-orphans| (?:-t|--timeout) \\d+|\(name))*",
            compose + " (?:exec|run)(?: --rm| -T| -it?| -t| -d| --no-deps| (?:-u|--user) \\w+| (?:-e|--env) \\w+=[\\w.-]*)*\(name)(?: \\S+)*",
            "docker (?:ps|images|logs|version|info|stats|inspect)\(word)*", "sleep [\\d.]+", "true", "echo(?: [\\w.,:=+%\u{2}-]+)*", "(?:tail|head|grep|egrep|wc|sort|uniq|cut|jq|cat)(?: [\\w.,:=+\u{2}-]+)*",
            "curl(?: -[a-zA-Z]*[sSifkLIv]| -X \\w+| (?:-m|--max-time|--retry|--retry-delay) \\d+| -o /dev/null| -w [\u{2}\u{3}]| (?:-H|-d|--data) [\u{2}\u{3}])* (?:http://)?(?:localhost|127\\.0\\.0\\.1)(?::\\d+)?(?:/[\\w./=&%-]*)?"]
        var any = false, files: [String] = []
        for s in bare.components(separatedBy: "\u{1}").map({ $0.replacing(regex: "\\s+", with: " ").trimmed }) where !s.isEmpty {
            guard fine.contains(where: { s.groups("^(?:\($0))$") != nil }) else { return nil }
            // `cat x`, `grep y x`: as a filter behind a pipe they need no file.
            if s.groups("^cat .") != nil { return nil }
            if let g = s.groups("^" + compose) { any = true; files += g[1].components(separatedBy: " ").filter { $0.groups("\\.ya?ml$") != nil } }
            if s.groups("^docker(?:-| )compose.* (?:exec|run) ") != nil, c.groups("\\b(?:drop|truncate|delete|dropdb|flushall|flushdb|shred|mkfs|prune|destroy|reset|purge|wipe|erase)\\w*\\b|(?<!-)\\brm\\b") != nil { return nil }
        }
        guard any, dir.path.hasPrefix(NSHomeDirectory() + "/"), dir.pathComponents.count > 4, !Mac.hiddenFromModel(dir.path), keeps(dir, files) else { return nil }; return dir
    }
    /// Whether the files of this project ask for nothing outside its folder. Looked at each time, because he may have changed them.
    private static func keeps(_ dir: URL, _ named: [String]) -> Bool {
        let m = FileManager.default, all = (try? m.contentsOfDirectory(atPath: dir.path)) ?? []
        if named.contains(where: { $0.contains("..") || $0.hasPrefix("/") }) { return false }
        // Without a file of its own, Docker would look in the folders above.
        guard all.contains(where: { $0.groups("^(?:docker-)?compose\\.ya?ml$") != nil }) || !named.isEmpty else { return false }
        if let env = try? String(contentsOf: dir.appending(path: ".env"), encoding: .utf8), env.groups("\\b(?:COMPOSE_|DOCKER_)") != nil { return false }
        for f in Set(all.filter { $0.groups("compose.*\\.ya?ml$") != nil } + named) {
            let u = dir.appending(path: f).resolvingSymlinksInPath(); guard u.path.hasPrefix(dir.path + "/"), let raw = try? String(contentsOf: u, encoding: .utf8) else { return false }
            let s = raw.replacing(regex: "(?m)(?:^|\\s)#.*$", with: "")
            if s.groups("privileged|docker\\.sock|cap_add|devices|security_opt|userns|cgroup|driver_opts|additional_contexts|\\b(?:network_mode|network|pid|ipc|uts)[\"']?\\s*:\\s*[\"']?(?:host|container)|(?m)^\\s*-?\\s*[\"']?(?:include|extends)[\"']?\\s*:|\\\\[xu]|\\.\\./|\\.\\.(?![\\w.])") != nil { return false }
            if s.groups("(?m)(?:^|[\\s\"'\\[,])[/~$][^\\s\"',\\]]*:/|\\b(?:source|src|file|context|env_file|path|device|dockerfile)[\"']?\\s*:\\s*[\"']?[/~$]|^\\s*-\\s*[\"']?[/~]\\S*\\s*$") != nil { return false }
            // A folder in the project may be a link that leads elsewhere.
            guard let r = try? NSRegularExpression(pattern: "(?:^|[\\s\"'\\[,])(\\.[^\\s\"':,\\]]*)(?=[:\\s\"',\\]]|$)", options: .anchorsMatchLines) else { return false }; let n = s as NSString
            for x in r.matches(in: s, range: NSRange(location: 0, length: n.length)) { let p = dir.appending(path: n.substring(with: x.range(at: 1))).standardizedFileURL.resolvingSymlinksInPath().path; if p != dir.path, !p.hasPrefix(dir.path + "/") { return false } }
        }
        return true
    }
}
