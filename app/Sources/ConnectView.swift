import SwiftUI

/// Services with an official address that Ronin may use. No key or client of Ronin's own is in here: where one is needed, the user makes his own.
struct Known: Identifiable {
    enum How { case click, client, key }
    var id: String, name: String, about: String, url: String, how: How = .click
    var steps: [String] = [], link: (String, String)?, scopes: String?, like: String?, sign = false, fixed = false, copy: String?

    static let all: [Known] = [
        // They let an app introduce itself, so signing in is all there is to it.
        Known(id: "notion", name: "Notion", about: "Pages and databases", url: "https://mcp.notion.com/mcp"),
        Known(id: "fastmail", name: "Fastmail", about: "Mail, calendar and contacts", url: "https://api.fastmail.com/mcp"),
        Known(id: "todoist", name: "Todoist", about: "Tasks and projects", url: "https://ai.todoist.net/mcp"),
        Known(id: "linear", name: "Linear", about: "Issues and projects", url: "https://mcp.linear.app/mcp"),
        Known(id: "atlassian", name: "Atlassian", about: "Jira and Confluence. A company may have to allow it first", url: "https://mcp.atlassian.com/v2/mcp"),
        Known(id: "airtable", name: "Airtable", about: "Tables and records", url: "https://mcp.airtable.com/mcp"),
        Known(id: "clickup", name: "ClickUp", about: "Tasks and documents", url: "https://mcp.clickup.com/mcp"),
        Known(id: "monday", name: "monday.com", about: "Boards and items. An admin has to allow it first", url: "https://mcp.monday.com/mcp"),
        Known(id: "granola", name: "Granola", about: "Meeting notes", url: "https://mcp.granola.ai/mcp"),
        // These only know apps that were made in their own settings. The user makes one for himself, and it stays his.
        google("gmail", "Gmail", "Read, sort and draft mail", "https://gmailmcp.googleapis.com/mcp/v1", ["gmail.readonly", "gmail.compose", "gmail.modify"]),
        google("drive", "Google Drive", "Find and read files, make new ones", "https://drivemcp.googleapis.com/mcp/v1", ["drive.readonly", "drive.file"]),
        google("calendar", "Google Calendar", "See and change events", "https://calendarmcp.googleapis.com/mcp/v1", ["calendar.calendarlist.readonly", "calendar.events.freebusy", "calendar.events.readonly", "calendar.events"]),
        Known(id: "slack", name: "Slack", about: "Find and send messages", url: "https://mcp.slack.com/mcp", how: .client,
              steps: ["Open Slack's app page and choose to make an app from a manifest, in your workspace.", "Paste the text from the button below as the manifest, and create the app. A company may have to allow it first.", "On the page Agents, check that the Slack MCP Server is on.", "On the page Basic Information, copy the Client ID and Client Secret to here."],
              link: ("Open Slack's app page", "https://api.slack.com/apps?new_app=1"), scopes: slack.joined(separator: " "), sign: true, copy: manifest),
        Known(id: "asana", name: "Asana", about: "Tasks and projects", url: "https://mcp.asana.com/v2/mcp", how: .client,
              steps: ["Open Asana's developer page and make a new MCP app.", "Add this as its redirect URL, exactly as it is: PLACE", "Under distribution, allow your workspace.", "Copy the client ID and client secret to here."], link: ("Open Asana's developer page", "https://app.asana.com/0/my-apps"), fixed: true),
        Known(id: "github", name: "GitHub", about: "Code, issues and pull requests", url: "https://api.githubcopilot.com/mcp/", how: .key,
              steps: ["Open GitHub's page for tokens and make a new one.", "Pick only the repositories and rights he should have, and an end date.", "Copy the token to here."], link: ("Open GitHub's page for tokens", "https://github.com/settings/personal-access-tokens/new")),
        Known(id: "zapier", name: "Zapier", about: "Thousands of other apps, through Zapier", url: "https://mcp.zapier.com/api/v1/connect", how: .key,
              steps: ["Open Zapier's MCP page, make a server and pick Other as the agent.", "Add the actions he should have.", "Generate a token and copy it to here. Zapier shows it only once."], link: ("Open Zapier's MCP page", "https://mcp.zapier.com")),
    ]
    private static func google(_ i: String, _ n: String, _ a: String, _ u: String, _ s: [String]) -> Known {
        Known(id: "google-" + i, name: n, about: a, url: u, how: .client,
              steps: ["Open Google's page for personal use. It makes a client that works only for your own Google account.", "Pick or make a project, keep Desktop app as the type, keep \"Use this client for an AI-powered agent\" on, and create it.", "Copy the Client ID and Client Secret to here. The same two work for Gmail, Drive and Calendar, so you do this once."],
              link: ("Open Google's page", "https://console.cloud.google.com/auth/overview/personal?apis=ws,wsmcp,tasksmcp&clientType=desktop&isAgent=true"), scopes: s.map { "https://www.googleapis.com/auth/" + $0 }.joined(separator: " "), like: "google-", sign: true)
    }
    private static let slack = ["search:read.public", "search:read.private", "search:read.im", "search:read.mpim", "search:read.files", "search:read.users", "channels:read", "groups:read", "channels:history", "groups:history", "im:history", "mpim:history", "users:read", "chat:write"]
    /// Describes the app to Slack, so nobody has to tick fourteen boxes.
    private static let manifest = "{\n  \"display_information\": { \"name\": \"Ronin\" },\n  \"oauth_config\": {\n    \"redirect_urls\": [\"http://127.0.0.1\", \"http://localhost\"],\n    \"scopes\": { \"user\": [\(slack.map { "\"\($0)\"" }.joined(separator: ", "))] },\n    \"pkce_enabled\": true\n  },\n  \"settings\": { \"is_mcp_enabled\": true }\n}"
    /// Asana wants the whole address told beforehand, so the port is picked by chance once and then kept.
    static var port: UInt16 { let d = UserDefaults.standard, n = d.integer(forKey: "connectPort"); if (49_152...65_535).contains(n) { return UInt16(n) }; let x = Int.random(in: 49_152...65_535); d.set(x, forKey: "connectPort"); return UInt16(x) }
}

/// The page "Connections" in Settings.
struct ConnectView: View {
    @ObservedObject var c = Connect.shared
    @State var open: String?
    @State private var busy = ""
    @State private var job: Task<Void, Never>?
    @State private var said = ""
    @State private var bad = false
    @State private var sure: String?
    @State private var client = ""
    @State private var pass = ""
    @State private var name = ""
    @State private var place = ""
    @State private var key = ""
    @State private var program = false

    /// What is connected already isn't offered again.
    private func offer(_ click: Bool) -> [Known] { Known.all.filter { k in (k.how == .click) == click && !c.items.contains { $0.kind == k.id } } }

    var body: some View {
        if !busy.isEmpty || !said.isEmpty {
            Section { HStack(alignment: .firstTextBaseline) {
                if busy.isEmpty { Text(said).foregroundStyle(bad ? .red : .primary).textSelection(.enabled); Spacer(); Button("OK") { said = "" } } else { ProgressView().controlSize(.small); Text("Connecting \(busy). If your browser opens, sign in there."); Spacer(); Button("Cancel") { job?.cancel() } } } }
        }
        Section {
            if c.items.isEmpty { Text("Nothing yet, and nothing has to be. He can use every app by clicking.").foregroundStyle(.secondary) }
            ForEach(c.items) { i in
                LabeledContent {
                    HStack {
                        if i.sign { Button("Sign in again") { run(i.name) { try await c.again(i.id, scopes: Known.all.first { $0.id == i.kind }?.scopes); return "\(i.name) is signed in again." } } }
                        if !i.refused.isEmpty { Button("Allow changed tools") { c.allow(i.id); said = "\(i.name): he will ask you about them once more when he needs one."; bad = false } }
                        Button("Disconnect") { sure = i.id }
                    }.disabled(!busy.isEmpty)
                } label: { Text(i.name); Text("\(i.place), \(c.count(i)) tool\(c.count(i) == 1 ? "" : "s")" + (i.sign ? ". Wants a new sign-in" : "")) }
            }
        } header: { Text("Connected") } footer: { foot("With a connection he works faster and more surely than by clicking. What he sends, changes or deletes there counts as serious, see Safety.") }
            .confirmationDialog("Disconnect \(c.items.first { $0.id == sure }?.name ?? "")?", isPresented: Binding { sure != nil } set: { if !$0 { sure = nil } }) {
                Button("Disconnect", role: .destructive) { if let s = sure { run(c.items.first { $0.id == s }?.name ?? "") { try await c.remove(s) } } }
            } message: { Text("Its sign-in is deleted from this Mac.") }
        Section { ForEach(offer(true)) { k in LabeledContent { Button("Connect") { connect(k) }.disabled(!busy.isEmpty).accessibilityLabel("Connect \(k.name)") } label: { Text(k.name); Text(k.about) } }
        } header: { Text("One click") } footer: { foot("Your browser opens the service's own page. You sign in there and choose what he may do. He never sees your password.") }
        Section { ForEach(offer(false)) { setup($0) }
        } header: { Text("With a little setup") } footer: { foot("These only let in apps they know, or want a key. So you make a small app or a key of your own there, once. It is yours; never share it.") }
        Section {
            Picker("It is", selection: $program) { Text("On the web").tag(false); Text("A program on this Mac").tag(true) }
            TextField("Name", text: $name, prompt: Text("My service")); TextField(program ? "Command" : "Address", text: $place, prompt: Text(program ? "npx -y some-server" : "https://example.com/mcp"))
            if !program { SecureField("Key", text: $key, prompt: Text("Only if it gave you one")) }
            HStack { Spacer(); Button("Connect") { own() }.disabled(place.trimmed.isEmpty || !busy.isEmpty) }
        } header: { Text("Add your own") } footer: { foot(program ? "Only add a program you trust: it runs on this Mac and can read your files. Put a key it needs in front, like NAME=value. That is kept in the Keychain too." : "Any service that speaks MCP. Only add one you trust: it sees what he sends it.") }
        Section {} footer: { foot("Sign-ins and keys are kept in the macOS Keychain and go only to the service they belong to. What he reads through a connection goes to the brain that answers you, like everything else he reads.\n\nNot in the list: Microsoft 365, Dropbox and Canva, because they only let in apps they approved, or need a company's admin. He uses those by clicking.") }
    }
    private func setup(_ k: Known) -> some View {
        DisclosureGroup(isExpanded: Binding { open == k.id } set: { open = $0 ? k.id : nil; client = ""; pass = ""; key = "" }) {
            let made = k.like.map { l in c.items.contains { $0.kind.hasPrefix(l) } } ?? false
            if made { Text("You already made a client for Google, so you can leave the two fields empty.").foregroundStyle(.secondary) }
            ForEach(Array(k.steps.enumerated()), id: \.offset) { n, s in Text("\(n + 1). " + s.replacingOccurrences(of: "PLACE", with: "http://127.0.0.1:\(k.fixed ? Known.port : 0)/callback")).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading) }
            HStack { if let l = k.link, let u = URL(string: l.1) { Link(l.0, destination: u) }; Spacer(); if let t = k.copy { Button("Copy the manifest") { NSPasteboard.general.clearContents(); NSPasteboard.general.setString(t, forType: .string) } } }
            if k.how == .key { SecureField("Token", text: $key) } else { TextField("Client ID", text: $client); SecureField("Client secret", text: $pass) }
            HStack { Spacer(); Button("Connect") { connect(k) }.disabled(!busy.isEmpty || (k.how == .key ? key.trimmed.isEmpty : client.trimmed.isEmpty && !made)) }
        } label: { VStack(alignment: .leading, spacing: 2) { Text(k.name); Text(k.about).font(.callout).foregroundStyle(.secondary) } }
    }
    private func foot(_ t: String) -> some View { Text(t).font(.callout).foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .leading) }
    private func connect(_ k: Known) {
        let w = Connect.Wish(kind: k.id, name: k.name, url: k.url, key: k.how == .key ? key : nil, client: k.how == .client ? client : nil, pass: k.how == .client ? pass : nil, scopes: k.scopes, port: k.fixed ? Known.port : nil, sign: k.sign, like: k.like)
        run(k.name) { let i = try await c.add(w); open = nil; client = ""; pass = ""; key = ""; return "\(i.name) is connected. It can do \(c.count(i)) things." }
    }
    private func own() {
        let w = program ? Connect.Wish(name: name, command: place) : Connect.Wish(name: name, url: place, key: key)
        run(name.isEmpty ? "it" : name) { let i = try await c.add(w); name = ""; place = ""; key = ""; return "\(i.name) is connected. It can do \(c.count(i)) things." }
    }
    private func run(_ n: String, _ f: @escaping () async throws -> String) {
        guard busy.isEmpty else { return }; busy = n; said = ""
        job = Task { do { said = try await f(); bad = false } catch { bad = !(error is CancellationError || Task.isCancelled); said = bad ? "\(n): \(error.localizedDescription)" : "Stopped. Nothing was changed." }; busy = ""; NSApp.activate() }
    }
}
