use super::{paint::{Frame, Ink, Painter, Reel}, *};
use serde_json::{json, Value};

/// One colour for each file, and as many files as the plan has.
struct Flat(Vec<Frame>, Vec<usize>);
impl Reel for Flat {
    fn at(&mut self, i: usize, _: f64) -> Res<&Frame> { Ok(&self.0[self.1[i]]) }
}
/// Letters without Windows: a block as big as they would be.
fn blocks(t: &str, tall: f64, _: i32, wide: u32) -> Res<Ink> {
    let (w, h) = (wide.max(1), tall as u32);
    let long = (t.len() as f64*tall*0.5).min(w as f64) as u32;
    Ok(Ink { size: (w,h), cover: (0..w*h).map(|i| if (i%w).abs_diff(w/2) < long/2 { 255 } else { 0 }).collect() })
}
fn flat((w,h): Size, [r,g,b]: [u8;3]) -> Frame { Frame::from_pixel(w,h,image::Rgba([b,g,r,255])) }
fn tone(hz: f64, long: f64, loud: f64) -> Vec<[i16;2]> {
    (0..(long*48000.) as usize).map(|i| [((i as f64/48000.*hz*std::f64::consts::TAU).sin()*loud*32767.) as i16;2]).collect()
}
fn file(n: &str, seconds: f64, size: Size, sound: Option<Sound>) -> Facts {
    Facts { path: paths::path(&format!("/films/{n}")), seconds, size, rate: if seconds > 0. { 25. } else { 0. }, sound, ..Default::default() }
}
fn make(a: Value, files: Vec<Facts>) -> Res<Plan> { plan(&Args(a),files,&Default::default()) }
fn spot(p: &Plan, colours: &[[u8;3]], t: f64, at: (u32,u32)) -> [u8;3] {
    let mut reel = Flat(p.files.iter().zip(colours).map(|(f,c)| flat(f.size,*c)).collect(),p.pieces.iter().map(|x| x.file).collect());
    let f = Painter::new(p,&blocks).picture(t,&mut reel).unwrap();
    assert_eq!(f.dimensions(),p.size);
    let q = f.get_pixel(at.0,at.1).0;
    [q[2],q[1],q[0]]
}
fn close(a: [u8;3], b: [u8;3]) { assert!(a.iter().zip(b).all(|(a,b)| a.abs_diff(b) <= 2),"{a:?} and not {b:?}") }

#[test]
fn colours_are_the_ones_of_the_mac() {
    // Both sides were measured: these numbers come out of the Mac's own painter.
    for (set, from, to) in [
        (json!({}), [200,120,60], [200,120,60]),
        (json!({"brightness":0.1}), [200,120,60], [214,146,109]),
        (json!({"contrast":1.3}), [60,120,200], [0,81,203]),
        (json!({"colour":0}), [200,120,60], [140,140,140]),
        (json!({"colour":1.5}), [60,120,200], [0,120,227]),
        (json!({"brightness":0.1,"contrast":1.3,"colour":1.5}), [200,120,60], [242,103,0]),
        (json!({"warmth":1}), [200,120,60], [205,119,51]),
        (json!({"warmth":-1}), [60,120,200], [0,118,232]),
    ] {
        let mut a = json!({"clips":[{"file":"/films/a.mp4"}]});
        a.as_object_mut().unwrap().extend(set.as_object().unwrap().clone());
        close(spot(&make(a,vec![file("a.mp4",4.,(64,36),None)]).unwrap(),&[from],1.,(30,20)),to);
    }
}
#[test]
fn pieces_melt_fade_and_fill_the_new_shape() {
    let two = || vec![file("a.mp4",4.,(160,90),None),file("b.mp4",4.,(160,90),None)];
    let c = [[255,0,0],[0,0,255]];
    let p = make(json!({"clips":[{"file":"/films/a.mp4","from":1,"to":4},{"file":"/films/b.mp4"}],"dissolve":1,"fade":true}),two()).unwrap();
    assert_eq!((p.long,p.pieces[1].at,p.rate),(6.,2.,25.));
    close(spot(&p,&c,0.,(80,45)),[0,0,0]);
    close(spot(&p,&c,1.5,(80,45)),[255,0,0]);
    close(spot(&p,&c,2.5,(80,45)),[191,0,191]);
    close(spot(&p,&c,4.,(80,45)),[0,0,255]);
    // A photo in another shape stands whole on its own blurred and darker picture; a film fills it.
    let p = make(json!({"clips":[{"file":"/films/a.png"}],"shape":"9:16"}),vec![file("a.png",0.,(160,90),None)]).unwrap();
    assert_eq!((p.size,p.long),((90,160),3.));
    close(spot(&p,&[[255,255,255]],1.,(45,80)),[255,255,255]);
    close(spot(&p,&[[255,255,255]],1.,(45,5)),[242,242,242]);
    let p = make(json!({"clips":[{"file":"/films/a.mp4"}],"shape":"9:16"}),vec![file("a.mp4",4.,(160,90),None)]).unwrap();
    close(spot(&p,&[[255,255,255]],1.,(45,5)),[255,255,255]);
    let p = make(json!({"clips":[{"file":"/films/a.mp4"}],"shape":"9:16","fit":"bars"}),vec![file("a.mp4",4.,(160,90),None)]).unwrap();
    close(spot(&p,&[[255,255,255]],1.,(45,5)),[0,0,0]);
    // Words come when they should, and lie where they should.
    let p = make(json!({"clips":[{"file":"/films/a.mp4"}],"texts":[{"text":"A title","from":1,"to":2,"big":true},{"text":"late","from":9,"to":10}]}),vec![file("a.mp4",4.,(320,180),None)]).unwrap();
    close(spot(&p,&[[10,90,10]],0.5,(160,90)),[10,90,10]);
    close(spot(&p,&[[10,90,10]],1.5,(160,90)),[255,255,255]);
    close(spot(&p,&[[10,90,10]],1.5,(160,20)),[10,90,10]);
    assert!(p.notes[0].contains("starts at 9.0 s, but the video ends at 4.0 s"));
}
#[test]
fn speech_is_tidied_and_captions_follow_it() {
    // Three words of a second each, with an um and long pauses in between.
    let mut s = vec![];
    for loud in [0.03,0.,0.03,0.,0.03] { s.extend(tone(300.,if loud > 0. { 1. } else { 2. },loud)) }
    let mut sound = Sound::new(48000,s);
    let word = |t: &str, from: f64| Label { text: t.into(), from, to: from+1., ..Default::default() };
    sound.words = vec![word("Hello",0.),word("um,",3.),word("king.",6.)];
    let talk = || {
        let mut s = Sound::new(48000,sound.samples.clone());
        s.words = sound.words.clone();
        vec![file("t.mp4",7.,(64,36),Some(s))]
    };
    let p = make(json!({"clips":[{"file":"/films/t.mp4"}],"tidy":"pauses"}),talk()).unwrap();
    assert_eq!(p.pieces.len(),3);
    assert!((p.long-3.56).abs() < 0.1,"{}",p.long);
    let p = make(json!({"clips":[{"file":"/films/t.mp4"}],"tidy":"speech","captions":true,"even_sound":true}),talk()).unwrap();
    assert!(p.pieces.len() == 2 && p.captions == 1 && p.notes[0].starts_with("Tidied: 2 pieces were kept"));
    assert_eq!(p.labels.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),["Hello king."]);
    assert!(speech::srt(&p.labels).starts_with("1\n00:00:00,000 --> 00:00:02,430\nHello king.\n"));
    // Quiet, then loud enough, and never so loud that it cracks.
    let m = p.mix(0.2,0.8);
    assert_eq!(m.len(),(0.6*48000.) as usize*2);
    assert!((6000..=7200).contains(&m.iter().max().unwrap().unsigned_abs()));
}
#[test]
fn faster_is_not_higher() {
    let s = Sound::new(48000,tone(440.,4.,0.5));
    for speed in [0.5,1.5,3.] {
        let f = s.stretched(1.,3.,speed);
        assert_eq!(f.samples.len(),(96000./speed) as usize);
        let ups = f.samples.windows(2).filter(|w| w[0][0] < 0 && w[1][0] >= 0).count() as f64/(2./speed);
        assert!((ups-440.).abs() < 8.,"{ups} at {speed}");
        let mid = &f.samples[f.samples.len()/4..f.samples.len()*3/4];
        for bit in mid.chunks_exact(480) { assert!(bit.iter().any(|s| s[0] > 13000),"a hole at {speed}") }
    }
}
#[test]
fn music_lies_under_all_of_it() {
    let f = || vec![file("a.png",0.,(64,36),None),file("m.mp3",1.,(0,0),Some(Sound::new(44100,tone(220.,1.,0.5))))];
    let p = make(json!({"clips":[{"file":"/films/a.png","to":4}],"music":"/films/m.mp3"}),f()).unwrap();
    assert!(p.sound() && p.notes[0].contains("begins again each time its") && p.notes[0].contains("from the first second to the last"));
    let top = |a: f64, b: f64| *p.mix(a,b).iter().max().unwrap();
    assert!(top(0.,0.05) < 1500 && (11000..14500).contains(&top(1.5,2.)) && top(3.98,4.) < 1500);
    assert!(make(json!({"clips":[{"file":"/films/m.mp3"}],"music":"/films/m.mp3"}),f()).err().unwrap().contains("no video or picture"));
}

#[test]
fn colours_there_and_back() {
    use super::paint::*;
    let new = Paper { red: 0.2126, blue: 0.0722, full: false };
    for c in [[250_u8, 0, 0], [0, 127, 0], [0, 0, 253], [252, 254, 1], [128, 128, 128], [255, 255, 255], [0, 0, 0]] {
        let f = Frame::from_raw(6, 4, [c[2], c[1], c[0], 255].repeat(24)).unwrap();
        let g = unpacked(&packed(&f), 6, 4, (6, 4), new).unwrap();
        assert!(g.as_raw().chunks(4).all(|p| (0..3).all(|i| p[i].abs_diff(c[2 - i]) <= 3)), "{c:?} {:?}", &g.as_raw()[..4]);
    }
    // Lines longer than the picture, and more of them, as decoders like it.
    let mut b = vec![200; 16 * 8];
    b.extend([128; 64]);
    let g = unpacked(&b, 16, 8, (6, 4), Paper { red: 0.299, blue: 0.114, full: true }).unwrap();
    assert!(g.dimensions() == (6, 4) && g.as_raw()[..4] == [200, 200, 200, 255]);
    assert!(unpacked(&b[..100], 16, 8, (6, 4), new).is_none());
}

/// What the hearing on Windows made of bench/film/um.mp4, and where there is sound in it.
#[test]
fn an_um_goes_as_a_whole() {
    let said = [(" So", 26), (",", 62), (" um", 92), (",", 106), (" I", 128), (" think", 158), (" we", 168), (" should", 196), (",", 222), (" ah", 252), (",", 270), (" start", 310), (" the", 324), (" project", 370), (" on", 394), (" Monday", 434), (",", 452), (" um", 492), (",", 512), (" and", 528), (" then", 550), (",", 584), (" ah", 604), (",", 636), (" we", 646), (" can", 664), (" show", 692), (" it", 708), (" to", 718), (" the", 732), (" team", 758), (" on", 770), (" Friday", 812), (".", 826)];
    let loud = [(0.12, 0.44), (0.64, 0.94), (1.16, 2.0), (2.26, 2.58), (2.8, 4.4), (4.62, 4.92), (5.14, 5.6), (5.82, 6.16), (6.36, 7.76), (7.84, 8.3)];
    let mut samples = vec![[0_i16; 2]; 8000 * 83 / 10];
    for (a, b) in loud { samples[(a * 8000.) as usize..(b * 8000.) as usize].fill([9000; 2]) }
    let mut s = Sound::new(8000, samples);
    let words: Vec<_> = said.iter().map(|w| json!({"word": w.0, "t_dtw": w.1})).collect();
    s.words = speech::marked(&json!({"segments": [{"text": ""}, {"words": words}]}), 0., &s.stretches(0, 415));
    let near = |a: f64, b: f64| (a - b).abs() < 0.03;
    for (n, (a, b)) in s.words.iter().filter(|w| ["um,", "ah,"].contains(&w.text.as_str())).zip([loud[1], loud[3], loud[5], loud[7]]) {
        assert!(near(n.from, a) && near(n.to, b), "{} {} {}", n.text, n.from, n.to);
    }
    let p = Piece { file: 0, from: 0., to: 8.3, speed: 1., ..Default::default() };
    let l: Vec<_> = s.keep(&p, true).iter().map(|p| (p.from, p.to)).collect();
    assert_eq!(l.len(), 5, "{l:?}");
    for (i, (a, b)) in loud.iter().enumerate() {
        let um = [1, 3, 5, 7].contains(&i);
        assert!(if um { l.iter().all(|p| p.1 < *a || p.0 > *b) } else { l.iter().any(|p| p.0 < a + 0.03 && p.1 > b - 0.03) }, "{a} {b} {l:?}");
    }
}
