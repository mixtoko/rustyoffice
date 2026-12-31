//! Neutral model to RTF.
//!
//! In RTF a paragraph and its text say all their properties, whatever their style is: they are
//! worked out here from the defaults, the style and what is their own.
use ooxml::font_features as ff;
use ooxml::light_sort::LightSort as _;
use super::model::*;
use std::collections::HashMap;
use std::fmt::Write;
use std::rc::Rc;

mod math;
mod pictures;
mod shapes;
mod tables;

/// Most fonts, colours and authors: beyond, the first one.
const MAX_TABLE: usize = 4000;
const MAX_STYLES: usize = 3000;
/// The number of the first character style: those of paragraph go before.
const CHARACTER_STYLES: usize = 5000;

/// Points to twips.
fn tw(pt: f32) -> i64 {
    (pt * 20.).round().clamp(-1e6, 1e6) as i64
}
fn emu(pt: f32) -> i64 {
    (pt as f64 * 12_700.).round().clamp(-2e9, 2e9) as i64
}

/// `\sl1000` is the word for a line as high as what it has: the nearest one is said instead.
fn sl(v: i64) -> i64 {
    if v == 1000 { 1001 } else { v }
}
/// Text with the specials of RTF escaped and what is not ASCII as `\uN?`.
fn escape(s: &str, o: &mut String) {
    for c in s.chars() {
        match c {
            '\\' | '{' | '}' => {
                o.push('\\');
                o.push(c);
            }
            '\t' => o.push_str("\\tab "),
            '\n' => o.push_str("\\line "),
            '\u{A0}' => o.push_str("\\~"),
            '\u{AD}' => o.push_str("\\-"),
            '\u{2011}' => o.push_str("\\_"),
            c if c.is_control() => {}
            c if c.is_ascii() => o.push(c),
            c => {
                let mut b = [0u16; 2];
                for u in c.encode_utf16(&mut b) {
                    let _ = write!(o, "\\u{}?", *u as i16);
                }
            }
        }
    }
}
/// The same for a name in a table or a destination, where `;` ends it.
fn name(s: &str) -> String {
    let mut o = String::new();
    escape(&s.replace([';', '\n', '\t'], " "), &mut o);
    o
}

/// The languages by their Windows number; the first of each one is the usual.
const LANGUAGES: [(&str, u16); 53] = [
        ("ca-ES", 1027), ("de-DE", 1031), ("en-US", 1033), ("es-ES", 3082), ("es-ES", 1034), ("es-MX", 2058), ("es-AR", 11274), ("fr-FR", 1036), ("it-IT", 1040), ("nl-NL", 1043), ("pl-PL", 1045),
        ("pt-BR", 1046), ("ru-RU", 1049), ("eu-ES", 1069), ("gl-ES", 1110), ("en-GB", 2057), ("pt-PT", 2070), ("ar-SA", 1025), ("he-IL", 1037), ("fa-IR", 1065), ("ur-PK", 1056),
        ("zh-CN", 2052), ("zh-TW", 1028), ("ja-JP", 1041), ("ko-KR", 1042), ("cs-CZ", 1029), ("da-DK", 1030), ("el-GR", 1032), ("fi-FI", 1035), ("hu-HU", 1038), ("nb-NO", 1044),
        ("ro-RO", 1048), ("sk-SK", 1051), ("sv-SE", 1053), ("tr-TR", 1055), ("uk-UA", 1058), ("de-AT", 3079), ("de-CH", 2055), ("fr-CA", 3084), ("en-IN", 16393), ("fr-BE", 2060),
        ("ca-ES-valencia", 2051), ("sr-Cyrl-RS", 10266), ("sr-RS", 10266), ("sr-Latn-RS", 9242), ("sr-Latn-BA", 6170), ("sr-Cyrl-BA", 7194), ("bs-Latn-BA", 5146), ("hr-HR", 1050), ("sl-SI", 1060), ("bg-BG", 1026),
        ("vi-VN", 1066), ("th-TH", 1054),
];
/// Windows number of a language.
fn language(l: &str) -> Option<u16> {
    if l == NOT_CHECKED {
        return Some(1024);
    }
    LANGUAGES.iter().find(|x| x.0.eq_ignore_ascii_case(l)).or_else(|| LANGUAGES.iter().find(|x| l.len() == 2 && x.0[..2].eq_ignore_ascii_case(l))).map(|x| x.1)
}

/// The language with a Windows number.
pub fn language_of(n: u16) -> Option<&'static str> {
    LANGUAGES.iter().find(|x| x.1 == n).map(|x| x.0)
}

/// Word's date in an RTF (`2024-01-02T03:04:05`).
fn dttm(d: &str) -> Option<u32> {
    let n = |a: usize, b: usize| d.get(a..b)?.parse::<u32>().ok();
    let (y, m, day) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (h, min) = (n(11, 13).unwrap_or(0), n(14, 16).unwrap_or(0));
    if !(1900..=2411).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&day) || h > 23 || min > 59 {
        return None;
    }
    // Day of the week, from Sunday (Sakamoto).
    let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let yy = if m < 3 { y - 1 } else { y };
    let week = (yy + yy / 4 - yy / 100 + yy / 400 + t[m as usize - 1] + day) % 7;
    Some(min | h << 6 | day << 11 | m << 16 | (y - 1900) << 20 | week << 29)
}

/// What `o` says over what there was. Here the borders are added to those of the style.
fn over(p: &mut PropP, o: &PropP) {
    let borders = p.borders.take();
    p.over(o);
    p.borders = match (borders, &o.borders) {
        (Some(mut a), Some(b)) => {
            for (a, b) in a.iter_mut().zip(b) {
                if b.is_some() {
                    *a = b.clone();
                }
            }
            Some(a)
        }
        (a, b) => b.clone().or(a),
    };
}

/// Fonts, colours or authors, numbered in order of appearance.
#[derive(Default)]
struct Names {
    v: Vec<String>,
    at: HashMap<String, usize>,
}
impl Names {
    fn get(&mut self, s: &str) -> usize {
        if let Some(i) = self.at.get(s) {
            return *i;
        }
        if self.v.len() >= MAX_TABLE {
            return 0;
        }
        self.v.push(s.to_string());
        self.at.insert(s.to_string(), self.v.len() - 1);
        self.v.len() - 1
    }
}

/// A style with everything it takes from the ones it is based on.
#[derive(Clone, Default)]
struct Full {
    pp: PropP,
    pc: PropC,
    list: Option<(usize, u8)>,
    /// Left and first line without those of its lists: for a paragraph that takes the list off.
    bare: [Option<f32>; 2],
}
/// A numbering in use (`\ls`).
struct Num {
    list: usize,
    /// First number of each level, from the first one, if they are not those of the list.
    starts: Vec<u32>,
    count: [Option<u32>; 9],
}
#[derive(Clone, Copy, PartialEq)]
enum End {
    Par,
    /// The end of the section or the story ends it.
    Nothing,
    Cell,
}

struct RtfWriter<'a> {
    d: &'a Doc,
    by_id: HashMap<&'a str, &'a Style>,
    o: String,
    fonts: Names,
    colors: Names,
    authors: Names,
    /// Number of each style, in the order of the document.
    numbers: HashMap<&'a str, usize>,
    full: HashMap<String, Rc<Full>>,
    nums: Vec<Num>,
    instances: HashMap<(usize, u32), usize>,
    /// The numbering that the styles of each list go on with: the first one of its paragraphs.
    of_styles: HashMap<usize, u32>,
    /// The words of the change that is open.
    change: Option<String>,
    /// Tables open around the text.
    depth: usize,
    /// Named hidden sections open.
    hidden: Vec<(String, bool)>,
    comments: Vec<bool>,
    /// What goes before the text of the next paragraph.
    prefix: String,
    pictures: HashMap<usize, Option<pictures::Picture>>,
    depths: HashMap<u32, usize>,
    shapes: usize,
    /// Where the last one was put, in twips.
    corner: (i64, i64),
    /// In a header or a footer.
    apart_from_text: bool,
    in_note: bool,
    /// The next properties are of a character style.
    alone: bool,
    /// Of the section being written.
    page: Page,
    /// Whether what is inside of a form field is not written: it draws itself.
    drawn: bool,
    warnings: Vec<&'static str>,
}

/// The document in RTF, and what it cannot hold.
pub fn write(d: &Doc) -> (String, Vec<&'static str>) {
    let mut w = RtfWriter {
        d,
        by_id: d.by_id(),
        o: String::with_capacity(1 << 16),
        fonts: Names::default(),
        colors: Names::default(),
        authors: Names::default(),
        numbers: HashMap::new(),
        full: HashMap::new(),
        nums: vec![],
        instances: HashMap::new(),
        of_styles: HashMap::new(),
        change: None,
        depth: 0,
        hidden: vec![],
        comments: vec![false; d.comments.len()],
        prefix: String::new(),
        pictures: HashMap::new(),
        depths: d.depths.iter().enumerate().map(|(i, k)| (*k, i)).collect(),
        shapes: 0, corner: (0, 0), apart_from_text: false,
        in_note: false,
        alone: false,
        page: Page::default(),
        drawn: false,
        warnings: vec![],
    };
    // The first one is what `\deff0` and `\cf0` mean.
    w.fonts.get(d.default_rp.font.as_deref().unwrap_or("Times New Roman"));
    w.authors.get("Unknown");
    let normal = |s: &&Style| s.kind == StyleKind::Paragraph && matches!(s.id.as_str(), "Normal" | "Standard");
    // In an RTF read before, only the name says it.
    let named = |s: &&Style| s.kind == StyleKind::Paragraph && s.name.eq_ignore_ascii_case("normal");
    let zero = d.styles.iter().find(normal).or_else(|| d.styles.iter().find(named)).map(|s| s.id.as_str());
    let (mut n, mut c) = (1, CHARACTER_STYLES);
    for s in d.styles.iter().take(MAX_STYLES) {
        let k = if zero == Some(&s.id) { &mut 0 } else if s.kind == StyleKind::Paragraph { &mut n } else { &mut c };
        w.numbers.insert(&s.id, *k);
        *k += 1;
    }
    for s in &d.sections {
        super::references::each_paragraph(&s.blocks, &mut |p| {
            if let Some(l) = p.list.as_ref().or(p.counted.as_ref()).filter(|l| !l.unnumbered) {
                w.of_styles.entry(l.list).or_insert(l.instance);
            }
        });
    }
    let sheet = w.stylesheet();
    let body = w.body();
    (w.file(&sheet, &body), w.warnings)
}

impl<'a> RtfWriter<'a> {
    fn warn(&mut self, s: &'static str) {
        if !self.warnings.contains(&s) {
            self.warnings.push(s);
        }
    }
    /// Number of a colour; 0 is the one of the text.
    fn color(&mut self, c: &str) -> usize {
        if c.len() != 6 || !c.bytes().all(|b| b.is_ascii_hexdigit()) {
            return 0;
        }
        self.colors.get(&c.to_ascii_uppercase()) + 1
    }
    /// What is written while `f` runs, apart.
    fn apart(&mut self, f: impl FnOnce(&mut Self)) -> String {
        let before = std::mem::take(&mut self.o);
        f(self);
        std::mem::replace(&mut self.o, before)
    }

    // ---------- Styles ----------

    fn full(&mut self, id: &str) -> Rc<Full> {
        if let Some(f) = self.full.get(id) {
            return f.clone();
        }
        let mut chain = vec![];
        let mut at = Some(id);
        while let Some(s) = at.and_then(|i| self.by_id.get(i)).copied().filter(|s| chain.len() < 40 && !chain.iter().any(|x: &&Style| x.id == s.id)) {
            chain.push(s);
            at = s.parent.as_deref();
        }
        let mut f = Full { pp: self.d.default_pp.clone(), pc: self.d.default_rp.clone(), list: None, bare: [self.d.default_pp.left, self.d.default_pp.first_line] };
        if chain.first().is_some_and(|s| s.kind == StyleKind::Character) {
            f = Full::default();
        }
        for s in chain.iter().rev() {
            f.list = s.list.or(f.list);
            if s.list.is_some_and(|l| l.0 == NO_LIST) {
                [f.pp.left, f.pp.first_line] = f.bare;
            }
            if let Some(l) = s.list.and_then(|(l, n)| self.d.lists.get(l)?.levels.get(n as usize)) {
                (f.pp.left, f.pp.first_line) = (Some(l.left), Some(-l.indent));
            }
            f.bare = [s.pp.left.or(f.bare[0]), s.pp.first_line.or(f.bare[1])];
            over(&mut f.pp, &s.pp);
            f.pc.over(&s.pc);
        }
        let f = Rc::new(f);
        self.full.insert(id.to_string(), f.clone());
        f
    }
    fn stylesheet(&mut self) -> String {
        let d = self.d;
        let mut o = String::from("{\\stylesheet");
        if !self.numbers.values().any(|n| *n == 0) {
            let f = self.full("");
            let (p, c) = (self.ppr(&f.pp, None), self.rpr(&f.pc, None));
            let _ = write!(o, "\n{{\\s0\\snext0{p}{c} Normal;}}");
        }
        for s in &d.styles {
            let Some(n) = self.numbers.get(s.id.as_str()).copied() else { continue };
            let f = self.full(&s.id);
            let known = super::docx_write::KNOWN.iter().find(|k| k.0 == s.id || k.1 == s.id).map_or(s.name.as_str(), |k| k.2);
            let base = s.parent.as_deref().filter(|p| self.by_id.get(p).is_some_and(|x| x.kind == s.kind)).and_then(|p| self.numbers.get(p)).copied().filter(|b| *b != n);
            let base = base.map(|b| format!("\\sbasedon{b}")).unwrap_or_default();
            if s.kind == StyleKind::Character {
                self.alone = true;
                let c = self.rpr(&f.pc, None);
                let _ = write!(o, "\n{{\\*\\cs{n}\\additive{base}{c} {};}}", name(known));
                continue;
            }
            let list = f.list.and_then(|(l, k)| Some(format!("\\ls{}\\ilvl{k}", self.num(l, u32::MAX, None)?))).unwrap_or_default();
            let (p, c) = (self.ppr(&f.pp, None), self.rpr(&f.pc, None));
            let next = s.next.as_deref().and_then(|p| self.numbers.get(p)).copied().unwrap_or(n);
            let _ = write!(o, "\n{{\\s{n}{base}\\snext{next}{list}{p}{c} {};}}", name(known));
        }
        o + "}\n"
    }

    // ---------- Properties ----------

    /// Character properties, all of them. `on`: those of the paragraph, whose switches have to
    /// be turned off by name.
    fn rpr(&mut self, c: &PropC, on: Option<&PropC>) -> String {
        let mut o = String::new();
        // A character style only says what is its own.
        let alone = std::mem::take(&mut self.alone);
        let font = c.font.as_deref().unwrap_or(self.d.default_rp.font.as_deref().unwrap_or("Times New Roman"));
        // What it is asked for goes in its name, as LibreOffice has it.
        let font = match c.features.as_deref().map(ff::plain).filter(|f| !f.is_empty()) {
            Some(f) => self.fonts.get(&ff::join(font, &f)),
            None => self.fonts.get(font),
        };
        let half = |t: f32| ((t * 2.).round() as i64).clamp(2, 3276);
        let size = c.size.unwrap_or(10.);
        let complex = c.font_complex.is_some() || c.size_complex.is_some_and(|s| Some(s) != c.size) || c.bold_complex.is_some_and(|b| Some(b) != c.bold) || c.italic_complex.is_some_and(|b| Some(b) != c.italic);
        if complex {
            let f = self.fonts.get(c.font_complex.as_deref().unwrap_or(&c.font.clone().unwrap_or_else(|| "Times New Roman".into())));
            let _ = write!(o, "\\rtlch\\af{f}\\afs{}", half(c.size_complex.unwrap_or(size)));
            for (v, k) in [(c.bold_complex.or(c.bold), "\\ab"), (c.italic_complex.or(c.italic), "\\ai")] {
                if v == Some(true) {
                    o.push_str(k);
                }
            }
            o.push_str("\\ltrch");
        }
        if let Some(f) = c.font_east_asia.as_deref().filter(|f| Some(*f) != c.font.as_deref()) {
            let _ = write!(o, "\\dbch\\af{}\\loch", self.fonts.get(f));
        }
        if !alone || c.font.is_some() || c.features.is_some() {
            let _ = write!(o, "\\f{font}");
        }
        if !alone || c.size.is_some() {
            let _ = write!(o, "\\fs{}", half(size));
        }
        let hidden = self.hidden.iter().any(|h| h.1);
        let mut flag = |k: &str, v: bool, was: bool| {
            if v || was {
                let _ = write!(o, "\\{k}{}", if v { "" } else { "0" });
            }
        };
        let is = |v: Option<bool>| v == Some(true);
        let b = on.cloned().unwrap_or_default();
        flag("b", is(c.bold), is(b.bold));
        flag("i", is(c.italic), is(b.italic));
        flag("caps", is(c.caps), is(b.caps));
        flag("scaps", is(c.small_caps), is(b.small_caps));
        flag("strike", c.strike == Some(1), b.strike == Some(1));
        flag("outl", is(c.shape_outline), is(b.shape_outline));
        flag("shad", is(c.shadow), is(b.shadow));
        flag("v", is(c.hidden) || hidden, is(b.hidden));
        if let Some(r) = c.relief.filter(|r| *r != Relief::No || b.relief.is_some_and(|r| r != Relief::No)) {
            o.push_str(match r {
                Relief::Raised => "\\embo",
                Relief::Sunken => "\\impr",
                Relief::No => "\\embo0\\impr0",
            });
        }
        if let Some(e) = c.emphasis.filter(|e| *e != "none" || b.emphasis.is_some_and(|e| e != "none")) {
            o.push_str(super::looks::emphasis_rtf(e));
        }
        if let Some(Some(x)) = &c.border {
            o.push_str("\\chbrdr");
            if ["bottom", "left", "right"].iter().any(|s| c.kept.was(&format!("loext:border-{s}")) != c.kept.was("loext:border-top")) {
                self.warn(super::looks::SOME_SIDES);
            }
            self.border(&mut o, x);
        } else if matches!(c.border, Some(None)) {
            // Over that of the paragraph or of a style of letters.
            o.push_str("\\chbrdr\\brdrnone");
        }
        match (c.strike, b.strike) {
            (Some(2), _) => o.push_str("\\striked1"),
            (_, Some(2)) => o.push_str("\\striked0"),
            _ => {}
        }
        let under = match c.underline {
            Some(u) if u != Sub::No => super::looks::underline_rtf(u),
            _ if b.underline.is_some_and(|u| u != Sub::No) => "\\ulnone",
            _ => "",
        };
        o.push_str(under);
        if let Some(k) = c.underline_color.as_deref().filter(|_| c.underline.is_some_and(|u| u != Sub::No)) {
            let _ = write!(o, "\\ulc{}", self.color(k));
        }
        // The words of LibreOffice, like those of the underline: Word leaves them out.
        match c.overline {
            Some(u) if u != Sub::No => {
                o.push_str(&super::looks::underline_rtf(u).replace("ul", "ol"));
                if let Some(k) = c.overline_color.as_deref().filter(|k| *k != "auto") {
                    let _ = write!(o, "\\olc{}", self.color(k));
                }
            }
            _ if b.overline.is_some_and(|u| u != Sub::No) => o.push_str("\\olnone"),
            _ => {}
        }
        match c.vertical {
            Some(Vert::Super) => o.push_str("\\super"),
            Some(Vert::Sub) => o.push_str("\\sub"),
            _ if b.vertical.is_some_and(|v| v != Vert::Normal) => o.push_str("\\nosupersub"),
            _ => {}
        }
        if let Some(r) = c.raise.filter(|r| *r != 0. || b.raise.is_some_and(|x| x != 0.)) {
            let v = (r * 2.).round() as i64;
            let _ = if v < 0 { write!(o, "\\dn{}", (-v).min(3168)) } else { write!(o, "\\up{}", v.min(3168)) };
        }
        let color = |w: &mut Self, v: &Option<String>| v.as_deref().map_or(0, |k| w.color(k));
        let k = color(self, &c.color);
        if k > 0 || color(self, &b.color) > 0 {
            let _ = write!(o, "\\cf{k}");
        }
        let k = color(self, &c.highlight);
        if k > 0 {
            let _ = write!(o, "\\chshdng0\\chcbpat{k}");
        } else if color(self, &b.highlight) > 0 {
            o.push_str("\\chcbpat0");
        }
        if let Some(v) = c.char_spacing.filter(|v| *v != 0. || b.char_spacing.is_some_and(|x| x != 0.)) {
            let _ = write!(o, "\\expnd{}\\expndtw{}", (v * 4.).round() as i64, tw(v));
        }
        if let Some(v) = c.scale.filter(|v| *v != 100 || b.scale.is_some_and(|x| x != 100)) {
            let _ = write!(o, "\\charscalex{v}");
        }
        if let Some((d, fit)) = c.turn.filter(|t| t.0 != 0) {
            let _ = write!(o, "\\horzvert{}{}", !fit as u8, if d == 270 { "\\roturn270" } else { "" });
        }
        // RTF has no word for it: who does not know this one goes past it.
        if let Some(v) = c.opacity.filter(|v| *v < 100) {
            let _ = write!(o, "\\rofaint{}", 100 - v);
            self.warn("La transparencia de las letras solo la leen de un RTF los programas de RustyOffice.");
        }
        if let Some(v) = c.kern.filter(|v| *v || b.kern == Some(true)) {
            let _ = write!(o, "\\kerning{}", 2 * v as u8);
        }
        if let Some(n) = c.lang.as_deref().and_then(language) {
            let _ = write!(o, "\\lang{n}{}", if n == 1024 { "\\noproof" } else { "" });
        }
        if let Some(n) = c.lang_complex.as_deref().and_then(language) {
            let _ = write!(o, "\\alang{n}");
        }
        o
    }

    fn border(&mut self, o: &mut String, b: &Border) {
        let k = self.color(&b.color);
        let kind = match b.style {
            BorderStyle::Simple => "\\brdrs",
            BorderStyle::Double => "\\brdrdb",
            BorderStyle::Points => "\\brdrdot",
            BorderStyle::Dashed => "\\brdrdash",
            BorderStyle::Other(n) => super::borders::rtf(n),
        };
        let _ = write!(o, "{kind}\\brdrw{}", tw(b.width).clamp(2, 255));
        if b.space > 0. {
            let _ = write!(o, "\\brsp{}", tw(b.space).min(620));
        }
        let _ = write!(o, "\\brdrcf{k}");
    }

    /// Paragraph properties, all of them. `list`: its numbering and level.
    fn ppr(&mut self, p: &PropP, list: Option<(usize, u8)>) -> String {
        let mut o = String::new();
        if p.rtl == Some(true) {
            o.push_str("\\rtlpar");
        }
        o.push_str(match p.align {
            Some(Align::Center) => "\\qc",
            // The ones of RTF are of the page, and those of the model, of the paragraph.
            Some(Align::Right) if p.rtl == Some(true) => "\\ql",
            Some(Align::Right) => "\\qr",
            Some(Align::Just) => "\\qj",
            Some(Align::JustCenter) => {
                self.warn("La última línea centrada de un párrafo justificado no se guarda en RTF.");
                "\\qj"
            }
            Some(Align::JustThai) => "\\qt",
            Some(Align::JustAll) => "\\qd",
            _ if p.rtl == Some(true) => "\\qr",
            _ => "\\ql",
        });
        if let Some((n, l)) = list {
            let _ = write!(o, "\\ls{n}\\ilvl{l}");
        }
        for (k, v) in [("keepn", p.keep_next), ("keep", p.keep_lines), ("pagebb", p.page_break_before.filter(|_| self.depth == 0)), ("contextualspace", p.contextual), ("noline", p.line_numbers.map(|v| !v)), ("nosnaplinegrid", p.grid.map(|v| !v))] {
            if v == Some(true) {
                let _ = write!(o, "\\{k}");
            }
        }
        o.push_str(if p.widow_control == Some(false) { "\\nowidctlpar" } else { "\\widctlpar" });
        if p.hyphenate == Some(false) {
            o.push_str("\\hyphpar0");
        }
        if let Some(d) = p.drop_cap {
            let _ = write!(o, "\\pvpara\\phcol\\wraparound\\dropcapli{}\\dropcapt1\\dfrmtxtx{}", d.lines.clamp(1, 10), tw(d.distance).max(0));
        }
        for (k, v) in p.borders.iter().flatten().enumerate() {
            if let Some(Some(b)) = v {
                o.push_str(["\\brdrt", "\\brdrb", "\\brdrl", "\\brdrr"][k]);
                self.border(&mut o, b);
                if p.box_shadow == Some(true) {
                    o.push_str("\\brdrsh");
                }
            }
        }
        if let Some(Some(b)) = &p.between {
            o.push_str("\\brdrbtw");
            self.border(&mut o, b);
        }
        if let Some(c) = p.background.as_deref() {
            let k = self.color(c);
            if k > 0 {
                let _ = write!(o, "\\cbpat{k}");
            }
        }
        for t in p.tabs.iter().flatten() {
            o.push_str(match t.kind {
                TabKind::Left => "",
                TabKind::Center => "\\tqc",
                TabKind::Right => "\\tqr",
                TabKind::Decimal => "\\tqdec",
                TabKind::Clear => continue,
            });
            o.push_str(match t.fill {
                Some('.') => "\\tldot",
                Some('-') => "\\tlhyph",
                Some('_') => "\\tlul",
                Some('·') => "\\tlmdot",
                _ => "",
            });
            let _ = write!(o, "\\tx{}", tw(t.pos));
        }
        let (l, r, f) = (tw(p.left.unwrap_or(0.)), tw(p.right.unwrap_or(0.)), tw(p.first_line.unwrap_or(0.)));
        // `\li` is the left side, and `\lin` the start of the paragraph.
        let (a, b) = if p.rtl == Some(true) { (r, l) } else { (l, r) };
        let _ = write!(o, "\\fi{f}\\li{a}\\lin{l}\\ri{b}\\rin{r}\\sb{}\\sa{}", tw(p.before.unwrap_or(0.)).max(0), tw(p.after.unwrap_or(0.)).max(0));
        let _ = match p.line_spacing {
            Some(LineRule::Prop(m) | LineRule::Added(_, m)) if (m - 1.).abs() > 0.002 => write!(o, "\\sl{}\\slmult1", sl((m * 240.).round() as i64)),
            Some(LineRule::Exact(v)) => write!(o, "\\sl-{}\\slmult0", sl(tw(v).max(1))),
            Some(LineRule::AtLeast(v)) if v > 0. => write!(o, "\\sl{}\\slmult0", sl(tw(v))),
            _ => Ok(()),
        };
        if let Some(n) = p.outline.map(|n| if n == 0 { 10 } else { n }).filter(|n| *n <= 10) {
            let _ = write!(o, "\\outlinelevel{}", n - 1);
        }
        o.push_str(match p.word.get("w:textAlignment", "w:val") {
            Some("top") => "\\fahang",
            Some("center") => "\\facenter",
            Some("baseline") => "\\faroman",
            Some("bottom") => "\\favar",
            _ => "",
        });
        o
    }

    // ---------- Lists ----------

    /// `\ls` of a numbering: those that go on counting share it.
    fn num(&mut self, list: usize, instance: u32, restart: Option<(u8, u32)>) -> Option<usize> {
        let levels = &self.d.lists.get(list)?.levels;
        let instance = if instance == u32::MAX { self.of_styles.get(&list).copied().unwrap_or(instance) } else { instance };
        if let (Some(n), None) = (self.instances.get(&(list, instance)), restart) {
            return Some(*n);
        }
        // Another numbering of the same list starts again; the first one does not need it.
        let used = self.instances.keys().any(|k| k.0 == list);
        let mut starts: Vec<u32> = if used || restart.is_some() { levels.iter().take(9).map(|l| l.start).collect() } else { vec![] };
        if let Some((k, v)) = restart {
            if let Some(s) = starts.get_mut(k as usize) {
                *s = v;
            }
        }
        if self.nums.len() >= 4000 {
            return None;
        }
        self.nums.push(Num { list, starts, count: [None; 9] });
        self.instances.insert((list, instance), self.nums.len());
        Some(self.nums.len())
    }
    /// The number of an item as text, for the programs that do not know lists.
    fn mark(&mut self, ls: usize, level: usize) -> String {
        let d = self.d;
        let Some(n) = self.nums.get_mut(ls - 1) else { return String::new() };
        let levels = &d.lists[n.list].levels;
        let start = |k: usize| n.starts.get(k).copied().unwrap_or(levels.get(k).map_or(1, |l| l.start));
        let first = [0, 1, 2, 3, 4, 5, 6, 7, 8].map(start);
        n.count[level] = Some(n.count[level].map_or(first[level], |v| v.saturating_add(1)));
        n.count[level + 1..].fill(None);
        let Some(l) = levels.get(level) else { return String::new() };
        let mut o = String::new();
        let mut it = l.text.chars().peekable();
        while let Some(c) = it.next() {
            match it.peek().and_then(|x| x.to_digit(10)).filter(|x| c == '%' && l.format != NumFormat::Bullet && (1..=9).contains(x)) {
                Some(k) => {
                    it.next();
                    let k = k as usize - 1;
                    let format = levels.get(k).map_or(NumFormat::Decimal, |l| l.format);
                    o.push_str(&figure(n.count[k].unwrap_or(first[k]), format));
                }
                None => o.push(c),
            }
        }
        o
    }
    fn list_tables(&mut self) -> String {
        if self.nums.is_empty() {
            return String::new();
        }
        let d = self.d;
        let mut o = String::from("{\\*\\listtable");
        let mut ids: Vec<usize> = self.nums.iter().map(|n| n.list).collect();
        ids.light_sort();
        ids.dedup();
        // The numbering that begins again is another list, with the same levels: LibreOffice does not
        // look at where an override begins, and it went on counting.
        let all: Vec<(usize, Vec<u32>)> = ids.iter().map(|id| (*id, vec![])).chain(self.nums.iter().filter(|n| !n.starts.is_empty()).map(|n| (n.list, n.starts.clone()))).collect();
        for (at, (id, starts)) in all.iter().enumerate() {
            let _ = write!(o, "\n{{\\list\\listtemplateid{}", at + 1);
            for k in 0..9 {
                // All nine have to be there.
                let none = Level { format: NumFormat::Nothing, text: String::new(), continues: Continue::Nothing, left: 0., indent: 0., ..Default::default() };
                let mut l = d.lists[*id].levels.get(k).unwrap_or(&none).clone();
                l.start = starts.get(k).copied().unwrap_or(l.start);
                self.level(&l, &mut o);
            }
            let _ = write!(o, "{{\\listname ;}}\\listid{}}}", at + 1);
        }
        let mut apart = ids.len();
        o.push_str("}\n{\\*\\listoverridetable");
        for (k, n) in self.nums.iter().enumerate() {
            let id = if n.starts.is_empty() {
                ids.binary_search(&n.list).unwrap_or(0) + 1
            } else {
                apart += 1;
                apart
            };
            let _ = write!(o, "\n{{\\listoverride\\listid{id}\\listoverridecount0\\ls{}}}", k + 1);
        }
        o + "}\n"
    }
    fn level(&mut self, l: &Level, o: &mut String) {
        let nfc = l.format.rtf();
        let jc = match l.align {
            Align::Center => 1,
            Align::Right => 2,
            _ => 0,
        };
        let follow = match l.continues {
            Continue::Tab => 0,
            Continue::Space => 1,
            Continue::Nothing => 2,
        };
        let _ = write!(o, "{{\\listlevel\\levelnfc{nfc}\\levelnfcn{nfc}\\leveljc{jc}\\leveljcn{jc}\\levelfollow{follow}\\levelstartat{}", l.start.min(32_767));
        if l.word.get("w:lvlRestart", "w:val") == Some("0") {
            o.push_str("\\levelnorestart1");
        }
        if l.word.on("w:isLgl") {
            o.push_str("\\levellegal1");
        }
        // The text, with its length first and the levels it shows as characters 0 to 8; then,
        // where those are.
        let (mut text, mut places, mut len) = (String::new(), String::new(), 0);
        let mut it = l.text.chars().peekable();
        while let Some(c) = it.next() {
            let level = it.peek().and_then(|d| d.to_digit(10)).filter(|d| c == '%' && nfc != 23 && (1..=9).contains(d));
            let size = level.map_or(c.len_utf16(), |_| 1);
            if len + size > 255 {
                break;
            }
            len += size;
            match level {
                Some(d) => {
                    it.next();
                    let _ = write!(text, "\\'{:02x}", d - 1);
                    let _ = write!(places, "\\'{len:02x}");
                }
                None if c == ';' => text.push_str("\\'3b"),
                None => escape(c.encode_utf8(&mut [0; 4]), &mut text),
            }
        }
        let _ = write!(o, "{{\\leveltext\\'{len:02x}{text};}}{{\\levelnumbers{places};}}");
        let p = &l.pc;
        for (v, k) in [(p.bold, "b"), (p.italic, "i"), (p.caps, "caps"), (p.small_caps, "scaps")] {
            if v == Some(false) {
                let _ = write!(o, "\\{k}0");
            }
        }
        // Only what is its own, as in a character style. Whether it is hidden is not of the text around it.
        let own = PropC { font: p.font.clone().filter(|f| !f.eq_ignore_ascii_case("OpenSymbol")), ..p.clone() };
        let around = std::mem::take(&mut self.hidden);
        self.alone = true;
        o.push_str(&self.rpr(&own, None));
        self.hidden = around;
        if p.color.as_deref() == Some("auto") {
            o.push_str("\\cf0");
        }
        let _ = write!(o, "\\fi{}\\li{}", tw(-l.indent), tw(l.left));
        if let Some(t) = l.tab.filter(|_| l.continues == Continue::Tab) {
            let _ = write!(o, "\\jclisttab\\tx{}", tw(t));
        }
        o.push('}');
    }

    // ---------- Text ----------

    fn blocks(&mut self, v: &[Block], last: End) {
        let shown = |b: &Block| !matches!(b, Block::Open(_) | Block::Close(_));
        let end = v.iter().rposition(shown);
        for (i, b) in v.iter().enumerate() {
            let e = if Some(i) == end { last } else { End::Par };
            match b {
                Block::P(p) => self.paragraph(p, e, false),
                Block::T(t) => {
                    if t.cell_spacing.is_some() {
                        self.warn("El espacio entre las celdas de una tabla no se guarda en RTF.");
                    }
                    self.table(t);
                    // Something has to come after a table, as small as it can be: in a page that the table
                    // fills, such as an envelope, a line of text would open another one.
                    let next = v[i + 1..].iter().find(|b| shown(b));
                    // Two with places of their own are two already.
                    if e != End::Par || matches!(next, Some(Block::T(n)) if t.float.is_none() || n.float.is_none() || t.float == n.float) {
                        let pp = PropP { before: Some(0.), after: Some(0.), line_spacing: Some(LineRule::Exact(1.)), ..Default::default() };
                        self.paragraph(&Paragraph { pp, pc: PropC { size: Some(1.), ..Default::default() }, ..Default::default() }, e, false);
                    }
                }
                Block::Index(x) => self.index(x, e),
                Block::Open(s) => {
                    self.warn(if s.hidden { "Las secciones ocultas se guardan en RTF como texto oculto." } else { "Las secciones con nombre no se guardan en RTF, solo su contenido." });
                    self.hidden.push((s.name.clone(), s.hidden));
                }
                Block::Close(_) => {
                    self.hidden.pop();
                }
            }
        }
        if end.is_none() && last != End::Par {
            self.paragraph(&Paragraph::default(), last, false);
        }
    }

    /// The field of an index, around its last result.
    fn index(&mut self, x: &Index, end: End) {
        self.blocks(&x.title, End::Par);
        if matches!(x.kind, IndexKind::Other(_)) {
            return self.blocks(&x.blocks, end);
        }
        let (Some(Block::P(_)), Some(Block::P(last))) = (x.blocks.first(), x.blocks.last()) else {
            return self.blocks(&x.blocks, end);
        };
        let mut i = String::new();
        escape(&super::references::index_instruction(x).0, &mut i);
        // Of who inserted all that it shows.
        let c = super::deletions::of_index(x).map_or(String::new(), |m| self.told(&m) + " ");
        self.prefix = format!("{{\\field{}{{\\*\\fldinst{{{c}{i}}}}}{{\\fldrslt ", if x.locked { "\\fldlock" } else { "" });
        let n = x.blocks.len();
        if n > 1 {
            self.blocks(&x.blocks[..n - 1], End::Par);
        }
        self.paragraph(last, end, true);
    }

    /// `closes`: a field that began in another paragraph ends here.
    fn paragraph(&mut self, p: &Paragraph, end: End, closes: bool) {
        if let Some((frame, rest)) = super::typography::split_drop_cap(p) {
            self.paragraph(&frame, End::Par, false);
            return self.paragraph(&rest, end, closes);
        }
        let base = self.full(p.style.as_deref().unwrap_or(""));
        let mut pp = base.pp.clone();
        let mut list = None;
        match &p.list {
            Some(l) if l.list == NO_LIST => [pp.left, pp.first_line] = base.bare,
            Some(l) => {
                if let Some(level) = self.d.lists.get(l.list).and_then(|x| x.levels.get(l.level as usize)) {
                    pp.left = Some(level.left);
                    pp.first_line = Some(if l.unnumbered { 0. } else { -level.indent });
                }
                if !l.unnumbered && l.level < 9 {
                    list = self.num(l.list, l.instance, l.restart.map(|r| (l.level, r))).map(|n| (n, l.level));
                }
            }
            None => list = base.list.filter(|l| l.1 < 9).and_then(|(l, k)| {
                let c = p.counted.as_ref().filter(|c| (c.list, c.level) == (l, k));
                Some((self.num(l, c.map_or(u32::MAX, |c| c.instance), c.and_then(|c| c.restart).map(|r| (k, r)))?, k))
            }),
        }
        over(&mut pp, &p.pp);
        let mut head = String::from("\\pard\\plain");
        if self.depth > 0 {
            let _ = write!(head, "\\intbl\\itap{}", self.depth);
        }
        if let Some(n) = p.style.as_deref().and_then(|s| self.numbers.get(s)) {
            let _ = write!(head, "\\s{n}");
        }
        head += &self.ppr(&pp, list);
        let mut mark = base.pc.clone();
        mark.over(&p.pc);
        head += &self.rpr(&mark, Some(&base.pc));
        head.push(' ');
        self.o.push_str(&head);
        if let Some((n, l)) = list {
            let text = self.mark(n, l as usize);
            let level = &self.d.lists[self.nums[n - 1].list].levels[l as usize];
            let after = match level.continues {
                Continue::Tab => "\\tab ",
                Continue::Space => " ",
                Continue::Nothing => "",
            };
            let mut t = String::new();
            escape(&text, &mut t);
            let _ = write!(self.o, "{{\\listtext {t}{after}}}");
        }
        let prefix = std::mem::take(&mut self.prefix);
        self.o.push_str(&prefix);
        self.inside(&p.ins, &base.pc);
        if closes {
            // Out of the field, the properties are again those of the paragraph it began in.
            let _ = write!(self.o, "}}}}{head}");
        }
        if p.before.is_some() {
            self.warn(super::docx_read::FORMAT_CHANGES);
        }
        // The change of an empty cell, that its row says too, would be for LibreOffice the beginning of one
        // that goes on through all that comes after the table.
        let said = !(matches!(end, End::Cell) && p.ins.is_empty());
        if let (End::Par | End::Cell, Some(m), true) = (end, &p.mark, said) {
            let c = self.told(m);
            let word = match end {
                End::Par => "\\par",
                _ if self.depth > 1 => "\\nestcell{\\nonesttables\\par}",
                _ => "\\cell",
            };
            let _ = writeln!(self.o, "{{{c}{word}}}");
            return;
        }
        // LibreOffice gives the number the colour of the end of its paragraph, over that of the level.
        let color = list.and_then(|(n, l)| self.d.lists[self.nums[n - 1].list].levels[l as usize].pc.color.clone()).filter(|c| matches!(end, End::Par) && !p.ins.is_empty() && mark.color.as_ref() != Some(c));
        if let Some(c) = color {
            let k = self.color(&c);
            let _ = writeln!(self.o, "{{\\cf{k}\\par}}");
            return;
        }
        self.o.push_str(match end {
            End::Par => "\\par\n",
            // An empty one would not be there without its end.
            End::Nothing if p.ins.is_empty() && self.depth == 0 => "\\par\n",
            End::Nothing => "\n",
            End::Cell if self.depth > 1 => "\\nestcell{\\nonesttables\\par}\n",
            End::Cell => "\\cell\n",
        });
    }

    /// A run of text or something in it, with its properties.
    fn run(&mut self, base: &PropC, style: Option<&str>, pc: &PropC, body: &str) {
        let mut c = base.clone();
        let mut o = String::from("{");
        if let Some(s) = style {
            let f = self.full(s);
            c.over(&f.pc);
            if let Some(n) = self.numbers.get(s).filter(|n| **n >= CHARACTER_STYLES) {
                let _ = write!(o, "\\cs{n}");
            }
        }
        c.over(pc);
        o += &self.rpr(&c, Some(base));
        o += self.change.as_deref().unwrap_or("");
        let _ = write!(self.o, "{o} {body}}}");
    }
    fn changed(&self) -> String {
        self.change.clone().unwrap_or_default()
    }
    /// The words of a change.
    fn told(&mut self, m: &Mark) -> String {
        let mut o = String::new();
        let mut one = |a: &str, author: &str, b: &str, date: &str| {
            let date = super::model::date_and_note(date).0;
            let _ = write!(o, "{a}{}", self.authors.get(author));
            if let Some(w) = dttm(date) {
                let _ = write!(o, "{b}{}", w as i32);
            }
        };
        let inserted = if m.kind == ChangeKind::Insertion { Some((&m.author, &m.date)) } else { m.inserted.as_deref().map(|x| (&x.0, &x.1)) };
        if let Some((author, date)) = inserted {
            one("\\revised\\revauth", author, "\\revdttm", date);
        }
        if m.kind == ChangeKind::Deleted {
            one("\\deleted\\revauthdel", &m.author, "\\revdttmdel", &m.date);
        }
        o
    }
    fn field(&mut self, instr: &str, result: &str) -> String {
        let mut i = String::new();
        escape(instr, &mut i);
        // Said of the whole field, LibreOffice takes all that comes after it as part of the change,
        // and rejecting it would leave nothing of that: it says it of the pieces, as Word does.
        let c = self.changed();
        format!("{{\\field{{\\*\\fldinst{{{c}{i}}}}}{{\\fldrslt {result}}}}}")
    }

    /// A text with its phonetic guide, as the field of Word.
    fn guided(&mut self, r: &super::ruby::Ruby, ins: &[Ins], base: &PropC) {
        let text: String = ins.iter().filter_map(|i| if let Ins::Text { t, .. } = i { Some(t.as_str()) } else { None }).collect();
        let Some(Ins::Text { style, pc, .. }) = ins.first() else { return };
        let style_size = |s: &mut Self, id: &Option<String>| id.as_deref().and_then(|id| s.full(id).pc.size);
        let own = pc.size.or_else(|| style_size(self, style)).or(base.size).unwrap_or(12.);
        let size = r.pc.size.or_else(|| style_size(self, &r.style)).unwrap_or(own / 2.);
        let q = ooxml::ruby::Eq { align: r.align, font: r.pc.font.clone(), size: Some(size), raise: Some(r.raise.unwrap_or(own)), guide: r.text.clone(), base: text };
        let mut t = String::new();
        escape(&format!(" {} ", q.write()), &mut t);
        let before = std::mem::take(&mut self.o);
        self.run(base, style.as_deref(), pc, &t);
        let i = std::mem::replace(&mut self.o, before);
        let _ = write!(self.o, "{{\\field{{\\*\\fldinst{{{i}}}}}{{\\fldrslt }}}}");
    }

    fn inside(&mut self, ins: &[Ins], base: &PropC) {
        // What is open, and what closes it.
        let mut open: Vec<bool> = vec![];
        let none = PropC::default();
        let mut under = 0;
        for at in shapes::order(ins) {
            let i = &ins[at];
            if self.drawn && !matches!(i, Ins::FormEnd) || at < under {
                continue;
            }
            match i {
                Ins::Text { t, style, pc } => {
                    if !t.is_empty() {
                        let mut x = String::with_capacity(t.len());
                        escape(t, &mut x);
                        self.run(base, style.as_deref(), pc, &x);
                    }
                }
                Ins::Tab { pc } => self.run(base, None, pc, "\\tab "),
                Ins::Break(b, _) => match b {
                    Break::Line => self.run(base, None, &none, "\\line "),
                    Break::Page | Break::Column if self.depth == 0 => {
                        let word = if *b == Break::Page { "\\page " } else { "\\column " };
                        match &self.change {
                            Some(c) => {
                                let _ = write!(self.o, "{{{c}{word}}}");
                            }
                            None => self.o.push_str(word),
                        }
                    }
                    _ => {}
                },
                Ins::Field { field: Field::TocEntry { text, level, .. }, .. } => {
                    let mut t = String::new();
                    escape(text, &mut t);
                    let _ = write!(self.o, "{{\\tc\\tcl{level}{{\\v {t}}}}}");
                }
                Ins::Field { field: Field::IndexEntry { levels, strong, more }, .. } => {
                    let mut t = String::new();
                    escape(&levels.iter().map(|l| l.replace(':', "\\:")).collect::<Vec<_>>().join(":"), &mut t);
                    let c = self.changed();
                    // Outside, on rejecting it LibreOffice takes all that comes next.
                    let look = [(*strong, "\\bxe"), (more.contains(" \\i"), "\\ixe")].map(|(is, k)| if is { k } else { "" }).concat();
                    let _ = write!(self.o, "{{\\xe{look}{{{c}\\v {t}}}}}");
                }
                Ins::Field { text, pc, .. } if super::forms::whole_field(ins, at) => {
                    let mut t = String::new();
                    escape(text, &mut t);
                    self.run(base, None, pc, &t);
                }
                Ins::Field { field, text, pc } => {
                    let instr = instruction(field);
                    let mut t = String::new();
                    escape(text, &mut t);
                    let before = std::mem::take(&mut self.o);
                    self.run(base, None, pc, &t);
                    let r = std::mem::replace(&mut self.o, before);
                    let f = self.field(&instr, &r);
                    self.o.push_str(&f);
                }
                Ins::LinkStart(d) => {
                    if let Some(k) = open.iter().rposition(|l| *l) {
                        (k..open.len()).for_each(|_| self.o.push_str("}}"));
                        open.truncate(k);
                    }
                    open.push(true);
                    let mut i = String::new();
                    let clean = d.to.replace(['"', '\n', '\r'], "");
                    escape(&match clean.strip_prefix('#') {
                        Some(m) => format!(" HYPERLINK \\l \"{m}\" "),
                        None => format!(" HYPERLINK \"{}\" ", clean.replace('\\', "\\\\")),
                    }, &mut i);
                    let c = match &self.change {
                        Some(c) => c.clone() + " ",
                        None => super::deletions::of_link(&ins[at + 1..]).map_or(String::new(), |m| self.told(&m) + " "),
                    };
                    let _ = write!(self.o, "{{\\field{{\\*\\fldinst{{{c}{i}}}}}{{\\fldrslt ");
                }
                Ins::LinkEnd => {
                    if open.last() == Some(&true) {
                        open.pop();
                        self.o.push_str("}}");
                    }
                }
                Ins::FormStart(f) => {
                    let shown: String = ins[at + 1..].iter().take_while(|i| !matches!(i, Ins::FormEnd)).take(50).filter_map(|i| if let Ins::Text { t, .. } = i { Some(&**t) } else { None }).collect();
                    let c = self.change.clone().or_else(|| super::deletions::of_link(&ins[at + 1..]).map(|m| self.told(&m)));
                    let x = self.form(f, &shown, c.as_deref().unwrap_or(""));
                    self.o.push_str(&x);
                    self.drawn = matches!(f.kind, FormKind::Check(_));
                    open.push(false);
                }
                Ins::RubyStart(r) => {
                    let n = ins[at..].iter().position(|i| matches!(i, Ins::RubyEnd)).unwrap_or(0);
                    let base_text = &ins[at + 1..at + n.max(1)];
                    // The field only has room for text.
                    if !base_text.is_empty() && base_text.iter().all(|i| matches!(i, Ins::Text { .. })) {
                        self.guided(r, base_text, base);
                        under = at + n;
                    } else {
                        self.warn("Las guías fonéticas que están sobre algo más que texto, como un campo, no se guardan en RTF.");
                    }
                }
                Ins::RubyEnd => {}
                Ins::FormEnd => {
                    self.drawn = false;
                    if let Some(k) = open.iter().rposition(|l| !*l) {
                        (k..open.len()).for_each(|_| self.o.push_str("}}"));
                        open.truncate(k);
                    }
                }
                Ins::BookmarkStart(n) => {
                    let _ = write!(self.o, "{{\\*\\bkmkstart {}}}", name(n));
                }
                Ins::BookmarkEnd(n) => {
                    let _ = write!(self.o, "{{\\*\\bkmkend {}}}", name(n));
                }
                Ins::Note { final_, body, pc, mark: own } => {
                    if self.in_note {
                        continue;
                    }
                    let mark = PropC { vertical: Some(Vert::Super), ..pc.clone() };
                    let signs = self.d.note_numbers[usize::from(*final_)].signs.each_ref().map(|s| {
                        let mut o = String::new();
                        escape(s, &mut o);
                        o
                    });
                    let shown = own.as_ref().map(|m| {
                        let mut o = String::new();
                        escape(m, &mut o);
                        o
                    });
                    let number = shown.clone().unwrap_or_else(|| format!("{}\\chftn {}", signs[0], signs[1]));
                    let text = self.story(|w| {
                        w.in_note = true;
                        // With a hanging indent, the text goes where it says.
                        let hanging = match body.first() {
                            Some(Block::P(p)) => p.pp.first_line.or_else(|| w.full(p.style.as_deref().unwrap_or("")).pp.first_line).unwrap_or(0.) < 0.,
                            _ => false,
                        };
                        w.prefix = format!("{{\\super {number}}}{}", if hanging { "\\tab " } else { "{ }" });
                        w.blocks(body, End::Nothing);
                        w.in_note = false;
                    });
                    let number = shown.as_deref().unwrap_or("\\chftn ");
                    self.run(base, None, &mark, &format!("{number}{{\\footnote{} {text}}}", if *final_ { "\\ftnalt" } else { "" }));
                }
                // Its picture comes next, and is what goes.
                Ins::Object(_) => {}
                Ins::Image(im) => {
                    if im.map.is_some() {
                        self.warn("Las zonas con enlace de las imágenes no se guardan en RTF.");
                    }
                    if im.kept.control.is_some() {
                        self.warn("Los controles de formulario se guardan en RTF como una imagen.");
                    }
                    self.image(im)
                }
                // Those that could be painted came as pictures.
                Ins::Chart(_) => self.warn("Algún gráfico no se pudo guardar en RTF."),
                Ins::TextBox(b) => self.text_box(b),
                Ins::Figure(f) => self.figure(f),
                Ins::Label(l) => self.label(l),
                Ins::Formula(e) => {
                    let x = math::write(&super::formulas::to_omml(e, &[]));
                    let _ = match self.changed() {
                        c if c.is_empty() => write!(self.o, "{x}"),
                        c => write!(self.o, "{{{c}{x}}}"),
                    };
                }
                Ins::CommentStart(i) => {
                    let _ = write!(self.o, "{{\\*\\atrfstart {i}}}");
                }
                Ins::CommentEnd(i) => self.comment(*i),
                Ins::ChangeStart { .. } => self.change = super::deletions::change(i).map(|m| self.told(&m)),
                Ins::ChangeEnd(_) => self.change = None,
                Ins::FormatStart(_) => self.warn(super::docx_read::FORMAT_CHANGES),
                Ins::FormatEnd | Ins::DeletedBreak(_) => {}
            }
        }
        self.drawn = false;
        open.iter().for_each(|_| self.o.push_str("}}"));
    }

    /// Text that goes apart, outside the tables and changes around it.
    fn story(&mut self, f: impl FnOnce(&mut Self)) -> String {
        let (depth, change, prefix) = (std::mem::take(&mut self.depth), self.change.take(), std::mem::take(&mut self.prefix));
        let o = self.apart(f);
        (self.depth, self.change, self.prefix) = (depth, change, prefix);
        o
    }

    fn comment(&mut self, i: usize) {
        let Some(c) = self.d.comments.get(i).filter(|_| !std::mem::replace(&mut self.comments[i], true)) else { return };
        let text = self.story(|w| w.blocks(&c.blocks, End::Nothing));
        let date = dttm(&c.date).map(|d| format!("{{\\*\\atndate {}}}", d as i32)).unwrap_or_default();
        let initials = if c.initials.is_empty() { c.author.split_whitespace().filter_map(|w| w.chars().next()).take(4).collect() } else { c.initials.clone() };
        let _ = write!(self.o, "{{\\*\\atrfend {i}}}{{\\*\\atnid {}}}{{\\*\\atnauthor {}}}{{\\chatn{{\\*\\annotation{{\\*\\atnref {i}}}{date}{text}}}}}", name(&initials), name(&c.author));
    }

    /// The beginning of a form field, whose result goes on: `shown` is its text and `change` who inserted or deleted it.
    fn form(&mut self, f: &Form, shown: &str, change: &str) -> String {
        if let FormKind::Field(i) = &f.kind {
            let mut t = String::new();
            escape(i, &mut t);
            let lock = if f.lock == "field" { "\\fldlock" } else { "" };
            return format!("{{\\field{lock}{{\\*\\fldinst{{{change} {t} }}}}{{\\fldrslt ");
        }
        if !f.old {
            self.warn("Los controles de contenido se guardan en RTF como campos de formulario.");
        }
        let (kind, data) = match &f.kind {
            FormKind::Check(b) => ("FORMCHECKBOX", format!("\\fftype1\\ffres{0}\\fftypetxt0\\ffhps20{{\\*\\ffname {1}}}\\ffdefres{0}", *b as u8, name(&f.name))),
            FormKind::List { items, chosen, .. } => {
                let v: String = items.iter().take(25).map(|i| format!("{{\\*\\ffl {}}}", name(&i.0))).collect();
                // A content control only has the text of the one that is chosen, and LibreOffice only
                // looks at the number.
                let k = chosen.or_else(|| items.iter().position(|i| i.0 == shown)).unwrap_or(0).min(24);
                ("FORMDROPDOWN", format!("\\fftype2\\ffres{k}\\fftypetxt0\\ffhaslistbox{{\\*\\ffname {}}}\\ffdefres{k}{v}", name(&f.name)))
            }
            _ => {
                let mut v = f.max.map(|n| format!("\\ffmaxlen{}", n.min(32_767))).unwrap_or_default();
                let _ = write!(v, "{{\\*\\ffname {}}}", name(&f.name));
                if !f.first.is_empty() {
                    let _ = write!(v, "{{\\*\\ffdeftext {}}}", name(&f.first));
                }
                if !f.format[1].is_empty() {
                    let _ = write!(v, "{{\\*\\ffformat {}}}", name(&f.format[1]));
                }
                if !f.help.is_empty() {
                    let _ = write!(v, "{{\\*\\ffhelptext {}}}", name(&f.help));
                }
                ("FORMTEXT", format!("\\fftype0\\ffres0\\ffownhelp{}\\fftypetxt{}{v}", !f.help.is_empty() as u8, ooxml::word_fields::FORM_TEXTS.iter().position(|t| *t == f.format[0]).unwrap_or(0)))
            }
        };
        format!("{{\\field{{\\*\\fldinst{{{change} {kind} }}{{\\*\\formfield{{{data}}}}}}}{{\\fldrslt ")
    }

    // ---------- Sections and the file ----------

    fn body(&mut self) -> String {
        let d = self.d;
        let n = d.sections.len();
        let even = d.sections.iter().any(|s| s.page.header.even_pages.is_some() || s.page.footer.even_pages.is_some());
        self.apart(|w| {
            for (i, s) in d.sections.iter().enumerate() {
                w.page = s.page.clone();
                let x = w.section(s, i);
                w.o.push_str(&x);
                let before = i.checked_sub(1).map(|k| &d.sections[k].page);
                for (footer, now, was) in [(false, &s.page.header, before.map(|p| &p.header)), (true, &s.page.footer, before.map(|p| &p.footer))] {
                    w.areas(footer, now, was, even);
                }
                w.blocks(&s.blocks, if i + 1 < n { End::Nothing } else { End::Par });
                if i + 1 < n {
                    w.o.push_str("\\sect\n");
                }
            }
        })
    }
    /// Headers or footers of a section; those of the one before go on if nothing is said.
    fn areas(&mut self, footer: bool, now: &HeaderSet, was: Option<&HeaderSet>, even: bool) {
        let tag = if footer { "footer" } else { "header" };
        let normal = if even { "r" } else { "" };
        for (k, v, w) in [(normal, &now.normal, was.map(|w| &w.normal)), ("l", &now.even_pages, was.map(|w| &w.even_pages)), ("f", &now.first_line, was.map(|w| &w.first_line))] {
            // The one of even pages goes with the usual one: alone, that one takes its place.
            let same = w.is_some_and(|w| w == v) && (k != "l" || v.is_none() || was.is_some_and(|w| w.normal == now.normal));
            if same || k == "l" && !even {
                continue;
            }
            // Without one now, an empty one hides the one there was.
            let empty = vec![];
            let b = match v {
                Some(b) => b,
                None if w.is_some_and(|w| w.is_some()) => &empty,
                None => continue,
            };
            self.apart_from_text = true;
            let text = self.story(|w| w.blocks(b, End::Nothing));
            self.apart_from_text = false;
            let _ = write!(self.o, "{{\\{tag}{k} {text}}}\n");
        }
    }
    fn section(&mut self, s: &Section, i: usize) -> String {
        let p = &s.page;
        let mut o = String::from("\\sectd");
        o.push_str(match p.side {
            _ if s.continuous && i > 0 => "\\sbknone",
            Some(true) => "\\sbkodd",
            Some(false) => "\\sbkeven",
            None => "\\sbkpage",
        });
        let m = p.word_margin();
        let _ = write!(o, "\\pgwsxn{}\\pghsxn{}\\margtsxn{}\\margrsxn{}\\margbsxn{}\\marglsxn{}\\headery{}\\footery{}", tw(p.width), tw(p.height), tw(m[0]), tw(m[1]), tw(m[2]), tw(m[3]), tw(p.header_dist), tw(p.footer_dist));
        if p.gutter > 0. {
            let _ = write!(o, "\\guttersxn{}", tw(p.gutter));
        }
        if p.horizontal {
            o.push_str("\\lndscpsxn");
        }
        if p.grid > 0. {
            let _ = write!(o, "\\sectlinegrid{}\\sectspecifyl", tw(p.grid));
        }
        let equal = p.col_widths.len() < 2;
        if p.columns > 1 || !equal {
            let n = if equal { p.columns as usize } else { p.col_widths.len() };
            let _ = write!(o, "\\cols{n}\\colsx{}", tw(p.column_gap));
            for (k, (w, gap)) in p.col_widths.iter().enumerate().filter(|_| !equal) {
                let _ = write!(o, "\\colno{}\\colw{}", k + 1, tw(*w));
                if k + 1 < n {
                    let _ = write!(o, "\\colsr{}", tw(*gap));
                }
            }
            if p.col_separator {
                o.push_str("\\linebetcol");
            }
        }
        if p.rtl {
            o.push_str("\\rtlsect");
        }
        if p.header.first_line.is_some() || p.footer.first_line.is_some() {
            o.push_str("\\titlepg");
        }
        if let Some(n) = p.page_num_start {
            let _ = write!(o, "\\pgnrestart\\pgnstarts{}", n.min(32_767));
        }
        o.push_str(match p.page_num_format.as_deref() {
            Some("upperRoman") => "\\pgnucrm",
            Some("lowerRoman") => "\\pgnlcrm",
            Some("upperLetter") => "\\pgnucltr",
            Some("lowerLetter") => "\\pgnlcltr",
            _ => "\\pgndec",
        });
        if let Some(l) = self.d.line_numbering {
            let _ = write!(o, "\\linemod{}\\linex{}\\linestarts{}{}", l.count_by.max(1), tw(l.distance), l.start, if l.restart_on_page { "\\lineppage" } else { "\\linecont" });
        }
        let (from_page, borders) = p.word_borders();
        if from_page {
            o.push_str("\\pgbrdropt32");
        }
        for (k, b) in borders.iter().enumerate() {
            if let Some(b) = b {
                o.push_str(["\\pgbrdrt", "\\pgbrdrb", "\\pgbrdrl", "\\pgbrdrr"][k]);
                self.border(&mut o, b);
            }
        }
        o.push('\n');
        o
    }

    fn file(&mut self, sheet: &str, body: &str) -> String {
        let d = self.d;
        let lists = self.list_tables();
        let lang = d.default_rp.lang.as_deref().and_then(language).unwrap_or(1033);
        let mut o = format!("{{\\rtf1\\ansi\\ansicpg1252\\deff0\\deflang{lang}\\uc1\n{{\\fonttbl");
        for (i, f) in self.fonts.v.iter().enumerate() {
            // Who does not know what is after the name has the name on its own.
            let other = ff::split(f).1.map(|_| format!("{{\\*\\falt {}}}", name(ff::split(f).0))).unwrap_or_default();
            let _ = write!(o, "{{\\f{i}\\fnil {}{other};}}", name(f));
        }
        o.push_str("}\n{\\colortbl;");
        for c in &self.colors.v {
            let v = u32::from_str_radix(c, 16).unwrap_or(0);
            let _ = write!(o, "\\red{}\\green{}\\blue{};", v >> 16 & 255, v >> 8 & 255, v & 255);
        }
        let _ = write!(o, "}}\n{sheet}{lists}");
        if self.authors.v.len() > 1 {
            o.push_str("{\\*\\revtbl");
            self.authors.v.iter().for_each(|a| { let _ = write!(o, "{{{};}}", name(a)); });
            o.push_str("}\n");
        }
        o.push_str("{\\*\\generator RustyOffice;}");
        if d.title.is_some() || d.author.is_some() || !d.core.is_empty() {
            o.push_str("{\\info");
            for (k, v) in [("title", &d.title), ("author", &d.author)] {
                if let Some(v) = v {
                    let _ = write!(o, "{{\\{k} {}}}", name(v));
                }
            }
            o.push_str(&super::properties::rtf(d, &name));
            o.push('}');
        }
        o.push('\n');
        let page = d.sections.first().map(|s| s.page.clone()).unwrap_or_default();
        let m = page.word_margin();
        let _ = write!(o, "\\paperw{}\\paperh{}\\margt{}\\margr{}\\margb{}\\margl{}{}", tw(page.width), tw(page.height), tw(m[0]), tw(m[1]), tw(m[2]), tw(m[3]), if d.sections.iter().all(|s| s.page.horizontal) { "\\landscape" } else { "" });
        let _ = write!(o, "\\deftab{}\\viewkind1", tw(d.default_tab.unwrap_or(36.)).max(1));
        if d.sections.iter().any(|s| s.page.header.even_pages.is_some() || s.page.footer.even_pages.is_some()) {
            o.push_str("\\facingp");
        }
        if !d.grid_in_tables {
            o.push_str("\\nolnhtadjtbl");
        }
        if d.mirrored {
            o.push_str("\\margmirror");
        }
        if d.recording {
            o.push_str("\\revisions");
        }
        if !d.add_spacing {
            o.push_str("\\htmautsp");
        }
        o.push_str(super::protection::to_rtf(d));
        if d.hyphenation {
            let _ = write!(o, "\\hyphauto1\\hyphhotz{}\\hyphconsec{}\\hyphcaps{}", d.hyphen.zone.map_or(360, tw), d.hyphen.limit, !d.hyphen.no_caps as u8);
        }
        o.push_str(&notes(d));
        if d.comments.iter().any(|c| c.done || c.parent.is_some()) {
            self.warn("Las respuestas a los comentarios se guardan en RTF como comentarios sueltos, y no se sabe cuáles están resueltos.");
        }
        if d.lists.iter().any(|l| l.levels.iter().any(|n| n.picture.is_some())) {
            self.warn("Las viñetas con una imagen se guardan en RTF con un punto.");
        }
        if d.merge_source.is_some() {
            self.warn("El origen de datos de la combinación de correspondencia no se guarda en RTF.");
        }
        if !d.sources.is_empty() {
            self.warn("Las fuentes bibliográficas no se guardan en RTF, solo sus citas.");
        }
        if let Some(c) = d.sections.iter().find_map(|s| s.page.background.as_ref()) {
            let _ = write!(o, "\\viewbksp1{{\\*\\background{{\\shp{{\\*\\shpinst\\shpleft0\\shptop0\\shpright0\\shpbottom0{}{}{}}}}}}}", shapes::property("shapeType", 1), shapes::property("fillColor", shapes::bgr(c)), shapes::property("fFilled", 1));
        }
        o.push('\n');
        o.push_str(body);
        o + "}\n"
    }
}

/// How the notes are numbered and where they go.
fn notes(d: &Doc) -> String {
    let mut o = String::new();
    for (k, n) in d.note_numbers.iter().enumerate() {
        let a = ["", "a"][k];
        let usual = ["ar", "rlc"][k];
        let format = match n.format.as_str() {
            "decimal" => "ar",
            "lowerLetter" => "alc",
            "upperLetter" => "auc",
            "lowerRoman" => "rlc",
            "upperRoman" => "ruc",
            "chicago" => "chi",
            _ => usual,
        };
        let _ = write!(o, "\\{a}ftnn{format}");
        if n.start > 1 {
            let _ = write!(o, "\\{a}ftnstart{}", n.start.min(16_383));
        }
        match n.restart {
            NoteRestart::Never => {}
            NoteRestart::Section => { let _ = write!(o, "\\{a}ftnrestart"); }
            NoteRestart::Page if k == 0 => o.push_str("\\ftnrstpg"),
            NoteRestart::Page => {}
        }
    }
    o.push_str(match d.note_numbers[0].place {
        NotePlace::Foot => "\\ftnbj",
        NotePlace::Beneath => "\\ftntj",
        NotePlace::End => "\\enddoc",
    });
    // They are read on a page of their own, as LibreOffice shows them, unless this says that they are not.
    let after = if d.endnotes_apart { "" } else { "{\\*\\rustyendnotes0}" };
    o + "\\aenddoc" + after + "{\\*\\ftnsep\\pard\\plain\\chftnsep\\par}{\\*\\aftnsep\\pard\\plain\\chftnsep\\par}"
}

/// The instruction of a field, not escaped.
fn instruction(f: &Field) -> String {
    if let Some(i) = super::references::word_instruction(f) {
        return i;
    }
    match f {
        Field::Page => " PAGE ".into(),
        Field::PageAs(f) => super::properties::page_instruction("PAGE", f),
        Field::PagesAs(f) => super::properties::page_instruction("NUMPAGES", f),
        Field::Made(saved, p) => super::properties::made_instruction(*saved, p.as_deref()),
        Field::Info(n) => format!(" {n} "),
        Field::Pages => " NUMPAGES ".into(),
        Field::Date(None) => " DATE ".into(),
        Field::Hour(None) => " TIME ".into(),
        Field::Date(Some(p)) => format!(" DATE \\@ \"{}\" ", p.replace('"', "")),
        Field::Hour(Some(p)) => format!(" TIME \\@ \"{}\" ", p.replace('"', "")),
        Field::Title => " TITLE ".into(),
        Field::Chapter(n) => format!(" STYLEREF {n} \\* MERGEFORMAT "),
        Field::Subject => " SUBJECT ".into(),
        Field::Author => " AUTHOR ".into(),
        Field::File => " FILENAME ".into(),
        Field::Words => " NUMWORDS ".into(),
        Field::Sequence(s) => s.word(),
        Field::ChapterNumber(n) => format!(" STYLEREF {n} \\s "),
        Field::Merge(n) => ooxml::word_fields::merge_instruction(n),
        Field::Next => " NEXT ".into(),
        Field::Formula(f) => format!(" ={f} "),
        Field::IndexEntry { levels, .. } => ooxml::word_fields::xe_of(&levels.iter().map(String::as_str).collect::<Vec<_>>()),
        Field::TocEntry { text, level, index } => ooxml::word_fields::tc_instruction(text, *level, index.as_deref()),
        Field::Property(..) | Field::Variable(..) => super::user_fields::instruction(f).unwrap_or_default(),
        // With fields inside its instruction, or without any program that knows it.
        Field::If(_) | Field::OdfCondition(_) | Field::Odf(_) => String::new(),
        Field::Ref { .. } | Field::NoteRef(_) | Field::Citation(_) => String::new(),
    }
}

/// A number as a list shows it.
fn figure(n: u32, f: NumFormat) -> String {
    match f {
        NumFormat::Bullet | NumFormat::Nothing => String::new(),
        NumFormat::Decimal | NumFormat::Other(_) => n.to_string(),
        NumFormat::DecimalZero => format!("{n:02}"),
        NumFormat::LowerLetter | NumFormat::UpperLetter => {
            let c = if f == NumFormat::LowerLetter { b'a' } else { b'A' };
            match n {
                0 => "0".into(),
                n => ((c + ((n - 1) % 26) as u8) as char).to_string().repeat(((n - 1) / 26 + 1).min(50) as usize),
            }
        }
        NumFormat::RomanLower | NumFormat::RomanUpper => {
            let mut o = String::new();
            let mut n = n.min(9999);
            for (v, s) in [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
                while n >= v {
                    o.push_str(s);
                    n -= v;
                }
            }
            if f == NumFormat::RomanUpper { o.to_uppercase() } else { o }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_colours_and_dates() {
        let mut o = String::new();
        escape("a{b}\\ñ\u{A0}😀\t", &mut o);
        assert_eq!(o, "a\\{b\\}\\\\\\u241?\\~\\u-10179?\\u-8704?\\tab ");
        // 2024-02-29 was a Thursday.
        let d = dttm("2024-02-29T13:45:00Z").unwrap();
        assert_eq!((d >> 29, d >> 20 & 511, d >> 16 & 15, d >> 11 & 31, d >> 6 & 31, d & 63), (4, 124, 2, 29, 13, 45));
        assert!(["", "2024", "0000-13-01", "día"].iter().all(|x| dttm(x).is_none()));
        assert_eq!((language("es-ES"), language("en"), language("xx-YY"), language_of(1034)), (Some(3082), Some(1033), None, Some("es-ES")));
        assert_eq!((figure(28, NumFormat::LowerLetter), figure(1994, NumFormat::RomanUpper), figure(3, NumFormat::DecimalZero)), ("bb".into(), "MCMXCIV".into(), "03".into()));
        assert_eq!(shapes::bgr("112233"), 0x332211);
    }
}
