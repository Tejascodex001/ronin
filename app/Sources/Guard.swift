import Foundation

/// The wall around commands. Ordinary ones run without asking, risky ones ask, and he never runs ones that could damage macOS, weaken its security or attack something.
/// Two layers: `verdict` decides first: run, ask, or never, and `profile` makes macOS itself block the same things if a command is worded in a way the first layer misses.
enum Guard {
    /// Where a command starts, so a file or person called "john" is not taken for the tool of that name.
    private static let at = "(?:^|[;&|({`]|\\b(?:then|do|else|xargs|env|exec|command|time|nohup)\\s)\\s*(?:\\S*/)?"
    /// Never, even with a Yes.
    private static let blocked: [(String, String)] = [
        (at + "(sudo|su|doas)\\s|with administrator privileges", "it needs administrator rights, so only the user can run it, in Terminal"),
        (at + "(csrutil|spctl|nvram|bless|kmutil|kextload|kextunload|fdesetup|tccutil|dscl|sysadminctl|systemsetup|profiles|pfctl|security)\\s|socketfilterfw|/usr/bin/security\\b|xattr\\b.*quarantine|defaults\\s+write\\s.*(loginwindow|com\\.apple\\.(alf|security|screensaver|gatekeeper|quarantine|softwareupdate))|lsquarantine", "it changes or reads the Mac's security settings"),
        (at + "(diskutil|newfs\\w*|mkfs\\w*|fdisk|gpt|asr|dd)\\s", "it can erase a disk"),
        (at + "(shutdown|reboot|halt)\\b|\\bkill\\s+(-\\S+\\s+)*-1(\\s|$)|\\bkill\\s+(-\\S+\\s+)*1(\\s|$)|\\b(killall|pkill)\\b.*(loginwindow|WindowServer|launchd|-u\\b)|:\\(\\)\\s*\\{|\\bwhile\\s+true.*&\\s*done", "it can take the whole Mac down"),
        ("/dev/(tcp|udp)/|\\b(nc|ncat|netcat)\\b.*\\s-\\w*[ec]\\b|" + at + "(masscan|zmap|hydra|medusa|hashcat|john|aircrack\\S*|airodump\\S*|msfconsole|msfvenom|sqlmap|nikto|ettercap|bettercap|arpspoof|mitmproxy|slowloris|hping3?)\\b", "it is an attack or spying tool"),
        ("\\.ssh/|\\.gnupg|\\.aws/|keychain|login data|cookies\\.(sqlite|binarycookies)|/secrets?/|(^|[\\s/'\"])\\.env\\b", "it touches passwords or keys"),
        ("system events.*\\b(keystroke|key ?code|key (down|up)|click|perform action|set (the )?value|select (row|menu|ui)|ui elements?|tell (the )?(application )?process|of (application )?process \\\\?[\"']|processes)\\b|\\b(CGEventPost|CGEventCreate|CGEvent\\(|AXUIElement|cliclick|pyautogui|pynput)", "it would click or type outside my rules. Use look_at_screen, click, type_text and press_key instead"),
        ("\\bfind\\b.*-delete|\\brsync\\b.*--delete|shutil\\.rmtree|os\\.(remove|unlink|rmdir)|\\bunlink\\b|\\bshred\\b|\\bsrm\\b|/bin/rm\\b", "it deletes for good. Use plain rm, which moves things to the Trash"),
    ]
    /// Asked every time, whatever the setting.
    private static let asked: [(String, String)] = [
        (at + "(nc|ncat|netcat|socat)\\s|http\\.server|\\bhttp-server\\b|\\bngrok\\b|\\bcloudflared\\b|\\blocaltunnel\\b|\\btailscale\\s+(serve|funnel|up|set)|\\bssh\\b.*\\s-\\w*[RLD]|0\\.0\\.0\\.0|--host\\b|" + at + "(serve|vite|php\\s+-S)\\b", "This opens a port, so other programs or people may be able to reach this Mac."),
        ("\\bcurl\\b.*(\\s-T\\b|--upload-file|=@|(-d|--data\\S*)\\s*['\"]?@)|\\b(scp|sftp|rsync)\\s.*:", "This sends files to another computer."),
        ("\\b(curl|wget|fetch)\\b.*\\|\\s*(\\S*/)?(env\\s+)?((ba|z|da|k|c)?sh|python\\S*|perl|ruby|node|osascript)\\b|\\b(ba|z|da)?sh\\b.*[<$]\\(\\s*(curl|wget)|" + at + "eval\\b|base64\\b.*(-d|--decode).*\\|", "This runs code straight from the internet, or code you can't read here."),
        ("\\b(launchctl|crontab)\\b|LaunchAgents|LaunchDaemons|\\bnohup\\b", "This makes something keep running by itself in the background."),
        (at + "(nmap|tcpdump|tshark)\\b", "This looks around on the network."),
        ("\\bosascript\\b(\\s+-[a-df-zA-Z]\\s*\\w*)*\\s+[^-\\s<|;&]|\\|\\s*(\\S*/)?osascript\\b|\\bosascript\\b.*\\b(run script|load script|eval)\\b", "This runs a script whose text you can't see here."),
        ("\\bchown\\s|\\bchmod\\b.*(777|[+]s|o[+])", "This lets others change files."),
        ("\\bnetworksetup\\b.*-set(?!airport(power|network))|\\bscutil\\b.*--(set|dns|proxy)", "This changes the network settings."),
        ("tell\\s+app(lication)?\\s+(id\\s+)?\\\\?\"?(terminal|iterm|com\\.apple\\.terminal)|\\bopen\\b.*\\.(command|tool|terminal|pkg|mpkg|scpt|workflow|mobileconfig)\\b|\\bopen\\b.*-a\\s*['\"]?(terminal|iterm)", "This runs something outside my limits."),
    ]
    enum Verdict { case run, ask(String), block(String) }
    static func verdict(_ c: String) -> Verdict {
        let t = c.replacing(regex: "\\\\\\n", with: " ").replacing(regex: "\\s+", with: " ")
        if let r = blocked.first(where: { t.groups($0.0) != nil }) { return .block(r.1) }
        if let r = asked.first(where: { t.groups($0.0) != nil }) { return .ask(r.1) }
        return .run
    }
    /// Files that run code when opened. The user opens those.
    static func runs(_ u: URL) -> Bool { ["command", "tool", "sh", "zsh", "bash", "terminal", "pkg", "mpkg", "scpt", "applescript", "workflow", "mobileconfig", "jar", "dmg", "prefpane", "kext"].contains(u.pathExtension.lowercased()) }

    /// `agreed`: the user said Yes to this one, so ports and background jobs are open to it. System files, keys and disks never are.
    static func profile(agreed: Bool) -> String {
        let h = NSHomeDirectory()
        func paths(_ l: [String]) -> String { l.map { "(subpath \"\($0)\")" }.joined(separator: " ") }
        let tools = ["/usr/bin/sudo", "/usr/bin/su", "/usr/bin/csrutil", "/usr/sbin/spctl", "/usr/sbin/nvram", "/usr/sbin/bless", "/usr/bin/kmutil", "/usr/bin/fdesetup", "/usr/bin/tccutil", "/usr/bin/dscl", "/usr/sbin/sysadminctl", "/usr/sbin/systemsetup", "/usr/bin/profiles", "/usr/bin/security", "/usr/sbin/diskutil", "/bin/dd", "/sbin/shutdown", "/sbin/reboot", "/sbin/halt", "/sbin/pfctl", "/usr/sbin/asr", "/bin/rm", "/usr/libexec/ApplicationFirewall/socketfilterfw"]
        let extra = agreed ? "" : """
        (deny process-exec* (literal "/bin/launchctl") (literal "/usr/bin/crontab") (literal "/usr/bin/at") (literal "/usr/bin/nc") (literal "/usr/sbin/tcpdump"))
        (deny file-write* (subpath "\(h)/Library/LaunchAgents"))
        (deny network-bind (local tcp "*:*")) (deny network-inbound (local tcp "*:*"))
        """
        let keys = paths(["\(h)/.ssh", "\(h)/.gnupg", "\(h)/.aws", "\(h)/Library/Keychains", "/Library/Keychains", "\(h)/.t3/userdata/secrets", "\(h)/Library/Application Support/com.apple.TCC", "\(h)/Library/Cookies"])
        return """
        (version 1)(allow default)
        (deny file-write* \(paths(["/System", "/Library", "/usr", "/bin", "/sbin", "/private/etc", "/private/var/db", "/private/var/root", "/Applications/Ronin.app", "\(h)/Library/Application Support/Ronin", "\(h)/.claude", "\(h)/.t3", "\(h)/.config/git"])))
        (allow file-write* (subpath "/usr/local"))
        (deny file-write* (regex #"^\(h)/\\.(zsh|zprofile|zlog|bash|profile|gitconfig|netrc|npmrc)"))
        (deny file-read* file-write* \(keys) (regex #"/Login Data$") (regex #"/Cookies$") (regex #"/\\.env$"))
        (deny process-exec* \(tools.map { "(literal \"\($0)\")" }.joined(separator: " ")))
        (deny hid-control)
        \(agreed ? "" : "(deny appleevent-send (appleevent-destination \"com.apple.Terminal\") (appleevent-destination \"com.googlecode.iterm2\"))")
        \(extra)
        (allow process-exec (literal "/bin/ps") (literal "/usr/bin/top") (with no-sandbox))
        """
    }
    /// `rm` moves things to the Trash instead, and leaves the main folders alone.
    private static let rm = """
    rm() { local a; local -a o; for a in "$@"; do [[ $a == -* ]] && continue; a=${a:a}; if [[ $a == / || $a == $HOME || ( ${a:h} == $HOME && -d $a ) || ( $a != $HOME/* && $a != /tmp/* && $a != /private/tmp/* && $a != /private/var/folders/* && $a != /var/folders/* ) || $a == $HOME/Library/* ]]; then print -u2 "refused: $a is a main or system folder"; return 1; fi; [[ -e $a || -L $a ]] && o+=("$a"); done; (( $#o )) || return 0; /usr/bin/trash "${o[@]}" }

    """
    static func run(_ c: String, agreed: Bool) async -> Ran { await Tools.Ronin_run("/usr/bin/sandbox-exec", ["-p", profile(agreed: agreed), "/bin/zsh", "-c", rm + c], URL(filePath: NSHomeDirectory()), 60) }
}
