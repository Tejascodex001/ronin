//! A job that runs beside the one at hand: "play that song" and, at the same time, "look for new models on Hugging Face". Each has a brain and a stop of its own.
//! There is one mouse, one keyboard and one question at a time: those they take in turns.
use crate::text::{first, has, swap};

/// What stands before a request.
const POLITE: &str = r"^(?:(?:hey|hi|ok|okay|so|and|also|then|now|please|just|ronin|um|uh|oh|yeah|meanwhile|by the way|at the same time|in the meantime|(?:can|could|will|would) you|i (?:want|need) you to|i(?: also)? want to|let'?s|go(?: ahead)? and|one more thing|another thing)[,. ]+)*";
const VERBS: &str = r"(?:open|search|find|look (?:up|for|into)|google|check|tell me|show me|what|who|when|where|how|which|is there|are there|remind|play|send|write|draft|create|make|set|start|go to|go through|summari[sz]e|read|translate|download|list|close|book|order|add|give me|get me|compare|explain|run|note|turn|delete|remove|move|rename|copy|install|convert|change|save|call|message|mail|count|fix)\b";
const PLACES: &[&str] = &[r"github", r"hugging ?face", r"google(?: (?:docs|drive|maps|sheets|slides))?", r"youtube", r"reddit", r"wikipedia", r"amazon", r"flipkart", r"linkedin", r"twitter", r"instagram", r"facebook", r"netflix", r"spotify", r"whatsapp", r"telegram", r"slack", r"discord", r"gmail", r"mails?", r"emails?", r"inbox", r"calendar", r"notes", r"reminders", r"messages", r"explorer", r"downloads", r"arxiv", r"hacker news", r"stack ?overflow", r"chatgpt", r"claude", r"notion", r"obsidian", r"figma", r"maps", r"web", r"internet", r"online", r"[a-z0-9-]+\.(?:com|org|net|io|ai|dev|in|co)", r"outlook", r"teams"];

/// A request of any kind, not only a word on how the job at hand should go.
pub fn asks(t: &str) -> bool {
    has(t, &format!("{POLITE}{VERBS}"))
}
fn tidy(t: &str) -> String {
    swap(t.trim(), r"^[\s.,;:!?…-]+(?=\S)|[.!?]+$", "").trim().to_string()
}
/// Said while another job runs: does it stand on its own? Only what plainly does. The rest goes to the brain that is at work.
pub fn apart(said: &str, main: &str) -> bool {
    let t = swap(&tidy(said).to_lowercase(), r"\b(?:this|that|the same|next|last) (?:week|month|year|morning|afternoon|evening|weekend|day|time)\b", "today");
    let starts = |rest: &str| has(&t, &format!("{POLITE}{rest}"));
    if t.split_whitespace().count() < 3 || !asks(&t) {
        return false;
    }
    if has(&t, r"\b(?:meanwhile|in the meantime|in (?:the )?background|at the same time|(?:another|a new|a different|a separate|one more) (?:tab|window|job|task)|side job|separately|while (?:you|that|this|it)(?:'s|'re| are| is)?)\b") {
        return true;
    }
    // Words that point back at what is going on there.
    if has(&t, r"\b(?:it|its|that|this|there|here|instead|the same|again|as well|faster|slower|bigger|smaller)\b") {
        return false;
    }
    // "Add a slide", "set it to blue": more of the same work, unless it says where.
    if starts(r"(?:add|make|create|set|turn|write|draft|send|run|start|close|note|delete|remove|move|rename|copy|convert|change|save|count|fix)\b") && !has(&t, r"\b(?:timer|alarm|reminder|calendar|mail|email|whatsapp|slack|telegram|notes?|bluetooth|wi-?fi|dark mode)\b") {
        return false;
    }
    // The place he is on already: more to do there. And a search that names no place is one on the page in front.
    let at: Vec<String> = PLACES.iter().map(|p| format!(r"\b(?:{p})\b")).filter(|p| has(&t, p)).collect();
    if at.iter().any(|p| has(main, p)) {
        return false;
    }
    if at.is_empty() {
        if has(&t, r"\b(?:them|those|these|too|one|ones|first|second|third|next|last|other|others|more)\b") {
            return false;
        }
        if starts(r"(?:search|find|play|look (?:up|for)|open|go to|book|order)\b") && !starts(r"(?:find|look up) (?:out )?(?:who|what|when|where|how|why|whether|if)\b") && !has(&t, r"\b(?:weather|news)\b") {
            return false;
        }
    }
    // "Open the comments", "play the song": mostly a part of the page he is on. "Open the calendar" and "read my mail" are not.
    !starts(r"(?:open|play|close|show me|read|list|add|make|set|run|start|turn|check|go to|summari[sz]e|translate|write) the (?!calendar|weather|news|notes|settings|mail|browser|camera|music|clock|explorer)")
}
/// A few words for the panel.
pub fn name(t: &str) -> String {
    let s = swap(&tidy(t), POLITE, "");
    let w: Vec<&str> = s.split_whitespace().collect();
    let n = if w.len() > 11 { format!("{}…", w[..10].join(" ")) } else { w.join(" ") };
    let n = first(&n, 70);
    let mut c = n.chars();
    c.next().map_or(String::new(), |a| a.to_uppercase().collect::<String>() + c.as_str())
}
/// Goes with the request, so that he keeps to his job.
pub fn note(main: &str) -> String {
    let which = if main.is_empty() { String::new() } else { format!(": \"{}\"", first(main, 200)) };
    format!("\n(The app: this is a job of its own, beside another one that goes on without you{which}. Do only this job, all of it, and don't touch the other's window or page. The user is looking at something else, so stay out of sight: web_search, read_page, files and commands need no window. Use open_url, open_app, click and type_text only when nothing else does it, and always give look_at_screen the name of your window. End with the result in one or two short sentences.)")
}
/// "Stop the GitHub one", "cancel the other job": which of them end. `None` when it means none of them.
pub fn halted(t: &str, on: &[(u64, String)]) -> Option<Vec<u64>> {
    let g = crate::text::groups(t.trim(), r"^(?:(?:ok|okay|please|hey|ronin|can you|and|just)[, ]+)*(?:stop|cancel|end|forget) (?:the |that |my |this )?(.+?)[.!? ]*$").filter(|_| !on.is_empty())?;
    if has(&g[1], r"^(?:other|second|side|background)(?: (?:job|one|task|thing))?s?$") {
        return Some(on.iter().map(|s| s.0).collect());
    }
    let what = g[1].to_lowercase();
    let w: Vec<&str> = what.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 2 && !["the", "job", "one", "task", "search", "about", "for"].contains(w)).collect();
    if w.is_empty() {
        return None;
    }
    on.iter().find(|s| w.iter().all(|w| s.1.to_lowercase().contains(w))).map(|s| vec![s.0])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_stands_on_its_own() {
        let main = "open YouTube and play some lofi";
        for t in ["what's the weather in Bangalore", "find new Swift repos on GitHub", "meanwhile look up flights to Goa", "set a timer for 5 minutes", "tell me who won the match", "search in another tab for red shoes", "open the calendar"] {
            assert!(apart(t, main), "{t}");
        }
        for t in ["play the next one", "make it louder", "open the comments", "search YouTube for jazz", "no, the green one", "skip that", "find red shoes", "add a slide", "yes please do", "what is this", "stop"] {
            assert!(!apart(t, main), "{t}");
        }
    }
    #[test]
    fn names_and_stops() {
        assert_eq!(name("can you please find new models on Hugging Face?"), "Find new models on Hugging Face");
        assert_eq!(name(""), "");
        let on = vec![(1, "Search GitHub for new repos".to_string()), (2, "The weather in Bangalore".to_string())];
        assert_eq!(halted("stop the GitHub one", &on), Some(vec![1]));
        assert_eq!(halted("cancel the weather job", &on), Some(vec![2]));
        assert_eq!(halted("stop the other job", &on), Some(vec![1, 2]));
        for t in ["stop", "stop it", "stop the music", "what about the weather"] {
            assert_eq!(halted(t, &on), None, "{t}");
        }
        assert_eq!(halted("stop the other job", &[]), None);
    }
}
