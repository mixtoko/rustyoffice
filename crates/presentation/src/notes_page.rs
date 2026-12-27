//! What the notes master says of a printed notes page: where the slide and the notes go, their
//! letters, and the header, footer, date and page number.
use crate::edit::FooterDate;
use crate::{emu, placeholder};
use ooxml::xml::Node;

/// What is written in the corners of a page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edges {
    pub header: String,
    pub footer: String,
    pub date: Option<FooterDate>,
    pub number: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct NotesPage {
    /// Page size, and the boxes of the slide and of the notes in it, in points.
    pub size: (f32, f32),
    pub slide: [f32; 4],
    pub body: [f32; 4],
    /// `None` is the usual font.
    pub font: Option<String>,
    pub letters: f32,
    pub header: String,
    pub footer: String,
    pub date: Option<FooterDate>,
    pub number: bool,
    /// Number of the first slide.
    pub first: i64,
    /// Which slide each page is of, when some are left out.
    pub numbers: Vec<usize>,
    /// What the handouts have, if it is not the same.
    pub handout: Option<Box<Edges>>,
}
impl Default for NotesPage {
    fn default() -> Self {
        NotesPage { size: (540., 720.), slide: [54., 90., 432., 243.], body: [54., 346.5, 432., 283.5], font: None, letters: 12., header: String::new(), footer: String::new(), date: None, number: false, first: 1, numbers: vec![], handout: None }
    }
}
impl NotesPage {
    pub fn edges(&self) -> Edges {
        Edges { header: self.header.clone(), footer: self.footer.clone(), date: self.date.clone(), number: self.number }
    }
    pub fn with_edges(self, e: Edges) -> NotesPage {
        NotesPage { header: e.header, footer: e.footer, date: e.date, number: e.number, ..self }
    }
    /// The same for the handouts.
    pub fn of_handouts(&self) -> NotesPage {
        self.clone().with_edges(self.handout.as_deref().cloned().unwrap_or_else(|| self.edges()))
    }
    pub(crate) fn with_handout(self, master: Option<&Node>) -> NotesPage {
        let handout = master.map(|n| read(n, None).edges()).filter(|h| *h != self.edges()).map(Box::new);
        NotesPage { handout, ..self }
    }
}

/// From the notes master; `size` is that of the notes pages (`p:notesSz`).
pub(crate) fn read(n: &Node, size: Option<(f32, f32)>) -> NotesPage {
    let mut o = NotesPage::default();
    if let Some((w, h)) = size.filter(|s| (72. ..=4000.).contains(&s.0) && (72. ..=4000.).contains(&s.1)) {
        let (kx, ky) = (w / o.size.0, h / o.size.1);
        for b in [&mut o.slide, &mut o.body] {
            *b = [b[0] * kx, b[1] * ky, b[2] * kx, b[3] * ky];
        }
        o.size = (w, h);
    }
    let hidden = |k: &str| n.child("hf").is_some_and(|h| matches!(h.attr(k), Some("0" | "false")));
    for s in n.path(&["cSld", "spTree"]).into_iter().flat_map(|t| t.all_items("sp")) {
        let Some((kind, _)) = placeholder(s) else { continue };
        let place = s.path(&["spPr", "xfrm"]).and_then(|x| {
            let (a, b) = (x.child("off")?, x.child("ext")?);
            let b = [emu(a, "x"), emu(a, "y"), emu(b, "cx"), emu(b, "cy")];
            (b[2] > 1. && b[3] > 1. && b[0] > -b[2] && b[1] > -b[3] && b[0] < o.size.0 && b[1] < o.size.1).then_some(b)
        });
        let text = || s.child("txBody").map(ooxml::chart::dml_text).unwrap_or_default().trim().to_string();
        match kind {
            "sldImg" => o.slide = place.unwrap_or(o.slide),
            "body" => o.body = place.unwrap_or(o.body),
            "hdr" if !hidden("hdr") => o.header = text(),
            "ftr" if !hidden("ftr") => o.footer = text(),
            "dt" if !hidden("dt") => o.date = Some(date_of(s).unwrap_or_else(|| FooterDate::Fixed(text()))),
            "sldNum" if !hidden("sldNum") => o.number = true,
            _ => {}
        }
    }
    if let Some(d) = n.path(&["notesStyle", "lvl1pPr", "defRPr"]) {
        o.letters = d.num::<f32>("sz").map_or(o.letters, |s| s / 100.).clamp(4., 96.);
        o.font = d.child("latin").and_then(|l| l.attr("typeface")).filter(|t| !t.is_empty() && !t.starts_with('+')).map(String::from);
    }
    o
}

/// The format of the first date that is always today's in a shape.
fn date_of(s: &Node) -> Option<FooterDate> {
    let fields = s.child("txBody").into_iter().flat_map(|b| b.all_items("p")).flat_map(|p| p.all_items("fld"));
    let kind = fields.filter_map(|f| f.attr("type")?.strip_prefix("datetime")).next()?;
    Some(FooterDate::Auto(kind.parse().ok().filter(|k| (1..=13).contains(k)).unwrap_or(1)))
}

/// That of a package, or how it is by default.
pub(crate) fn of_package(q: &mut ooxml::Package) -> NotesPage {
    let mut get = || {
        let main = q.primary().ok()?;
        let rels = q.relationships(&main);
        let of = |kind: &str| rels.values().find(|r| r.kind == kind).map(|r| r.target.clone());
        let (target, handout) = (of("notesMaster"), of("handoutMaster"));
        let x = q.xml(&main).ok()?;
        let size = x.child("notesSz").map(|s| (emu(s, "cx"), emu(s, "cy")));
        let page = target.and_then(|t| Some(read(&q.xml(&t).ok()?, size))).unwrap_or_default();
        let handout = handout.and_then(|t| q.xml(&t).ok());
        Some(NotesPage { first: x.num("firstSlideNum").unwrap_or(1), ..page.with_handout(handout.as_ref()) })
    };
    get().unwrap_or_default()
}
