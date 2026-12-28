//! Things without a name, such as icons and spots in a drawing: found by their looks, with the sharp eyes (see `eyes`). What may be pressed is decided in `screen`, as for everything else.
use crate::desk::{Item, Rect};
use crate::text::has;
use crate::tools::Hands;
use crate::{eyes, screen};
use std::collections::HashMap;
use std::sync::atomic::Ordering::SeqCst;
use std::time::Instant;

/// No picture is wider or higher than this.
pub const SIDE: u32 = 1100;
pub const BY_EYE: &str = "Icons and other things without a name: you do not have to recognise them or know where they are. A second model with sharp eyes finds them from your words alone, so just name the thing as the user did: click {\"what\":\"the brush tool\"}, point_out {\"marks\":[{\"what\":\"the eyedropper\"}]}, drag with from_what and to_what. Do that now, without searching for it first. When the job needs two or more clicks, send all of them at once, which is much faster: do_steps {\"steps\":[{\"do\":\"click\",\"what\":\"the brush tool\"},{\"do\":\"click\",\"what\":\"the eye icon beside Boat\"}]}. That also goes through menus, though you can't see them yet: {\"do\":\"click\",\"what\":\"the Add menu\"},{\"do\":\"click\",\"what\":\"the Mesh entry in the menu\"}, because each one is looked for when its turn comes. A shortcut you know for sure is faster still: {\"do\":\"press\",\"keys\":\"shift+a\"}.";
pub const BLIND: &str = "I can't find things by their looks: the pointing model isn't there (Settings, General), the PC is short of memory, or there is no picture of this window. Use a number from the list.";
pub const SAME: &str = "You have this very picture already: nothing in the window has changed since. Don't look again. Do the next step now, or, when the job is done, tell the user so.";

struct Hit {
    at: (i32, i32),
    win: u64,
    when: Instant,
    changed: bool,
}
#[derive(Default)]
pub struct Sight {
    /// The last picture his brain got in this answer.
    pub given: Option<Vec<u8>>,
    /// He worked by looks, so the list won't tell what came of it: the answer brings a new picture.
    pub looked: bool,
    /// The picture in which he found something last.
    pub pic: Option<Vec<u8>>,
    /// The last press that may have opened a box to write in, in a window that draws itself.
    pub poked: Option<(u64, Instant)>,
    /// The last picture of a window: where that stood, and how many of its pixels one on the screen is.
    view: Option<(u64, Rect, f64)>,
    /// Look once, then do them all: the spots of the steps to come, found in one picture.
    plan: Option<(Vec<u8>, HashMap<String, (f64, f64)>)>,
    /// The words of a menu entry that stand nowhere.
    missing: String,
    clicks: Vec<(String, Instant)>,
    /// The last click by looks. A second one on the same spot would switch it back, so he is asked first whether he means it.
    hit: Option<Hit>,
}
impl Sight {
    pub fn done(&mut self) {
        self.plan = None
    }
    pub fn changed(&mut self, yes: bool) {
        if let Some(h) = &mut self.hit {
            h.changed = yes
        }
    }
}
/// How wide and high a PNG is.
pub fn size(p: &[u8]) -> Option<(u32, u32)> {
    let n = |k: usize| Some(u32::from_be_bytes(p.get(k..k + 4)?.try_into().ok()?));
    p.starts_with(b"\x89PNG").then(|| Some((n(16)?, n(20)?)))?.filter(|s| s.0 > 0 && s.1 > 0)
}
/// A picture of this window, also when others cover it.
pub fn shot(h: &mut Hands, id: u64) -> Result<Vec<u8>, String> {
    let d = h.desk()?;
    let p = d.picture(id, SIDE)?;
    if let Some((f, s)) = d.frame(id).ok().zip(size(&p)).filter(|x| x.0 .2 > 0) {
        h.screen.sight.view = Some((id, f, s.0 as f64 / f.2 as f64));
    }
    Ok(p)
}
/// The place on the screen of a spot in the last picture.
pub fn spot(h: &Hands, id: u64, x: i64, y: i64) -> Result<(i32, i32), String> {
    let (_, f, k) = h.screen.sight.view.filter(|v| v.0 == id).ok_or("Take a picture with look_at_screen first, or use a number.")?;
    let (x, y) = ((x as f64 / k) as i32, (y as f64 / k) as i32);
    if x < 0 || y < 0 || x >= f.2 || y >= f.3 { Err("That is outside the window.".into()) } else { Ok((f.0 + x, f.1 + y)) }
}
/// Where a thing is that has no name. The answer comes from a fresh picture, for the window may have changed since the last one.
fn look(h: &mut Hands, id: u64, what: &str) -> Option<(i32, i32)> {
    if !eyes::ready() {
        return None;
    }
    let pic = shot(h, id).ok()?;
    let f = h.desk().ok()?.frame(id).ok()?;
    let stop = h.stop.clone();
    h.screen.sight.missing.clear();
    // The pointing model always answers with a spot, also for something that isn't there. A menu entry is words, and words can be read: when they stand nowhere, the menu isn't open.
    let read = entry(what).map(|e| (h.desk().and_then(|d| d.words(id)).unwrap_or_default(), e)).filter(|r| !r.0.is_empty());
    let at = if let Some((l, e)) = read {
        let l = stands(&l, &e);
        if l.is_empty() {
            h.screen.sight.missing = e;
            return None;
        }
        if l.len() == 1 {
            l[0]
        } else {
            let g = eyes::find(what, &pic, &stop).map(|q| place(f, q));
            let off = |p: &(i32, i32)| g.map_or(0, |g| (p.0 - g.0).pow(2) + (p.1 - g.1).pow(2));
            *l.iter().min_by_key(|p| off(p))?
        }
    } else {
        // Several steps were looked up in one picture. A spot still counts when nothing has changed around it; otherwise it is looked for again.
        let old = h.screen.sight.plan.as_ref().and_then(|(p, l)| l.get(what).copied().filter(|q| calm(p, &pic, *q)));
        place(f, old.or_else(|| eyes::find(what, &pic, &stop))?)
    };
    let s = &mut h.screen.sight;
    (s.looked, s.pic, s.poked) = (true, Some(pic), Some((id, Instant::now())));
    Some(at)
}
fn place(f: Rect, q: (f64, f64)) -> (i32, i32) {
    (f.0 + (q.0 * f.2 as f64) as i32, f.1 + (q.1 * f.3 as f64) as i32)
}
/// The same, or why it can't be found.
pub fn find(h: &mut Hands, id: u64, what: &str) -> Result<(i32, i32), String> {
    h.front.step(&format!("Looking for {what}"));
    look(h, id, what).ok_or_else(|| {
        let m = &h.screen.sight.missing;
        if h.stop.load(SeqCst) {
            "Stopped by the user.".into()
        } else if m.is_empty() {
            BLIND.into()
        } else {
            format!("Not clicked: \"{m}\" stands nowhere in this window now, so its menu isn't open or it is called something else. Open the menu first (a right click needs how right), look at the picture, or take another way.")
        }
    })
}
/// To press it. Not over and over, and not twice on a spot that has just done something.
pub fn aim(h: &mut Hands, id: u64, what: &str) -> Result<(i32, i32), String> {
    let k = what.to_lowercase();
    let s = &mut h.screen.sight;
    s.clicks.retain(|c| c.1.elapsed().as_secs() < 90);
    if s.clicks.iter().filter(|c| c.0 == k).count() >= 3 {
        s.clicks.clear();
        return Err(format!("Not clicked: you clicked \"{what}\" three times already and it didn't get you there. Take another way: the menu bar, a shortcut, a command, or tell the user plainly that it doesn't work."));
    }
    let p = find(h, id, what)?;
    let s = &mut h.screen.sight;
    s.clicks.push((k, Instant::now()));
    if s.hit.as_ref().is_some_and(|h| h.changed && h.win == id && (h.at.0 - p.0).pow(2) + (h.at.1 - p.1).pow(2) < 14 * 14 && h.when.elapsed().as_secs() < 60) {
        (s.hit, s.looked) = (None, false);
        return Err("Not clicked: this is the spot you clicked just before, and the window did change then. A second click could switch it back. If the last picture shows what the user wanted, it is done: say so. If you do mean a second click, ask for it once more.".into());
    }
    s.hit = Some(Hit { at: p, win: id, when: Instant::now(), changed: false });
    Ok(p)
}
/// "the Shade Smooth option in the menu": the words that must be readable. None for icons and everything else that needs no words.
pub fn entry(what: &str) -> Option<String> {
    const KIND: &str = r"(?i:entry|option|command|menu item|menu entry|menu option|item|submenu)\b";
    let real = |p: &str| fancy_regex::Regex::new(p).ok()?.captures(what).ok()?.map(|c| c[1].to_string());
    let l = real(&format!(r#"["“']([^"”']{{2,40}})["”']\s+{KIND}"#)).or_else(|| real(&format!(r"\b([A-Z][\w'’-]*(?: (?:(?:to|as|of|and|from|with|by|in|on) )?[A-Z0-9][\w'’.-]*){{0,5}})\s+{KIND}")))?;
    (l.chars().count() > 1 && !["The", "A", "This", "That"].contains(&&l[..])).then(|| l.strip_prefix("The ").or(l.strip_prefix("A ")).unwrap_or(&l).to_string())
}
/// Where these words stand. A line may hold a shortcut or an arrow beside them; a longer sentence that only has them in it is something else.
fn stands(l: &[(String, Rect)], e: &str) -> Vec<(i32, i32)> {
    let bare = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let k = bare(e);
    let all: Vec<(String, Rect)> = l.iter().map(|(t, r)| (bare(t), *r)).collect();
    let whole = all.iter().any(|a| a.0 == k);
    all.iter().filter(|a| if whole { a.0 == k } else { a.0.contains(&k) && a.0.len() <= k.len() + 8 }).map(|a| (a.1 .0 + a.1 .2 / 2, a.1 .1 + a.1 .3 / 2)).collect()
}
/// Finds the spots of the steps to come in one picture. What only shows once a menu is open is looked for when its turn comes.
pub fn ahead(h: &mut Hands, id: u64, l: &[String]) {
    h.screen.sight.plan = None;
    if l.len() < 2 || !eyes::ready() {
        return;
    }
    let Ok(p) = shot(h, id) else { return };
    let mut d = HashMap::new();
    for w in l {
        if d.contains_key(w) || w != &l[0] && has(w, r"\b(menus?|sub-?menu|entry|option|pop-?up|dialog|drop-?down|that (opens|appears|comes up))\b") {
            continue;
        }
        if h.stop.load(SeqCst) {
            return;
        }
        if let Some(q) = eyes::find(w, &p, &h.stop) {
            d.insert(w.clone(), q);
        }
    }
    h.screen.sight.plan = Some((p, d));
}
/// Whether two pictures show the same around a spot, a thumb's width each way. Small differences, such as a blinking cursor nearby, don't count.
fn calm(a: &[u8], b: &[u8], q: (f64, f64)) -> bool {
    if a == b {
        return true;
    }
    const N: u32 = 48;
    let part = |p: &[u8]| {
        let i = image::load_from_memory(p).ok()?.to_luma8();
        let (w, h) = i.dimensions();
        let (x, y) = ((q.0 * w as f64) as i64 - N as i64 / 2, (q.1 * h as f64) as i64 - N as i64 / 2);
        Some(((w, h), (0..N * N).map(|k| i.get_pixel_checked((x + (k % N) as i64).try_into().unwrap_or(u32::MAX), (y + (k / N) as i64).try_into().unwrap_or(u32::MAX)).map_or(0, |p| p.0[0])).collect::<Vec<u8>>()))
    };
    let (Some(x), Some(y)) = (part(a), part(b)) else { return false };
    x.0 == y.0 && x.1.iter().zip(&y.1).filter(|(a, b)| a.abs_diff(**b) > 24).count() < (N * N / 50) as usize
}
/// What to say about something at a spot: its own name, else the words by which it was found.
pub fn called(own: Option<&Item>, thing: &str) -> String {
    own.map(|i| i.name.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| thing.trim().to_string())
}
/// The named thing at a spot that can be used, or none when there is only a picture there.
pub fn under(l: &crate::desk::Look, (x, y): (i32, i32)) -> Option<Item> {
    let holds = |p: i32, from: i32, long: i32| (from as i64..from as i64 + long as i64).contains(&(p as i64));
    let inside = |i: &&Item| holds(x, i.at.0, i.at.2) && holds(y, i.at.1, i.at.3);
    l.items.iter().filter(inside).filter(|i| i.works || i.writes || i.password || screen::person(&i.name)).min_by_key(|i| i.at.2 as i64 * i.at.3 as i64).cloned()
}
/// What he worked on by its looks: a new picture as soon as the window has changed and stands still.
pub fn after(h: &mut Hands, id: u64) -> Option<Vec<u8>> {
    let before = h.screen.sight.pic.take();
    let mut now: Option<Vec<u8>> = None;
    for _ in 0..5 {
        std::thread::sleep(std::time::Duration::from_millis(if cfg!(test) { 1 } else { 110 }));
        if h.stop.load(SeqCst) {
            return None;
        }
        let Ok(p) = shot(h, id) else { break };
        let done = now.as_ref() == Some(&p) && before.as_ref() != Some(&p);
        now = Some(p);
        if done {
            break;
        }
    }
    if now.is_some() {
        h.screen.sight.changed(now != before)
    }
    now
}
/// The words about a picture that goes to the brain, and which of its ways to point at something it has.
pub fn hint(h: &Hands, p: &[u8]) -> (String, String) {
    let (sees, aims) = (h.eyes, h.aims);
    if aims {
        let s = size(p).map_or(String::new(), |s| format!("The picture of this window is {} by {}. ", s.0, s.1));
        return (String::new(), format!("\n{s}click also takes x and y in that picture."));
    }
    let with = if sees { "The picture of this window comes with this answer: you need no second look and no screenshot. " } else { "" };
    if eyes::ready() { (format!("{with}{BY_EYE}\n"), String::new()) } else { (String::new(), if sees { "\nThe picture comes with this answer.".into() } else { String::new() }) }
}
