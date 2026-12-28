import Foundation

/// The last look before he says "done": was everything the user asked for really done, and does something he saw prove it?
/// Only for jobs that changed something or took several steps, so a quick question stays quick.
enum Check {
    struct Did { var name: String, args: String, result: String }
    /// Only the tests switch it off, to measure what it is worth.
    static let on = ProcessInfo.processInfo.environment["RONIN_CHECK"] != "off"
    /// Tools that change something, or work something out.
    private static let acts: Set<String> = ["run_command", "write_file", "write_sheet", "write_slides", "write_document", "edit_file", "move_file", "trash_file", "notes_done", "blender", "edit_video", "click", "type_text", "press_key", "do_steps", "drag", "add_event", "change_event", "add_reminder", "draft_email", "local_server", "test_page", "test_app", "test_site"]
    static func acted(_ d: Did) -> Bool { acts.contains(d.name) }
    /// It made or changed something itself. A command counts as looking: it is what he proves things with.
    static func changed(_ d: Did) -> Bool { acts.contains(d.name) && !["run_command", "test_page", "test_app", "test_site"].contains(d.name) }
    /// Worth a look: it did something, and either took a few steps or was asked for several things.
    static func due(_ did: [Did], _ asked: String) -> Bool {
        guard on else { return false }; let n = did.filter(acted).count
        return n >= 3 || n >= 1 && (asked.count > 160 || did.count >= 4 || !open(did).isEmpty) || did.count >= 2 && sums(asked)
    }
    /// Money and sums out of several papers: he had every total right and then named the second cheapest. One more look costs seconds, a wrong amount costs money.
    static func sums(_ asked: String) -> Bool { asked.groups("\\b(how much|cheap(er|est)|totals?|altogether|add(ed)? up|sums?|owes?|average|compare|which (one|offer|supplier)|most expensive)\\b") != nil }
    /// What the app itself knows went wrong and was not tried again with success.
    static func open(_ did: [Did]) -> [String] {
        var bad: [String: String] = [:], order: [String] = []
        for d in did where acted(d) {
            let first = d.result.components(separatedBy: "\n")[0], a = Args(d.args), line = a?.text("command") ?? "", tool = program(line), key = d.name == "run_command" ? "run_command " + tool : d.name + (a?.text("path") ?? "")
            // These end with 1 to say "nothing found" or "not the same", which is an answer and no failure.
            if ["grep", "rg", "diff", "cmp", "test", "[", "pgrep"].contains(tool), first.groups("^(?:It )?(?:failed|stopped|ended) with[^0-9]*1\\b|^Exit code 1\\b") != nil { continue }
            let failed = first.hasPrefix("Nothing was done") || first.groups("^(?:It )?(?:failed|stopped|ended) (?:with|after)|^Exit code [1-9]|^The arguments were not") != nil
            if failed { if bad[key] == nil { order.append(key) }; bad[key] = "\(d.name): \(first.prefix(160))" } else { bad[key] = nil }
        }
        return order.compactMap { bad[$0] }
    }
    /// The program a command line really runs, so that a later `ls` that works does not hide a test that failed.
    static func program(_ line: String) -> String {
        let parts = line.components(separatedBy: CharacterSet(charactersIn: ";&|\n")).map(\.trimmed).filter { !$0.isEmpty }
        let main = parts.first { $0.groups("^(?:cd|export|set|source|mkdir|echo)\\b|^[A-Za-z_]+=\\S*$") == nil } ?? parts.first ?? ""
        return (main.split(separator: " ").first { !$0.contains("=") }.map(String.init) ?? "").components(separatedBy: "/").last ?? ""
    }
    /// Asked in the same talk. Everything before it is already read, so this costs little.
    static func look(_ asked: String, _ did: [Did]) -> String {
        let bad = open(did)
        return """
        (The app: the user has not seen that answer yet. First check it against the request, word for word: "\(asked.prefix(2000))"
        Go through every single thing it asks for or forbids: names, places, formats, numbers, order, what must stay as it was. For each one, is there a tool result AFTER your last change that shows it is right? What you meant to do, or a command that only ran without an error, is no proof. Rules in a file the request points to, such as a README, count as asked, each of them: tests that pass only prove what they test, so try every rule they leave out yourself, also where two rules meet, such as a limit and an exception. Look out for total rows, near-duplicates, odd names, cut-off lists, later text that changes earlier text, and sums: do the parts add up to the whole, and does what some get back equal what the others pay? When you name the cheapest, the most or the last, hold it against every other number once more.\(bad.isEmpty ? "" : "\nThese steps failed, and nothing after them shows that the same thing worked: " + bad.joined(separator: "; "))
        If something is wrong, missing or not proven, call tools now to look and put it right. If everything is proven and that answer is right as it stands, reply with only: OK. If anything in it has to change, write the whole new answer.)
        """
    }
    /// Tools that only look. Anything else may have made the change he speaks of.
    private static let looks: Set<String> = ["read_file", "search_files", "list_folder", "find_files", "notes_todo", "web_search", "read_page", "gather", "look_at_screen", "open_apps", "agents", "calendar_events", "find_contact", "mac_status", "browser_page", "browser_tabs", "read_clipboard", "connections", "scroll", "point_out", "schedules", "start_research"]
    static func made(_ d: Did) -> Bool {
        if looks.contains(d.name) || ["Nothing ", "The arguments were not", Tools.no, Outside.no, Tools.settings, Tools.locked].contains(where: d.result.hasPrefix) { return false }
        // The file tools say so when it worked. Any other answer of theirs is a refusal or a failure.
        if ["write_file", "write_sheet", "write_slides", "write_document", "edit_file", "move_file", "trash_file", "notes_done"].contains(d.name) { return ["Saved ", "Added to ", "Changed ", "Moved to ", "It's in the Trash"].contains(where: d.result.hasPrefix) }
        guard d.name == "run_command", let c = Args(d.args)?.body("command") else { return true }
        // A command that only reads: every program in it does, and nothing goes into a file.
        if c.replacing(regex: "\\d?>\\s*/dev/null|2>&1", with: "").contains(">") || c.groups("\\bsed\\s+-[a-zA-Z]*i|\\s-(?:delete|exec\\w*)\\b") != nil { return true }
        return !c.components(separatedBy: CharacterSet(charactersIn: ";|&\n")).map(\.trimmed).filter { !$0.isEmpty }.allSatisfy { $0.groups("^(?:cat|grep|rg|ls|head|tail|wc|diff|cmp|find|sed|awk|cd|echo|pwd|stat|file|sort|uniq|cut|tr|less|nl|test|which|date|jq|od|xxd|du|tree|git (?:status|diff|log|show))\\b") != nil }
    }
    /// The user wants something on this Mac to be different afterwards. Something to write or think up can be an answer in words, so that needs a file or folder in it.
    static func wants(_ asked: String) -> Bool {
        asked.groups("\\b(?:fix|correct|repair|chang|updat|edit|replac|renam|mov|delet|remov|tidy|clean|sort|install|sav|add)\\w*\\b") != nil && asked.groups("^\\W*(?:how|what|why|when|where|who|which|is|are|was|does|did|has|have)\\b") == nil || asked.groups("[/~][^\\s]+[\\s\\S]*\\b(?:writ|creat|mak|build|put)\\w*|\\b(?:writ|creat|mak|build|put)\\w*[\\s\\S]*[/~][^\\s]+") != nil
    }
    /// "Fixed", "I've changed it", "Done": he says that it is different now.
    static func claims(_ said: String) -> Bool { said.groups("(?:^|[.!\\n]\\s*|\\b(?:i|i['’]ve|i have|it['’]?s|is|are|was|were|has been|have been|all|now)\\s+(?:now |just |also |been )?)(?:done|fixed|corrected|repaired|changed|updated|edited|replaced|renamed|moved|deleted|removed|tidied|cleaned|sorted|installed|saved|added|written|wrote|created|made|built|put|finished)\\b") != nil && said.groups("\\b(?:nothing|not|no|couldn['’]?t|can['’]?t|didn['’]?t|already|without)\\b") == nil }
    /// What the last look at a 3D scene measured as broken: parts in the air, torn off or hidden.
    static func loose(_ did: [Did]) -> String? {
        guard let d = did.last(where: { $0.name == "blender" }) else { return nil }
        let l = d.result.components(separatedBy: "\n").filter { ["- In the air", "- These touched", "- Hidden inside", "- Sinks into", "- Cut off at the edge", "- Leaves the camera", "- The camera does not see"].contains(where: $0.hasPrefix) }; return l.isEmpty ? nil : l.joined(separator: "\n")
    }
    /// They want something in front of their eyes: "show me the comments", "scroll down to the reviews". "Show me how" wants words.
    static func sees(_ asked: String) -> Bool { asked.groups("\\b(?:show me|let me see|scroll|take me|bring me|bring up|jump to|go to)\\b(?! (?:how|what|why|a (?:way|summary|list|plan|draft)|your)\\b)") != nil || opens(asked) }
    static func opens(_ asked: String) -> Bool { asked.groups("(?:^|[,.] ?|\\b(?:and|then|please|you|to|ronin) )open (?:up )?(?:the|a|an|my|this|that|its) ") != nil }
    /// Anything that puts something into view, or is no mere look.
    static func shown(_ d: Did) -> Bool { (!looks.contains(d.name) || ["scroll", "point_out"].contains(d.name)) && !["Nothing ", "Not scrolled", "The arguments were not", Tools.no, Outside.no, Tools.settings, Tools.locked].contains(where: d.result.hasPrefix) }
    /// He looked at the window or page, and only told what is there.
    static func only(_ did: [Did], _ asked: String) -> Bool { did.contains { ["browser_page", "look_at_screen"].contains($0.name) || $0.name == "read_page" && opens(asked) } && !did.contains(where: shown) }
    static let unseen = "(The app: the user has not seen that answer yet. They want to SEE it, and you only read the page: browser_page also gives what is far below, out of sight, so \"it is there already\" is no proof. If it is on this page or in this window, bring it into view now, with scroll {\"to\":\"words of its heading\"}, and say what is in view. If they asked you to open something and you only read it, open it for them now, a page with open_url. If it was a question for you to answer in words, give the answer again.)"
    static let silent = "(The app: you stopped without a word, and the user is waiting. If you can't tell whether it worked, look once with a tool. Then say in one short sentence what is done, or what is missing.)"
    static let unproven = "(The app: the user has not seen that answer yet. It says something was changed, but nothing has been changed since they asked: no file, no window, no setting. If they want a change, make it now with the tools and look at the result. If it isn't needed or can't be done, say that plainly.)"
    static func fine(_ s: String) -> Bool { s.trimmed.groups("^[\"'*(]*ok(?:ay)?[\"'*).!]*$") != nil }

}
