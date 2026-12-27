//! The slides of a presentation with their notes, as a new document: something to hand out, or what is
//! to be said. The pictures are made in another thread.
use super::impress::film_dialog::Message;
use super::impress::Map;
use super::outline_send::file_name;
use super::*;
use crate::templates;
use ::presentation::edit::Editor;
use ::presentation::{NoteList, NoteLook, Notes};
use ooxml::tree::escape;

/// Slides of a document, at most.
const MOST: usize = 1000;
/// Pixels across a slide, enough for paper.
const ACROSS: f32 = 1280.;
/// A picture that takes more than this is tried as a JPEG too.
const LARGE: usize = 200_000;
/// Numbered lists of all the notes, at most: each one has its own numbering in the file.
const MOST_LISTS: usize = 2000;
/// English metric units of a twentieth of a point, and of a point.
const TWIP: f32 = 635.;

struct Slide {
    /// Its number in the presentation.
    n: usize,
    title: String,
    notes: Notes,
    picture: Option<Picture>,
}
struct Picture {
    bytes: Vec<u8>,
    jpg: bool,
    /// Height by width.
    tall: f32,
}

fn one_line(s: &str) -> String {
    s.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}
/// The runs of a line, with its tabs.
fn runs(t: &str, from: usize, notes: &Notes) -> String {
    let mut o = String::new();
    let (mut at, to) = (from, from + t.len());
    let first = notes.runs.partition_point(|r| r.0 <= from);
    let rest = std::iter::once((usize::MAX, NoteLook::default()));
    for (end, k) in notes.runs[first..].iter().copied().chain(rest) {
        let end = end.min(to);
        if at >= to || end <= at {
            break;
        }
        let mut p = String::new();
        for (on, x) in [(k.bold, "<w:b/><w:bCs/>"), (k.italic, "<w:i/><w:iCs/>"), (k.strike, "<w:strike/>")] {
            p += if on { x } else { "" };
        }
        if let Some(c) = k.color {
            p += &format!("<w:color w:val=\"{:06X}\"/>", c & 0xFFFFFF);
        }
        if k.underline {
            p += "<w:u w:val=\"single\"/>";
        }
        let p = if p.is_empty() { p } else { format!("<w:rPr>{p}</w:rPr>") };
        o += &format!("<w:r>{p}");
        for (i, s) in t[at - from..end - from].split('\t').enumerate() {
            if i > 0 {
                o += "<w:tab/>";
            }
            let s: String = s.chars().filter(|c| !c.is_control()).collect();
            if !s.is_empty() {
                o += &format!("<w:t xml:space=\"preserve\">{}</w:t>", escape(&s));
            }
        }
        o += "</w:r>";
        at = end;
    }
    o
}
/// How a kind of number of a slide is called in a document, and what goes after it.
fn numbers(kind: &str) -> (&'static str, char) {
    let of = [("alphaLc", "lowerLetter"), ("alphaUc", "upperLetter"), ("romanLc", "lowerRoman"), ("romanUc", "upperRoman")];
    (of.iter().find(|x| kind.starts_with(x.0)).map_or("decimal", |x| x.1), if kind.ends_with("ParenR") || kind.ends_with("ParenBoth") { ')' } else { '.' })
}
/// The numbered lists of the document: the kind of number of each and the one it begins with.
type Lists = Vec<(String, u32)>;

/// The notes as paragraphs, with their lists.
fn notes_body(notes: &Notes, lists: &mut Lists) -> String {
    let mut o = String::new();
    let mut open = false;
    let mut from = 0;
    // The numbered list that goes on at each level.
    let mut going: [Option<usize>; 9] = [None; 9];
    for (k, t) in notes.text.split('\n').enumerate() {
        let l = notes.lines.get(k).cloned().unwrap_or_default();
        if l.same && open {
            o += "<w:r><w:br/></w:r>";
        } else {
            if open {
                o += "</w:p>";
            }
            let level = (l.level as usize).min(8);
            let num = match &l.list {
                NoteList::None => None,
                NoteList::Bullet(_) => Some(1),
                NoteList::Number(kind, first) => {
                    let old = going[level].filter(|n| lists[*n] == (kind.clone(), *first));
                    let n = old.or_else(|| (lists.len() < MOST_LISTS).then(|| {
                        lists.push((kind.clone(), *first));
                        lists.len() - 1
                    }));
                    going[level] = n;
                    n.map(|n| n + 2)
                }
            };
            // A list goes on after what is inside one of its items.
            let ends = if matches!(l.list, NoteList::Number(..)) { level + 1 } else { level };
            going[ends..].fill(None);
            o += "<w:p>";
            if let Some(n) = num {
                o += &format!("<w:pPr><w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{n}\"/></w:numPr></w:pPr>");
            }
            open = true;
        }
        o += &runs(t, from, notes);
        from += t.len() + 1;
    }
    if open {
        o += "</w:p>";
    }
    o
}
/// The numbering of a document with those lists after the one of the bullets.
fn with_lists(numbering: &str, lists: &Lists) -> String {
    let (mut kinds, mut nums) = (String::new(), String::new());
    for (k, (kind, first)) in lists.iter().enumerate() {
        let (format, after) = numbers(kind);
        let level = |l: usize| {
            format!("<w:lvl w:ilvl=\"{l}\"><w:start w:val=\"{first}\"/><w:numFmt w:val=\"{format}\"/><w:lvlText w:val=\"%{}{after}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr></w:lvl>", l + 1, 720 * (l + 1))
        };
        kinds += &format!("<w:abstractNum w:abstractNumId=\"{}\"><w:multiLevelType w:val=\"hybridMultilevel\"/>{}</w:abstractNum>", k + 1, (0..9).map(level).collect::<String>());
        nums += &format!("<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"{}\"/></w:num>", k + 2, k + 1);
    }
    numbering.replacen("<w:num ", &format!("{kinds}<w:num "), 1).replace("</w:numbering>", &format!("{nums}</w:numbering>"))
}
/// With `more` under it, in the same page.
fn picture_body(p: &Picture, id: usize, rel: &str, title: &str, (text_width, more): (f32, bool)) -> String {
    const D: &str = "http://schemas.openxmlformats.org/drawingml/2006";
    // Two of them, with a few lines each, fit in a page; and an upright slide is not longer than half of it.
    let w = (text_width * 0.72).min(text_width * 0.72 * 0.6 / p.tall.max(0.01));
    let (cx, cy) = ((w * TWIP) as i64, ((w * p.tall) * TWIP).max(1.) as i64);
    let (called, title) = (escape(&format!("{} {id}", ooxml::word("Imagen"))), escape(title));
    let stays = if more { "<w:pPr><w:keepNext/></w:pPr>" } else { "" };
    format!(
        "<w:p>{stays}<w:r><w:drawing><wp:inline xmlns:wp=\"{D}/wordprocessingDrawing\" distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{id}\" name=\"{called}\" descr=\"{title}\"/>\
         <a:graphic xmlns:a=\"{D}/main\"><a:graphicData uri=\"{D}/picture\"><pic:pic xmlns:pic=\"{D}/picture\"><pic:nvPicPr><pic:cNvPr id=\"{id}\" name=\"{called}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"{rel}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
         <pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:ln w=\"6350\"><a:solidFill><a:srgbClr val=\"BFBFBF\"/></a:solidFill></a:ln></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"
    )
}
/// The document, as the bytes of a DOCX.
fn document_of(v: Vec<Slide>, a: &crate::settings::Settings) -> Result<Vec<u8>, String> {
    const DOCUMENT: &str = "word/document.xml";
    const NUMBERING: &str = "word/numbering.xml";
    let e = |e: ooxml::Error| e.to_string();
    let mut q = templates::headed_document(a, "");
    let parts = v.iter().filter_map(|s| s.picture.as_ref().map(|p| (s.n, p)));
    let parts = parts.map(|(n, p)| if p.jpg { (format!("word/media/slide{n}.jpg"), p.bytes.clone(), "image", "image/jpeg") } else { (format!("word/media/slide{n}.png"), p.bytes.clone(), "image", "image/png") }).collect();
    let mut rels = ooxml::parts::add_parts(&mut q, DOCUMENT, parts).map_err(e)?.into_iter();
    let mut lists = vec![];
    let mut body = String::new();
    for s in &v {
        body += &templates::heading(&if s.title.is_empty() { trf!("Diapositiva {}", s.n) } else { format!("{}. {}", s.n, s.title) });
        if let Some((p, rel)) = s.picture.as_ref().and_then(|p| Some((p, rels.next()?))) {
            body += &picture_body(p, s.n, &rel, &s.title, (templates::text_width(), !s.notes.text.is_empty()));
        }
        if !s.notes.text.is_empty() {
            body += &notes_body(&s.notes, &mut lists);
        }
    }
    let part = |q: &mut ooxml::Package, n: &str| q.part(n).map_err(e).map(|b| String::from_utf8_lossy(&b).into_owned());
    let x = part(&mut q, DOCUMENT)?.replacen("<w:sectPr>", &format!("{body}<w:sectPr>"), 1);
    q.set(DOCUMENT, x.into_bytes());
    if !lists.is_empty() {
        let x = with_lists(&part(&mut q, NUMBERING)?, &lists);
        q.set(NUMBERING, x.into_bytes());
    }
    q.write().map_err(e)
}
fn picture_of(e: &mut Editor, k: usize, fonts: &mut Fonts, painter: &mut Painter) -> Result<Picture, String> {
    let p = e.draw(k, fonts)?.0;
    let (w, h) = (p.width.max(1.), p.height.max(1.));
    let across = ACROSS.min(ACROSS * w / h);
    let (pw, ph) = ((across.round() as usize).max(1), ((across * h / w).round() as usize).max(1));
    let m = Map::from_page(&p, pw, ph, 0xFFFFFF, painter);
    let px = render::canvas::rgb8(&m.px);
    let (pw, ph, kind) = (pw as u32, ph as u32, image::ExtendedColorType::Rgb8);
    let png = render::image_write::png(&px, pw, ph, kind).ok_or("no se ha podido hacer")?;
    // With photos.
    let jpg = if png.len() > LARGE { render::image_write::jpeg(&px, pw, ph, kind, 88).filter(|b| b.len() < png.len()) } else { None };
    Ok(Picture { jpg: jpg.is_some(), bytes: jpg.unwrap_or(png), tall: h / w })
}
/// The slides that go in: all of them with their picture or, without it, those with notes.
fn slides_of(e: &mut Editor, pictures: bool) -> Vec<Slide> {
    let mut v = vec![];
    for k in 0..e.num() {
        let notes = e.rich_notes(k);
        if pictures || !notes.text.trim().is_empty() {
            v.push(Slide { n: k + 1, title: one_line(&e.outline(k).title.unwrap_or_default()), notes, picture: None });
        }
    }
    v
}

impl App {
    /// Makes a document of the notes of the presentation in view, with a picture of each slide or without it.
    pub(super) fn notes_to_text(&mut self, pictures: bool) {
        if let Err(e) = self.load_slides() {
            return self.notify(e);
        }
        let em = self.sender.clone();
        let Some(p) = self.tabs.get_mut(self.current) else { return };
        if p.conversion.is_some() {
            p.note = Some("Espera a que termine la exportación anterior".into());
            return;
        }
        let View::Slides(v) = &mut p.view else { return };
        v.sync_notes();
        let Some(e) = v.editor.as_mut() else { return };
        let mut slides = slides_of(e, pictures);
        if slides.is_empty() {
            return self.notify("La presentación no tiene notas");
        }
        let cut = slides.len() > MOST;
        slides.truncate(MOST);
        if !pictures {
            let r = document_of(slides, &crate::settings::current());
            self.send_new(r, "docx");
        } else {
            let Some(mut e) = e.fork() else { return self.notify("no se ha podido leer la presentación") };
            let stop = Arc::new(AtomicBool::new(false));
            let (id, name, settings) = (p.id, file_name(&p.title), crate::settings::current());
            (p.conversion, p.filming, p.note) = (Some(stop.clone()), Some((1, slides.len())), None);
            let thread = move || {
                let make = || {
                    let (mut fonts, mut painter, total) = (Fonts::default(), Painter::default(), slides.len());
                    for (k, s) in slides.iter_mut().enumerate() {
                        if stop.load(Relaxed) {
                            return Err(String::new());
                        }
                        em(Event::Filmed(id, Message::Slide(k + 1, total)));
                        s.picture = Some(picture_of(&mut e, s.n - 1, &mut fonts, &mut painter)?);
                    }
                    document_of(slides, &settings)
                };
                let r = catch_unwind(AssertUnwindSafe(make)).unwrap_or_else(|_| Err("hay algo en la presentación que no se puede dibujar".into()));
                em(Event::Filmed(id, Message::Document(r, name)));
                crate::platform::release_memory();
            };
            if std::thread::Builder::new().name("notes".into()).stack_size(16 << 20).spawn(thread).is_err() {
                (p.conversion, p.filming, p.note) = (None, None, Some("no se ha podido empezar".into()));
            }
        }
        if cut {
            self.notify(trf!("Solo se han pasado las primeras {} diapositivas", MOST));
        }
    }
}

#[cfg(test)]
#[path = "notes_send_tests.rs"]
mod tests;
