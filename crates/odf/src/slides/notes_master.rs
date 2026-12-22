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
    pub date: bool,
    pub number: bool,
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
    let mut o = NotesMaster { size: if sensible(size) { size } else { (6_858_000, 9_144_000) }, slide: None, body: None, letters: 1200, font: None, header: String::new(), footer: String::new(), date: false, number: false };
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
            "dt" => o.date = !hidden(kind),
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
/// notes page of the first slide, and `text` those of the letters of the notes.
pub fn from_odf(n: &El, size: (Emu, Emu), shown: Option<&El>, text: Option<&El>, font: Option<String>) -> NotesMaster {
    let mut o = NotesMaster { size: if sensible(size) { size } else { (7_560_000, 10_692_000) }, slide: None, body: None, letters: 1200, font, header: String::new(), footer: String::new(), date: false, number: false };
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
            Some("header") => header = text(),
            Some("footer") => footer = text(),
            _ => {}
        }
    }
    (o.slide, o.body, o.header, o.footer) = (slide, body, header, footer);
    (o.date, o.number) = (on("presentation:display-date-time"), on("presentation:display-page-number"));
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

/// What a master page of ODF has inside `presentation:notes`.
pub fn to_odf(m: &NotesMaster, style: &str, cm: fn(Emu) -> String) -> String {
    let place = |b: Rect| format!("svg:x=\"{}\" svg:y=\"{}\" svg:width=\"{}\" svg:height=\"{}\"", cm(b.x), cm(b.y), cm(b.w), cm(b.h));
    let mut o = String::new();
    let [a, b, c, d] = corners(m.size);
    for (class, r, text) in [("header", a, xml_escape(&m.header).to_string()), ("date-time", b, "<presentation:date-time/>".into()), ("footer", c, xml_escape(&m.footer).to_string()), ("page-number", d, "<text:page-number>&lt;number&gt;</text:page-number>".into())] {
        if !text.is_empty() {
            let _ = write!(o, "<draw:frame presentation:style-name=\"{style}\" draw:layer=\"backgroundobjects\" {} presentation:class=\"{class}\"><draw:text-box><text:p>{text}</text:p></draw:text-box></draw:frame>", place(r));
        }
    }
    o
}

/// Shapes of the header, date, footer and number for PowerPoint, and `p:hf`.
pub fn to_pptx(m: &NotesMaster) -> (String, String) {
    let field = |id: &str, k: &str, t: &str| format!("<a:fld id=\"{{{id}}}\" type=\"{k}\"><a:rPr lang=\"es-ES\"/><a:t>{t}</a:t></a:fld>");
    let run = |t: &str| format!("<a:r><a:rPr lang=\"es-ES\"/><a:t>{}</a:t></a:r>", xml_escape(t));
    let all = [
        ("hdr", !m.header.is_empty(), "l", run(&m.header)),
        ("dt", m.date, "r", field("1D8BD707-D9CF-40AE-B4C6-C98DA3205C09", "datetime1", "")),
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
    use presentation::edit::{Editor, ParaFormat, TextFormat};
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
        (x.letters, x.header, x.footer, x.number, x.date, x.font) = (16., "Course & more".into(), "Foot".into(), true, false, Some("Georgia".into()));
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
        assert_eq!((y.letters, &y.font, &y.header, &y.footer, y.number, y.date), (x.letters, &x.font, &x.header, &x.footer, true, false));
        for (a, b) in x.slide.iter().chain(&x.body).zip(y.slide.iter().chain(&y.body)) {
            assert!((a - b).abs() < 0.5, "{x:?} {y:?}");
        }
    }
}
