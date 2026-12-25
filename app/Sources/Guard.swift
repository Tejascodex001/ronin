import Foundation

/// The wall around commands. Ordinary ones run without asking, risky ones ask, and he never runs ones that could damage macOS, weaken its security or attack something.
/// Two layers: `verdict` decides first: run, ask, or never, and `profile` makes macOS itself block the same things if a command is worded in a way the first layer misses.
enum Guard {
    /// Where a command starts, so a file or person called "john" is not taken for the tool of that name.
    private static let at = "(?:^|[;&|({`]|\\b(?:then|do|else|xargs|env|exec|command|time|nohup)\\s)\\s*(?:\\S*/)?"
    private static let git = "\\bgit\\s+(?:-C\\s+(?:'[^']*'|\"[^\"]*\"|\\S+)\\s+|--no-pager\\s+)*", tool = at + "(?:(?:npx|bunx|pnpm dlx|yarn dlx)\\s+(?:-\\S+\\s+)*)?"
    /// Never, even with a Yes.
    private static let blocked: [(String, String)] = [
        (at + "(sudo|su|doas)\\s|with administrator privileges", "it needs administrator rights, so only the user can run it, in Terminal"),
        (at + "(csrutil|spctl|nvram|bless|kmutil|kextload|kextunload|fdesetup|tccutil|dscl|sysadminctl|systemsetup|profiles|pfctl|security)\\s|socketfilterfw|/usr/bin/security\\b|xattr\\b.*quarantine|defaults\\s+write\\s.*(loginwindow|com\\.apple\\.(alf|security|screensaver|gatekeeper|quarantine|softwareupdate))|lsquarantine", "it changes or reads the Mac's security settings"),
        (at + "(diskutil|newfs\\w*|mkfs\\w*|fdisk|gpt|asr|dd)\\s", "it can erase a disk"),
        (at + "(shutdown|reboot|halt)\\b|\\bkill\\s+(-\\S+\\s+)*-1(\\s|$)|\\bkill\\s+(-\\S+\\s+)*1(\\s|$)|\\b(killall|pkill)\\b.*(loginwindow|WindowServer|launchd|-u\\b)|:\\(\\)\\s*\\{|\\bwhile\\s+true.*&\\s*done", "it can take the whole Mac down"),
        ("/dev/(tcp|udp)/|\\b(nc|ncat|netcat)\\b.*\\s-\\w*[ec]\\b|" + at + "(masscan|zmap|hydra|medusa|hashcat|john|aircrack\\S*|airodump\\S*|msfconsole|msfvenom|sqlmap|nikto|ettercap|bettercap|arpspoof|mitmproxy|slowloris|hping3?)\\b", "it is an attack or spying tool"),
        ("\\.ssh/|\\.gnupg|\\.aws/|keychain|login data|cookies\\.(sqlite|binarycookies)|/secrets?/|(^|[\\s/'\"])\\.env(?!\\.(example|sample|template))\\b", "it touches passwords or keys"),
        ("system ?events.*\\b(keystroke|key ?code|key (down|up)|click|perform action|set (the )?value|select (row|menu|ui)|ui elements?|tell (the )?(application )?process|of (application )?process \\\\?[\"']|processes)\\b|\\b(CGEventPost|CGEventCreate|CGEvent\\(|AXUIElement|cliclick|pyautogui|pynput)", "it would click or type outside my rules. Use look_at_screen, click, type_text and press_key instead"),
        ("\\bfind\\b.*-delete|\\brsync\\b.*--delete|shutil\\.rmtree|os\\.(remove|unlink|rmdir)|\\bunlink\\b|\\bshred\\b|\\bsrm\\b|/bin/rm\\b", "it deletes for good. Use plain rm, which moves things to the Trash"),
    ]
    /// Asked every time, whatever the setting.
    private static let asked: [(String, String)] = [
        (at + "(nc|ncat|netcat|socat)\\s|http\\.server|\\bhttp-server\\b|\\bngrok\\b|\\bcloudflared\\b|\\blocaltunnel\\b|\\btailscale\\s+(serve|funnel|up|set)|\\bssh\\b.*\\s-\\w*[RLD]|0\\.0\\.0\\.0|--host\\b|" + at + "(serve|vite(?!\\s+(build|optimize|-v|--version))|php\\s+-S)\\b", "This opens a port, so other programs or people may be able to reach this Mac."),
        ("\\bcurl\\b.*(\\s-T\\b|--upload-file|=@|(-d|--data\\S*)\\s*['\"]?@)|\\b(scp|sftp|rsync)\\s.*:", "This sends files to another computer."),
        ("\\b(curl|wget|fetch)\\b.*\\|\\s*(\\S*/)?(env\\s+)?((ba|z|da|k|c)?sh|python\\S*|perl|ruby|node|osascript)\\b|\\b(ba|z|da)?sh\\b.*[<$]\\(\\s*(curl|wget)|" + at + "eval\\b|base64\\b.*(-d|--decode).*\\|", "This runs code straight from the internet, or code you can't read here."),
        ("\\b(launchctl|crontab)\\b|LaunchAgents|LaunchDaemons|\\bnohup\\b", "This makes something keep running by itself in the background."),
        (at + "(nmap|tcpdump|tshark)\\b", "This looks around on the network."),
        ("\\bosascript\\b(?:\\s+-(?:[ls]\\s+\\w+|(?!e\\b)\\w+))*+(?:\\s+[^-\\s<|;&]|(?:\\s+-)?\\s*<(?!<))|\\|\\s*(\\S*/)?osascript\\b|\\bosascript\\b.*\\b(run script|load script|eval)\\b", "This runs a script whose text you can't see here."),
        ("\\bchown\\s|\\bchmod\\b.*(777|[+]s|o[+])", "This lets others change files."),
        ("\\bnetworksetup\\b.*-set(?!airport(power|network))|\\bscutil\\b.*--(set|dns|proxy)", "This changes the network settings."),
        ("tell\\s+app(lication)?\\s+(id\\s+)?\\\\?\"?(terminal|iterm|com\\.apple\\.terminal)|\\bopen\\b.*\\.(command|tool|terminal|pkg|mpkg|scpt|workflow|mobileconfig)\\b|\\bopen\\b.*-a\\s*['\"]?(terminal|iterm)", "This runs something outside my limits."),
        (git + "push\\b", "This sends your code to the repository online."),
        (git + "(reset\\b.*--hard|clean\\b.*-\\w*f|checkout\\s+(--\\s|\\.)|restore\\b(?!.*--staged)|stash\\s+(drop|clear)|branch\\s+.*-D\\b|filter-branch|filter-repo|reflog\\s+expire)|" + git + "gc\\b.*--prune", "This throws away work that is not saved anywhere else."),
        (git + "config\\b.*(hookspath|fsmonitor|sshcommand|pager|editor|helper|alias)|\\.git/(config|hooks)|" + git + "-c\\s*(core|alias|credential)", "This changes which programs git runs."),
        ("\\b(npm|yarn|pnpm|bun)\\s+publish\\b|\\btwine\\s+upload\\b|\\bcargo\\s+publish\\b|\\bgem\\s+push\\b|\\bdocker\\s+push\\b|" + tool + "(vercel(?!\\s+(dev|ls|list|logs|--version))|netlify\\s+deploy|wrangler\\s+(deploy|publish)|firebase\\s+deploy|railway\\s+(up|deploy)|fly(ctl)?\\s+deploy|surge|gh-pages)\\b|\\bgh\\s+(pr\\s+(create|merge|close|comment)|issue\\s+(create|close|comment)|repo\\s+(create|delete|edit)|release|gist\\s+create)\\b", "This puts something online."),
    ]
    enum Verdict { case run, ask(String), block(String) }
    static func verdict(_ c: String) -> Verdict {
        let t = c.replacing(regex: "\\\\\\n", with: " ").replacing(regex: "\\s+", with: " ")
        if let r = blocked.first(where: { t.groups($0.0) != nil }) { return .block(r.1) }
        if let r = asked.first(where: { t.groups($0.0) != nil }) { return .ask(r.1) }
        if t.groups("\\bosascript\\b") != nil, !gentle(t) { return .ask("This controls another app with a script.") }
        return .run
    }
    /// Apps a script may use without a Yes, as long as it only reads, makes or plays something.
    private static let everyday = "finder|system events|system settings|notes|reminders|calendar|music|spotify|tv|podcasts|photos|safari|google chrome|ardia|arc|brave browser|microsoft edge|firefox|textedit|preview|pages|numbers|keynote|calculator|maps"
    /// A script is gentle when every app in it is a named everyday one and none of its own words delete, send, run other code or switch the Mac off. Words inside quotes are only text.
    private static func gentle(_ c: String) -> Bool {
        if c.groups("[$`«»]|javascript|\\bosascript\\b.*\\s-\\w*l\\b") != nil { return false }
        let q = "\\\\?\""
        var t = c.replacing(regex: "\\btell\\s+app(?:lication)?\\s+" + q + "(?!terminal|iterm|script|automator|shortcuts|loginwindow|ronin)[\\w .()-]+" + q + "\\s+to\\s+(?:activate|quit|launch)\\b", with: "OK ")
        t = t.replacing(regex: "\\bapp(?:lication)?\\s+" + q + "(?:" + everyday + ")" + q, with: "OK ")
        if c.contains("\\\"") { t = t.replacing(regex: "\\\\\"[^\"\\\\]*\\\\\"", with: " ") } else if c.groups("'\"\\S|\"'\"|-\\w*e\\s*\"") == nil, c.filter({ $0 == "\"" }).count % 2 == 0 { t = t.replacing(regex: "\"[^\"]*\"", with: " ") }
        t = t.replacing(regex: "['\"]{2}|\\\\", with: "")
        // It may set a plain variable, the sound, the look or the player, but not the text, name or address of something.
        if t.groups("\\bset\\s+(?:the\\s+)?(?!(?:sound )?volume\\b|dark mode\\b|shuffl|song repeat\\b|player position\\b|(?!(?:body|text|contents?|names?|value|completed|summary|description|source|url|comment|due|start|end)\\b)\\w+\\s+to\\b)|\\burl\\s*:") != nil { return false }
        return t.groups("\\bapp(?:lication)?s?\\b|\\b(?:delete|empty|erase|remove|trash|move|replacing|send|forward|reply|redirect|attendees?|shut|shutdown|restart|log|logout|sleep|run|load|store|eval|do|javascript|execute|hidden|login|use|import|framework|password|posix|access|write|read|duplicate|copy|save|saving|open|put|clear|reset|mount|alias)\\b") == nil
    }
    /// Files that run code when opened. The user opens those.
    static func runs(_ u: URL) -> Bool { ["command", "tool", "sh", "zsh", "bash", "terminal", "pkg", "mpkg", "scpt", "applescript", "workflow", "mobileconfig", "jar", "dmg", "prefpane", "kext"].contains(u.pathExtension.lowercased()) }

    /// `agreed`: the user said Yes to this one, so ports and background jobs are open to it. System files, keys and disks never are.
    /// `project`: a server or test the user said Yes to in this folder, so it may open a port and read that folder's settings file.
    static func profile(agreed: Bool, project: URL? = nil) -> String {
        let h = NSHomeDirectory(), env = "/\\.env(\\.(local|production|development|staging|test|prod|dev))?(\\.local)?$"
        func paths(_ l: [String]) -> String { l.map { "(subpath \"\($0)\")" }.joined(separator: " ") }
        let tools = ["/usr/bin/sudo", "/usr/bin/su", "/usr/bin/csrutil", "/usr/sbin/spctl", "/usr/sbin/nvram", "/usr/sbin/bless", "/usr/bin/kmutil", "/usr/bin/fdesetup", "/usr/bin/tccutil", "/usr/bin/dscl", "/usr/sbin/sysadminctl", "/usr/sbin/systemsetup", "/usr/bin/profiles", "/usr/bin/security", "/usr/sbin/diskutil", "/bin/dd", "/sbin/shutdown", "/sbin/reboot", "/sbin/halt", "/sbin/pfctl", "/usr/sbin/asr", "/bin/rm", "/usr/libexec/ApplicationFirewall/socketfilterfw"]
        let extra = agreed ? "" : """
        (deny process-exec* (literal "/bin/launchctl") (literal "/usr/bin/crontab") (literal "/usr/bin/at") (literal "/usr/bin/nc") (literal "/usr/sbin/tcpdump"))
        (deny file-write* (subpath "\(h)/Library/LaunchAgents"))
        \(project == nil ? "(deny network-bind (local tcp \"*:*\")) (deny network-inbound (local tcp \"*:*\"))" : "")
        """
        let keys = paths(["\(h)/.ssh", "\(h)/.gnupg", "\(h)/.aws", "\(h)/Library/Keychains", "/Library/Keychains", "\(h)/.t3/userdata/secrets", "\(h)/Library/Application Support/com.apple.TCC", "\(h)/Library/Cookies"])
        return """
        (version 1)(allow default)
        (deny file-write* \(paths(["/System", "/Library", "/usr", "/bin", "/sbin", "/private/etc", "/private/var/db", "/private/var/root", "/Applications/Ronin.app", "\(h)/Library/Application Support/Ronin", "\(h)/.claude", "\(h)/.t3", "\(h)/.config/git"])))
        (allow file-write* (subpath "/usr/local"))
        (deny file-write* (regex #"^\(h)/\\.(zsh|zprofile|zlog|bash|profile|gitconfig|netrc|npmrc)"))
        (deny file-read* file-write* \(keys) (regex #"/Login Data$") (regex #"/Cookies$"))
        (deny file-read* file-write* (regex #"\(env)"))
        \(project.map { "(allow file-read* (require-all (subpath \"\($0.path)\") (regex #\"\(env)\")))" } ?? "")
        (deny file-write* (regex #"/\\.git/hooks/"))
        (deny process-exec* \(tools.map { "(literal \"\($0)\")" }.joined(separator: " ")))
        (deny hid-control)
        \(agreed ? "" : "(deny appleevent-send (appleevent-destination \"com.apple.Terminal\") (appleevent-destination \"com.googlecode.iterm2\") (appleevent-destination \"com.apple.ScriptEditor2\") (appleevent-destination \"com.apple.Automator\") (appleevent-destination \"com.apple.shortcuts\") (appleevent-destination \"com.apple.shortcuts.events\") (appleevent-destination \"com.apple.loginwindow\") (appleevent-destination \"com.apple.mail\") (appleevent-destination \"com.apple.MobileSMS\"))")
        \(extra)
        \(Config.trial == nil ? "" : "(deny lsopen) (deny network-outbound (remote ip \"*:*\")) (allow network-outbound (remote ip \"localhost:*\"))")
        (allow process-exec (literal "/bin/ps") (literal "/usr/bin/top") (with no-sandbox))
        """
    }
    /// `rm` moves things to the Trash instead, and leaves the main folders alone. It is a small program of its own, so build scripts and makefiles use it too.
    static let bin = Config.dir.appending(path: "bin")
    private static let rm: Bool = {
        let me = """
        #!/bin/zsh -f
        # Ronin: rm that moves to the Trash and leaves main and system folders alone.
        local a f=0 only=0; local -a o; H=$HOME
        for a in "$@"; do
          if (( ! only )) && [[ $a == -- ]]; then only=1; continue; fi
          if (( ! only )) && [[ $a == -* ]]; then [[ $a == --force || ( $a != --* && $a == *f* ) ]] && f=1; continue; fi
          p=${a:a}
          if [[ $p == / || $p == $H || ( ${p:h} == $H && -d $p ) || ( $p != $H/* && $p != /tmp/* && $p != /private/tmp/* && $p != /private/var/folders/* && $p != /var/folders/* ) || $p == $H/Library/* ]]; then print -u2 "refused: $p is a main or system folder"; exit 1; fi
          if [[ -e $p || -L $p ]]; then o+=("$p"); elif (( ! f )); then print -u2 "rm: $a: No such file or directory"; exit 1; fi
        done
        (( $#o )) || exit 0
        exec /usr/bin/trash "${o[@]}"

        """
        let u = bin.appending(path: "rm"), m = FileManager.default; try? m.createDirectory(at: bin, withIntermediateDirectories: true)
        if (try? String(contentsOf: u, encoding: .utf8)) != me { try? me.write(to: u, atomically: true, encoding: .utf8) }; try? m.setAttributes([.posixPermissions: 0o755], ofItemAtPath: u.path); return true
    }()
    /// What every command starts with: the safe `rm`, no paging, and git without copied hooks.
    static func surroundings() -> [String: String] { _ = rm; return ["PATH": bin.path + ":" + searchPath, "GIT_TEMPLATE_DIR": "", "GIT_PAGER": "cat", "PAGER": "cat", "GIT_TERMINAL_PROMPT": "0", "PYTHONUNBUFFERED": "1"] }
    static var start: String { "rm() { \"\(bin.path)/rm\" \"$@\" }\n" }

    /// macOS makes apps refuse scripts from inside a sandbox. So one plain script, written out in full, goes straight to osascript: nothing around it, and nothing in it that runs other code or touches files.
    private static func direct(_ c: String, agreed: Bool) -> String? {
        guard let g = c.groups("^\\s*(?:/usr/bin/)?osascript((?:\\s+-e\\s*(?:'[^']*'|\"(?:[^\"\\\\$`]|\\\\[\"\\\\])*\"))+)\\s*$") else { return nil }
        guard gentle(c) || (agreed && c.groups("[«»]|\\\\\\\\|['\"]{2}|\\b(?:do|doscript|run|load|store|eval|javascript|execute|login|use|import|framework|posix|access|write|eof|duplicate|copy|terminal|iterm\\w*|script|automator|shortcuts|loginwindow|ronin)\\b") == nil) else { return nil }
        return "/usr/bin/osascript" + g[1]
    }
    static func run(_ c: String, agreed: Bool, folder: URL = URL(filePath: NSHomeDirectory()), seconds: Double = 60, project: URL? = nil) async -> Ran {
        if case .block = verdict(c) { return Ran(code: 1, out: "Blocked.") }
        if Config.trial != nil, c.groups("\\bosascript\\b") != nil { return Ran(code: 1, out: "No app scripts in the test bench.") }
        if let d = direct(c, agreed: agreed) { return await Tools.Ronin_run("/bin/zsh", ["-f", "-c", d], folder, seconds) }
        var r = await Tools.Ronin_run("/usr/bin/sandbox-exec", ["-p", profile(agreed: agreed, project: project), "/bin/zsh", "-c", start + c], folder, seconds, tidy: !agreed)
        if (r.out + r.err).contains("-10004") { r.out += "\nmacOS refuses app scripts sent this way. Send the whole script as one command, only osascript -e '...', with nothing before or after it." }
        return r
    }
    /// Why a command failed, when it was the wall that stopped it from opening a port or reading a project's settings file.
    static func stopped(_ out: String) -> String? {
        if out.groups("listen EPERM|(bind|listen|address|socket)[^\\n]{0,80}(operation not permitted|EPERM)|\\bbind\\b[\\s\\S]{0,400}(errno 1\\]|operation not permitted)") != nil { return "It wants to open a port on this Mac while it runs." }
        if out.groups("(EPERM|not permitted|PermissionError)[^\\n]{0,200}\\.env\\b|\\.env\\b[^\\n]{0,80}(not permitted|EPERM)") != nil { return "It wants to read this project's .env file, which may hold keys." }
        return nil
    }
}
