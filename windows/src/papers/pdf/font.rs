use super::*;

#[derive(Default)]
pub(super) struct Font {
    wide: bool,
    base: String,
    map: HashMap<usize, String>,
    first: usize,
    widths: Vec<f64>,
    /// The same for fonts with many letters.
    each: HashMap<usize, f64>,
    usual: Option<f64>,
}
fn code(v: V) -> Res<(usize, usize)> {
    let Str(s) = v else { return Err(BAD.into()) };
    if s.is_empty() || s.len() > 2 {
        return Err(BAD.into());
    }
    Ok((s.iter().fold(0, |n, &c| n * 256 + c as usize), s.len()))
}
fn unicode(b: &[u8]) -> String {
    String::from_utf16_lossy(&b.chunks_exact(2).map(|x| u16::from_be_bytes([x[0], x[1]])).collect::<Vec<_>>())
}
fn glyph(name: &str) -> String {
    let name = name.split('.').next().unwrap_or("");
    if name.len() == 1 {
        return name.into();
    }
    if let Some(h) = name.strip_prefix("uni").or_else(|| name.strip_prefix('u')) {
        if let Some(c) = u32::from_str_radix(h, 16).ok().and_then(char::from_u32) {
            return c.into();
        }
    }
    for (names,chars) in [
        ("space exclam quotedbl numbersign dollar percent ampersand quotesingle parenleft parenright asterisk plus comma hyphen period slash zero one two three four five six seven eight nine colon semicolon less equal greater question at"," !\"#$%&'()*+,-./0123456789:;<=>?@"),
        ("bracketleft backslash bracketright asciicircum underscore grave braceleft bar braceright asciitilde","[\\]^_`{|}~"),
        ("Euro bullet endash emdash quoteleft quoteright quotedblleft quotedblright ellipsis fi fl ff ffi ffl oe OE Lslash lslash dotlessi minus trademark dagger daggerdbl Scaron scaron Ydieresis Zcaron zcaron","€•–—‘’“”…ﬁﬂﬀﬃﬄœŒŁłı−™†‡ŠšŸŽž"),
        ("nonbreakingspace exclamdown cent sterling currency yen brokenbar section dieresis copyright ordfeminine guillemotleft logicalnot softhyphen registered macron degree plusminus twosuperior threesuperior acute mu paragraph periodcentered cedilla onesuperior ordmasculine guillemotright onequarter onehalf threequarters questiondown"," ¡¢£¤¥¦§¨©ª«¬­®¯°±²³´µ¶·¸¹º»¼½¾¿"),
        ("Agrave Aacute Acircumflex Atilde Adieresis Aring AE Ccedilla Egrave Eacute Ecircumflex Edieresis Igrave Iacute Icircumflex Idieresis Eth Ntilde Ograve Oacute Ocircumflex Otilde Odieresis multiply Oslash Ugrave Uacute Ucircumflex Udieresis Yacute Thorn germandbls agrave aacute acircumflex atilde adieresis aring ae ccedilla egrave eacute ecircumflex edieresis igrave iacute icircumflex idieresis eth ntilde ograve oacute ocircumflex otilde odieresis divide oslash ugrave uacute ucircumflex udieresis yacute thorn ydieresis","ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕÖ×ØÙÚÛÜÝÞßàáâãäåæçèéêëìíîïðñòóôõö÷øùúûüýþÿ"),
        ("alpha beta gamma delta epsilon1 zeta eta theta iota kappa lambda mu nu xi pi rho sigma tau upsilon phi chi psi omega epsilon theta1 pi1 rho1 sigma1 phi1 omicron","αβγδϵζηθικλμνξπρστυφχψωεϑϖϱςϕο"),
        ("Gamma Delta Theta Lambda Xi Pi Sigma Upsilon Phi Psi Omega Alpha Beta Epsilon Zeta Eta Iota Kappa Mu Nu Omicron Rho Tau Chi","ΓΔΘΛΞΠΣΥΦΨΩΑΒΕΖΗΙΚΜΝΟΡΤΧ"),
        ("lessequal greaterequal notequal equivalence similar approxequal proportional element infinity partialdiff gradient radical integral summation product arrowright arrowleft arrowup arrowdown arrowboth arrowdblright arrowdblleft universal existential logicaland logicalor union intersection propersubset reflexsubset propersuperset emptyset asteriskmath openbullet minusplus circleplus circlemultiply lscript star prime bardbl angbracketleft angbracketright radicalbig integraldisplay summationdisplay summationtext productdisplay integraltext producttext periodcentered negationslash circlecopyrt triangleright triangleleft perpendicular visiblespace fraction floorleft floorright ceilingleft ceilingright","≤≥≠≡∼≈∝∈∞∂∇√∫∑∏→←↑↓↔⇒⇐∀∃∧∨∪∩⊂⊆⊃∅∗∘∓⊕⊗ℓ⋆′‖⟨⟩√∫∑∑∏∫∏·̸◯▷◁⊥␣⁄⌊⌋⌈⌉"),
        ("parenleftbig parenrightbig parenleftBig parenrightBig parenleftbigg parenrightbigg parenleftBigg parenrightBigg bracketleftbig bracketrightbig bracketleftBig bracketrightBig bracketleftbigg bracketrightbigg bracketleftBigg bracketrightBigg braceleftbig bracerightbig braceleftBig bracerightBig braceleftbigg bracerightbigg braceleftBigg bracerightBigg","()()()()[][][][]{}{}{}{}")
    ]{
        if let Some((_,c))=names.split_whitespace().zip(chars.chars()).find(|(n,_)|*n==name){return c.into()}
    }
    "�".into()
}

impl Font {
    pub(super) fn load(doc: &Doc, v: &V) -> Res<Self> {
        let mut font = Self::default();
        let v = doc.resolve(v)?;
        let enc = doc.resolve(v.get("Encoding"))?;
        font.base = if enc.name().is_empty() { enc.get("BaseEncoding").name() } else { enc.name() }.into();
        font.wide = font.base.starts_with("Identity-") || v.get("Subtype").name() == "Type0";
        font.first = v.get("FirstChar").int().unwrap_or(0);
        font.widths = doc.resolve(v.get("Widths"))?.list().iter().map(V::num).collect();
        if let (Name(_), Ok(d)) = (v.get("Type"), doc.resolve(v.get("FontDescriptor"))) {
            // An old kind of font has its own list of which number is which letter, in plain words at its start.
            if let (true, Ok(b)) = (font.base.is_empty(), doc.stream(d.get("FontFile"))) {
                font.own(&b)
            }
        }
        let mut i = 0usize;
        for item in doc.resolve(enc.get("Differences"))?.list() {
            if let Some(c) = item.int() {
                i = c
            } else if i < 256 {
                font.map.insert(i, glyph(item.name()));
                i += 1
            }
        }
        if let Ref(_) = v.get("ToUnicode") {
            // Half a table is better than none.
            let _ = doc.stream(v.get("ToUnicode")).and_then(|b| font.cmap(&b));
        }
        if v.get("Subtype").name() != "Type0" {
            font.wide = false
        } else if let Some(d) = doc.resolve(v.get("DescendantFonts"))?.list().first() {
            let d = doc.resolve(d)?;
            font.usual = Some(doc.resolve(d.get("DW"))?.name().parse().unwrap_or(1000.));
            let l = doc.resolve(d.get("W"))?.list();
            let mut i = 0;
            while let (Some(from), Some(x)) = (l.get(i).and_then(V::int), l.get(i + 1)) {
                match (doc.resolve(x)?, l.get(i + 2)) {
                    (Array(w), _) => {
                        font.each.extend(w.iter().enumerate().map(|(n, w)| (from + n, w.num())));
                        i += 2
                    }
                    (to, Some(w)) => {
                        font.each.extend((from..=to.int().unwrap_or(0).min(65535)).map(|n| (n, w.num())));
                        i += 3
                    }
                    _ => break,
                }
                if font.each.len() > 200_000 {
                    break;
                }
            }
        }
        Ok(font)
    }
    fn own(&mut self, b: &[u8]) {
        let end = b.windows(5).position(|w| w == b"eexec").unwrap_or(b.len()).min(1 << 16);
        let mut l = Lex(&b[..end]);
        while l.more() {
            let w = l.word();
            if w.is_empty() {
                let _ = l.byte();
            } else if w == b"dup" {
                let mut next = l;
                if let (Some(k @ 0..=255), Ok(Name(n))) = (next.number(), next.value(0)) {
                    if next.word() == b"put" {
                        self.map.insert(k, glyph(&n));
                        l = next
                    }
                }
            }
        }
    }
    fn cmap(&mut self, b: &[u8]) -> Res<()> {
        let mut l = Lex(b);
        let mut count = 0;
        let mut budget = 4usize << 20;
        while l.more() {
            let w = l.word();
            if w.is_empty() {
                l.byte()?;
                continue;
            }
            if w != b"beginbfchar" && w != b"beginbfrange" {
                count = std::str::from_utf8(w).ok().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                continue;
            }
            for _ in 0..count {
                let (lo, width) = code(l.value(0)?)?;
                self.wide = width == 2;
                let hi = if w == b"beginbfchar" { lo } else { code(l.value(0)?)?.0 };
                let mut dest = l.value(0)?;
                for k in lo..=hi {
                    let bytes = match &dest {
                        Str(s) => s,
                        Array(a) => match a.get(k - lo) {
                            Some(Str(s)) => s,
                            _ => return Err(BAD.into()),
                        },
                        _ => return Err(BAD.into()),
                    };
                    budget = budget.checked_sub(bytes.len() + 16).ok_or(BIG)?;
                    self.map.insert(k, unicode(bytes));
                    if let Str(s) = &mut dest {
                        for c in s.iter_mut().rev() {
                            *c = c.wrapping_add(1);
                            if *c != 0 {
                                break;
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }
    pub(super) fn show(&self, b: &[u8], out: &mut String) -> Res<(f64, usize, usize)> {
        let (mut width, mut n, mut blanks) = (0., 0, 0);
        for chunk in b.chunks(if self.wide { 2 } else { 1 }) {
            let k = chunk.iter().fold(0usize, |n, &c| n * 256 + c as usize);
            width += match self.usual {
                Some(w) => self.each.get(&k).copied().unwrap_or(w),
                None => k.checked_sub(self.first).and_then(|i| self.widths.get(i)).copied().unwrap_or(if k == 32 { 250. } else { 500. }),
            };
            n += 1;
            blanks += (!self.wide && k == 32) as usize;
            if let Some(s) = self.map.get(&k) {
                out.push_str(s)
            } else if self.wide || (k < 32 && !matches!(k, 9 | 10 | 13)) {
                // The number of a shape in the font. Which letter that is, nobody says.
                out.push('�')
            } else if self.base == "MacRomanEncoding" && k >= 128 {
                out.push(MAC.chars().nth(k - 128).unwrap_or('�'))
            } else if matches!(self.base.as_str(), "" | "StandardEncoding") && k >= 161 {
                out.push(STANDARD.chars().nth(k - 161).unwrap_or('�'))
            } else {
                out.push(rtf::ansi(k as u8))
            }
            if out.len() > 4 << 20 {
                return Err(BIG.into());
            }
        }
        Ok((width / 1000., n, blanks))
    }
}
const STANDARD: &str = "¡¢£⁄¥ƒ§¤'“«‹›ﬁﬂ��–†‡·�¶•‚„”»…‰�¿`´ˆ˜¯˘˙¨�˚¸�˝˛ˇ—�����������������Æ�ª�ŁØŒº�����æ�ı�łøœß";
const MAC: &str =
    "ÄÅÇÉÑÖÜáàâäãåçéèêëíìîïñóòôöõúùûü†°¢£§•¶ß®©™´¨≠ÆØ∞±≤≥¥µ∂∑∏π∫ªºΩæø¿¡¬√ƒ≈∆«»… ÀÃÕŒœ–—“”‘’÷◊ÿŸ⁄€‹›ﬁﬂ‡·‚„‰ÂÊÁËÈÍÎÏÌÓÔÒÚÛÙıˆ˜¯˘˙˚¸˝˛ˇ";
