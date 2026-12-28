//! A number means the same control as on the last look, even after scrolling.
use super::*;
use crate::brain::base64;

#[derive(Clone)]
struct Node {
    index: usize,
    name: String,
    value: String,
    id: String,
    flags: String,
    kind: String,
    rect: [i64; 4],
}
struct Screen {
    nodes: Vec<Node>,
    words: Vec<String>,
    bounds: [i64; 4],
    covers: Vec<[i64; 4]>,
    front: String,
}
fn rect(v: &Value) -> [i64; 4] {
    std::array::from_fn(|i| v[i].as_i64().unwrap_or(0))
}
impl Node {
    fn key(&self) -> String {
        format!("{}|{}|{}", self.kind, self.id, self.name)
    }
    fn control(&self) -> bool {
        self.flags.contains(['c', 'e', 'k', 'l'])
    }
}
impl Screen {
    fn read(v: &Value, app: &str) -> Answer<Self> {
        let windows = v["windows"].as_array().ok_or("The phone's screen can't be read.")?;
        let top = windows
            .iter()
            .filter(|w| (w["type"] == 1 || w["type"] == 3) && w["pkg"] != "com.android.systemui" && w["nodes"].as_array().is_some_and(|l| !l.is_empty()))
            .max_by_key(|w| w["layer"].as_i64())
            .ok_or("There is nothing to read on the screen.")?;
        let mut s = Self { nodes: vec![], words: vec![], bounds: rect(&top["box"]), covers: vec![], front: top["pkg"].as_str().unwrap_or("").into() };
        for w in windows {
            if w["layer"].as_i64() > top["layer"].as_i64() {
                s.covers.push(rect(&w["box"]))
            }
        }
        for (i, n) in top["nodes"].as_array().unwrap().iter().enumerate() {
            let field = |j: usize| n[j].as_str().unwrap_or("");
            let f = field(8);
            let [l, t, r, b] = rect(&n[9]);
            if !f.contains('v') || l >= r || t >= b {
                continue;
            }
            let id = field(5).rsplit('/').next().unwrap_or("");
            let value = if f.contains(['p', 'h']) { "" } else { field(2) };
            let names = if f.contains('e') { [field(4), field(3), id] } else { [field(3), value, field(4)] };
            let name = names.into_iter().find(|x| !x.is_empty()).unwrap_or(id);
            let node = Node {
                value: value.into(),
                index: top["from"].as_u64().unwrap_or(0) as usize + i,
                name: name.into(),
                id: id.into(),
                flags: f.into(),
                kind: field(1).rsplit('.').next().unwrap_or("").into(),
                rect: [l, t, r, b],
            };
            if !name.is_empty() && !node.control() {
                s.words.push(name.into())
            }
            if node.control() && name.is_empty() {
                s.words.push(format!("A {} has no name.", node.kind))
            }
            if !field(6).is_empty() {
                s.words.push(format!("Error: {}", field(6)))
            }
            if !field(10).is_empty() && !f.contains('p') {
                s.words.push(format!("Text may be cut off: {name}"))
            }
            s.nodes.push(node);
        }
        for t in v["toasts"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            if let Some((pkg, text)) = t.split_once('\t') {
                if pkg == app {
                    s.words.push(format!("Message: {text}"))
                }
            }
        }
        Ok(s)
    }
    fn find(&self, a: &Args, shown: &[String]) -> Answer<&Node> {
        let name = a.text("name").to_lowercase();
        let old = if let Some(i) = a.int("number") { Some(shown.get(i.saturating_sub(1) as usize).ok_or("That number was not in the last list.")?) } else { None };
        let mut found = self
            .nodes
            .iter()
            .filter(|n| {
                if a.text("do").eq_ignore_ascii_case("type") && !n.flags.contains('e') {
                    return false;
                }
                if let Some(key) = old {
                    return n.key() == *key;
                }
                if name.is_empty() {
                    return n.flags.contains('f');
                }
                n.name.to_lowercase().contains(&name) || n.id.to_lowercase() == name
            })
            .collect::<Vec<_>>();
        if old.is_none() && !name.is_empty() && found.iter().any(|n| n.name.to_lowercase() == name) {
            found.retain(|n| n.name.to_lowercase() == name)
        }
        if found.len() > 1 {
            return Err("That fits several controls. Give the number from the last list.".into());
        }
        let n = found.first().ok_or("That control isn't on the screen now. Look again or scroll.")?;
        if !n.flags.contains('n') {
            return Err(format!("\"{}\" is disabled, so a person can't use it now.", n.name));
        }
        Ok(n)
    }
    fn spot(&self, n: &Node) -> Answer<(i64, i64)> {
        let [l, t, r, b] = n.rect;
        let (x, y) = ((l + r) / 2, (t + b) / 2);
        let inside = |[l, t, r, b]: [i64; 4]| x >= l && x < r && y >= t && y < b;
        if !inside(self.bounds) || self.covers.iter().copied().any(inside) {
            return Err(format!("\"{}\" is covered, so a person can't tap it.", n.name));
        }
        Ok((x, y))
    }
    fn mark(&self) -> Vec<String> {
        self.nodes.iter().map(|n| format!("{} {} {} {:?}", n.key(), n.value, n.flags, n.rect)).collect()
    }
}
impl Phone {
    fn look(&mut self) -> Answer<Screen> {
        Screen::read(&self.ask("tree\t1")?, &self.app)
    }
    fn settle(&mut self) -> Answer<Screen> {
        self.ask("quiet\t200\t3000\t300")?;
        self.look()
    }
    fn tap(&mut self, s: &Screen, n: &Node) -> Answer<()> {
        let (x, y) = s.spot(n)?;
        let r = self.ask(&format!("tap\t{x}\t{y}\t60"))?;
        if r["ok"] == false || r["up"] == false {
            return Err("The phone refused the tap.".into());
        }
        Ok(())
    }
    pub(super) fn step(&mut self, a: &Args) -> Answer<String> {
        let what = a.text("do").to_lowercase();
        let text = a.body("text");
        let mut s = self.look()?;
        if s.front != self.app && !has(&s.front, "permissioncontroller|packageinstaller") {
            return Err(format!("{} is in front. Give app again to reopen the app under test.", s.front));
        }
        let before = s.mark();
        let [l, t, r, b] = s.bounds;
        let said = match what.as_str() {
            "wait" => {
                let seconds = a.int("seconds").unwrap_or(if text.is_empty() { 1 } else { 10 }).clamp(1, 30);
                for _ in 0..seconds * 4 {
                    if !text.is_empty() && s.mark().join(" ").to_lowercase().contains(&text.to_lowercase()) {
                        return Ok(format!("\"{text}\" is on the screen."));
                    }
                    wait(&self.stop, 250)?;
                    if !text.is_empty() {
                        s = self.look()?
                    }
                }
                if !text.is_empty() {
                    return Err(format!("\"{text}\" did not come up within {seconds} seconds."));
                }
                return Ok(format!("Waited {seconds} seconds."));
            }
            "home" => {
                self.ask("key\t3\t0")?;
                wait(&self.stop, a.int("seconds").unwrap_or(1).clamp(1, 20) as u64 * 1000)?;
                self.device.shell(&format!("am start -W {}", self.launch))?;
                "Left the app and came back.".into()
            }
            "rotate" => {
                if self.before.iter().filter(|(k, _)| k.starts_with("system ")).count() != 2 {
                    return Err("I can't put the rotation settings back, so I didn't turn the phone.".into());
                }
                let side = if text.is_empty() { r - l < b - t } else { has(&text, "land|side") };
                self.turned = true;
                if self.ask(&format!("rotate\t{}", side as u8))?["ok"] == false {
                    return Err("The phone didn't turn.".into());
                }
                "Turned the phone.".into()
            }
            "press" | "back" => {
                let mut key = a.text("keys");
                if key.is_empty() {
                    key = text
                }
                if what == "back" {
                    key = "back".into()
                }
                let code = match key.to_lowercase().as_str() {
                    "enter" | "return" => 66,
                    "back" => 4,
                    "escape" | "esc" => 111,
                    "tab" => 61,
                    "space" => 62,
                    "delete" | "backspace" => 67,
                    "up" => 19,
                    "down" => 20,
                    "left" => 21,
                    "right" => 22,
                    _ if key.chars().count() == 1 => 0,
                    _ => return Err("That isn't a phone key.".into()),
                };
                if code == 0 {
                    if self.ask(&format!("chars\t{}", base64(key.as_bytes())))?["ok"] != true {
                        return Err("That key couldn't be typed.".into());
                    }
                } else {
                    self.ask(&format!("key\t{code}\t0"))?;
                }
                format!("Pressed {key}.")
            }
            "scroll" => {
                let dir = if a.text("direction").is_empty() { text.to_lowercase() } else { a.text("direction").to_lowercase() };
                let (x, y, dx, dy) = ((l + r) / 2, (t + b) / 2, (r - l) / 4, (b - t) / 4);
                let (u, v) = match dir.as_str() {
                    "up" | "top" => (0, -dy),
                    "down" | "bottom" | "" => (0, dy),
                    "left" => (-dx, 0),
                    "right" => (dx, 0),
                    _ => return Err("Scroll up, down, left or right.".into()),
                };
                for _ in 0..if matches!(dir.as_str(), "top" | "bottom") { 12 } else { 1 } {
                    self.ask(&format!("swipe\t{}\t{}\t{}\t{}\t300", x + u, y + v, x - u, y - v))?;
                    let next = self.settle()?;
                    if next.mark() == s.mark() {
                        break;
                    }
                    s = next;
                }
                "Scrolled.".into()
            }
            "click" | "type" | "select" => {
                let n = s.find(a, &self.shown)?;
                s.spot(n)?;
                if what == "type" {
                    if self.ask(&format!("act\t{}\t2097152\t{}", n.index, base64(text.as_bytes())))?["ok"] != true {
                        return Err("The app wouldn't let me type there.".into());
                    }
                    format!("Typed into \"{}\".", n.name)
                } else {
                    self.tap(&s, n)?;
                    if what == "select" {
                        let menu = self.settle()?;
                        let choice = menu.find(&Args(serde_json::json!({"name":text})), &[])?;
                        self.tap(&menu, choice)?;
                        format!("Selected \"{text}\".")
                    } else {
                        format!("Clicked \"{}\".", n.name)
                    }
                }
            }
            _ => return Err(format!("\"{what}\" is not a step. Use click, type, select, press, scroll, wait, back, rotate or home.")),
        };
        let after = self.settle()?;
        if after.front != self.app && !has(&after.front, "permissioncontroller|packageinstaller") {
            return Err(format!("{said} The app left the screen. {} is in front.", after.front));
        }
        if matches!(what.as_str(), "rotate" | "home") {
            let lost = s
                .nodes
                .iter()
                .filter(|n| n.flags.contains('e') && !n.value.is_empty() && after.nodes.iter().any(|m| m.key() == n.key() && m.value != n.value))
                .map(|n| n.name.as_str())
                .collect::<Vec<_>>();
            if !lost.is_empty() {
                return Ok(format!("{said} What was typed was lost in {}.", lost.join(", ")));
            }
        }
        if what == "type" {
            if let Ok(n) = after.find(a, &self.shown) {
                if !n.flags.contains('p') && n.value != a.body("text") {
                    return Err(format!("{said} What the field shows is not what was typed."));
                }
            }
        }
        Ok(if after.mark() == before { format!("{said} NOTHING on the screen changed after it.") } else { said })
    }
    pub(super) fn report(&mut self) -> Answer<String> {
        let s = self.look()?;
        self.shown.clear();
        let mut out = vec![format!("On the screen in {}:", s.front)];
        for n in s.nodes.iter().filter(|n| n.control()) {
            self.shown.push(n.key());
            let value = if n.flags.contains('e') && !n.value.is_empty() { format!(": {}", n.value) } else { String::new() };
            out.push(format!(
                "{}. {} {}{value}{}{}",
                self.shown.len(),
                n.kind,
                n.name,
                if n.flags.contains('n') { "" } else { " (disabled)" },
                if n.flags.contains('x') { " (checked)" } else { "" }
            ))
        }
        out.extend(s.words);
        if let Ok(log) = self.device.run(&["logcat", "-d", "-v", "epoch", "-b", "crash,events", "-t", "300", "AndroidRuntime:E", "am_anr:I", "DEBUG:F", "*:S"], 5) {
            for line in log.lines() {
                let Some(time) = line.split_whitespace().next().and_then(|t| t.parse::<f64>().ok()) else { continue };
                if time < self.since || !line.contains(&self.app) {
                    continue;
                }
                if line.contains("am_anr") {
                    out.push("NOT RESPONDING: Android reported that the app was stuck.".into())
                }
                if line.contains(&format!("Process: {},", self.app)) || line.contains(&format!(">>> {} <<<", self.app)) {
                    out.push("CRASH: Android reported that the app crashed.".into())
                }
                self.since = time + 0.000001;
            }
        }
        self.calls += 1;
        for t in out.iter().filter(|t| t.starts_with("CRASH") || t.starts_with("NOT RESPONDING") || t.starts_with("Text may be cut off") || t.starts_with("Error:")) {
            if self.problems.len() < 60 && !self.problems.contains(t) {
                self.problems.push(t.clone())
            }
        }
        if self.calls >= 6 {
            out.push(format!(
                "(Call {} for this app. Problems the phone showed so far: {})",
                self.calls,
                if self.problems.is_empty() { "none".into() } else { self.problems.join("; ") }
            ))
        }
        Ok(out.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn passwords_stay_hidden_and_covered_controls_are_left_alone() {
        let v = json!({"windows":[{"type":1,"layer":1,"pkg":"local.test","box":[0,0,200,300],"nodes":[
            [0,"EditText","hidden","","Password","","","","nepv",[0,10,200,80],"",0],
            [0,"Button","Next","","","","","","ncv",[0,200,200,260],"",0]
        ]},{"type":2,"layer":2,"box":[0,150,200,300]}]});
        let s = Screen::read(&v, "local.test").unwrap();
        assert!(!s.mark().join("").contains("hidden"));
        assert!(s.spot(&s.nodes[1]).is_err());
        assert!(s.find(&Args(json!({"number":1})), &["different".into()]).is_err());
    }
}
