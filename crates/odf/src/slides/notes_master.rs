//! The notes master: where the slide and the notes go in a page, their letters, and the header,
//! footer, date and number.
use super::dom::{xml_escape, El};
use super::model::{Emu, Pres, Rect};
use ooxml::xml::Node;
use std::fmt::Write;

#[derive(Clone, Debug, PartialEq)]
pub struct NotesMaster {
    pub size: (Emu, Emu),
    pub slide: Option<Rect>,
    pub body: Option<Rect>,
    /// Hundredths of a point.
    pub letters: u32,
    pub font: Option<String>,
    pub header: String,
    pub footer: String,
    pub date: Option<Date>,
    pub number: bool,
    /// The page of the handouts, if its header, footer, date or number are others.
    pub handout: Option<Box<NotesMaster>>,
}
impl NotesMaster {
    /// What a page of handouts shows without saying it is as in the notes: LibreOffice does not read
    /// what it says, and saves it like that.
    pub fn or_of(mut self, notes: &NotesMaster, shown: Option<&El>) -> NotesMaster {
        let on = |k: &str| shown.and_then(|p| p.attr(k)) == Some("true");
        if self.header.is_empty() && on("presentation:display-header") {
            self.header.clone_from(&notes.header);
        }
        if self.footer.is_empty() && on("presentation:display-footer") {
            self.footer.clone_from(&notes.footer);
        }
        if self.date.is_none() && on("presentation:display-date-time") {
            self.date.clone_from(&notes.date);
        }
        self
    }
    pub fn with_handout(self, h: Option<NotesMaster>) -> NotesMaster {
        let handout = h.filter(|h| (&h.header, &h.footer, &h.date, h.number) != (&self.header, &self.footer, &self.date, self.number)).map(Box::new);
        NotesMaster { handout, ..self }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Date {
    /// Today's, in one of the formats of `dates`.
    Auto(u8),
    Fixed(String),
}
/// What the notes of the first slide say of their header, footer and date.
#[derive(Default)]
pub struct Declared {
    pub header: Option<String>,
    pub footer: Option<String>,
    pub date: Option<Date>,
}

const MAX_TEXT: usize = 1000;
fn short(s: &str) -> String {
    s.trim().chars().take(MAX_TEXT).collect()
}
fn sensible(size: (Emu, Emu)) -> bool {
    let r = 914_400..=51_206_400;
    r.contains(&size.0) && r.contains(&size.1)
}
fn within(b: Rect, size: (Emu, Emu)) -> Option<Rect> {
    let far = 2 * size.0.max(size.1);
    (b.w > 0 && b.h > 0 && b.w <= far && b.h <= far && b.x.abs() <= far && b.y.abs() <= far).then_some(b)
}

pub fn from_pptx(master: &Node, pres: &Node) -> NotesMaster {
    let s = pres.child("notesSz");
    let size = (s.and_then(|s| s.num("cx")).unwrap_or(0), s.and_then(|s| s.num("cy")).unwrap_or(0));
    let mut o = NotesMaster { size: if sensible(size) { size } else { (6_858_000, 9_144_000) }, slide: None, body: None, letters: 1200, font: None, header: String::new(), footer: String::new(), date: None, number: false, handout: None };
    let hidden = |k: &str| master.child("hf").is_some_and(|h| matches!(h.attr(k), Some("0" | "false")));
    for sp in master.path(&["cSld", "spTree"]).into_iter().flat_map(|t| t.all_items("sp")) {
        let Some(kind) = sp.path(&["nvSpPr", "nvPr", "ph"]).and_then(|p| p.attr("type")) else { continue };
        let place = sp.path(&["spPr", "xfrm"]).and_then(|x| {
            let (a, b) = (x.child("off")?, x.child("ext")?);
            within(Rect { x: a.num("x")?, y: a.num("y")?, w: b.num("cx")?, h: b.num("cy")?, ..Default::default() }, o.size)
        });
        let text = || sp.child("txBody").map(|t| short(&ooxml::chart::dml_text(t))).unwrap_or_default();
        match kind {
            "sldImg" => o.slide = place,
            "body" => o.body = place,
            "hdr" if !hidden(kind) => o.header = text(),
            "ftr" if !hidden(kind) => o.footer = text(),
            "dt" if !hidden(kind) => {
                let fields = sp.child("txBody").into_iter().flat_map(|b| b.all_items("p")).flat_map(|p| p.all_items("fld"));
                o.date = Some(fields.filter_map(|f| super::dates::of_pptx(f.attr("type")?)).next().map_or_else(|| Date::Fixed(text()), Date::Auto));
            }
            "sldNum" => o.number = !hidden(kind),
            _ => {}
        }
    }
    if let Some(d) = master.path(&["notesStyle", "lvl1pPr", "defRPr"]) {
        o.letters = d.num::<u32>("sz").unwrap_or(1200).clamp(400, 9600);
        o.font = d.child("latin").and_then(|l| l.attr("typeface")).filter(|t| !t.is_empty() && !t.starts_with('+')).map(short);
    }
    o
}

/// From the notes of a master page; `size` is that of its layout, `shown` the properties of the
/// notes page of the first slide, `text` those of the letters of the notes, and `said` what that
/// page declares.
pub fn from_odf(n: &El, size: (Emu, Emu), shown: Option<&El>, text: Option<&El>, font: Option<String>, said: Declared) -> NotesMaster {
    let mut o = NotesMaster { size: if sensible(size) { size } else { (7_560_000, 10_692_000) }, slide: None, body: None, letters: 1200, font, header: String::new(), footer: String::new(), date: None, number: false, handout: None };
    let place = |e: &El| {
        let l = |k| super::read_odp::length(e.attr(k)?);
        within(Rect { x: l("svg:x")?, y: l("svg:y")?, w: l("svg:width")?, h: l("svg:height")?, ..Default::default() }, o.size)
    };
    let on = |k: &str| shown.and_then(|p| p.attr(k)) == Some("true");
    let (slide, mut body, mut header, mut footer) = (n.child("draw:page-thumbnail").and_then(place), None, String::new(), String::new());
    for f in n.all_items("draw:frame") {
        let text = || f.child("draw:text-box").map(|t| short(&t.text())).unwrap_or_default();
        match f.attr("presentation:class") {
            Some("notes") => body = place(f),
            // Usually a field for what is declared; a text of its own is seen in every page.
            Some("header") => header = Some(text()).filter(|t| !t.is_empty()).or_else(|| said.header.as_deref().filter(|_| on("presentation:display-header")).map(short)).unwrap_or_default(),
            Some("footer") => footer = Some(text()).filter(|t| !t.is_empty()).or_else(|| said.footer.as_deref().filter(|_| on("presentation:display-footer")).map(short)).unwrap_or_default(),
            _ => {}
        }
    }
    (o.slide, o.body, o.header, o.footer) = (slide, body, header, footer);
    o.number = on("presentation:display-page-number");
    o.date = said.date.filter(|d| on("presentation:display-date-time") && !matches!(d, Date::Fixed(s) if s.trim().is_empty()));
    if let Some(Date::Fixed(s)) = &mut o.date {
        *s = short(s);
    }
    if let Some(s) = text.and_then(|t| t.attr("fo:font-size")).and_then(|s| s.strip_suffix("pt")?.parse::<f32>().ok()).filter(|s| s.is_finite()) {
        o.letters = (s * 100.).round().clamp(400., 9600.) as u32;
    }
    o
}

/// Boxes of the header, date, footer and number, in the corners.
fn corners(size: (Emu, Emu)) -> [Rect; 4] {
    let (w, h) = (size.0 * 433 / 1000, size.1 / 20);
    [(0, 0), (size.0 - w, 0), (0, size.1 - h), (size.0 - w, size.1 - h)].map(|(x, y)| Rect { x, y, w, h, ..Default::default() })
}

/// Whether its pages have more than the slide and the notes.
pub fn says_something(m: &NotesMaster) -> bool {
    m.number || m.date.is_some() || !m.header.is_empty() || !m.footer.is_empty()
}
/// Whether its notes have letters of their own, for when there are some.
pub fn is_dressed(m: &NotesMaster) -> bool {
    m.letters != 1200 || m.font.is_some()
}
/// Names of what is declared for the notes and the handouts.
const NAMES: [&str; 3] = ["notes-header", "notes-footer", "notes-date"];
/// The same for handouts that say something else.
const HANDOUT_NAMES: [&str; 3] = ["handout-header", "handout-footer", "handout-date"];
/// The page of the handouts, with its declarations as `declared` gives them if they are its own.
pub fn handouts(m: &NotesMaster) -> (&NotesMaster, String, String, Option<u8>) {
    match &m.handout {
        Some(h) => {
            let (decl, quotes, format) = declared_as(h, HANDOUT_NAMES);
            (h, decl, quotes, format)
        }
        None => (m, String::new(), declared(m).1, None),
    }
}
/// The declarations, the attributes that quote them, and the format of the date to define.
pub fn declared(m: &NotesMaster) -> (String, String, Option<u8>) {
    declared_as(m, NAMES)
}
fn declared_as(m: &NotesMaster, names: [&str; 3]) -> (String, String, Option<u8>) {
    let (mut decl, mut quotes, mut format) = (String::new(), String::new(), None);
    for (k, t, n) in [("header", &m.header, names[0]), ("footer", &m.footer, names[1])] {
        if !t.is_empty() {
            let _ = write!(decl, "<presentation:{k}-decl presentation:name=\"{n}\">{}</presentation:{k}-decl>", xml_escape(t));
            let _ = write!(quotes, " presentation:use-{k}-name=\"{n}\"");
        }
    }
    if let Some(d) = &m.date {
        let n = names[2];
        let _ = match d {
            Date::Auto(k) => {
                format = Some(*k);
                write!(decl, "<presentation:date-time-decl presentation:name=\"{n}\" presentation:source=\"current-date\" style:data-style-name=\"{}\"/>", super::dates::style_name(*k))
            }
            Date::Fixed(s) => write!(decl, "<presentation:date-time-decl presentation:name=\"{n}\" presentation:source=\"fixed\">{}</presentation:date-time-decl>", xml_escape(s)),
        };
        let _ = write!(quotes, " presentation:use-date-time-name=\"{n}\"");
    }
    (decl, quotes, format)
}
/// The properties of a page of notes or handouts: which of the four are seen.
pub fn shown(m: Option<&NotesMaster>) -> String {
    let on = |f: fn(&NotesMaster) -> bool| m.is_some_and(f);
    format!("><style:drawing-page-properties presentation:display-header=\"{}\" presentation:display-footer=\"{}\" presentation:display-page-number=\"{}\" presentation:display-date-time=\"{}\"/>", on(|m| !m.header.is_empty()), on(|m| !m.footer.is_empty()), on(|m| m.number), on(|m| m.date.is_some()))
}

/// What a master page of ODF has inside `presentation:notes`, and the page of the handouts.
pub fn to_odf(m: &NotesMaster, style: &str, cm: fn(Emu) -> String) -> String {
    let place = |b: Rect| format!("svg:x=\"{}\" svg:y=\"{}\" svg:width=\"{}\" svg:height=\"{}\"", cm(b.x), cm(b.y), cm(b.w), cm(b.h));
    let mut o = String::new();
    let [a, b, c, d] = corners(m.size);
    for (class, r, text) in [("header", a, "<presentation:header/>"), ("date-time", b, "<presentation:date-time/>"), ("footer", c, "<presentation:footer/>"), ("page-number", d, "<text:page-number>&lt;number&gt;</text:page-number>")] {
        let _ = write!(o, "<draw:frame {style} draw:layer=\"backgroundobjects\" {} presentation:class=\"{class}\"><draw:text-box><text:p>{text}</text:p></draw:text-box></draw:frame>", place(r));
    }
    o
}

/// Shapes of the header, date, footer and number for PowerPoint, and `p:hf`.
pub fn to_pptx(m: &NotesMaster, lang: &str) -> (String, String) {
    let field = |id: &str, k: &str, t: &str| format!("<a:fld id=\"{{{id}}}\" type=\"{k}\"><a:rPr{lang}/><a:t>{t}</a:t></a:fld>");
    let run = |t: &str| format!("<a:r><a:rPr{lang}/><a:t>{}</a:t></a:r>", xml_escape(t));
    let all = [
        ("hdr", !m.header.is_empty(), "l", run(&m.header)),
        ("dt", m.date.is_some(), "r", match &m.date {
            Some(Date::Fixed(s)) => run(s),
            Some(Date::Auto(k)) => field("1D8BD707-D9CF-40AE-B4C6-C98DA3205C09", &format!("datetime{k}"), ""),
            None => String::new(),
        }),
        ("ftr", !m.footer.is_empty(), "l", run(&m.footer)),
        ("sldNum", m.number, "r", field("B6F15528-21DE-4FAA-801E-634DDDAF4B2B", "slidenum", "‹#›")),
    ];
    let (mut shapes, mut hf) = (String::new(), String::from("<p:hf"));
    for (i, ((kind, on, side, body), r)) in all.into_iter().zip(corners(m.size)).enumerate() {
        if !on {
            let _ = write!(hf, " {kind}=\"0\"");
            continue;
        }
        let id = 20 + i;
        let _ = write!(shapes, "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{kind} {id}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"{kind}\" sz=\"quarter\"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:lstStyle><a:lvl1pPr algn=\"{side}\"><a:defRPr sz=\"1200\"/></a:lvl1pPr></a:lstStyle><a:p>{body}</a:p></p:txBody></p:sp>", r.x, r.y, r.w, r.h);
    }
    (shapes, hf + "/>")
}

/// Places of the slide and of the notes in ODF, those of the master or the usual ones.
pub fn boxes(p: &Pres, slide: Rect, body: Rect) -> (Rect, Rect) {
    let m = p.notes_master.as_ref();
    (m.and_then(|m| m.slide).unwrap_or(slide), m.and_then(|m| m.body).unwrap_or(body))
}

#[cfg(test)]
mod tests {
    use presentation::edit::{Editor, FooterDate, ParaFormat, TextFormat};
    use presentation::NoteList;

    #[test]
    fn notes_and_their_master_there_and_back() {
        let mut e = Editor::blank();
        e.set_notes(0, "bold red\nitem\nplain").unwrap();
        e.format_notes(0, 0..4, &TextFormat::Bold(true)).unwrap();
        e.format_notes(0, 5..8, &TextFormat::Color(Some(0xFF0000))).unwrap();
        e.format_notes(0, 16..19, &TextFormat::Italic(true)).unwrap();
        e.format_note_lines(0, 9..10, ParaFormat::Bullet(1)).unwrap();
        let mut x = e.notes_page();
        (x.letters, x.header, x.footer, x.number, x.date, x.font) = (16., "Course & more".into(), "Foot".into(), true, Some(FooterDate::Auto(4)), Some("Georgia".into()));
        x.slide = [100., 80., 320., 180.];
        x.body = [60., 300., 420., 330.];
        e.set_notes_page(&x).unwrap();
        let odp = crate::slides::from_pptx(&e.bytes().unwrap()).unwrap().bytes;
        let back = crate::slides::to_pptx(&odp).unwrap().bytes;
        let mut g = Editor::new(back).unwrap();
        let n = g.rich_notes(0);
        assert_eq!(n, "bold red\nitem\nplain");
        assert!(n.look_at(2).bold && !n.look_at(7).bold && n.look_at(7).color == Some(0xFF0000), "{n:?}");
        assert!(matches!(n.lines[1].list, NoteList::Bullet(_)) && n.lines[2].list == NoteList::None && n.lines[0].list == NoteList::None, "{n:?}");
        // The look of the end of a paragraph does not reach its start.
        assert!(!n.look_at(15).italic && n.look_at(18).italic, "{n:?}");
        let y = g.notes_page();
        assert_eq!((y.letters, &y.font, &y.header, &y.footer, y.number, &y.date), (x.letters, &x.font, &x.header, &x.footer, true, &x.date));
        for (a, b) in x.slide.iter().chain(&x.body).zip(y.slide.iter().chain(&y.body)) {
            assert!((a - b).abs() < 0.5, "{x:?} {y:?}");
        }
    }

    /// As LibreOffice saves them: declared, and quoted by the notes and by the handouts.
    #[test]
    fn what_the_notes_and_handouts_say_is_declared() {
        let mut e = Editor::blank();
        let mut x = e.notes_page();
        (x.header, x.footer, x.date) = ("Course & more".into(), "Foot".into(), Some(FooterDate::Fixed("May <1>".into())));
        e.set_notes_page(&x).unwrap();
        let odp = crate::slides::from_pptx(&e.bytes().unwrap()).unwrap().bytes;
        if let Ok(d) = std::env::var("ODF_VOLCAR") {
            std::fs::write(std::path::Path::new(&d).join("notes.odp"), &odp).unwrap();
        }
        let mut q = ooxml::Package::from_bytes(odp.clone()).unwrap();
        let mut part = |n: &str| String::from_utf8(q.part(n).unwrap()).unwrap();
        let (c, s) = (part("content.xml"), part("styles.xml"));
        assert!(c.contains(">Course &amp; more</presentation:header-decl>") && c.contains("presentation:use-header-name=\"notes-header\"") && c.contains("presentation:display-header=\"true\""), "{c}");
        assert!(s.contains("<style:handout-master") && s.contains("<presentation:header/>") && s.contains("presentation:use-date-time-name=\"notes-date\""), "{s}");
        let y = Editor::new(crate::slides::to_pptx(&odp).unwrap().bytes).unwrap().notes_page();
        // Kept with no notes in any slide.
        assert_eq!((y.header, y.footer, y.date, y.number), (x.header, x.footer, x.date, false));
    }

    /// Handouts that say something else keep it both ways, with the notes as they were.
    #[test]
    fn handouts_with_their_own() {
        let mut e = Editor::blank();
        let mut x = e.notes_page();
        (x.header, x.number) = ("Course".into(), true);
        x.handout = Some(Box::new(presentation::Edges { header: "For you".into(), footer: "Foot".into(), date: Some(FooterDate::Fixed("May".into())), number: false }));
        e.set_notes(0, "note").unwrap();
        e.set_notes_page(&x).unwrap();
        let odp = crate::slides::from_pptx(&e.bytes().unwrap()).unwrap().bytes;
        let y = Editor::new(crate::slides::to_pptx(&odp).unwrap().bytes).unwrap().notes_page();
        assert_eq!((&y.header, y.number, &y.handout), (&x.header, true, &x.handout));
        // With nothing in them, they have nothing.
        x.handout = Some(Box::default());
        e.set_notes_page(&x).unwrap();
        let odp = crate::slides::from_pptx(&e.bytes().unwrap()).unwrap().bytes;
        let y = Editor::new(crate::slides::to_pptx(&odp).unwrap().bytes).unwrap().notes_page();
        assert_eq!((&y.header, &y.handout), (&x.header, &x.handout));
    }

    /// As LibreOffice saves them again: the header is seen, and which one is not said.
    #[test]
    fn handouts_that_do_not_say_their_header() {
        let mut e = Editor::blank();
        let mut x = e.notes_page();
        x.header = "Course".into();
        e.set_notes_page(&x).unwrap();
        let odp = crate::slides::from_pptx(&e.bytes().unwrap()).unwrap().bytes;
        let mut q = ooxml::Package::from_bytes(odp).unwrap();
        let s = String::from_utf8(q.part("styles.xml").unwrap()).unwrap();
        let bare = s.replacen(" presentation:use-header-name=\"notes-header\"", "", 1);
        assert_ne!(s, bare);
        q.set("styles.xml", bare.into_bytes());
        let y = Editor::new(crate::slides::to_pptx(&q.write().unwrap()).unwrap().bytes).unwrap().notes_page();
        assert_eq!((y.header.as_str(), y.handout), ("Course", None));
    }
}
