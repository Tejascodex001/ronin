//! The everyday sentences that need no brain: scrolling, the keys of a browser, louder and brighter, the pages of the settings, where a window stands.
//! This file only understands them. `quick` does them.
use crate::desk::{Far, Spot, Way};
use crate::text::{groups, has, swap};

/// "Scroll down a bit", "to the top". `last` is the way he scrolled a moment ago, for "a bit more" and "back".
pub fn roll(t: &str, last: Option<Way>) -> Option<(Way, Far)> {
    let way = |w: &str| match w.to_lowercase().as_str() {
        "up" => Way::Up,
        "left" => Way::Left,
        "right" => Way::Right,
        _ => Way::Down,
    };
    const ON: &str = "(?: (?:on |in )?(?:the |this |that )?(?:page|screen|window|site|article|document|list))?";
    if let Some(g) = groups(t, &format!(r"^(?:scroll|page){ON}(?: (?:it|this))? (up|down|left|right){ON}(?: (?:by )?((?:just )?(?:a |one )?(?:little|tiny|bit|touch)(?: bit)?(?: more)?|slightly|(?:a )?lot(?: more)?|much more|(?:some |once )?more|further|again|a page|one page))?{ON}$")) {
        return Some((way(&g[1]), if has(&g[2], "little|tiny|bit|touch|slightly") { Far::Bit } else if has(&g[2], "lot|much") { Far::Lot } else { Far::Page }));
    }
    if let Some(g) = groups(t, r"^(?:scroll|go|jump|take me)(?: all the way)?(?: back)?(?: (?:up|down))? to the (?:very )?(top|bottom|end|start|beginning)(?: of (?:the |this )(?:page|site|article|document|list))?$") {
        return Some((if has(&g[1], "bottom|end") { Way::Down } else { Way::Up }, Far::End));
    }
    if let Some(g) = groups(t, "^scroll all the way (up|down)$") {
        return Some((way(&g[1]), Far::End));
    }
    let last = last?;
    if has(t, "^(?:(?:just )?(?:a |one )?(?:little|tiny)? ?(?:bit )?(?:more|further)|(?:keep|go) (?:going|on)|again|once more)$") {
        return Some((last, if has(t, "little|bit|tiny") { Far::Bit } else { Far::Page }));
    }
    if has(t, "^(?:back|(?:back )?(?:up|down)|too far|back a (?:bit|little))(?: (?:again|a (?:bit|little)))?$") {
        let back = match last {
            Way::Up => Way::Down,
            Way::Left => Way::Right,
            Way::Right => Way::Left,
            _ => Way::Up,
        };
        return Some((groups(t, r"\b(up|down)\b").map_or(back, |g| way(&g[1])), Far::Bit));
    }
    None
}
/// Only what a browser does and you can take back at once. Closing a tab isn't one of them.
pub fn browser_key(t: &str) -> Option<(&'static str, &'static str)> {
    const KEYS: &[(&str, &str, &str)] = &[
        ("^(?:open |make |give me )?(?:a |an? empty )?new tab$", "ctrl+t", "A new tab."),
        ("^(?:go to |switch to |show )?(?:the )?next tab$", "ctrl+pagedown", "The next tab."),
        ("^(?:go to |switch to |go back to |show )?(?:the )?previous tab$", "ctrl+pageup", "The previous tab."),
        ("^(?:re-?open|bring back)(?: the| my)?(?: last)?(?: closed)? tab$", "ctrl+shift+t", "I asked for the closed tab again."),
        ("^(?:go )?back(?: (?:a|one) page| to the (?:last|previous) page)?$", "alt+left", "Back."),
        ("^go forward(?: (?:a|one) page)?$", "alt+right", "Forward."),
        ("^(?:refresh|reload)(?: (?:the |this )?(?:page|tab|site))?$", "ctrl+r", "Loading it again."),
        ("^zoom in(?: a (?:bit|little))?$", "ctrl+=", "Bigger."),
        ("^zoom out(?: a (?:bit|little))?$", "ctrl+-", "Smaller."),
        ("^(?:reset (?:the )?zoom|normal zoom)$", "ctrl+0", "Normal size."),
    ];
    KEYS.iter().find(|k| has(t, k.0)).map(|k| (k.1, k.2))
}
pub fn browser(exe: &str) -> bool {
    ["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe", "arc.exe", "zen.exe", "librewolf.exe", "chromium.exe"].contains(&exe.to_lowercase().as_str())
}
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Level {
    To(u32),
    By(i32),
}
/// "Reduce the brightness by 20%", "brightness 50", "turn the volume down 10", "dim the screen". True stands for the light.
pub fn level(t: &str) -> Option<(bool, Level)> {
    if let Some(g) = groups(t, "^(?:make )?(?:the |my )?(?:screen |display )?(?:a (?:bit|little) )?(brighter|darker)$") {
        return Some((true, Level::By(if g[1].eq_ignore_ascii_case("darker") { -15 } else { 15 })));
    }
    let g = groups(t, r"^(?:(reduce|lower|decrease|dim|drop|increase|raise|boost|brighten|set|change|turn|put|make) )?(?:(up|down) )?(?:the |my )?(?:(?:screen|display|pc|computer|laptop|monitor)(?:'s)? )?(volume|sound|brightness|screen|display)(?: (up|down))?(?: (to|at|by))?(?: (\d{1,3}) ?(?:%|per ?cent)?)?$")?;
    let (verb, dir, noun, link) = (g[1].to_lowercase(), format!("{}{}", g[2], g[4]).to_lowercase(), g[3].to_lowercase(), g[5].to_lowercase());
    let light = !["volume", "sound"].contains(&noun.as_str());
    if ["screen", "display"].contains(&noun.as_str()) && !["dim", "brighten"].contains(&verb.as_str()) {
        return None;
    }
    let sign = if dir == "down" || ["reduce", "lower", "decrease", "dim", "drop"].contains(&verb.as_str()) { -1 } else if dir == "up" || ["increase", "raise", "boost", "brighten"].contains(&verb.as_str()) { 1 } else { 0 };
    let n = g[6].parse::<u32>().ok();
    if n.is_some_and(|n| n > 100) || !link.is_empty() && n.is_none() {
        return None;
    }
    if link != "by" && (["to", "at"].contains(&link.as_str()) || sign == 0) {
        return n.map(|n| (light, Level::To(n)));
    }
    (sign != 0).then(|| (light, Level::By(sign * n.map_or(if light { 15 } else { 10 }, |n| n as i32))))
}

/// The pages of the Windows settings with the words people use for them. Windows opens each by its own address.
const PAGES: &[(&str, &str)] = &[
    ("wi-? ?fi|wireless|wlan", "network-wifi"), ("bluetooth", "bluetooth"), ("network|ethernet|internet", "network-status"), ("vpn", "network-vpn"), ("airplane mode|flight mode", "network-airplanemode"),
    ("(?:mobile )?hotspot", "network-mobilehotspot"), ("power|energy|sleep|power and sleep|battery", "powersleep"), ("battery saver|energy saver|low power", "batterysaver"), ("storage|disk space", "storagesense"),
    ("(?:windows |software )?updates?", "windowsupdate"), ("about(?: this (?:pc|computer))?", "about"), ("login items|start-?up (?:items|apps|programs)", "startupapps"), ("languages?(?: and region)?|region", "regionlanguage"),
    ("date(?: and time)?|time|time ?zone|clock", "dateandtime"), ("accessibility|ease of access", "easeofaccess"), ("dark mode|light mode|colou?rs?", "personalization-colors"), ("appearance|personali[sz]ation", "personalization"),
    ("themes?", "themes"), ("task ?bar", "taskbar"), ("start(?: menu)?", "personalization-start"), ("displays?|screen|monitor|resolution|brightness", "display"), ("night light", "nightlight"), ("wallpaper|background", "personalization-background"),
    ("lock screen", "lockscreen"), ("notifications?", "notifications"), ("sounds?|audio|volume", "sound"), ("focus|do not disturb", "quiethours"), ("privacy(?: and security)?", "privacy"), ("microphone", "privacy-microphone"),
    ("camera|webcam", "privacy-webcam"), ("location", "privacy-location"), ("sign-?in(?: options)?|pin|password|fingerprint|windows hello", "signinoptions"), ("accounts?|users?", "yourinfo"), ("e?-?mail accounts|internet accounts", "emailandaccounts"),
    ("keyboard|typing", "typing"), ("mouse", "mousetouchpad"), ("touch ?pad|track ?pad", "devices-touchpad"), ("printers?(?: and scanners?)?|scanners?", "printers"), ("usb", "usb"), ("apps(?: and features)?|installed apps|programs", "appsfeatures"),
    ("default (?:apps|programs|browser)", "defaultapps"), ("clipboard", "clipboard"), ("multi-?tasking|snap|virtual desktops?", "multitasking"), ("(?:windows )?security|defender|antivirus", "windowsdefender"), ("recovery", "recovery"),
    ("activation", "activation"), ("developers?(?: mode)?", "developers"), ("fonts?", "fonts"), ("remote desktop", "remotedesktop"), ("speech|dictation", "speech"),
];
pub fn page(said: &str) -> Option<String> {
    let t = swap(&said.to_lowercase().replace('&', "and"), "^(?:open )?(?:the |my )?| (?:settings?|preferences|page|options)$", "");
    let t = t.trim();
    if ["", "settings", "windows", "system", "pc"].contains(&t) {
        return Some("ms-settings:".into());
    }
    PAGES.iter().find(|p| has(t, &format!("^(?:{})$", p.0))).map(|p| format!("ms-settings:{}", p.1))
}
/// "Open the wifi settings". "The settings of this video" is none of them and stays with the brain.
pub fn settings(t: &str) -> Option<String> {
    let g = groups(t, r"^(?:open|show me|show|go to|take me to|bring up)(?: up)? (?:the |my )?(?:(.+?) )?(?:settings|preferences)(?: page)?(?: (?:in|on|of) (?:the |my |this )?(?:pc|computer|windows))?$")?;
    page(&g[1]).map(|_| if g[1].is_empty() { "windows".into() } else { g[1].to_lowercase() })
}

/// "Put Notepad on the left", "maximise this window": the program, empty for the window in front, and where to.
pub fn place(t: &str) -> Option<(String, Spot)> {
    let name = |s: &str| if has(s, "^(?:this|it|the|that|this one|the current|the front)?$") { String::new() } else { swap(s, "^(?:the|my) ", "").to_lowercase() };
    const WHO: &str = r"([\p{L}\p{N}][\p{L}\p{N} .+-]{0,39}?)";
    if let Some(g) = groups(t, &format!(r"^(?:put|move|snap|dock) {WHO}(?: window)?(?: (?:on|to|at|in))? (?:the )?(left|right|top|bottom)(?:[- ]hand)?(?: (?:half|side))?(?: of (?:the |my )?(?:screen|display|monitor))?$")) {
        return Some((name(&g[1]), match g[2].to_lowercase().as_str() { "left" => Spot::Left, "right" => Spot::Right, "top" => Spot::Top, _ => Spot::Bottom }));
    }
    if let Some(g) = groups(t, r"^snap (?:to the )?(left|right)$") {
        return Some((String::new(), if g[1].eq_ignore_ascii_case("left") { Spot::Left } else { Spot::Right }));
    }
    if let Some(g) = groups(t, &format!(r"^(?:put|move|send) {WHO}(?: window)? (?:on|to|onto) (?:the |my )?(?:other|next|second) (?:screen|display|monitor)$")) {
        return Some((name(&g[1]), Spot::Other));
    }
    if let Some(g) = groups(t, &format!(r"^(maximi[sz]e|minimi[sz]e|restore) {WHO}(?: window)?$")) {
        // "Maximise the volume" is about the sound, "minimise everything" about all windows.
        if has(&g[2], r"\b(?:volume|sound|brightness|everything|all|every|both|other)\b") {
            return None;
        }
        return Some((name(&g[2]), if has(&g[1], "^max") { Spot::Whole } else if has(&g[1], "^min") { Spot::Hidden } else { Spot::Before }));
    }
    None
}
const SPOTS: &[(Spot, &str, &str)] = &[
    (Spot::Left, "left", "on the left"), (Spot::Right, "right", "on the right"), (Spot::Top, "top", "at the top"), (Spot::Bottom, "bottom", "at the bottom"),
    (Spot::Whole, "maximise", "over the whole screen"), (Spot::Hidden, "minimise", "down in the taskbar"), (Spot::Before, "restore", "back as it was"), (Spot::Other, "next_screen", "on the other screen"),
];
pub fn called(s: Spot) -> &'static str {
    SPOTS.iter().find(|x| x.0 == s).map_or("", |x| x.1)
}
/// The place a brain names, and how to say it.
pub fn spot(word: &str) -> Option<(Spot, &'static str)> {
    let w = word.trim().to_lowercase().replace([' ', '-'], "_").replace("imize", "imise");
    SPOTS.iter().find(|x| x.1 == w).map(|x| (x.0, x.2))
}
/// All windows at once, and the desktops of Windows: the keys, and what to say.
pub fn desktop(t: &str) -> Option<(&'static str, &'static str)> {
    const KEYS: &[(&str, &str, &str)] = &[
        (r"^(?:show (?:me )?(?:the |my )?desktop|(?:minimi[sz]e|hide) (?:everything|all(?: (?:the |my )?windows)?|(?:the |my )?windows))$", "win+m", "I asked Windows to put all windows down."),
        (r"^(?:bring (?:all |back )*(?:my |the )?windows back|restore (?:all|the|my)(?: (?:the |my )?windows)?|bring back (?:all )?(?:my |the )?windows)$", "win+shift+m", "I asked Windows to bring them back."),
        (r"^(?:go to |switch to )?(?:the )?next desktop$", "win+ctrl+right", "I pressed the keys for the next desktop."),
        (r"^(?:go to |switch to |go back to )?(?:the )?previous desktop$", "win+ctrl+left", "I pressed the keys for the previous desktop."),
        (r"^(?:open |make |create |add )?(?:a )?new desktop$", "win+ctrl+d", "I pressed the keys for a new desktop."),
        (r"^show (?:me )?all (?:my |the |open )*windows$", "win+tab", "I pressed the keys that show all windows."),
    ];
    KEYS.iter().find(|k| has(t, k.0)).map(|k| (k.1, k.2))
}
pub fn lock(t: &str) -> bool {
    has(t, "^lock (?:the |my |this )?(?:screen|pc|computer|laptop)$")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scrolling() {
        for (t, r) in [
            ("scroll down", (Way::Down, Far::Page)), ("scroll the page up a little", (Way::Up, Far::Bit)), ("Scroll down a lot", (Way::Down, Far::Lot)), ("scroll right", (Way::Right, Far::Page)),
            ("go to the top", (Way::Up, Far::End)), ("scroll all the way down to the bottom of the page", (Way::Down, Far::End)), ("scroll all the way up", (Way::Up, Far::End)), ("page down", (Way::Down, Far::Page)),
        ] {
            assert_eq!(roll(t, None), Some(r), "{t}");
        }
        for t in ["a bit more", "back", "again", "down", "scroll", "scroll down to the comments", "scroll down the hall", "go to the top story", "go to the end of the street", "write scroll down", "more"] {
            assert_eq!(roll(t, None), None, "{t}");
        }
        for (t, r) in [("a bit more", (Way::Down, Far::Bit)), ("more", (Way::Down, Far::Page)), ("keep going", (Way::Down, Far::Page)), ("back", (Way::Up, Far::Bit)), ("too far", (Way::Up, Far::Bit)), ("down a bit", (Way::Down, Far::Bit))] {
            assert_eq!(roll(t, Some(Way::Down)), Some(r), "{t}");
        }
        assert_eq!(roll("more coffee", Some(Way::Down)), None);
    }
    #[test]
    fn levels() {
        for (t, r) in [
            ("reduce the brightness by 20%", (true, Level::By(-20))), ("brightness 50", (true, Level::To(50))), ("turn the volume down 10", (false, Level::By(-10))), ("dim the screen", (true, Level::By(-15))),
            ("turn the volume down to 20", (false, Level::To(20))), ("volume up", (false, Level::By(10))), ("raise the laptop's brightness", (true, Level::By(15))), ("make the screen darker", (true, Level::By(-15))), ("lower the sound to 5 percent", (false, Level::To(5))),
        ] {
            assert_eq!(level(t), Some(r), "{t}");
        }
        for t in ["volume", "volume by 10", "volume 120", "turn the screen", "turn down the screen 10", "set the volume to", "increase the volume by 200", "brightness of the sun", "dim the lights", "volume -20", "turn off the screen"] {
            assert_eq!(level(t), None, "{t}");
        }
    }
    #[test]
    fn pages_of_the_settings() {
        for (t, r) in [("wifi", "network-wifi"), ("the Wi-Fi settings", "network-wifi"), ("Date & time", "dateandtime"), ("display", "display"), ("default apps", "defaultapps"), ("windows", "")] {
            assert_eq!(page(t), Some(format!("ms-settings:{r}")), "{t}");
        }
        assert_eq!(settings("open the bluetooth settings").as_deref(), Some("bluetooth"));
        assert_eq!(settings("open settings").as_deref(), Some("windows"));
        for t in ["open the settings of this video", "open the Chrome settings", "show bluetooth", "change the display settings", "open the settings file"] {
            assert_eq!(settings(t), None, "{t}");
        }
        // Every address is one of its own, in the letters Windows uses.
        for (i, p) in PAGES.iter().enumerate() {
            assert!(p.1.chars().all(|c| c.is_ascii_lowercase() || c == '-'), "{}", p.1);
            assert!(!PAGES[..i].iter().any(|q| q.1 == p.1), "{}", p.1);
        }
    }
    #[test]
    fn places() {
        for (t, n, s) in [
            ("put Notepad on the left", "notepad", Spot::Left), ("move this window to the right half of the screen", "", Spot::Right), ("snap left", "", Spot::Left), ("snap it to the right", "", Spot::Right), ("maximize", "?", Spot::Whole),
            ("maximise this window", "", Spot::Whole), ("minimise Google Chrome", "google chrome", Spot::Hidden), ("restore the window", "", Spot::Before), ("move Word to the other screen", "word", Spot::Other), ("put the Notepad window at the top", "notepad", Spot::Top),
        ] {
            assert_eq!(place(t), (n != "?").then(|| (n.to_string(), s)), "{t}");
        }
        for t in ["maximise the volume", "minimise everything", "put milk on the list", "turn left", "move the file to the other folder", "restore all windows"] {
            assert_eq!(place(t), None, "{t}");
        }
        for s in SPOTS {
            assert_eq!(spot(called(s.0)).map(|x| x.0), Some(s.0));
        }
        assert_eq!((spot("Maximize").map(|x| x.0), spot("Next screen").map(|x| x.0), spot("moon")), (Some(Spot::Whole), Some(Spot::Other), None));
        assert_eq!(desktop("show the desktop").map(|d| d.0), Some("win+m"));
        assert_eq!(desktop("minimise everything").map(|d| d.0), Some("win+m"));
        assert_eq!(desktop("next desktop").map(|d| d.0), Some("win+ctrl+right"));
        assert_eq!(desktop("clean up my desktop"), None);
        assert!(lock("lock my pc") && !lock("lock the door") && !lock("unlock the screen"));
    }
}
