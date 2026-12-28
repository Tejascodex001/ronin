//! Services with an official address that Ronin may use. No key or client of Ronin's own is in here: where one is needed, you make your own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    /// They let an app introduce itself, so signing in is all there is to it.
    Click,
    /// It only knows apps that were made in its own settings. You make one for yourself, and it stays yours.
    Client,
    Key,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub url: &'static str,
    pub how: How,
    pub steps: &'static [&'static str],
    /// What the button says, and the page it opens.
    pub link: (&'static str, &'static str),
    pub scopes: &'static str,
    /// Services that can share the client you made, such as Google's.
    pub like: &'static str,
    /// It answers strangers too, so it has to be told to ask for a sign-in.
    pub sign: bool,
    /// It wants the whole way back told beforehand, so the port is always the same.
    pub fixed: bool,
    pub copy: &'static str,
}
const NONE: Known = Known { id: "", name: "", about: "", url: "", how: How::Click, steps: &[], link: ("", ""), scopes: "", like: "", sign: false, fixed: false, copy: "" };
/// The port for those.
pub const PORT: u16 = 41_873;
const fn click(id: &'static str, name: &'static str, about: &'static str, url: &'static str) -> Known {
    Known { id, name, about, url, ..NONE }
}
const fn google(id: &'static str, name: &'static str, about: &'static str, url: &'static str, scopes: &'static str) -> Known {
    Known {
        id, name, about, url, scopes, how: How::Client, like: "google-", sign: true,
        steps: &["Open Google's page for personal use. It makes a client that works only for your own Google account.", "Pick or make a project, keep Desktop app as the type, keep \"Use this client for an AI-powered agent\" on, and create it.", "Copy the Client ID and Client Secret to here. The same two work for Gmail, Drive and Calendar, so you do this once."],
        link: ("Open Google's page", "https://console.cloud.google.com/auth/overview/personal?apis=ws,wsmcp,tasksmcp&clientType=desktop&isAgent=true"),
        ..NONE
    }
}
/// Describes the app to Slack, so nobody has to tick fourteen boxes.
const MANIFEST: &str = r#"{
  "display_information": { "name": "Ronin" },
  "oauth_config": {
    "redirect_urls": ["http://127.0.0.1", "http://localhost"],
    "scopes": { "user": ["search:read.public", "search:read.private", "search:read.im", "search:read.mpim", "search:read.files", "search:read.users", "channels:read", "groups:read", "channels:history", "groups:history", "im:history", "mpim:history", "users:read", "chat:write"] },
    "pkce_enabled": true
  },
  "settings": { "is_mcp_enabled": true }
}"#;
pub const ALL: &[Known] = &[
    click("notion", "Notion", "Pages and databases", "https://mcp.notion.com/mcp"),
    click("fastmail", "Fastmail", "Mail, calendar and contacts", "https://api.fastmail.com/mcp"),
    click("todoist", "Todoist", "Tasks and projects", "https://ai.todoist.net/mcp"),
    click("linear", "Linear", "Issues and projects", "https://mcp.linear.app/mcp"),
    click("atlassian", "Atlassian", "Jira and Confluence. A company may have to allow it first", "https://mcp.atlassian.com/v2/mcp"),
    click("airtable", "Airtable", "Tables and records", "https://mcp.airtable.com/mcp"),
    click("clickup", "ClickUp", "Tasks and documents", "https://mcp.clickup.com/mcp"),
    click("monday", "monday.com", "Boards and items. An admin has to allow it first", "https://mcp.monday.com/mcp"),
    click("granola", "Granola", "Meeting notes", "https://mcp.granola.ai/mcp"),
    google("google-gmail", "Gmail", "Read, sort and draft mail", "https://gmailmcp.googleapis.com/mcp/v1", "https://www.googleapis.com/auth/gmail.readonly https://www.googleapis.com/auth/gmail.compose https://www.googleapis.com/auth/gmail.modify"),
    google("google-drive", "Google Drive", "Find and read files, make new ones", "https://drivemcp.googleapis.com/mcp/v1", "https://www.googleapis.com/auth/drive.readonly https://www.googleapis.com/auth/drive.file"),
    google("google-calendar", "Google Calendar", "See and change events", "https://calendarmcp.googleapis.com/mcp/v1", "https://www.googleapis.com/auth/calendar.calendarlist.readonly https://www.googleapis.com/auth/calendar.events.freebusy https://www.googleapis.com/auth/calendar.events.readonly https://www.googleapis.com/auth/calendar.events"),
    Known {
        id: "slack", name: "Slack", about: "Find and send messages", url: "https://mcp.slack.com/mcp", how: How::Client, sign: true,
        steps: &["Press \"Copy the text\", open Slack's app page, and choose to make an app from a manifest, in your workspace.", "Paste the text as the manifest, and create the app. A company may have to allow it first.", "On the page Agents, check that the Slack MCP Server is on.", "On the page Basic Information, copy the Client ID and Client Secret to here."],
        link: ("Open Slack's app page", "https://api.slack.com/apps?new_app=1"),
        scopes: "search:read.public search:read.private search:read.im search:read.mpim search:read.files search:read.users channels:read groups:read channels:history groups:history im:history mpim:history users:read chat:write",
        copy: MANIFEST, ..NONE
    },
    Known {
        id: "asana", name: "Asana", about: "Tasks and projects", url: "https://mcp.asana.com/v2/mcp", how: How::Client, fixed: true,
        steps: &["Open Asana's developer page and make a new MCP app.", "Press \"Copy the text\" and add that as its redirect URL, exactly as it is.", "Under distribution, allow your workspace.", "Copy the client ID and client secret to here."],
        link: ("Open Asana's page", "https://app.asana.com/0/my-apps"), copy: "http://127.0.0.1:41873/callback", ..NONE
    },
    Known {
        id: "github", name: "GitHub", about: "Code, issues and pull requests", url: "https://api.githubcopilot.com/mcp/", how: How::Key,
        steps: &["Open GitHub's page for tokens and make a new one.", "Pick only the repositories and rights he should have, and an end date.", "Copy the token to here."],
        link: ("Open GitHub's page", "https://github.com/settings/personal-access-tokens/new"), ..NONE
    },
    Known {
        id: "zapier", name: "Zapier", about: "Thousands of other apps, through Zapier", url: "https://mcp.zapier.com/api/v1/connect", how: How::Key,
        steps: &["Open Zapier's MCP page, make a server and pick Other as the agent.", "Add the actions he should have.", "Generate a token and copy it to here. Zapier shows it only once."],
        link: ("Open Zapier's page", "https://mcp.zapier.com"), ..NONE
    },
];
/// "connect Notion", "connect to my Google Drive": the service that is meant, when that is all that was said.
pub fn asked(t: &str) -> Option<&'static Known> {
    let g = crate::text::groups(t.trim(), r"^(?:(?:hey |ok(?:ay)? )?ronin,? )?(?:please )?(?:connect|link)(?: yourself)?(?: to| with)?(?: my)? ([\w. ]{2,30}?)(?: please)?[.!]?$")?;
    let n = g[1].to_lowercase();
    ALL.iter().find(|k| k.name.to_lowercase() == n || k.id == n || k.name.to_lowercase().trim_end_matches(".com") == n)
}
#[test]
fn the_list_is_right() {
    for k in ALL {
        assert!(super::road::fine(&url::Url::parse(k.url).unwrap()) && k.url.starts_with("https://"), "{}", k.name);
        assert!(k.how == How::Click || !k.steps.is_empty() && k.link.1.starts_with("https://"), "{}", k.name);
        assert_eq!(ALL.iter().filter(|x| x.id == k.id).count(), 1);
    }
    assert!(serde_json::from_str::<serde_json::Value>(MANIFEST).is_ok() && ALL.iter().find(|k| k.fixed).unwrap().copy.contains(&PORT.to_string()));
    let n = |s: &str| asked(s).map(|k| k.name);
    assert_eq!((n("Connect Notion"), n("connect to my google drive please"), n("ronin, connect monday"), n("connect to the wifi"), n("connect Notion and tell me what is new")), (Some("Notion"), Some("Google Drive"), Some("monday.com"), None, None));
}
