import Foundation

/// A job that runs beside the one at hand: "open YouTube and play that song" and, at the same time, "look for new models on Hugging Face in another tab".
/// Each has a brain of its own, so none waits for another. There is one mouse, one keyboard and one question at a time: those they take in turns, see `Hands`.
@MainActor final class Side: ObservableObject, Identifiable {
    enum State: String { case waiting, working, done, failed, stopped }
    nonisolated let id = UUID()
    let title: String, text: String
    @Published var state = State.waiting
    @Published var step = ""
    @Published var reply = ""
    var brain: Brain!, task: Task<Void, Never>?, log: [String] = [], over = Date.distantPast
    init(_ title: String, _ text: String) { self.title = title; self.text = text }
    var running: Bool { state == .working || state == .waiting }
    /// The side job whose code is running now. Nil for the job at hand.
    @TaskLocal nonisolated static var now: Side?
    /// So many run at once, beside the one at hand. A model on the user's own computer gets one more talk and not three.
    static func room(_ m: Mind?) -> Int { m?.kind == .here ? 0 : m?.isLogin == true || m?.mine == false ? 2 : 1 }

    // MARK: is it a job of its own?
    private static let polite = "^(?:(?:hey|hi|ok|okay|so|and|also|then|now|please|just|ronin|um|uh|oh|yeah|meanwhile|by the way|at the same time|in the meantime|(?:can|could|will|would) you|i (?:want|need) you to|i(?: also)? want to|let'?s|go(?: ahead)? and|one more thing|another thing)[,. ]+)*"
    private static let verbs = "(?:open|search|find|look (?:up|for|into)|google|check|tell me|show me|what|who|when|where|how|which|is there|are there|remind|play|send|write|draft|create|make|set|start|go to|go through|summari[sz]e|read|translate|download|list|close|book|order|add|give me|get me|compare|explain|run|note|turn|delete|remove|move|rename|copy|install|convert|change|save|call|message|mail|count|fix)\\b"
    /// A request of any kind, not only a word on how the job at hand should go.
    static func asks(_ t: String) -> Bool { t.groups(polite + verbs) != nil }
    /// Said while another job runs: does it stand on its own? Only what plainly does. The rest goes to the brain that is at work, and it can still start a side job.
    static func apart(_ said: String, beside main: String) -> Bool {
        let t = Words.tidy(said).lowercased().replacing(regex: "\\b(?:this|that|the same|next|last) (?:week|month|year|morning|afternoon|evening|weekend|day|time)\\b", with: "today"); guard t.split(separator: " ").count > 2, asks(t) else { return false }
        // "Another tab", "meanwhile", "in the background": said in so many words.
        if t.groups("\\b(?:meanwhile|in the meantime|in (?:the )?background|at the same time|(?:another|a new|a different|a separate|one more) (?:tab|window|job|task)|side job|separately|while (?:you|that|this|it)(?:'s|'re| are| is)?)\\b") != nil { return true }
        // Words that point back at what is going on there. Some may also point at something in the request itself: "find new repos on GitHub and compare the best of them".
        if t.groups("\\b(?:it|its|that|this|there|here|instead|the same|again|as well|faster|slower|bigger|smaller)\\b") != nil { return false }
        // "Add a slide", "set it to blue": more of the same work, unless it says where.
        if t.groups(polite + "(?:add|make|create|set|turn|write|draft|send|run|start|close|note|delete|remove|move|rename|copy|convert|change|save|count|fix)\\b") != nil, t.groups("\\b(?:timer|alarm|reminder|calendar|mail|email|whatsapp|slack|telegram|notes?|bluetooth|wi-?fi|dark mode)\\b") == nil { return false }
        // The place he is on already: more to do there. And a search that names no place is one on the page in front.
        let m = main.lowercased(), at = places.filter { t.groups("\\b\($0)\\b") != nil }; if at.contains(where: { m.groups("\\b\($0)\\b") != nil }) { return false }
        if at.isEmpty, t.groups("\\b(?:them|those|these|too|one|ones|first|second|third|next|last|other|others|more)\\b") != nil { return false }
        if at.isEmpty, t.groups(polite + "(?:search|find|play|look (?:up|for)|open|go to|book|order)\\b") != nil, t.groups(polite + "(?:find|look up) (?:out )?(?:who|what|when|where|how|why|whether|if)\\b|\\bweather\\b|\\bnews\\b") == nil { return false }
        // "Open the comments", "play the song": mostly a part of the page he is on. "Open the calendar" and "read my mail" are not.
        if t.groups(polite + "(?:open|play|close|show me|read|list|add|make|set|run|start|turn|check|go to|summari[sz]e|translate|write) the (?!calendar|weather|news|notes|settings|mail|browser|camera|music|clock|finder)") != nil { return false }
        return true
    }
    private static let places = ["github", "hugging ?face", "google(?: (?:docs|drive|maps|sheets|slides))?", "youtube", "reddit", "wikipedia", "amazon", "flipkart", "linkedin", "twitter", "instagram", "facebook", "netflix", "spotify", "whatsapp", "telegram", "slack", "discord", "gmail", "mails?", "emails?", "inbox", "calendar", "notes", "reminders", "messages", "finder", "downloads", "arxiv", "hacker news", "stack ?overflow", "chatgpt", "claude", "notion", "obsidian", "figma", "maps", "web", "internet", "online", "[a-z0-9-]+\\.(?:com|org|net|io|ai|dev|in|co)"]
    /// A few words for the panel.
    static func name(_ t: String) -> String {
        let s = Words.tidy(t).replacing(regex: "(?i)" + polite, with: "").replacing(regex: "[.!?]+$", with: "").trimmed, w = s.split(separator: " "), n = (w.count > 11 ? w.prefix(10).joined(separator: " ") + "…" : s).prefix(70); return n.prefix(1).uppercased() + n.dropFirst()
    }
    static func note(_ main: String) -> String {
        "\n(The app: this is a job of its own, beside another one that goes on without you\(main.isEmpty ? "" : ": \"\(main.prefix(200))\""). Do only this job, all of it, and don't touch the other's window or page. The user is looking at something else, so stay out of sight: open_url opens a tab in the background, and web_search, read_page, gather, files and commands need no window. You can't click in the browser from here. Use look_at_screen, click and type_text only in another app and only when nothing else does it. End with the result in one or two short sentences.)"
    }
}

/// One pair of hands for all jobs. A job has them for one step, then the next in line. Each finds the window as it left it.
@MainActor enum Turns {
    static let tools: Set<String> = ["look_at_screen", "click", "type_text", "press_key", "scroll", "do_steps", "drag", "point_out", "wait_for_user", "terminal_command", "blender", "open_app", "go_to_tab", "close_tab", "video_player", "open_url", "browser_page"]
    private static var busy = false, line: [CheckedContinuation<Void, Never>] = []
    private static weak var owner: Brain?
    static func take(_ b: Brain) async {
        if busy { await withCheckedContinuation { line.append($0) } } else { busy = true }
        let had = owner ?? b.ronin.brain; if had !== b { had.view = Screen.seen; Screen.seen = b.view }; owner = b
    }
    static func free() { if line.isEmpty { busy = false } else { line.removeFirst().resume() } }
    /// A new request: what this job saw before counts no more. The windows of the others stay as they are.
    static func clear(_ b: Brain) { b.view = nil; if (owner ?? b.ronin.brain) === b { Screen.seen = nil } }
}
