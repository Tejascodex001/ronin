import Foundation

/// Settings, Safety, Overdrive: he asks nothing and goes everywhere. Off unless you switch it on by hand; neither a brain nor a page can do that.
/// What stays shut in both states is only what takes the whole Mac down: switching it off or restarting it, erasing disks, and deleting macOS or your main folders.
/// Two layers again. `forbidden` reads the command, and `profile` lets macOS itself stop the same things when they hide in a script.
enum Overdrive {
    nonisolated(unsafe) static var on = false
    private static let home = NSHomeDirectory(), main = ["Applications", "Desktop", "Documents", "Downloads", "Library", "Movies", "Music", "Pictures", "Public"]
    /// Folders that belong to macOS. Nothing in them is changed.
    private static let os = ["/System", "/bin", "/sbin", "/usr/bin", "/usr/lib", "/usr/libexec", "/usr/sbin", "/usr/share", "/private/var/db"]
    /// Folders that may be changed, but not deleted as a whole.
    private static let whole = ["/", "/Applications", "/Library", "/Users", "/Volumes", "/cores", "/etc", "/opt", "/private", "/private/etc", "/private/var", "/tmp", "/private/tmp", "/usr", "/var"]
    static func vital(_ p: String) -> Bool {
        let p = p.count > 1 && p.hasSuffix("/") ? String(p.dropLast()) : p, l = p.lowercased()
        return (whole + [home] + main.map { home + "/" + $0 }).contains { $0.lowercased() == l } || inside(p)
    }
    /// Part of macOS, or Ronin himself with his settings.
    static func inside(_ p: String) -> Bool { let l = p.lowercased() + "/"; return (os + ["/Applications/Ronin.app", Config.dir.path]).contains { l.hasPrefix($0.lowercased() + "/") } }

    // MARK: what a command says
    private static let at = "(?:^|[;&|({`]|\\b(?:then|do|else|xargs|env|exec|command|time|nohup)\\s|\\b(?:sudo|doas)\\s+(?:-\\S+\\s+)*|\\b(?:ba|z|da|k)?sh\\s+(?:-\\w+\\s+)+['\"])\\s*(?:\\S*/)?"
    /// A main folder or one of macOS, as it stands in a command, with or without quotes: / ~ $HOME /Users/x ~/Documents /System/Library.
    private static let place: String = {
        let me = NSRegularExpression.escapedPattern(for: home), house = "(?:~|\\$\\{?home\\}?|/users/[^/\\s'\"]+|\(me))"
        return "['\"]?(?:/|\(house)|\(house)['\"]?/(?:\(main.joined(separator: "|")))|/(?:applications|library|users|volumes|opt|private|private/etc|private/var|etc|var|usr)|/(?:system|bin|sbin|usr/(?:bin|lib|libexec|sbin|share)|private/var/db)(?:/[^\\s;|&'\"]*)?)['\"]?/?(?:\\.?\\*|\\{[^}]*\\})?['\"]?(?=\\s|$|[;&|)`,])"
    }()
    private static let shut: [(String, String)] = [
        (at + "(?:shutdown|reboot|halt|poweroff)\\b(?!\\s*=)|\\blaunchctl\\s+(?:reboot|bootout\\s+(?:system|gui/\\d+|user/\\d+)\\s*(?:$|[;&|]))|do shell script\\s+\\\\?\"[^\"]*\\b(?:shutdown|reboot|halt)\\b", "it would switch the Mac off, restart it or log the user out"),
        ("\\bosascript\\b.*(?:(?:system ?events|loginwindow|finder).*\\b(?:shut ?down|restart|log ?out)\\b|aevt ?r(?:sdn|rst|lgo)|\\b(?:rsdn|rrst|rlgo)\\b)", "it would switch the Mac off, restart it or log the user out"),
        ("\\bkill\\s+(?:-\\S+\\s+)+-1\\s*(?:$|[;&|])|\\bkill\\s+(?:-\\S+\\s+)*1\\s*(?:$|[;&|])|\\b(?:killall|pkill)\\b.*\\b(?:loginwindow|windowserver|launchd)\\b|\\bpkill\\b.*\\s-u\\b|:\\(\\)\\s*\\{", "it would take the whole Mac down"),
        ("\\bdiskutil\\b.*\\b(?:erase\\w*|partitiondisk|resizevolume|reformat|zerodisk|randomdisk|secureerase|mergepartitions|splitpartition|delete\\w*|resizecontainer)\\b|" + at + "(?:newfs\\w*|mkfs\\S*|fdisk|gpt|asr)\\s|\\bdd\\b.*\\bof=['\"]?/dev/|>\\s*['\"]?/dev/r?disk", "it would erase or change a disk"),
        (at + "(?:csrutil|nvram|bless)\\s", "it could stop the Mac from starting"),
        ("\\b(?:rm|srm|unlink|shred|rmdir|trash)\\s(?:[^;&|]*\\s)?" + place + "|\\bfind\\s+(?:-\\w+\\s+)*" + place + "[^;&|]*(?:-delete|-exec\\w*\\s+(?:\\S*/)?rm\\b)|\\bmv\\s+(?:-\\w+\\s+)*" + place + "|\\b(?:chmod|chown|chflags)\\s+(?=[^;&|]*-\\w*r)[^;&|]*\\s" + place, "it would delete or change macOS or a whole main folder"),
        ("\\bcd\\s+" + place + "\\s*(?:;|&&)[^;&|]*\\brm\\s[^;&|]*\\s(?:\\./)?(?:\\*|\\.)(?:\\s|$)|\\brsync\\b.*--delete.*\\s" + place + "\\s*(?:$|[;&|])", "it would empty a whole main folder"),
        ("\\b(?:rmtree|rmsync|rm|rmdir|removeitem)\\w*\\(\\s*(?:os\\.path\\.expanduser\\(\\s*|path\\(\\s*|os\\.homedir\\(\\)|path\\.home\\(\\))?" + "(?:\(place)|\\s*\\))", "it would delete a whole main folder"),
    ]
    static func forbidden(_ forms: [String]) -> String? { shut.first { r in forms.contains { $0.groups(r.0) != nil } }?.1 }

    // MARK: on the screen
    private static let off = "^(?:shut ?down|restart|log ?out\\b.*)(?:…|\\.\\.\\.)?$", wipe = "^(?:erase\\b.*|delete (?:volume|apfs volume|container|partition).*|partition(?:…|\\.\\.\\.)?|restore(?:…|\\.\\.\\.)?)$"
    /// The Apple menu, the shutdown window, Disk Utility and "Erase All Content and Settings".
    static func noTap(_ label: String, menu: Bool, app: String) -> Bool {
        let l = label.trimmed, a = app.lowercased()
        return (menu || a.hasPrefix("com.apple.loginwindow") || a == "com.apple.systemevents") && l.groups(off) != nil || a.groups("^com\\.apple\\.(?:diskutility|eraseassistant|systempreferences)") != nil && l.groups(wipe) != nil
    }
    static let noTapWord = "That would switch the Mac off, log the user out or erase a disk. That stays the user's own click, also in Overdrive."

    // MARK: what macOS stops
    static func profile(_ c: String) -> String {
        func each(_ l: [String], _ k: String) -> String { l.map { "(\(k) \"\($0)\")" }.joined(separator: " ") }
        let tools = ["/sbin/shutdown", "/sbin/reboot", "/sbin/halt", "/usr/sbin/asr", "/usr/sbin/fdisk", "/usr/sbin/gpt", "/usr/sbin/bless", "/usr/sbin/nvram", "/usr/bin/csrutil", "/bin/rm"] + (c.groups("\\bdiskutil\\b") == nil ? ["/usr/sbin/diskutil"] : [])
        return """
        (version 1)(allow default)
        (deny file-write* \(each(os + ["/Applications/Ronin.app", Config.dir.path], "subpath")) (regex #"^/dev/r?disk"))
        (deny file-write-unlink \(each(whole + [home] + main.map { home + "/" + $0 }, "literal")))
        (deny process-exec* \(each(tools, "literal")) (regex #"^/sbin/newfs"))
        (deny appleevent-send (appleevent-destination "com.apple.loginwindow"))
        \(Config.trial == nil ? "" : "(deny lsopen) (deny network-outbound (remote ip \"*:*\")) (allow network-outbound (remote ip \"localhost:*\"))")
        (allow process-exec \(each(["/bin/ps", "/usr/bin/top", "/usr/bin/sudo", "/usr/bin/crontab", "/usr/bin/at"], "literal")) (with no-sandbox))
        """
    }
    /// The real rm is shut, so that an empty "$X"/ in a script can't wipe the home folder. Ronin's own one takes its place and puts things in the Trash.
    static func tame(_ c: String) -> String { c.replacing(regex: "(?<![\\w.])/bin/rm(?=\\s)", with: "rm") }
    /// macOS makes apps refuse scripts from inside a sandbox, so a command that is only one AppleScript, written out in full, goes straight there.
    static func script(_ c: String) -> Bool {
        c.groups("^\\s*(?:/usr/bin/)?osascript(?:(?:\\s+-l\\s+\\w+)?(?:\\s+-e\\s*(?:'[^']*'|\"(?:[^\"\\\\$`]|\\\\[\"\\\\])*\"))+|(?:\\s+-)?\\s*<<-?\\s*(['\"])(\\w+)\\1\\n[\\s\\S]*\\n\\2)\\s*$") != nil && c.groups("do ?shell ?script|\\b(?:run|load) script\\b|\\bNSTask\\b|\\beval\\b") == nil
    }
}
