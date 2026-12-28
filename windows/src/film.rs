//! One plan, made from the originals. Only what we can read back counts as done.
use crate::{
    desk::Res, files, paths, text::{first, groups, has, Args},
    tools::{self, Hands, NO, SETTINGS}, wire::Stop,
};
use std::{fs, path::{Path, PathBuf}, sync::atomic::Ordering::Relaxed, time::Instant};
pub mod paint;
mod speech;
pub use speech::{Label, Sound};
pub const ABOUT: &str = include_str!("mac/film.md");
pub type Size = (u32, u32);
pub struct Picture {
    pub name: String,
    pub size: Size,
    pub pixels: Vec<u8>,
}
#[derive(Default)]
pub struct Facts {
    pub path: PathBuf,
    pub seconds: f64,
    pub size: Size,
    pub rate: f64,
    pub sound: Option<Sound>,
    pub cuts: Vec<f64>,
    pub pictures: Vec<Picture>,
    pub recipe: String,
}
#[derive(Clone, Copy)]
pub struct View {
    pub from: f64,
    pub to: f64,
    pub count: usize,
    pub many: bool,
}
pub fn stopped(stop: &Stop) -> Res<()> {
    if stop.load(Relaxed) { Err("Stopped by the user.".into()) } else { Ok(()) }
}
fn name(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}
fn num(a: &Args, k: &str, default: f64) -> f64 {
    a.text(k).parse::<f64>().ok().filter(|x| x.is_finite()).unwrap_or(default)
}
pub fn clock(t: f64) -> String {
    let n = (t*10.).round() as u64;
    if n < 600 { format!("{t:.1}") } else { format!("{}:{:02}.{}", n/600, n/10%60, n%10) }
}
impl Facts {
    fn tell(&mut self, v: View, stop: &Stop) -> Res<String> {
        let mut t = format!("{}\n", self.path.display());
        let (w,h) = self.size;
        if self.seconds == 0. { return Ok(format!("{t}a picture, {w} x {h}")) }
        t += &format!("{} s", clock(self.seconds));
        if w == 0 { t += ", only sound" } else { t += &format!(", {w} x {h}, {:.0} pictures a second", self.rate) }
        if !self.recipe.is_empty() { t += &format!("\nI made it with this plan; to change it, send the plan again with the change, from the originals: {}\nIts numbers", self.recipe) }
        if let Some(s) = &mut self.sound {
            if let Err(e) = s.listen(stop) { s.note = e }
            t += &s.tell(v.from, v.to.min(self.seconds));
        } else { t += ", no sound" }
        let cuts = self.cuts.iter().filter(|&&x| x >= v.from && x <= v.to).take(60).map(|&x| clock(x)).collect::<Vec<_>>();
        if !cuts.is_empty() { t += &format!("\nThe picture cuts at: {}", cuts.join(", ")) }
        stopped(stop)?;
        Ok(t)
    }
}
fn view(a: &Args, count: usize, eyes: bool) -> View {
    View { from: num(a, "from", 0.).max(0.), to: num(a, "to", f64::INFINITY), count: if eyes { (12/count).max(1) } else { 0 }, many: count > 1 }
}
fn show(h: &mut Hands, pics: &[Picture], out: &mut Vec<String>, what: &str) {
    if !pics.is_empty() {
        match h.shell.sheet(pics) {
            Ok(p) => {
                h.picture = Some(p);
                out.push(format!("The picture with this shows moments from {what}, with their times."));
            }
            Err(e) => out.push(e),
        }
    }
}
pub fn watch(h: &mut Hands, a: &Args) -> Res<String> {
    let paths: Vec<_> = a.text("paths").split('|').map(str::trim).filter(|s| !s.is_empty()).map(paths::path).collect();
    if !(1..=20).contains(&paths.len()) { return Err("Give 1 to 20 paths.".into()) }
    if paths.iter().any(|p| files::closed(p)) { return Err(SETTINGS.into()) }
    let v = view(a,paths.len(),h.eyes);
    let (mut out, mut pics) = (vec![],vec![]);
    for p in paths {
        stopped(&h.stop)?;
        h.front.step(&format!("Watching {}",name(&p)));
        match h.shell.film(&p, Some(v), &h.stop) {
            Ok(mut f) => {
                out.push(f.tell(v,&h.stop)?);
                pics.append(&mut f.pictures);
            }
            Err(e) => out.push(format!("{}: {e}",p.display())),
        }
    }
    stopped(&h.stop)?;
    show(h,&pics,&mut out,"it");
    Ok(out.join("\n\n"))
}
#[derive(Clone, Default)]
pub struct Piece {
    pub file: usize,
    pub from: f64,
    pub to: f64,
    pub speed: f64,
    pub volume: f64,
    pub at: f64,
    pub melt: f64,
    pub out: f64,
}
impl Piece {
    pub fn long(&self) -> f64 { (self.to-self.from)/self.speed }
    pub fn end(&self) -> f64 { self.at+self.long() }
}
pub struct Plan {
    pub files: Vec<Facts>,
    pub pieces: Vec<Piece>,
    pub labels: Vec<Label>,
    pub size: Size,
    pub rate: f64,
    pub long: f64,
    pub fit: String,
    pub fade: f64,
    pub drift: bool,
    pub colour: [f64;4],
    pub music: Option<(usize,f64)>,
    pub notes: Vec<String>,
    captions: usize,
    /// The sound of the pieces that run faster or slower, at its new length and as high as it was.
    fast: Vec<Option<Sound>>,
}
fn shape((w,h): Size, ratio: &str) -> Res<Size> {
    let (mut w,mut h) = (f64::from(w),f64::from(h));
    if !ratio.is_empty() {
        let k = groups(ratio,r"^\s*(\d+(?:\.\d+)?)\s*[:x/]\s*(\d+(?:\.\d+)?)").and_then(|g| Some(g[1].parse::<f64>().ok()? / g[2].parse::<f64>().ok()?));
        if let Some(k) = k.filter(|k| k.is_finite() && *k > 0.) {
            let short = w.min(h);
            (w,h) = (short*k.max(1.),short/k.min(1.));
        }
    }
    let down = (3840./w.max(h)).min(1.);
    let even = |x: f64| (x*down/2.).round() as u32 * 2;
    let size = (even(w),even(h));
    if size.0.min(size.1) < 2 { return Err("Nothing was done: the picture would be too small.".into()) }
    Ok(size)
}
fn inputs(a: &Args, save: &Path) -> Res<Vec<PathBuf>> {
    let mut list: Vec<_> = a.list("clips").into_iter().map(|v| paths::path(&Args(v).text("file"))).collect();
    if list.is_empty() { return Err("Nothing was done: there are no clips.".into()) }
    if !a.text("music").is_empty() { list.push(paths::path(&a.text("music"))) }
    let key = paths::key(&paths::real(save));
    let mut unique = vec![];
    for p in list {
        if files::closed(&p) { return Err(SETTINGS.into()) }
        if paths::key(&paths::real(&p)) == key { return Err("Nothing was done: `save` is one of the originals. Give the new video another name.".into()) }
        if !unique.contains(&p) { unique.push(p) }
    }
    Ok(unique)
}
fn plan(a: &Args, mut files: Vec<Facts>, stop: &Stop) -> Res<Plan> {
    let tidy = a.text("tidy").to_lowercase();
    let speech = has(&tidy, "speech|um|filler");
    let texts = a.list("texts");
    let changing = a.yes("captions") || !texts.is_empty() || !a.text("shape").is_empty() || !tidy.is_empty();
    let mut notes = vec![];
    let mut pieces = vec![];
    let mut whole = 0.;
    let index = |p: &str| files.iter().position(|f| f.path == paths::path(p)).ok_or("Nothing was done: I couldn't find that file.");
    let music = (!a.text("music").is_empty()).then(|| index(&a.text("music"))).transpose()?;
    for c in a.list("clips").into_iter().map(Args) {
        let file = index(&c.text("file"))?;
        let f = &files[file];
        let n = name(&f.path);
        if f.size.0 == 0 { return Err(format!("Nothing was done: {n} is no video or picture this PC can open.")) }
        if changing && (f.recipe.contains("\"captions\"") || f.recipe.contains("\"texts\"")) {
            return Err(format!("Nothing was done: {n} has captions or titles in its picture already, so they would be there twice or cut through. Begin with the original again and put everything into one plan. This is the plan it was made with; send it with your changes and the new `save`:\n{}",f.recipe));
        }
        let start = num(&c,"from",0.);
        let (from,to) = if f.seconds == 0. { (0.,num(&c,"to",3.)-start) } else {
            let to = num(&c,"to",f.seconds);
            if to > f.seconds+0.2 { notes.push(format!("{n} ends at {} s, so the clip ends there.",clock(f.seconds))) }
            (start.max(0.),to.min(f.seconds))
        };
        if to-from <= 0.05 { return Err(format!("Nothing was done: a clip of {n} would be empty. The file is {} s long.",clock(f.seconds))) }
        let p = Piece { file,from,to,speed:num(&c,"speed",1.).clamp(0.1,20.), volume:num(&c,"volume",1.).clamp(0.,6.), ..Default::default() };
        whole += p.long();
        pieces.push(p);
    }
    let first_piece = pieces.first().ok_or("Nothing was done: there are no clips.")?;
    let size = shape(files[first_piece.file].size,&a.text("shape"))?;
    let mut fit = a.text("fit").to_lowercase();
    let wide = |p: &Piece| { let (w,h) = files[p.file].size; w > h };
    if fit.is_empty() && pieces.iter().any(|p| wide(p) != wide(first_piece)) { fit = "blur".into() }
    let rate = pieces.iter().map(|p| files[p.file].rate).find(|r| *r > 1.).unwrap_or(30.).min(60.);
    if !whole.is_finite() || whole * rate > u32::MAX as f64 { return Err("Nothing was done: the film would be too long.".into()) }
    let (mut peak,mut loud) = (0_f64,-90_f64);
    let mut sound = false;
    for (i,f) in files.iter_mut().enumerate() {
        let Some(s) = f.sound.as_mut().filter(|_| pieces.iter().any(|p| p.file == i && p.volume > 0.)) else { continue };
        sound = true;
        peak = peak.max(s.peak);
        loud = loud.max(s.loud);
        if speech || a.yes("captions") { s.listen(stop).map_err(|e| format!("Nothing was done: {e}"))? }
    }
    if !tidy.is_empty() {
        pieces = pieces.into_iter().flat_map(|p| match &files[p.file].sound {
            Some(s) if p.volume > 0. => s.keep(&p,speech),
            _ => vec![p],
        }).collect();
    }
    let limit = (0.95/peak).max(1.);
    let gain = if a.yes("even_sound") && loud > -80. { 10_f64.powf((-17.-loud)/20.).min(limit).max(1.) } else { 1. };
    let melt = pieces.iter().map(|p| p.long()/2.2).fold(num(a,"dissolve",0.), f64::min);
    let mut now = 0.;
    for i in 0..pieces.len() {
        let join = i > 0 && melt > 0.04 && !(pieces[i-1].file == pieces[i].file && (!tidy.is_empty() || (pieces[i].from-pieces[i-1].to).abs() < 0.05));
        if join {
            now -= melt;
            pieces[i-1].out = melt;
            pieces[i].melt = melt;
        }
        let p = &mut pieces[i];
        p.at = now;
        p.volume = if gain > 1. { p.volume.min(1.)*gain } else { p.volume.min(limit) };
        now = p.end();
    }
    if !tidy.is_empty() { notes.push(format!("Tidied: {} pieces were kept, {} s were cut out.", pieces.len(),clock(whole-now))) }
    let music = if let Some(i) = music {
        let f = &files[i];
        let s = f.sound.as_ref().filter(|s| !s.samples.is_empty()).ok_or_else(|| format!("Nothing was done: {} is no music this PC can open.",f.path.display()))?;
        let volume = num(a,"music_volume",if sound { 0.15 } else { 0.8 }).clamp(0.,1.);
        let again = if f.seconds < now-0.01 { format!(", and begins again each time its {} s are over", clock(f.seconds)) } else { String::new() };
        let level = if loud > -80. { format!(", the sound of the clips at about {:.0} dB",loud+20.*gain.log10()) } else { String::new() };
        notes.push(format!("The music {} runs from the first second to the last{again}. It comes in softly and fades out at the end. It plays at about {:.0} dB{level}.", name(&f.path),s.loud+20.*volume.max(0.001).log10()));
        Some((i,volume))
    } else { None };
    let mut labels = vec![];
    for t in texts.into_iter().map(Args) {
        let l = Label { text:t.text("text"), from:num(&t,"from",0.), to:num(&t,"to",now), place:t.text("where").to_lowercase(), big:t.yes("big") };
        if l.from >= now { notes.push(format!("The text \"{}\" starts at {} s, but the video ends at {} s, so it never shows.",first(&l.text,30),clock(l.from),clock(now))) }
        labels.push(l);
    }
    let mut captions = 0;
    if a.yes("captions") {
        let c = speech::captions(&pieces,&files);
        captions = c.len();
        if c.is_empty() { notes.push("No speech was found, so there are no captions.".into()) }
        labels.extend(c);
    }
    let colour = [num(a,"brightness",0.).clamp(-1.,1.), num(a,"contrast",1.), num(a,"colour",1.), num(a,"warmth",0.).clamp(-1.,1.)];
    let fast = pieces.iter().map(|p| files[p.file].sound.as_ref().filter(|_| p.speed != 1. && p.volume > 0.).map(|s| s.stretched(p.from,p.to,p.speed))).collect();
    Ok(Plan { fast,files,pieces,labels,size,rate,fit,colour,notes,captions,music,long:now,drift:a.yes("drift"),fade:if a.yes("fade") { (now/4.).min(0.8) } else { 0. } })
}
pub fn edit(h: &mut Hands, a: &Args) -> Res<String> {
    let out = paths::path(&a.text("save"));
    if !paths::may_change(&out) || out.is_dir() { return Err(SETTINGS.into()) }
    // Windows itself can't write a .mov.
    if !out.extension().is_some_and(|x| x.eq_ignore_ascii_case("mp4")) { return Err("Nothing was done: `save` has to end in .mp4.".into()) }
    let paths = inputs(a,&out)?;
    let (old,mine) = (out.exists(),h.kept.contains(&paths::key(&out)));
    let mut sources = vec![];
    for p in paths {
        stopped(&h.stop)?;
        sources.push(h.shell.film(&p,None,&h.stop).map_err(|e| format!("Nothing was done: {}: {e}",p.display()))?);
    }
    let ask = format!("{} {}?",if old { "Replace" } else { "Make the video" }, name(&out));
    if !h.front.confirm(&ask,&out.to_string_lossy(),old && !mine) { return Err(NO.into()) }
    h.front.step("Editing the video");
    let mut plan = plan(a,sources,&h.stop)?;
    stopped(&h.stop)?;
    if plan.captions > 0 {
        let srt = out.with_extension("srt");
        if !srt.exists() || h.kept.contains(&paths::key(&srt)) {
            let text = speech::srt(&plan.labels[plan.labels.len()-plan.captions..]);
            if files::write(&srt,&text,false,&mut h.kept,h.shell.as_ref()).starts_with("Saved ") { h.front.thing(&srt) }
        }
    }
    let start = Instant::now();
    let dir = out.parent().ok_or(SETTINGS)?;
    fs::create_dir_all(dir).map_err(|e| format!("Nothing was done: {e}"))?;
    let tmp = dir.join(format!(".ronin-{}.mp4",&crate::local::secret()[..8]));
    let made = h.shell.render(&plan,&tmp,&h.stop,h.front.as_ref()).map_err(|e| match stopped(&h.stop) {
        Err(s) => format!("{s} No video was made."),
        _ => format!("Nothing was made: {e}"),
    }).and_then(|_| {
        files::keep(&out,&mut h.kept,h.shell.as_ref())?;
        fs::rename(&tmp,&out).map_err(|e| format!("The video was made but could not be put in its place: {e}"))
    });
    if let Err(e) = made {
        let _ = fs::remove_file(tmp);
        return Err(e);
    }
    remember(&out,&a.0.to_string());
    tools::changed(h,&out);
    h.front.thing(&out);
    // Now the finished file, as if it were somebody else's.
    h.front.quiet("Checking the video");
    let v = View { from:0.,to:f64::INFINITY,count:if h.eyes { 12 } else { 0 },many:false };
    plan.files.clear();
    let mut f = h.shell.film(&out,Some(v),&h.stop).map_err(|e| format!("A file was written, but it can't be opened. It did NOT work. {e}"))?;
    f.recipe.clear();
    let mut report = vec![format!("Made in {} s. MEASURED in the finished file:",start.elapsed().as_secs()),f.tell(v,&h.stop)?];
    if (f.seconds-plan.long).abs() > 0.3 { report.push(format!("It should be {} s long and is {} s. Look into that.",clock(plan.long),clock(f.seconds))) }
    report.append(&mut plan.notes);
    if plan.captions > 0 { report.push(format!("{} captions are on the picture.",plan.captions)) }
    show(h,&f.pictures,&mut report,"the finished video");
    Ok(report.join("\n"))
}
/// The plan a video was made with travels with the file, so that a later change starts from the originals.
/// Windows keeps it beside the file's own bytes. It is lost when the file goes to a stick or through the web.
fn mark(p: &Path) -> PathBuf { format!("{}:local.ronin.plan",p.display()).into() }
fn remember(p: &Path, plan: &str) {
    if cfg!(windows) && plan.len() < 60000 { let _ = fs::write(mark(p),plan); }
}
pub fn recipe(p: &Path) -> String {
    fs::read_to_string(mark(p)).ok().filter(|s| s.len() < 60000 && serde_json::from_str::<serde_json::Value>(s).is_ok_and(|v| v["clips"].is_array())).unwrap_or_default()
}

/// Stereo at 48 kHz. Count samples from zero, so a fraction of a frame never builds up into a delay.
impl Plan {
    pub fn sound(&self) -> bool {
        self.music.is_some() || self.pieces.iter().any(|p| p.volume > 0. && self.files[p.file].sound.is_some())
    }
    pub fn mix(&self, from: f64, to: f64) -> Vec<i16> {
        let sample = |t: f64| (t * 48000.).round() as usize;
        let mut out = vec![[0.;2];sample(to)-sample(from)];
        let mut add = |s: &Sound, begin: f64, end: f64, source: f64, volume: f64, up: f64, down: f64, repeat: bool| {
            let range = sample(from.max(begin))..sample(to.min(end));
            for i in range {
                let t = i as f64/48000.;
                let gain = volume * ((t-begin)/up).min((end-t)/down).clamp(0.,1.);
                let x = (source+t-begin)*s.rate as f64;
                let n = if repeat { x as usize % s.samples.len() } else { x as usize };
                if let Some(a) = s.samples.get(n) {
                    let b = s.samples.get(n+1).unwrap_or(a);
                    for c in 0..2 {
                        out[i-sample(from)][c] += gain * (a[c] as f64 * (1.-x.fract()) + b[c] as f64 * x.fract());
                    }
                }
            }
        };
        for (p,fast) in self.pieces.iter().zip(&self.fast).filter(|(p,_)| p.at < to && p.end() > from && p.volume > 0.) {
            if let Some(s) = fast.as_ref().or(self.files[p.file].sound.as_ref()) {
                add(s,p.at,p.end(),if fast.is_some() { 0. } else { p.from },p.volume,p.melt.max(0.012),p.out.max(0.012),false);
            }
        }
        if let Some((i,gain)) = self.music {
            add(self.files[i].sound.as_ref().unwrap(),0.,self.long,0.,gain,(self.long/4.).min(0.8),(self.long/3.).min(2.),true);
        }
        out.into_iter().flatten().map(|v| v.round() as i16).collect()
    }
}
/// A sudden change, compared with the movements in the last few pictures.
#[derive(Default)]
pub struct Cuts {
    last: Vec<u8>,
    calm: f64,
}
impl Cuts {
    pub fn changed(&mut self, pixels: &[u8], (w,h): Size) -> bool {
        let mut small = Vec::with_capacity(48*48*3);
        for y in 0..48 {
            for x in 0..48 {
                let i = ((y*h/48)*w+x*w/48) as usize * 4;
                small.extend_from_slice(&pixels[i..i+3]);
            }
        }
        let last = std::mem::replace(&mut self.last, small);
        if last.is_empty() {
            self.calm = 2.;
            return false;
        }
        let difference = self.last.iter().zip(&last).map(|(a,b)| a.abs_diff(*b) as u32).sum::<u32>() as f64 / last.len() as f64;
        if difference > 18. && difference > self.calm*5. { return true }
        self.calm = self.calm*0.9 + difference.max(1.)*0.1;
        false
    }
}
#[cfg(test)]
mod tests;
