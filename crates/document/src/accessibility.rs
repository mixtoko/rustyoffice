//! Hands a text document over to the accessibility check, and puts right what can be.
use crate::edit::{CharFormat, Editor, ParaFormat, Selection, TextPos};
use crate::*;
pub use ::accessibility::{Problem, MAX_ISSUES};
use ::accessibility::{Checker, Item};
use std::sync::Arc;

pub type Issue = ::accessibility::Issue<Selection>;
const MAX_DEPTH: usize = 24;

fn at(p: &Paragraph, a: u32, b: u32) -> Selection {
    (TextPos { p: p.id, i: a }, TextPos { p: p.id, i: b })
}
/// It is a picture for whoever listens to the document, as in a tagged PDF.
fn is_figure(d: &Drawing) -> bool {
    match d {
        Drawing::Image { .. } | Drawing::Chart(_) | Drawing::Group(_) | Drawing::Stub(_) => true,
        Drawing::Figure { inside: Some(d), .. } | Drawing::Washout(d) | Drawing::Turned(d, _) | Drawing::Grows(d) | Drawing::Placed(d, ..) => is_figure(d),
        Drawing::Art(a) => a.inside.iter().any(|x| is_figure(x)),
        Drawing::Label(l) => !l.watermark,
        _ => false,
    }
}
/// The text inside a drawing, with its background.
fn boxed(d: &Drawing) -> Option<(&[Block], Option<Color>)> {
    match d {
        Drawing::Rect { blocks, background, .. } => Some((blocks, *background)),
        Drawing::Figure { inside: Some(d), background, .. } => boxed(d).map(|(b, f)| (b, f.or(*background))),
        Drawing::Turned(d, _) | Drawing::Grows(d) => boxed(d),
        Drawing::Art(a) => a.inside.iter().find_map(|x| boxed(x)),
        _ => None,
    }
}

struct Walk<'a> {
    c: Checker<Selection>,
    d: &'a Document,
}
impl Walk<'_> {
    /// `background` is unknown over a picture or a shape with a gradient: contrast is not looked at there.
    fn blocks(&mut self, v: &[Block], background: Option<Color>, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for b in v.iter().filter(|b| !b.is_deleted()) {
            match b {
                Block::Paragraph(p) => self.paragraph(p, background, depth),
                Block::Table(t) => {
                    let rows: Vec<&Row> = t.rows.iter().filter(|r| !r.deleted).collect();
                    let mut first = None;
                    let mut text = String::new();
                    paragraphs(std::slice::from_ref(b), &mut |p| {
                        if p.id != 0 && first.is_none() {
                            first = Some(at(p, 0, 0));
                        }
                        if text.len() < 200 {
                            text.push_str(&p.text());
                            text.push(' ');
                        }
                    });
                    if let Some(place) = first {
                        let merged = rows.iter().flat_map(|r| &r.cells).any(|c| c.columns > 1 || c.union != UnionV::No);
                        self.c.add(Item::Table { place, rows: rows.len(), header: rows.first().is_some_and(|r| r.header), merged, text: &text });
                    }
                    for c in rows.iter().flat_map(|r| &r.cells) {
                        self.blocks(&c.blocks, c.background.or(background), depth + 1);
                    }
                }
            }
        }
    }
    fn paragraph(&mut self, p: &Paragraph, background: Option<Color>, depth: usize) {
        let background = p.prop.background.or(background);
        let gone = |t: &Run| t.prop.hidden || t.prop.change.as_ref().is_some_and(|c| c.kind == RevisionKind::Deleted);
        if let Some(k) = p.prop.outline.filter(|k| *k < 9) {
            let text = p.text();
            if !text.trim().is_empty() && p.id != 0 {
                self.c.add(Item::Heading { place: at(p, 0, 0), level: k + 1, text: &text });
            }
        }
        // Consecutive pieces that look the same, or that are the same link, are one thing.
        type Look = (Color, Color, u32, bool);
        let mut look: Option<(Look, u32, u32, String)> = None;
        let mut link: Option<(Arc<str>, u32, u32, String)> = None;
        let mut i = 0u32;
        for t in p.chunks.iter().filter(|_| p.id != 0) {
            let end = i + t.content.len() as u32;
            let text = match &t.content {
                RunContent::Text(s) if !gone(t) => Some(s.as_str()),
                RunContent::Tab if !gone(t) => Some("\t"),
                _ => None,
            };
            let l = match (text, t.prop.color, t.prop.background.or(background)) {
                (Some(_), Some(c), Some(f)) => Some((c, f, t.prop.size.to_bits(), t.prop.bold)),
                _ => None,
            };
            match (&mut look, l, text) {
                (Some(x), Some(l), Some(s)) if x.0 == l => {
                    x.2 = end;
                    x.3.push_str(s);
                }
                (x, l, s) => {
                    let old = std::mem::replace(x, l.map(|l| (l, i, end, s.unwrap_or("").to_string())));
                    self.look(p, old);
                }
            }
            let target = t.prop.link.clone().filter(|d| !d.starts_with('#') && text.is_some());
            match (&mut link, target, text) {
                (Some(x), Some(d), Some(s)) if x.0 == d => {
                    x.2 = end;
                    x.3.push_str(s);
                }
                (x, d, s) => {
                    let old = std::mem::replace(x, d.map(|d| (d, i, end, s.unwrap_or("").to_string())));
                    self.link(p, old);
                }
            }
            if let RunContent::Object(o) = &t.content {
                if !gone(t) {
                    if is_figure(&o.drawing) {
                        self.c.add(Item::Object { place: at(p, i, end), alt: &o.alt });
                    }
                    if let Some((b, f)) = boxed(&o.drawing) {
                        self.blocks(b, f, depth + 1);
                    }
                }
            }
            i = end;
        }
        self.look(p, look);
        self.link(p, link);
        for t in &p.chunks {
            if let RunContent::Note(n) = t.content {
                if let Some(n) = self.d.notes.get(n).filter(|_| !gone(t)) {
                    self.blocks(&n.blocks, background, depth + 1);
                }
            }
        }
    }
    fn look(&mut self, p: &Paragraph, x: Option<((Color, Color, u32, bool), u32, u32, String)>) {
        if let Some(((color, background, size, bold), a, b, text)) = x {
            self.c.add(Item::Text { place: at(p, a, b), text: &text, color, background, size: f32::from_bits(size), bold });
        }
    }
    fn link(&mut self, p: &Paragraph, x: Option<(Arc<str>, u32, u32, String)>) {
        if let Some((target, a, b, text)) = x {
            self.c.add(Item::Link { place: at(p, a, b), text: &text, target: &target });
        }
    }
}
/// The language of the text or, without any text yet, the one it will have.
fn language(d: &Document) -> Option<String> {
    lang::main_language(d).or_else(|| {
        let mut n = lang::UNSPECIFIED;
        let mut any = false;
        for s in &d.sections {
            paragraphs(&s.blocks, &mut |p| {
                any |= !p.text().trim().is_empty();
                n = if n == lang::UNSPECIFIED { p.end.lang } else { n };
            });
        }
        // Text in no language on purpose is said as such.
        lang::name(n).filter(|_| !any).map(|l| l.to_string())
    })
}

/// Everything found, in reading order. It goes through the whole document: not for every key.
pub fn check(d: &Document, title: &str) -> Vec<Issue> {
    let mut w = Walk { c: Checker::default(), d };
    w.c.document(title, language(d).as_deref());
    for s in &d.sections {
        w.blocks(&s.blocks, Some(d.background.unwrap_or(0xFFFFFF)), 0);
    }
    w.c.finish()
}
/// It can be put right without asking anything.
pub fn has_fix(p: Problem) -> bool {
    matches!(p, Problem::NoHeaderRow | Problem::HeadingJump { .. } | Problem::LowContrast { .. })
}

impl Editor {
    /// Puts right, in one step, those that need no answer.
    pub fn fix_issues(&mut self, sel: Selection, v: &[Issue]) -> Result<Selection, String> {
        self.as_one(|e| {
            let mut done = false;
            for i in v {
                let Some(s) = i.place.filter(|s| e.exists(s.0) && e.exists(s.1)) else { continue };
                match i.problem {
                    Problem::NoHeaderRow => {
                        let Some(p) = e.table_props(s.0.p) else { continue };
                        e.set_table_props(s, &crate::edit::TableProps { header: 1, ..p })?;
                    }
                    Problem::HeadingJump { before, .. } => {
                        let id = e.heading_style(before.min(5)).ok_or("no existe ese estilo")?;
                        e.paragraphs_with(s, &ParaFormat::Style(id))?;
                    }
                    Problem::LowContrast { better, .. } => {
                        e.format_value(s, &[CharFormat::Color(Some(better))])?;
                    }
                    _ => continue,
                }
                done = true;
            }
            if done { Ok(sel) } else { Err("este aviso no se arregla solo".into()) }
        })
    }
    /// The same address, with other words.
    pub fn set_link_text(&mut self, sel: Selection, place: Selection, text: &str) -> Result<Selection, String> {
        let text: String = text.chars().filter(|c| !c.is_control()).take(1000).collect();
        if text.trim().is_empty() {
            return Err("escribe el texto del enlace".into());
        }
        let target = self.link_at(TextPos { i: place.1.i, ..place.1 }).ok_or("aquí no hay ningún enlace")?;
        self.as_one(|e| {
            // Written inside it, before removing the old one: it keeps its format.
            let first = e.paragraph(place.0.p).and_then(|p| p.logical()[place.0.i as usize..].chars().next()).map_or(0, |c| c.len_utf8() as u32);
            let mid = TextPos { i: place.0.i + first, ..place.0 };
            let s = e.write((mid, mid), text.trim(), &[])?;
            let n = s.1.i - mid.i;
            e.delete((s.1, TextPos { i: place.1.i + n, ..place.1 }))?;
            e.delete(place_of(place.0, first))?;
            let end = TextPos { i: place.0.i + n, ..place.0 };
            if e.link_at(end).as_deref() != Some(&target) {
                e.set_link((place.0, end), &target, text.trim())?;
            }
            Ok((end, end))
        })
        .map(|r| if self.exists(sel.1) { r } else { (self.start(), self.start()) })
    }
}
fn place_of(a: TextPos, n: u32) -> Selection {
    (a, TextPos { i: a.i + n, ..a })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit_tests::{editor_with, texts};

    fn seen(e: &Editor, title: &str) -> Vec<(Problem, String)> {
        check(&e.doc, title).into_iter().map(|i| (i.problem, i.text)).collect()
    }

    #[test]
    fn finds_and_fixes() {
        let x = r#"<w:p><w:pPr><w:outlineLvl w:val="0"/></w:pPr><w:r><w:t>Uno</w:t></w:r></w:p><w:p><w:pPr><w:outlineLvl w:val="2"/></w:pPr><w:r><w:t>Tres</w:t></w:r></w:p>
            <w:p><w:r><w:rPr><w:color w:val="CCCCCC"/></w:rPr><w:t>muy </w:t></w:r><w:r><w:rPr><w:i/><w:color w:val="CCCCCC"/></w:rPr><w:t>claro</w:t></w:r><w:r><w:t> normal</w:t></w:r></w:p>
            <w:tbl><w:tr><w:tc><w:tcPr><w:shd w:val="clear" w:fill="000000"/></w:tcPr><w:p><w:r><w:rPr><w:color w:val="202020"/></w:rPr><w:t>oscuro</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl><w:p/>"#;
        let mut e = editor_with(x);
        let v = check(&e.doc, "");
        let kinds: Vec<_> = v.iter().map(|i| std::mem::discriminant(&i.problem)).collect();
        let want = [Problem::NoTitle, Problem::HeadingJump { before: 1, level: 3 }, Problem::LowContrast { color: 0, background: 0, ratio: 0., better: 0 }, Problem::NoHeaderRow, Problem::LowContrast { color: 0, background: 0, ratio: 0., better: 0 }];
        assert_eq!(kinds, want.iter().map(std::mem::discriminant).collect::<Vec<_>>(), "{v:?}");
        assert_eq!(v[2].text, "muy claro");
        let s = (e.start(), e.start());
        let n = e.version();
        e.fix_issues(s, &v).unwrap();
        assert!(seen(&e, "Título").is_empty(), "{:?}", seen(&e, "Título"));
        e.undo(false).unwrap();
        assert_eq!((check(&e.doc, ""), e.version()), (v, n));
        assert!(e.fix_issues(s, &[Issue { problem: Problem::NoTitle, place: None, text: String::new() }]).is_err());
    }

    #[test]
    fn pictures_links_and_language() {
        let mut e = editor_with("<w:p/>");
        for alt in ["", "Un gato"] {
            let s = (e.start(), e.start());
            e.insert_image(s, vec![1, 2, 3], "png", 10, 10).unwrap();
            let id = e.object_at(s.0).unwrap();
            e.set_alt_text(s, id, alt).unwrap();
        }
        assert_eq!(seen(&e, "T").iter().filter(|x| x.0 == Problem::NoAltText).count(), 1);
        let mut e = editor_with("<w:p><w:r><w:t>Mira </w:t></w:r></w:p>");
        let end = e.end_of(e.start().p);
        e.set_link((end, end), "https://a.es/cosas", "https://a.es/cosas").unwrap();
        let v = check(&e.doc, "T");
        assert_eq!((v.len(), v[0].problem), (1, Problem::BareLink));
        let s = (e.start(), e.start());
        assert!(e.set_link_text(s, v[0].place.unwrap(), " ").is_err());
        e.set_link_text(s, v[0].place.unwrap(), "las cosas").unwrap();
        assert_eq!(texts(&e), ["Mira las cosas"]);
        assert_eq!(e.link_at(TextPos { i: 8, ..e.start() }).as_deref(), Some("https://a.es/cosas"));
        assert!(check(&e.doc, "T").is_empty());
        // Without a language anywhere, until the document says one.
        let mut q = crate::blank::template();
        let st = String::from_utf8(q.part("word/styles.xml").unwrap().to_vec()).unwrap();
        q.set("word/styles.xml", st.replace("w:val=\"es-ES\"", "").into_bytes());
        q.set("word/document.xml", br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Hola</w:t></w:r></w:p></w:body></w:document>"#.to_vec());
        let mut e = Editor::new(q.write().unwrap()).unwrap();
        assert_eq!(seen(&e, "T"), [(Problem::NoLanguage, String::new())]);
        let s = (e.start(), e.start());
        e.set_document_language(s, "fr-FR").unwrap();
        assert!(seen(&e, "T").is_empty());
        assert_eq!(lang::main_language(&e.doc).as_deref(), Some("fr-FR"));
        assert!(e.set_document_language(s, "no vale \"").is_err());
        e.undo(false).unwrap();
        assert_eq!(seen(&e, "T").len(), 1);
    }
}
