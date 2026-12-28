//! Your day: the calendar with what is still free, new events, changes, people's addresses, and reminders.
//! The calendar is the one in Outlook on this PC, or any that gives out a private link, as Google, Outlook.com and iCloud do.
//! Windows has no list of reminders of its own, so he keeps one, and a note of Windows comes up when one is due.
use crate::desk::Shell;
use crate::ics::{self, Event};
use crate::outlook::{self, stamp};
use crate::plan::{date, days as day_of, moment, words, DAY, MONTHS, NAMES};
use crate::text::{first, groups, has, letters, swap, Args};
use crate::tools::{failed, Hands, NO};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;
use url::Url;

#[derive(Clone, Copy, PartialEq, Debug)]
enum From {
    Outlook,
    Google,
    Link,
}
/// What he was shown last, by number.
#[derive(Default)]
pub struct Shown {
    events: Vec<(Event, From)>,
    open: Vec<Reminder>,
}
type Zone<'a> = &'a dyn Fn(i64) -> i64;

// Words for times.

fn clock(t: i64, zone: Zone) -> String {
    let m = (t + zone(t)).rem_euclid(DAY) / 60;
    let h = m / 60;
    format!("{}:{:02} {}", if h % 12 == 0 { 12 } else { h % 12 }, m % 60, if h < 12 { "AM" } else { "PM" })
}
fn day_name(t: i64, zone: Zone) -> String {
    let n = (t + zone(t)).div_euclid(DAY);
    let (_, m, d) = date(n);
    format!("{} {d} {}", NAMES[(n + 4).rem_euclid(7) as usize], MONTHS[m as usize - 1])
}
/// "2026-12-28 10:00", or only the day. Also whether it was only a day.
fn at(s: &str, zone: Zone) -> Option<(i64, bool)> {
    let g = groups(s.trim(), r"^(\d{4})-(\d\d?)-(\d\d?)(?:[T ](\d\d?):(\d\d)(?::\d\d)?)?$")?;
    let n = |i: usize| g[i].parse::<i64>().unwrap_or(0);
    let d = ((1..=12).contains(&n(2)) && n(1) >= 1970).then(|| day_of(n(1), n(2), n(3))).filter(|d| date(*d) == (n(1), n(2), n(3)))?;
    (n(4) < 24 && n(5) < 60).then(|| (moment(d * DAY + n(4) * 3600 + n(5) * 60, zone), g[4].is_empty()))
}
const WHEN: &str = "I need a start like 2026-12-26 10:00.";

// The calendars.

fn links(s: &dyn Shell) -> Vec<Url> {
    s.key("calendar").unwrap_or_default().lines().filter_map(|l| Url::parse(l.trim()).ok()).collect()
}
fn kind(u: &Url) -> From {
    if u.host_str().is_some_and(|h| h.ends_with("google.com")) { From::Google } else { From::Link }
}
/// The private link of a calendar in what you wrote.
fn link(said: &str) -> Option<Url> {
    let g = groups(said, r"((?:https?|webcal)://[^\s<>]+)")?;
    let u = Url::parse(&swap(g[1].trim_end_matches(['.', ',', ')']), "^webcal://", "https://")).ok()?;
    let theirs = g[1].to_lowercase().starts_with("webcal") || u.path().to_lowercase().ends_with(".ics") || u.path().contains("/calendar/ical/");
    // With a longer wish around it, it is something else.
    (theirs && u.scheme() == "https" && letters(said) - letters(&g[1]) < 90).then_some(u)
}
fn load(web: &crate::web::Web, u: &Url) -> Result<String, String> {
    let t = web.file(u)?;
    if t.contains("BEGIN:VCALENDAR") { Ok(t) } else { Err("That link gives no calendar.".into()) }
}
/// A calendar's link is as good as a password, so it is taken here and no brain ever sees it.
pub fn hear(h: &mut Hands, said: &str) -> Option<String> {
    if has(said, r"^\W*(?:please )?(?:forget|remove|disconnect|delete) (?:my |the )?calendar(?:'s)?(?: links?)?[.!]*$") && !links(&*h.shell).is_empty() {
        return Some(h.shell.set_key("calendar", None).map_or_else(failed, |_| "The link to your calendar is gone from this PC.".into()));
    }
    let u = link(said)?;
    h.front.step("Trying your calendar's link");
    let zone = crate::pc::zone;
    let now = crate::pc::unix();
    let t = match load(h.web(), &u) {
        Ok(t) => t,
        Err(e) => return Some(format!("I could not read a calendar there. {e} Nothing was kept.")),
    };
    let n = ics::read(&t, now, now + 30 * DAY, &zone).len();
    let mut l = links(&*h.shell);
    l.retain(|x| *x != u);
    l.push(u);
    // One entry of Windows' store holds so much.
    let all = l.iter().map(Url::as_str).collect::<Vec<_>>().join("\n");
    if l.len() > 6 || all.len() > 1200 {
        return Some("There are too many calendars. Say \"forget my calendar\" and give me the ones you need again.".into());
    }
    Some(h.shell.set_key("calendar", Some(&all)).map_or_else(failed, |_| format!("Your calendar is connected. It has {} in the next 30 days. The link stays in Windows' own password store, and I took it before any AI saw it. Say \"forget my calendar\" to remove it.", if n == 1 { "one event".into() } else { format!("{n} events") })))
}
/// There is no Outlook to ask. Looked for once, for it takes a moment.
static NONE: AtomicBool = AtomicBool::new(false);
const HOW: &str = "No calendar is connected yet. Tell the user how, in short: in Google Calendar on the web, Settings, pick the calendar, copy \"Secret address in iCal format\"; in Outlook on the web, Settings, Calendar, Shared calendars, publish one and copy the ICS link; in iCloud, share a calendar publicly and copy its link. Then they paste the link into Ronin. Ronin keeps it on this PC and no AI sees it. An Outlook installed on this PC with an account in it works without a link.";
/// Everything between two moments, and what could not be read.
fn events(h: &mut Hands, from: i64, to: i64) -> Result<(Vec<(Event, From)>, Vec<String>), String> {
    let (mut out, mut bad, mut any) = (vec![], vec![], false);
    if !NONE.load(SeqCst) {
        match outlook::read(from, to) {
            Ok(None) => NONE.store(true, SeqCst),
            Ok(Some(l)) => {
                any = true;
                out.extend(l.into_iter().map(|e| (e, From::Outlook)));
            }
            Err(e) => {
                any = true;
                bad.push(e);
            }
        }
    }
    let zone = crate::pc::zone;
    for u in links(&*h.shell) {
        any = true;
        match load(h.web(), &u) {
            Ok(t) => out.extend(ics::read(&t, from, to, &zone).into_iter().map(|e| (e, kind(&u)))),
            Err(e) => bad.push(format!("The calendar of {} could not be read: {e}", u.host_str().unwrap_or("that link"))),
        }
    }
    if !any {
        return Err(HOW.into());
    }
    // The same meeting stands in two calendars when one shows the other.
    let mut seen = std::collections::HashSet::new();
    out.retain(|(e, _)| seen.insert((e.start, e.end, e.title.clone())));
    out.sort_by(|a, b| (a.0.start, &a.0.title).cmp(&(b.0.start, &b.0.title)));
    Ok((out, bad))
}
fn call(e: &Event) -> Option<String> {
    groups(&format!("{} {}", e.place, e.notes), r#"(https://[^\s<>"')]*(?:meet\.google\.com|zoom\.us|teams\.(?:microsoft|live)\.com|webex\.com|whereby\.com|meet\.jit\.si|slack\.com/huddle)[^\s<>"')]*)"#).map(|g| g[1].clone())
}
/// Only what takes your time: not whole days, not what is declined, cancelled or marked as free.
fn busy(e: &Event) -> bool {
    !e.whole && e.busy && !e.cancelled && !e.declined
}
/// The gaps of half an hour or more between nine and six.
fn free(midnight: i64, l: &[(i64, i64)], now: i64, zone: Zone) -> Vec<(i64, i64)> {
    let wall = (midnight + zone(midnight)).div_euclid(DAY) * DAY;
    let (mut a, end) = (moment(wall + 9 * 3600, zone).max(now), moment(wall + 18 * 3600, zone));
    let (mut l, mut out) = (l.to_vec(), vec![]);
    l.sort();
    for (s, e) in l.into_iter().filter(|x| x.0 < end) {
        if s - a >= 1800 {
            out.push((a, s));
        }
        a = a.max(e);
    }
    if end - a >= 1800 {
        out.push((a, end));
    }
    out
}
fn line(e: &Event, most: usize, zone: Zone) -> String {
    let same = (e.start + zone(e.start)).div_euclid(DAY) == (e.end + zone(e.end)).div_euclid(DAY);
    let mut s = if e.whole { "All day".into() } else if same { format!("{} to {}", clock(e.start, zone), clock(e.end, zone)) } else { format!("{} {} to {} {}", day_name(e.start, zone), clock(e.start, zone), day_name(e.end, zone), clock(e.end, zone)) };
    s += &format!(": {}", if e.title.is_empty() { "Untitled" } else { &e.title });
    if !e.place.is_empty() && !e.place.starts_with("http") {
        s += &format!(" | at {}", first(&e.place.replace('\n', ", "), 120));
    }
    if let Some(l) = call(e) {
        s += &format!(" | link {l}");
    }
    if !e.guests.is_empty() {
        s += &format!(" | with {}{}", e.guests.iter().take(most).cloned().collect::<Vec<_>>().join(", "), if e.guests.len() > most { format!(" and {} more", e.guests.len() - most) } else { String::new() });
    }
    for (on, t) in [(e.pending, "not answered yet"), (e.declined, "declined"), (e.repeats, "repeats"), (e.cancelled, "cancelled by its host")] {
        if on {
            s += &format!(" | {t}");
        }
    }
    s
}
fn told(all: &[(Event, From)], shown: &[(Event, From)], from: i64, days: i64, find: &str, now: i64, zone: Zone) -> String {
    let first_day = (from + zone(from)).div_euclid(DAY);
    let today = (now + zone(now)).div_euclid(DAY);
    let mut out = vec![];
    for d in first_day..first_day + days {
        let (a, b) = (moment(d * DAY, zone), moment((d + 1) * DAY, zone));
        let l: Vec<(usize, &Event)> = shown.iter().map(|x| &x.0).enumerate().filter(|(_, e)| e.start < b && (e.end > a || e.start >= a)).collect();
        if l.is_empty() && (!find.is_empty() || days > 7) {
            continue;
        }
        let mut s = format!("{}{}{}", day_name(a, zone), if d == today { " (today)" } else if d == today + 1 { " (tomorrow)" } else { "" }, if l.is_empty() { ": nothing" } else { "" });
        for (n, e) in &l {
            s += &format!("\n  [{}] {}", n + 1, line(e, if days > 1 { 4 } else { 10 }, zone));
        }
        for (i, (n, e)) in l.iter().enumerate().filter(|x| busy(x.1 .1)) {
            for (m, _) in l[i + 1..].iter().filter(|(_, f)| busy(f) && f.start < e.end && f.end > e.start) {
                s += &format!("\n  [{}] and [{}] are at the same time", n + 1, m + 1);
            }
        }
        if find.is_empty() && days <= 14 && !l.is_empty() && b > now {
            let hot: Vec<_> = all.iter().map(|x| &x.0).filter(|e| busy(e) && e.start < b && e.end > a).map(|e| (e.start, e.end)).collect();
            let g = free(a, &hot, if d == today { now } else { 0 }, zone);
            s += &format!("\n  Free between 9 and 6: {}", if g.is_empty() { "nothing".into() } else { g.iter().map(|(a, b)| format!("{} to {}", clock(*a, zone), clock(*b, zone))).collect::<Vec<_>>().join(", ") });
        }
        out.push(s);
    }
    if shown.is_empty() {
        return if find.is_empty() { format!("Nothing on the calendar in {}.", if days == 1 { "that day".into() } else { format!("these {days} days") }) } else { format!("No event with \"{find}\" in these {days} days.") };
    }
    out.join("\n") + if days > 7 { "\nDays that are not listed have nothing." } else { "" }
}
pub fn read(h: &mut Hands, a: &Args) -> String {
    h.front.step("Checking your calendar");
    let zone = crate::pc::zone;
    let now = crate::pc::unix();
    let start = if a.text("start").is_empty() { now } else { match at(&a.text("start"), &zone) { Some(t) => t.0, _ => return WHEN.into() } };
    let from = moment((start + zone(start)).div_euclid(DAY) * DAY, &zone);
    let days = a.int("days").unwrap_or(1).clamp(1, 31);
    let to = moment(((from + zone(from)).div_euclid(DAY) + days) * DAY, &zone);
    let (all, bad) = match events(h, from, to) {
        Ok(x) => x,
        Err(e) => return e,
    };
    let find = a.text("find").to_lowercase();
    let mut shown: Vec<_> = all.iter().filter(|(e, _)| find.is_empty() || format!("{} {} {} {}", e.title, e.place, e.notes, e.guests.join(" ")).to_lowercase().contains(&find)).cloned().collect();
    shown.truncate(80);
    let t = told(&all, &shown, from, days, &find, now, &zone);
    h.day.events = shown;
    if bad.is_empty() { t } else { format!("{t}\nNot everything could be read, so say that: {}", bad.join(" ")) }
}
/// What else is at that time.
fn clash(h: &mut Hands, s: i64, e: i64, own: &str) -> String {
    let zone = crate::pc::zone;
    let l: Vec<_> = events(h, s, e).map(|x| x.0).unwrap_or_default().into_iter().map(|x| x.0).filter(|x| busy(x) && x.start < e && x.end > s && !(x.start == s && x.title == own)).take(4).map(|x| format!("{}, {} to {}", x.title, clock(x.start, &zone), clock(x.end, &zone))).collect();
    if l.is_empty() { String::new() } else { format!(" At that time there is also: {}. Tell the user.", l.join("; ")) }
}
fn compact(t: i64, whole: bool) -> String {
    let s = swap(&stamp(t), r"[-:]", "");
    if whole { first(&s, 8).into() } else { format!("{}00", s.replace(' ', "T")) }
}
/// The page of Google with the event filled in, or a file every calendar program can take.
fn filled(e: &Event, often: &str, google: bool) -> Result<Url, String> {
    let when = (compact(e.start, e.whole), compact(e.end, e.whole));
    let rule = if often.is_empty() { String::new() } else { format!("RRULE:FREQ={}", often.to_uppercase()) };
    if google {
        let mut u = Url::parse("https://calendar.google.com/calendar/render?action=TEMPLATE").map_err(|e| e.to_string())?;
        let mut q = u.query_pairs_mut();
        for (k, v) in [("text", &e.title), ("dates", &format!("{}/{}", when.0, when.1)), ("location", &e.place), ("details", &e.notes), ("recur", &rule)] {
            if !v.is_empty() {
                q.append_pair(k, v);
            }
        }
        drop(q);
        return Ok(u);
    }
    let safe = |s: &str| s.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace('\r', "").replace('\n', "\\n");
    let form = if e.whole { ";VALUE=DATE:" } else { ":" };
    let mut t = format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Ronin//EN\r\nBEGIN:VEVENT\r\nUID:{}-{}@ronin\r\nDTSTAMP:{}\r\nDTSTART{form}{}\r\nDTEND{form}{}\r\nSUMMARY:{}\r\n", e.start, crate::pc::unix(), compact(crate::pc::unix(), false), when.0, when.1, safe(&e.title));
    for (k, v) in [("LOCATION", &e.place), ("DESCRIPTION", &e.notes)] {
        if !v.is_empty() {
            t += &format!("{k}:{}\r\n", safe(v));
        }
    }
    if !rule.is_empty() {
        t += &format!("{rule}\r\n");
    }
    let f = std::env::temp_dir().join("New event.ics");
    std::fs::write(&f, t + "END:VEVENT\r\nEND:VCALENDAR\r\n").map_err(|e| e.to_string())?;
    Url::from_file_path(f).map_err(|_| "No place for the event.".into())
}
pub fn add(h: &mut Hands, a: &Args) -> String {
    let zone = crate::pc::zone;
    let Some((start, whole)) = at(&a.text("start"), &zone) else { return WHEN.into() };
    let (title, often) = (a.text("title"), a.text("repeats").to_lowercase());
    if title.is_empty() {
        return "I need a title.".into();
    }
    if !often.is_empty() && !["daily", "weekly", "monthly", "yearly"].contains(&&often[..]) {
        return "repeats has to be daily, weekly, monthly or yearly.".into();
    }
    let m = a.int("minutes").unwrap_or(60).clamp(5, 20_160);
    let end = if whole { moment((start + zone(start)).div_euclid(DAY) * DAY + DAY, &zone) } else { start + m * 60 };
    let e = Event { title: title.clone(), start, end, whole, place: a.text("place"), notes: a.body("notes"), ..Default::default() };
    let when = if whole { format!("{}, the whole day", day_name(start, &zone)) } else { format!("{}, {} to {}", day_name(start, &zone), clock(start, &zone), clock(end, &zone)) };
    let l = links(&*h.shell);
    if !NONE.load(SeqCst) && outlook::here() {
        if !h.front.confirm("Add this to your calendar?", &format!("{title}\n{when}{}{}", if often.is_empty() { String::new() } else { format!(", {often}") }, if e.place.is_empty() { String::new() } else { format!("\n{}", e.place) }), false) {
            return NO.into();
        }
        h.front.step("Adding to your calendar");
        return match outlook::add(json!({"title": title, "start": stamp(start), "minutes": m, "whole": whole, "place": e.place, "notes": e.notes, "repeats": often})) {
            Ok(Some(_)) => format!("Added to the calendar in Outlook: {title}, {when}.{}", if whole { String::new() } else { clash(h, start, end, &title) }),
            Ok(None) => failed("Outlook did not take it.".into()),
            Err(e) => failed(e),
        };
    }
    // A link is only for reading. The user puts it in with one press.
    let google = l.is_empty() || l.iter().any(|u| kind(u) == From::Google);
    let u = match filled(&e, &often, google) {
        Ok(u) => u,
        Err(e) => return failed(e),
    };
    h.front.step("Filling in the event");
    let r = if google { h.shell.open_url(u.as_str()) } else { h.shell.open_file(&u.to_file_path().unwrap_or_default()) };
    let other = if whole || l.is_empty() { String::new() } else { clash(h, start, end, &title) };
    r.map_or_else(failed, |_| format!("{title}, {when}, is filled in and open on the screen. It is not on the calendar yet: the user presses Save there.{other}"))
}
/// A number alone could be of an older list, so the words have to fit too.
fn same(a: &str, b: &str) -> bool {
    let f = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let (x, y) = (f(a), f(b));
    x == y || letters(&y) >= 4 && x.starts_with(&y)
}
pub fn change(h: &mut Hands, a: &Args) -> String {
    let zone = crate::pc::zone;
    let Some((e, from)) = a.int("number").and_then(|n| h.day.events.get(usize::try_from(n).ok()?.checked_sub(1)?)).cloned() else { return "Nothing was changed: there is no such number. Call calendar_events first.".into() };
    let was = if e.title.is_empty() { "Untitled".to_string() } else { e.title.clone() };
    if !same(&was, &a.text("title")) {
        return format!("Nothing was changed: that number is \"{was}\", not \"{}\". Call calendar_events again.", a.text("title"));
    }
    if from != From::Outlook {
        let (y, m, d) = date((e.start + zone(e.start)).div_euclid(DAY));
        return format!("Nothing was changed: through its link this calendar can only be read. {}", if from == From::Google { format!("Open https://calendar.google.com/calendar/r/day/{y}/{m}/{d} with open_url and do it there with clicks, as the user would.") } else { "Do it in the program or on the page of the calendar, as the user would.".into() });
    }
    let (off, all) = (a.yes("cancel"), a.yes("all") && e.repeats);
    if !e.by.is_empty() && !off {
        return format!("Nothing was changed: {} made this event, so only they can move it. The user can ask them, or decline it.", e.by);
    }
    let (mut ask, mut says) = (json!({"id": e.id, "was": stamp(e.start), "all": all, "cancel": off}), vec![]);
    if !a.text("start").is_empty() {
        let Some((t, _)) = at(&a.text("start"), &zone) else { return WHEN.into() };
        ask["start"] = json!(stamp(t));
        says.push(format!("to {} {}", day_name(t, &zone), clock(t, &zone)));
    }
    if let Some(m) = a.int("minutes") {
        if !(5..=20_160).contains(&m) {
            return "The length has to be between 5 and 20160 minutes.".into();
        }
        ask["minutes"] = json!(m);
        says.push(format!("{m} minutes long"));
    }
    for (k, w) in [("name", "called"), ("place", "at")] {
        if !a.text(k).is_empty() {
            ask[k] = json!(a.text(k));
            says.push(format!("{w} {}", a.text(k)));
        }
    }
    if says.is_empty() && !off {
        return "Nothing was changed: say what should be different.".into();
    }
    let who = if e.guests.is_empty() { String::new() } else { format!("\n\nWith {}. They get a message about it.", e.guests.iter().take(6).cloned().collect::<Vec<_>>().join(", ")) };
    let which = if !e.repeats { "" } else if all { "\nAll of them, past ones too" } else { "\nOnly this one" };
    let when = format!("{} {}", day_name(e.start, &zone), clock(e.start, &zone));
    if !h.front.confirm(&format!("{} {was}?", if off { "Cancel" } else { "Change" }), &format!("{when}{}{which}{who}", if off { String::new() } else { format!("\n{}", says.join(", ")) }), off || !e.guests.is_empty()) {
        return NO.into();
    }
    h.front.step(&format!("{} {was}", if off { "Cancelling" } else { "Changing" }));
    let which = which.replace('\n', " ");
    match outlook::change(ask) {
        Err(e) => format!("Nothing was changed: {e}"),
        Ok(None) => format!("Taken off the calendar: {was}, {when}.{which}"),
        Ok(Some(n)) => format!("Changed: {}, {}, {} to {}.{which}{}", n.title, day_name(n.start, &zone), clock(n.start, &zone), clock(n.end, &zone), if n.whole { String::new() } else { clash(h, n.start, n.end, &n.title) }),
    }
}
pub fn contact(h: &mut Hands, a: &Args) -> String {
    let name = a.text("name");
    if letters(&name) < 2 {
        return "I need a name.".into();
    }
    h.front.step("Looking in your contacts");
    match if NONE.load(SeqCst) { Ok(None) } else { outlook::people(&name) } {
        Err(e) => failed(e),
        Ok(None) => {
            NONE.store(true, SeqCst);
            "There are no contacts to look in: that needs an Outlook installed on this PC with an account in it. The address may be in the user's mail or in a file; otherwise ask them. Never guess one.".into()
        }
        Ok(Some(l)) if l.is_empty() => format!("Nobody called \"{name}\" is in the contacts. Their address may be in the user's mail."),
        Ok(Some(l)) => {
            let t = l.iter().map(|p| [vec![p.name.clone(), p.work.clone()], p.mail.clone(), p.phone.clone()].concat().into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" | ")).collect::<Vec<_>>().join("\n");
            if l.len() > 1 { format!("{t}\nMore than one fits. If it isn't clear who is meant, ask.") } else { t }
        }
    }
}

// Reminders.

#[derive(Clone, Debug, PartialEq)]
pub struct Reminder {
    id: u64,
    text: String,
    at: Option<i64>,
    /// Its note has been shown.
    told: bool,
}
struct List {
    file: PathBuf,
}
static ONE: Mutex<()> = Mutex::new(());
static BELL: Condvar = Condvar::new();
fn alone() -> MutexGuard<'static, ()> {
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}
impl List {
    fn own() -> List {
        List { file: crate::config::dir().join("reminders.json") }
    }
    fn read(&self) -> Vec<Reminder> {
        let l: Vec<Value> = std::fs::read(&self.file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let mut l: Vec<_> = l.iter().filter_map(|v| Some(Reminder { id: v["id"].as_u64()?, text: v["text"].as_str()?.into(), at: v["at"].as_i64(), told: v["told"] == true })).collect();
        l.sort_by_key(|r| (r.at.unwrap_or(i64::MAX), r.id));
        l
    }
    fn write(&self, l: &[Reminder]) -> Result<(), String> {
        let l: Vec<_> = l.iter().map(|r| json!({"id": r.id, "text": r.text, "at": r.at, "told": r.told})).collect();
        let new = self.file.with_extension("new");
        let _ = std::fs::create_dir_all(self.file.parent().unwrap_or(&self.file));
        std::fs::write(&new, serde_json::to_string_pretty(&l).unwrap_or_default()).and_then(|_| std::fs::rename(&new, &self.file)).map_err(|e| format!("The reminders could not be saved: {e}"))?;
        BELL.notify_all();
        Ok(())
    }
    fn change<T>(&self, f: impl FnOnce(&mut Vec<Reminder>) -> T) -> Result<T, String> {
        let _one = alone();
        let mut l = self.read();
        let r = f(&mut l);
        self.write(&l).map(|_| r)
    }
    fn add(&self, text: &str, at: Option<i64>) -> Result<(), String> {
        self.change(|l| l.push(Reminder { id: l.iter().map(|r| r.id).max().unwrap_or(0) + 1, text: text.into(), at, told: false }))
    }
    /// Those whose time has come and that were not shown yet. They count as shown from now on.
    fn due(&self, now: i64) -> Vec<Reminder> {
        let l = self.read();
        if !l.iter().any(|r| !r.told && r.at.is_some_and(|t| t <= now)) {
            return vec![];
        }
        self.change(|l| {
            let mut out = vec![];
            for r in l.iter_mut().filter(|r| !r.told && r.at.is_some_and(|t| t <= now)) {
                r.told = true;
                out.push(r.clone());
            }
            out
        })
        .unwrap_or_default()
    }
    fn press(&self, r: &Reminder, n: usize, now: i64, zone: Zone) {
        let _ = self.change(|l| match n {
            0 => l.retain(|x| x.id != r.id || x.text != r.text),
            _ => {
                let w = now + zone(now);
                // Tomorrow at the time it had, or the same time as now.
                let tomorrow = (w.div_euclid(DAY) + 1) * DAY + r.at.map_or(w, |t| t + zone(t)).rem_euclid(DAY);
                l.iter_mut().filter(|x| x.id == r.id).for_each(|x| (x.at, x.told) = (Some(if n == 1 { now + 600 } else { moment(tomorrow, zone) }), false));
            }
        });
    }
}
/// Shows a note when one is due. Sleeps without any work while there is none.
pub fn ring(shell: Arc<dyn Shell>) {
    let _ = std::thread::Builder::new().name("reminders".into()).stack_size(256 << 10).spawn(move || loop {
        let zone = crate::pc::zone;
        let now = crate::pc::unix();
        for r in List::own().due(now) {
            let late = r.at.is_some_and(|t| now - t > 180);
            let (sh, x) = (shell.clone(), r.clone());
            shell.note(&r.text, &format!("Reminder{}", if late { format!(", it was due {}", r.at.map_or(String::new(), |t| past(t, now, &zone))) } else { String::new() }), &["Done", "In 10 minutes", "Tomorrow"], true, Box::new(move |n| match n {
                Some(n) => List::own().press(&x, n, crate::pc::unix(), &crate::pc::zone),
                None => sh.panel(),
            }));
        }
        let g = alone();
        let next = List::own().read().into_iter().filter(|r| !r.told).filter_map(|r| r.at).min();
        // The clock may be set, and the PC may sleep, so with one ahead he looks again now and then.
        let wait = next.map_or(Duration::from_secs(86_400), |t| Duration::from_secs((t - crate::pc::unix()).clamp(0, 30) as u64));
        drop(BELL.wait_timeout(g, wait.max(Duration::from_millis(200))));
    });
}
fn past(t: i64, now: i64, zone: Zone) -> String {
    let (d, n) = ((t + zone(t)).div_euclid(DAY), (now + zone(now)).div_euclid(DAY));
    let on = match n - d { 0 => "today".into(), 1 => "yesterday".into(), _ => day_name(t, zone) };
    format!("{on} at {}", clock(t, zone))
}
fn due(t: i64, now: i64, zone: Zone) -> String {
    if t < now { format!("{} (late)", past(t, now, zone)) } else { words(t, now, zone) }
}
pub fn remind(h: &mut Hands, a: &Args) -> String {
    let zone = crate::pc::zone;
    let now = crate::pc::unix();
    let (text, when) = (a.text("text"), a.text("at"));
    if text.is_empty() {
        return "I need to know what for.".into();
    }
    let t = match at(&when, &zone) {
        // Only a day: in the morning of it.
        Some((t, true)) => Some(moment((t + zone(t)).div_euclid(DAY) * DAY + 9 * 3600, &zone)),
        Some((t, _)) => Some(t),
        None if when.is_empty() => None,
        None => return "I need a time like 2026-12-26 10:00.".into(),
    };
    if t.is_some_and(|t| t <= now) {
        return "Nothing was added: that time has already passed.".into();
    }
    h.front.step("Adding a reminder");
    List::own().add(&text, t).map_or_else(failed, |_| t.map_or(format!("Added to your reminders: {text}."), |t| format!("I'll remind the user {}: {text}. It comes up as a note while Ronin is open; if it was closed, as soon as it opens.", words(t, now, &zone))))
}
pub fn reminders(h: &mut Hands, a: &Args) -> String {
    let zone = crate::pc::zone;
    let now = crate::pc::unix();
    let l = a.list("done");
    if !l.is_empty() {
        let (mut hit, mut bad) = (vec![], vec![]);
        for x in l.into_iter().map(Args) {
            match x.int("number").and_then(|n| h.day.open.get(usize::try_from(n).ok()?.checked_sub(1)?)).filter(|r| same(&r.text, &x.text("text"))) {
                Some(r) => hit.push(r.clone()),
                _ => bad.push(format!("\"{}\"", x.text("text"))),
            }
        }
        if !bad.is_empty() {
            return format!("Nothing was ticked: {} is not in the last list under that number. Read them first.", bad.join(", "));
        }
        let names: Vec<_> = hit.iter().map(|r| r.text.clone()).collect();
        if !h.front.confirm(&if hit.len() == 1 { "Tick off this reminder?".to_string() } else { format!("Tick off these {} reminders?", hit.len()) }, &names.join("\n"), false) {
            return NO.into();
        }
        h.front.step("Ticking off");
        return List::own().change(|l| l.retain(|r| !hit.iter().any(|x| x.id == r.id && x.text == r.text))).map_or_else(failed, |_| format!("Ticked off: {}.", names.join("; ")));
    }
    h.front.step("Looking at your reminders");
    h.day.open = List::own().read();
    if h.day.open.is_empty() {
        return "No open reminders.".into();
    }
    h.day.open.iter().take(100).enumerate().map(|(i, r)| format!("[{}] {}{}", i + 1, r.text, r.at.map_or(String::new(), |t| format!(" | due {}", due(t, now, &zone))))).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn w(y: i64, m: i64, d: i64, h: i64, min: i64) -> i64 {
        day_of(y, m, d) * DAY + h * 3600 + min * 60 - 3600
    }
    const Z: fn(i64) -> i64 = |_| 3600;
    fn e(title: &str, start: i64, min: i64) -> (Event, From) {
        (Event { title: title.into(), start, end: start + min * 60, busy: true, ..Default::default() }, From::Outlook)
    }
    #[test]
    fn a_week_in_words() {
        let mut l = vec![e("Demo for Meena", w(2031, 3, 3, 11, 0), 45), e("Dentist", w(2031, 3, 3, 11, 30), 60), (Event { whole: true, ..e("Fair", w(2031, 3, 4, 0, 0), 1440).0 }, From::Link), e("Night train", w(2031, 3, 5, 22, 0), 600)];
        (l[0].0.place, l[0].0.notes, l[0].0.guests) = ("Room 2".into(), "Join: https://meet.google.com/abc-defg-hij now".into(), vec!["Ann".into(), "Ravi".into()]);
        l[1].0.repeats = true;
        let t = told(&l, &l, w(2031, 3, 3, 0, 0), 4, "", w(2031, 3, 2, 10, 0), &Z);
        assert_eq!(t, "Monday 3 March (tomorrow)\n  [1] 11:00 AM to 11:45 AM: Demo for Meena | at Room 2 | link https://meet.google.com/abc-defg-hij | with Ann, Ravi\n  [2] 11:30 AM to 12:30 PM: Dentist | repeats\n  [1] and [2] are at the same time\n  Free between 9 and 6: 9:00 AM to 11:00 AM, 12:30 PM to 6:00 PM\nTuesday 4 March\n  [3] All day: Fair\n  Free between 9 and 6: 9:00 AM to 6:00 PM\nWednesday 5 March\n  [4] Wednesday 5 March 10:00 PM to Thursday 6 March 8:00 AM: Night train\n  Free between 9 and 6: 9:00 AM to 6:00 PM\nThursday 6 March\n  [4] Wednesday 5 March 10:00 PM to Thursday 6 March 8:00 AM: Night train\n  Free between 9 and 6: 9:00 AM to 6:00 PM");
        assert_eq!(told(&l, &[], w(2031, 3, 3, 0, 0), 4, "zebra", 0, &Z), "No event with \"zebra\" in these 4 days.");
        // Today only what is left of it counts.
        assert_eq!(free(w(2031, 3, 3, 0, 0), &[(w(2031, 3, 3, 13, 0), w(2031, 3, 3, 17, 45))], w(2031, 3, 3, 12, 0), &Z), [(w(2031, 3, 3, 12, 0), w(2031, 3, 3, 13, 0))]);
    }
    #[test]
    fn links_and_times() {
        let is = |s: &str| link(s).map(|u| u.to_string());
        assert_eq!(is("my calendar: https://calendar.google.com/calendar/ical/me%40example.com/private-abc/basic.ics").as_deref(), Some("https://calendar.google.com/calendar/ical/me%40example.com/private-abc/basic.ics"));
        assert_eq!(is("webcal://p01-caldav.icloud.com/published/2/abc").as_deref(), Some("https://p01-caldav.icloud.com/published/2/abc"));
        assert!(is("open https://example.com/page").is_none() && is("http://example.com/a.ics").is_none());
        assert!(is(&format!("download https://example.com/a.ics {}", "and tell me all the matches of my team in it ".repeat(3))).is_none());
        assert_eq!(at("2031-03-03 11:05", &Z), Some((w(2031, 3, 3, 11, 5), false)));
        assert_eq!(at("2031-03-03", &Z), Some((w(2031, 3, 3, 0, 0), true)));
        assert!(at("2031-02-30", &Z).is_none() && at("tomorrow", &Z).is_none() && at("2031-03-03 25:00", &Z).is_none());
        assert!(same("Call Meena", "call meena!") && same("Call Meena", "Call Me") && !same("Call Meena", "Call Ravi") && !same("Call Meena", "ca"));
    }
    #[test]
    fn a_new_event_for_other_calendars() {
        let e = Event { title: "Lunch, late; ok".into(), start: 1_929_999_960, end: 1_930_003_560, place: "Café 1".into(), notes: "a\nb".into(), ..Default::default() };
        let u = filled(&e, "weekly", true).unwrap();
        let q: std::collections::HashMap<_, _> = u.query_pairs().into_owned().collect();
        assert!(q["text"] == e.title && q["location"] == "Café 1" && q["recur"] == "RRULE:FREQ=WEEKLY" && q["dates"] == format!("{}/{}", compact(e.start, false), compact(e.end, false)));
        let f = filled(&e, "", false).unwrap().to_file_path().unwrap();
        // What he writes he can read again.
        let l = ics::read(&std::fs::read_to_string(&f).unwrap(), e.start - 10, e.end, &crate::pc::zone);
        assert!(l.len() == 1 && (&l[0].title, l[0].start, l[0].end, &l[0].place, &l[0].notes) == (&e.title, e.start, e.end, &e.place, &e.notes), "{l:?}");
        let _ = std::fs::remove_file(f);
    }
    #[test]
    fn reminders_come_once_and_can_wait() {
        let l = List { file: std::env::temp_dir().join(format!("ronin reminders {}/reminders.json", std::process::id())) };
        let now = w(2031, 3, 3, 10, 0);
        l.add("Pay the ZEBRA bill", Some(now - 60)).unwrap();
        l.add("Some day", None).unwrap();
        l.add("Call the LION office", Some(now + 3600)).unwrap();
        assert_eq!(l.read().iter().map(|r| &r.text[..]).collect::<Vec<_>>(), ["Pay the ZEBRA bill", "Call the LION office", "Some day"]);
        let d = l.due(now);
        assert!(d.len() == 1 && d[0].text == "Pay the ZEBRA bill" && l.due(now).is_empty());
        l.press(&d[0], 1, now, &Z);
        assert!(l.due(now + 599).is_empty());
        let d = l.due(now + 600);
        l.press(&d[0], 2, now + 700, &Z);
        assert_eq!(l.read().iter().find(|r| r.id == 1).unwrap().at, Some(now + DAY + 600));
        l.press(&d[0], 0, now, &Z);
        assert_eq!(l.read().len(), 2);
        assert_eq!((due(now - DAY, now, &Z), due(now + DAY, now, &Z)), ("yesterday at 10:00 AM (late)".into(), "tomorrow at 10:00 AM".into()));
        let _ = std::fs::remove_dir_all(l.file.parent().unwrap());
    }
}
