//! Build in the scene the user sees. Blender checks the code and measures the result.
use crate::{
    check::Did,
    paths,
    reader::{self, Reader},
    text::{has, Args},
    tools::{Hands, NO, SETTINGS},
};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};

/// The same words the Mac app has for it.
pub const ABOUT: &str = include_str!("mac/blender.md");
static OPEN: Mutex<Option<Reader>> = Mutex::new(None);

pub fn program() -> Option<PathBuf> {
    #[cfg(windows)]
    if let Some(p) = crate::hidden::launch::find_windows("blender.exe", r"Blender Foundation\Blender\blender.exe") {
        return Some(p);
    }
    let mut files = Vec::new();
    if let Some(root) = std::env::var_os("ProgramFiles") {
        for item in fs::read_dir(PathBuf::from(root).join("Blender Foundation")).into_iter().flatten().flatten() {
            let p = item.path().join("blender.exe");
            if item.file_name().to_string_lossy().starts_with("Blender ") && p.is_file() {
                files.push(p)
            }
        }
    }
    files.into_iter().max().or_else(|| std::env::split_paths(&std::env::var_os("PATH")?).filter(|p| p.is_absolute()).map(|p| p.join("blender.exe")).find(|p| p.is_file()))
}

/// Share the Python checker, scene tools and measurements with the Mac.
fn script() -> String {
    let source = include_str!("mac/blender.py");
    let (start, rest) = source.split_once("def serve():").unwrap();
    let (_, end) = rest.split_once("def tick():").unwrap();
    format!("{start}{}def tick():{end}", include_str!("bridge.py"))
}

pub fn loose(did: &[Did]) -> Option<String> {
    let d = did.iter().rev().find(|d| d.name == "blender")?;
    let t = d
        .result
        .lines()
        .filter(|s| {
            ["- In the air", "- These touched", "- Hidden inside", "- Sinks into", "- Cut off at the edge", "- Leaves the camera", "- The camera does not see"]
                .iter()
                .any(|p| s.starts_with(p))
        })
        .collect::<Vec<_>>()
        .join("\n");
    (!t.is_empty()).then_some(t)
}

fn request(h: &mut Hands, a: &Args, dir: &Path, notes: &mut Vec<String>) -> Result<Value, String> {
    let mut q = json!({});
    if !a.text("code").is_empty() {
        q["code"] = json!(a.body("code"))
    }
    if a.yes("full") {
        q["full"] = json!(true)
    }
    for (k, kinds) in [("open", "blend"), ("save", "blend"), ("render", "png mp4"), ("export", "glb stl obj ply fbx usd usdz")] {
        let s = a.text(k);
        if s.is_empty() {
            continue;
        }
        if k == "render" && matches!(s.to_lowercase().as_str(), "look" | "true" | "preview") {
            q[k] = json!(dir.join("look.png"));
            continue;
        }
        if k != "open"
            && !h.talk.wish.is_empty()
            && !has(
                &h.talk.wish,
                r"\b(render\w*|picture|pic|image|photo|png|film|video|movie|clip|animation|mp4|save\w*|keep|file|export\w*|stl|glb|obj|usdz?|fbx|blend|print\w*|folder|desktop|documents|downloads|send|share|post|put it)\b",
            )
        {
            notes.push(
                if k == "render" {
                    "The user asked for no picture, so none was saved. The scene is open in front of them; that is the result."
                } else {
                    "The user didn't ask for a file, so nothing was saved. The scene stays open in front of them. Don't offer a path; you may ask at the end if it should be kept."
                }
                .into(),
            );
            continue;
        }
        let p = paths::path(&s);
        if !paths::may_change(&p) {
            return Err(SETTINGS.into());
        }
        if !kinds.split_whitespace().any(|e| p.extension().is_some_and(|x| x.eq_ignore_ascii_case(e))) {
            return Err(format!("Nothing was done: `{k}` takes a path ending in .{}.", kinds.replace(' ', ", .")));
        }
        if k == "open" {
            if !p.is_file() {
                return Err(format!("Nothing was done: {} isn't there.", p.display()));
            }
        } else {
            let old = p.exists();
            let title = format!("{} {}?", if old { "Replace" } else { "Save" }, p.file_name().unwrap().to_string_lossy());
            if !h.front.confirm(&title, &p.to_string_lossy(), old) {
                return Err(NO.into());
            }
            fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
        }
        q[k] = json!(p);
    }
    if h.eyes && q["code"].is_string() && q["render"].is_null() {
        q["sheet"] = json!(dir.join("view"))
    }
    Ok(q)
}

pub fn work(h: &mut Hands, a: &Args) -> Result<String, String> {
    let exe = program().ok_or("Blender isn't on this PC. It is free, at blender.org.")?;
    let dir = reader::temp()?;
    let result = build(h, a, &exe, &dir);
    let _ = fs::remove_dir_all(dir);
    result
}

fn before_open(h: &Hands, q: &Value, before: &Value, new: bool) -> Result<(), String> {
    if let Some(p) = q["open"].as_str() {
        if !new
            && before["scene"]["unsaved"] == true
            && !h.front.confirm(
                &format!("Open {} in Blender?", Path::new(p).file_name().unwrap().to_string_lossy()),
                "The scene that is open now has changes that were not saved. They would be lost.",
                true,
            )
        {
            return Err(NO.into());
        }
    }
    Ok(())
}

fn build(h: &mut Hands, a: &Args, exe: &Path, dir: &Path) -> Result<String, String> {
    let mut notes = vec![];
    let q = request(h, a, dir, &mut notes)?;
    if !h.talk.okayed.contains("build in Blender") {
        if !h.front.confirm("Let me build in Blender?", &format!("What is in the scene goes to {}.", h.mind.name), false) {
            return Err(NO.into());
        }
        h.talk.okayed.insert("build in Blender".into());
    }
    let mut line = OPEN.try_lock().map_err(|_| "Another job is using Blender right now.")?;
    if line.as_mut().is_some_and(|r| matches!(r.child.try_wait(), Ok(Some(_)))) {
        *line = None
    }
    let new = line.is_none();
    if new {
        if h.desk()?.windows()?.iter().any(|w| w.exe == "blender.exe") {
            return Err("Nothing was done: this Blender was opened without me, so I can't build in it. Tell the user: save what is open and close Blender, and I open it again myself. Don't click around in it instead.".into());
        }
        h.front.step("Opening Blender");
        let py = dir.join("bridge.py");
        fs::write(&py, script()).map_err(|e| e.to_string())?;
        *line = Some(Reader::start(Command::new(exe).arg("--python").arg(py).args(["--", "--ronin"]).arg(dir.join("line")), true)?);
    }
    let reader = line.as_mut().unwrap();
    let before = reader.ask("{}", 30, &h.stop)?;
    before_open(h, &q, &before, new)?;
    let code = q["code"].is_string();
    h.front.step(if q["render"].is_string() {
        "Rendering in Blender"
    } else if code {
        "Building in Blender"
    } else {
        "Looking at Blender"
    });
    let r = if q == json!({}) { before } else { reader.ask(&q.to_string(), 3600, &h.stop)? };
    h.talk.saw_private = true;
    let mut out = vec![];
    let list = |k: &str| r[k].as_array().into_iter().flatten().filter_map(Value::as_str).take(60).collect::<Vec<_>>();
    let wrong = r["error"].as_str().unwrap_or("");
    let changes = list("changed");
    if !wrong.is_empty() {
        out.push(format!("{} {wrong}", if changes.is_empty() { "Nothing was done." } else { "It failed half way." }))
    }
    if !list("left").is_empty() {
        out.push(format!("Note: {}.", list("left").join("; ")))
    }
    if !changes.is_empty() {
        out.push(format!("What really changed, says Blender:\n{}", changes.join("\n")))
    } else if code && wrong.is_empty() {
        out.push("Blender says NOTHING changed in objects, materials, light or camera.".into())
    }
    if !list("odd").is_empty() {
        out.push(format!("MEASURED, look at each and put it right unless the user wants it so:\n- {}", list("odd").join("\n- ")))
    } else if code && wrong.is_empty() {
        out.push("Measured: all parts touch, nothing floats, nothing is hidden inside.".into())
    }
    if !list("motion").is_empty() {
        out.push(format!("How it REALLY moves, read frame by frame:\n{}", list("motion").join("\n")))
    }
    out.extend(notes);
    if let Some(t) = r["printed"].as_str().filter(|s| !s.trim().is_empty()) {
        out.push(format!("Printed:\n{t}"))
    }
    for (k, w) in [("rendered", "Rendered"), ("exported", "Exported"), ("saved", "Saved")] {
        if let Some(p) = r[k].as_str() {
            let size = fs::metadata(p).map_or(0, |m| m.len());
            if size == 0 {
                out.push(format!("{w} {p} was asked for, but no such file is there. It did NOT work."))
            } else if Path::new(p) == dir.join("look.png") {
                out.push("Rendered for you to look at; no file was kept.".into())
            } else {
                out.push(format!("{w} {p}, {} KB.", size / 1024));
                h.front.thing(Path::new(p))
            }
        }
    }
    if !code || new {
        out.push(format!("The scene now:\n{}", r["scene"]))
    }
    if h.eyes {
        h.picture = picture(&r, dir);
        if h.picture.is_none() && (wrong.is_empty() || new) {
            if let Some(w) = h.desk()?.windows()?.iter().find(|w| w.exe == "blender.exe") {
                h.picture = h.desk()?.picture(w.id, 1200).ok()
            }
        }
    }
    Ok(out.join("\n"))
}

#[cfg(windows)]
fn picture(r: &Value, dir: &Path) -> Option<Vec<u8>> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    let pic = if let Some(p) = r["rendered"].as_str().filter(|s| s.to_lowercase().ends_with(".png")) {
        image::open(p).ok()?.thumbnail(1200, 1200)
    } else {
        let mut sheet = image::DynamicImage::new_rgb8(1100, 880);
        for (i, side) in ["front", "right", "top", "corner"].iter().enumerate() {
            let pic = image::open(dir.join(format!("view-{side}.png"))).ok()?;
            image::imageops::replace(&mut sheet, &pic, (i as i64 % 2) * 550, (i as i64 / 2) * 440);
        }
        sheet
    };
    pic.write_to(&mut bytes, image::ImageFormat::Png).ok()?;
    Some(bytes.into_inner())
}
#[cfg(not(windows))]
fn picture(_: &Value, _: &Path) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::tests::hands;
    /// What both apps share lies here a second time, for the Windows build machine lays out only this folder.
    #[test]
    fn the_copies_from_the_mac_are_the_same() {
        let mac = |p: &str| fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../app").join(p)).ok();
        let Some(bridge) = mac("blender/bridge.py") else { return };
        assert!(bridge == include_str!("mac/blender.py"), "copy app/blender/bridge.py to src/mac/blender.py");
        assert!(mac("packs/blender.md").unwrap().split_once("# blender").unwrap().1.trim() == ABOUT, "copy the text of app/packs/blender.md to src/mac/blender.md");
        let phone = mac("Sources/Phone.swift").unwrap();
        assert!(phone.split_once("static let reader = \"").unwrap().1.split('"').next().unwrap() == include_str!("mac/reader.txt"), "copy the reader in Phone.swift to src/mac/reader.txt");
    }
    #[test]
    fn no_files_unless_asked_and_agreed() {
        let (mut h, questions) = hands(false);
        h.hear("Build a model");
        let mut notes = vec![];
        let q = request(&mut h, &Args(json!({"save":"~/model.blend","render":"look"})), Path::new("views"), &mut notes).unwrap();
        assert!(q["save"].is_null() && q["render"].as_str().unwrap().ends_with("look.png"));
        assert_eq!(notes.len(), 1);
        h.hear("Save the model");
        assert_eq!(request(&mut h, &Args(json!({"save":"~/model.blend"})), Path::new("views"), &mut notes).unwrap_err(), NO);
        assert_eq!(*questions.0.lock().unwrap(), ["Save model.blend?"]);
        assert!(request(&mut h, &Args(json!({"export":"~/model.exe"})), Path::new("views"), &mut notes).unwrap_err().contains(".glb"));
    }
    #[test]
    fn opening_over_unsaved_changes_needs_a_yes() {
        let (h, questions) = hands(false);
        let q = json!({"open":"next.blend"});
        let scene = json!({"scene":{"unsaved":true}});
        assert_eq!(before_open(&h, &q, &scene, false).unwrap_err(), NO);
        before_open(&h, &q, &scene, true).unwrap();
        before_open(&h, &q, &json!({"scene":{"unsaved":false}}), false).unwrap();
        assert_eq!(*questions.0.lock().unwrap(), ["Open next.blend in Blender?"]);
    }
    #[test]
    fn only_the_latest_measurement_counts() {
        let mut did = vec![Did { name: "blender".into(), args: Value::Null, result: "MEASURED\n- In the air: part\n- Something else".into() }];
        assert_eq!(loose(&did).unwrap(), "- In the air: part");
        did.push(Did { name: "blender".into(), args: Value::Null, result: "Measured: all parts touch.".into() });
        assert!(loose(&did).is_none());
        assert!(script().contains("def tick():") && !script().contains("socket.AF_UNIX"));
    }
    #[cfg(unix)]
    #[test]
    fn what_blender_says_changed() {
        let dir = reader::temp().unwrap();
        let exe = dir.join("pretend");
        reader::tests::program(&exe, r#"while read line; do echo 'RONIN {"scene":{"unsaved":true},"changed":["Added a light"],"odd":["In the air: part"]}'; done"#);
        let (mut h, q) = hands(true);
        let t = build(&mut h, &Args(json!({"code":"print(1)"})), &exe, &dir).unwrap();
        assert!(t.contains("Added a light") && t.contains("- In the air"));
        assert_eq!(*q.0.lock().unwrap(), ["Let me build in Blender?"]);
        let mut r = OPEN.lock().unwrap().take().unwrap();
        let _ = r.child.kill();
        let _ = r.child.wait();
        fs::remove_dir_all(dir).unwrap();
    }
}
