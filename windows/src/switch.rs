//! Which brain does what. You can say it: "switch to Claude 2", "use DeepSeek for this", "use Opus for hard jobs".
//! Understood here and not by a brain, so it works at once, and also when the brain you want to leave is slow or gone.
//! Only names of brains you have count, so "switch to Chrome" still means the window.
use crate::config::{Config, Mind, Strong};
use crate::text::{groups, has, safe, swap};

#[derive(Debug, Clone, PartialEq)]
pub enum Wish {
    /// `job`: what is to be done, empty when that was all. `once`: only for this job. `always`: tomorrow too.
    To { who: Vec<Mind>, job: String, once: bool, always: bool },
    /// This one does all the coding from now on, or all the long jobs.
    Hard(Vec<Mind>, Job),
    /// The usual one again.
    Back,
    /// Another one, but which?
    Any,
    /// No brain has this name.
    None(String),
}
/// Why a job goes to a stronger brain.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Job {
    Code,
    Long,
    /// He tried and it didn't work. Who does the long jobs does these.
    Stuck,
}
impl Job {
    pub fn of(s: &str) -> Job {
        match s.trim().to_lowercase().as_str() {
            "code" => Job::Code,
            "stuck" => Job::Stuck,
            _ => Job::Long,
        }
    }
    pub fn says(self) -> &'static str {
        match self {
            Job::Code => "This is a programming job.",
            Job::Long => "This is a long job.",
            Job::Stuck => "I am stuck on this.",
        }
    }
    pub fn why(self) -> &'static str {
        match self {
            Job::Code => "it is programming",
            Job::Long => "it is a long job",
            Job::Stuck => "it was stuck",
        }
    }
    /// As it is said in the settings: "use Claude 2 for programming".
    pub fn kind(self) -> &'static str {
        if self == Job::Code { "programming" } else { "long jobs" }
    }
    pub fn who(self, c: &Config) -> &Strong {
        if self == Job::Code { &c.coding } else { &c.long }
    }
    pub fn set(self, c: &mut Config, s: Strong) {
        *(if self == Job::Code { &mut c.coding } else { &mut c.long }) = s;
    }
}
const PRE: &str = r"^(?:(?:ok|okay|hey|please|now|ronin|so|then|and|no|actually|just|(?:can|could|will|would),? you|(?:can|could),? (?:i|we)|let['’]?s|i want(?: you)? to)[,. ]+)*";
const POST: &str = r"(?: (?:model|brain|again|now|please|instead|from now on|for now|always|by default|as (?:the |my )?default|for good|permanently))*";
const NAME: &str = r"(.{2,40}?)";
const JOB: &str = r"(?:[.!?]*$|\s*[,.:;]\s+(?:and |then )?([\s\S]+)$| (?:to|and|then) ([\s\S]+)$)";
/// Claude's models by their family. A login or a key for Claude can use each of them.
const CLAUDE: [(&str, &str); 4] = [("haiku", "claude-haiku-5-5"), ("sonnet", "claude-sonnet-5-6"), ("opus", "claude-opus-5-6"), ("fable", "claude-fable-5-2")];
fn anthropic(m: &Mind) -> bool {
    m.kind == "claude" || m.kind == "anthropic"
}
/// How a brain is called when it matters which model it uses.
pub fn title(m: &Mind) -> String {
    match CLAUDE.iter().find(|c| anthropic(m) && m.model.contains(c.0)) {
        Some((f, _)) if !m.name.to_lowercase().contains(f) => format!("{} with {}{}", m.name, f[..1].to_uppercase(), &f[1..]),
        _ => m.name.clone(),
    }
}
/// Letters and digits only, with "two" as 2.
fn bare(s: &str) -> String {
    let s = ["one", "two", "three", "four", "five"].iter().enumerate().fold(s.to_lowercase(), |s, (i, w)| swap(&s, &format!(r"\b{w}$"), &(i + 1).to_string()));
    s.chars().filter(|c| c.is_alphanumeric()).collect()
}
/// Whether this name stands in what you said.
pub fn names(said: &str, name: &str) -> bool {
    let n = bare(name);
    n.len() > 2 && bare(said).contains(&n)
}
/// Which of your brains a name can mean. More than one: it fits several.
pub fn find(said: &str, minds: &[Mind]) -> Vec<Mind> {
    let s = swap(&said.trim().to_lowercase(), r"^(?:the|my|your) | (?:model|brain)$", "");
    let b = bare(&s);
    if b.len() < 2 {
        return vec![];
    }
    let same = |b: &str| minds.iter().filter(|m| bare(&m.name) == b || !m.model.is_empty() && bare(&m.model) == b).cloned().collect::<Vec<_>>();
    // "Claude 1" is the first of them, which has no number.
    let whole = Some(same(&b)).filter(|l| !l.is_empty()).unwrap_or_else(|| b.strip_suffix('1').map_or(vec![], same));
    if whole.len() == 1 || !whole.is_empty() && whole.iter().all(|m| bare(&m.name) == b) {
        return whole;
    }
    // "Opus", "Claude 2 with Haiku", "Sonnet on Claude 2": a model of a login or key you have.
    if let Some(g) = groups(&s, r"^(?:(.+?),? (?:with|and|using) )?(?:claude )?(haiku|sonnet|opus|fable)(?: \d(?:[. ]\d)?)?(?: (?:on|with|in|from) (.+))?$") {
        let on = [&g[1], &g[3]].into_iter().find(|x| !x.is_empty());
        let of = on.map_or_else(|| minds.to_vec(), |n| find(n, minds));
        let Some(id) = CLAUDE.iter().find(|c| c.0 == g[2]).map(|c| c.1) else { return vec![] };
        // One that uses it already comes first, and nobody is asked which account.
        let l: Vec<&Mind> = of.iter().filter(|m| anthropic(m)).collect();
        return l.iter().find(|m| m.model.contains(&g[2])).map(|m| vec![(**m).clone()]).unwrap_or_else(|| l.first().map(|m| Mind { model: id.into(), ..(**m).clone() }).into_iter().collect());
    }
    if b.len() < 3 {
        return vec![];
    }
    let of = |m: &Mind| {
        let by = if m.kind == "chatgpt" { "chatgpt codex openai".to_string() } else if anthropic(m) { "claude anthropic".into() } else { crate::address::host(&m.url).to_string() };
        [&m.name, &m.model, &by].iter().any(|x| bare(x).contains(&b))
    };
    minds.iter().filter(|m| of(m)).cloned().collect()
}
/// A wish for another brain in what you said. None: it is about something else.
pub fn hear(t: &str, minds: &[Mind]) -> Option<Wish> {
    let t = t.trim();
    if t.len() > 4000 || !has(t, r"\b(?:switch|change|use|using|with|take|try|set|ask|let|go on|work)\b") {
        return None;
    }
    let always = has(t, r"\b(?:default|always|from now on|permanently|for good)\b");
    let tail = |g: &[String]| g.iter().rev().take(2).find(|x| !x.trim().is_empty()).map_or(String::new(), |x| x.trim().to_string());
    let to = |name: &str, job: String, once: bool| Some(find(name, minds)).filter(|l| !l.is_empty()).map(|who| Wish::To { who, job, once, always: always && !once });
    for (job, what) in [(Job::Code, r"(?:coding|code|programming)(?: jobs?| tasks?| work| things)?"), (Job::Long, r"(?:long|longer|big|bigger|hard|harder|difficult|heavy|large)(?: jobs?| tasks?| work| things| ones)")] {
        if let Some(g) = groups(t, &format!(r"{PRE}(?:use|take|switch to|set) {NAME} (?:model )?(?:for|to do) (?:all |any |my |the )*{what}(?: from now on| always| please)*[.!]?$")) {
            if let Some(l) = Some(find(&g[1], minds)).filter(|l| !l.is_empty()) {
                return Some(Wish::Hard(l, job));
            }
        }
    }
    if has(t, &format!(r"{PRE}(?:switch|change) back(?: to (?:normal|the (?:usual|normal|old|first)(?: one| model| brain)?))?[.! ]*$")) {
        return Some(Wish::Back);
    }
    if has(t, &format!(r"{PRE}(?:switch|change)(?: (?:the|your|to|a|another|different|other))* (?:model|brain)s?(?: please)?[.!? ]*$")) {
        return Some(Wish::Any);
    }
    // "switch to Claude 2 and fix the tests": from now on. "use DeepSeek to read my mail": for this one.
    if let Some(g) = groups(t, &format!(r"{PRE}(?:switch|change)(?: (?:back|over|the|your|my|default|usual|model|brain))* (?:to|into) {NAME}{POST}{JOB}")) {
        if let Some(w) = to(&g[1], tail(&g[2..]), false) {
            return Some(w);
        }
        if has(t, r"^[^,.:;]*\b(?:model|brain)\b") {
            return Some(Wish::None(g[1].clone()));
        }
    }
    if let Some(g) = groups(t, &format!(r"{PRE}(?:use|take|try|continue with|go on with|work with) {NAME}{POST}(?: for (?:this|it|that)(?: one| job| task)?)?{JOB}")) {
        let job = tail(&g[2..]);
        let once = !job.is_empty();
        if let Some(w) = to(&g[1], job, once) {
            return Some(w);
        }
    }
    // Longest name first, or "Claude 2" would be Claude with a job that begins with 2.
    let mut names: Vec<String> = minds.iter().map(|m| safe(&m.name)).chain(CLAUDE.iter().map(|c| c.0.into())).collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    if let Some(g) = groups(t, &format!(r"{PRE}(?:ask|let) ({}) (?!code\b|app\b|desktop\b)([\s\S]{{4,}})$", names.join("|"))) {
        if let Some(w) = to(&g[1], g[2].trim().into(), true) {
            return Some(w);
        }
    }
    let g = groups(t, &format!(r"^([\s\S]+?)[,.;]? (?:use|using|with) {NAME} for (?:this|it|that)(?: one| job| task)?(?: please)?[.!]?$"))
        .or_else(|| groups(t, &format!(r"^([\s\S]+?)[,.;] ?(?:and |but |please )*use {NAME}(?: please)?[.!]?$")))?;
    to(&g[2], g[1].trim().into(), true)
}

/// How much a model can take on: 1 single questions, 3 everyday work, 4 long jobs and programming, 5 the hardest ones. The first line that fits counts; one that isn't here is a 3.
const LEVELS: [(u8, &str); 5] = [
    (1, r"(?:^|[^\d.])[0-4](?:\.\d+)?b\b"),
    (2, r"(?:^|[^\d.])(?:[5-9]|1\d)b\b"),
    (3, r"\b(?:haiku|flash|mini|nano|luna|lite|small|air)\b"),
    (5, r"\b(?:opus|fable)\b|gpt-?5|\bpro\b"),
    (4, r"\b(?:sonnet|codex|chatgpt|deepseek|kimi|glm|coder|large|max|plus)\b"),
];
pub fn level(m: &Mind) -> u8 {
    let n = if m.model.is_empty() { &m.kind } else { &m.model };
    LEVELS.iter().find(|l| has(n, l.1)).map_or(3, |l| l.0)
}
/// The one a hard job can go to, and whether you have settled that already. None: this one does it all.
pub fn stronger(m: &Mind, c: &Config, job: Job) -> Option<(Mind, bool)> {
    let other = |x: &Mind| x.name != m.name || x.model != m.model;
    match job.who(c) {
        Strong::Never => None,
        Strong::One { name, model } => c.minds.iter().find(|x| x.name == *name).map(|x| Mind { model: model.clone(), ..x.clone() }).filter(other).map(|x| (x, true)),
        Strong::Ask => above(m, c).into_iter().next().map(|x| (x, false)),
    }
}
/// The stronger ones that could take a job over, the best first. The login that answers now stays, so nobody is asked which one.
pub fn above(m: &Mind, c: &Config) -> Vec<Mind> {
    // What stays in your own house is not sent to a company on a guess.
    if crate::quirks::mine(m) || level(m) >= 4 {
        return vec![];
    }
    if anthropic(m) {
        return find(&format!("opus on {}", m.name), std::slice::from_ref(m));
    }
    let mut l: Vec<Mind> = c.minds.iter().filter(|x| !x.off && (x.name != m.name || x.model != m.model) && level(x) >= 4).cloned().collect();
    l.sort_by_key(|x| std::cmp::Reverse(level(x)));
    l
}
/// "Opus 5.6"
pub fn model_name(id: &str) -> String {
    match id.strip_prefix("claude-").and_then(|t| t.split_once('-')) {
        Some((f, n)) if !f.is_empty() => format!("{}{} {}", f[..1].to_uppercase(), &f[1..], n.replace('-', ".")),
        _ => id.into(),
    }
}
/// Claude's models to pick from, and what each is called.
pub fn claudes() -> Vec<(String, String)> {
    CLAUDE.iter().map(|c| (c.1.to_string(), format!("{}{}", model_name(c.1), if c.0 == "haiku" { ", fastest" } else { "" }))).collect()
}
/// All there is to choose from, with its title: each brain, and one with each of Claude's models where a login or key has them.
pub fn doors(c: &Config) -> Vec<(String, Mind)> {
    let l = c.minds.iter().filter(|m| !m.off);
    l.flat_map(|m| {
        let more = CLAUDE.iter().filter(|x| anthropic(m) && !m.model.contains(x.0)).map(|x| Mind { model: x.1.into(), ..m.clone() });
        std::iter::once(m.clone()).chain(more).map(|m| (title(&m), m)).collect::<Vec<_>>()
    })
    .collect()
}
/// Whether there is more than one to choose from.
pub fn several(c: &Config) -> bool {
    c.minds.len() > 1 || c.minds.first().is_some_and(anthropic)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn minds() -> Vec<Mind> {
        [("Claude", "login:", "claude-haiku-5-5", "claude"), ("Claude 2", r"login:C:\x", "claude-haiku-5-5", "claude"), ("DeepSeek", "https://api.deepseek.com/v1", "deepseek-flash", "openai"), ("ChatGPT", "login:", "", "chatgpt"), ("Ollama", "http://localhost:11434/v1", "qwen3:4b", "openai")]
            .map(|(n, u, m, k)| Mind { name: n.into(), url: u.into(), model: m.into(), kind: k.into(), ..Default::default() })
            .into()
    }
    fn said(t: &str) -> String {
        let l = |w: Vec<Mind>| w.iter().map(title).collect::<Vec<_>>().join("|");
        match hear(t, &minds()) {
            None => "-".into(),
            Some(Wish::To { who, job, once, always }) => format!("{}{}{}{}", l(who), if once { " once" } else { "" }, if always { " always" } else { "" }, if job.is_empty() { String::new() } else { format!(": {job}") }),
            Some(Wish::Hard(w, j)) => format!("{} {}", if j == Job::Code { "code" } else { "long" }, l(w)),
            Some(w) => format!("{w:?}"),
        }
    }
    #[test]
    fn what_you_say_about_brains() {
        for (t, want) in [
            ("switch to DeepSeek", "DeepSeek"),
            ("Okay, can you switch to deep seek please?", "DeepSeek"),
            ("switch to Claude two", "Claude 2 with Haiku"),
            ("change the model to claude 1", "Claude with Haiku"),
            ("Switch to Claude 2 and fix the tests.\n  One\n  Two", "Claude 2 with Haiku: fix the tests.\n  One\n  Two"),
            ("use opus", "Claude with Opus"),
            ("switch to opus on claude 2", "Claude 2 with Opus"),
            ("use ChatGPT to read my mail", "ChatGPT once: read my mail"),
            ("ask Claude 2 what the capital of Peru is", "Claude 2 with Haiku once: what the capital of Peru is"),
            ("Write a poem about rain, use deepseek", "DeepSeek once: Write a poem about rain"),
            ("sort these files with ollama for this", "Ollama once: sort these files"),
            ("use DeepSeek from now on", "DeepSeek always"),
            ("switch to qwen by default", "Ollama always"),
            ("use opus for hard jobs", "long Claude with Opus"),
            ("use Claude 2 for all my coding", "code Claude 2 with Haiku"),
            ("switch back", "Back"),
            ("change the model", "Any"),
            ("switch to another brain", "Any"),
            ("switch to the gemini model", "None(\"the gemini\")"),
        ] {
            assert_eq!(said(t), want, "{t}");
        }
    }
    #[test]
    fn what_has_nothing_to_do_with_them() {
        for t in ["switch to Chrome", "switch to the next tab", "go back", "use the blue one", "change the volume to 40", "change the title to Report and save it", "open Claude", "ask Tom if he has time", "let me know", "use Word to write a letter", "switch the light off", "try again", "use spaces for this", "take a note: use less salt", "set a timer for 5 minutes", "with a friend for this"] {
            assert_eq!(said(t), "-", "{t}");
        }
    }
    #[test]
    fn a_name_you_said() {
        assert!(names("I'd like deep seek to answer me", "DeepSeek") && !names("read this page", "DeepSeek") && !names("anything", ""));
    }
    #[test]
    fn hard_jobs_go_up_only() {
        let mut c = Config { minds: minds(), ..Default::default() };
        let who = |m: &Mind, c: &Config| stronger(m, c, Job::Long).map(|(x, sure)| (title(&x), sure));
        assert_eq!(who(&c.minds[0], &c), Some(("Claude with Opus".into(), false)));
        // DeepSeek Flash is a small one, and ChatGPT is the first that can take more.
        assert_eq!(who(&c.minds[2], &c), Some(("ChatGPT".into(), false)));
        assert_eq!(who(&c.minds[3], &c), None);
        // Nothing leaves your own computer because of a guess.
        assert_eq!(who(&c.minds[4], &c), None);
        c.long = Strong::One { name: "Claude 2".into(), model: "claude-opus-5-6".into() };
        assert_eq!(who(&c.minds[4], &c), Some(("Claude 2 with Opus".into(), true)));
        assert_eq!(Config::from(&c.json()), c);
        // Coding is a choice of its own.
        assert_eq!(stronger(&c.minds[4], &c, Job::Code), None);
        c.long = Strong::Never;
        assert_eq!(who(&c.minds[0], &c), None);
        assert!(stronger(&c.minds[0], &c, Job::Code).is_some());
        // Kept from before there were two.
        let old = Config::from(&serde_json::json!({"strong": {"name": "Claude 2", "model": "claude-opus-5-6"}}));
        assert!(old.coding == old.long && matches!(old.coding, Strong::One { .. }));
        assert_eq!(model_name("claude-opus-5-6"), "Opus 5.6");
    }
}
