//! The outline of a document as a new presentation, and that of a presentation as a new document.
//! The new file goes to the program it belongs to as a template, which opens it untitled: nothing
//! is saved until its owner says so.
use super::*;
use crate::templates;
use ::document::{Block, Paragraph};
use ::presentation::edit::{OutlineSlide, MAX_OUTLINE_LEVEL};

/// Slides made of a document, at most.
const MAX_SLIDES: usize = 1000;

/// Title and bullets, each with its level.
type Lines = (String, Vec<(u8, String)>);

/// What a paragraph says, on one line and without what is deleted with track changes.
fn line(p: &Paragraph) -> String {
    let all = p.logical();
    let mut s = String::new();
    let mut at = 0;
    for f in &p.fonts {
        let to = at + f.len as usize;
        if !f.deleted {
            s.push_str(all.get(at..to).unwrap_or(""));
        }
        at = to;
    }
    s.push_str(all.get(at..).unwrap_or(""));
    s.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}
/// The slides of a document: one for each of its main headings, with the headings under it and
/// the lists as bullets. The rest of the text stays in the document. True if some were left out.
pub(super) fn slides_of(e: &::document::edit::Editor) -> (Vec<Lines>, bool) {
    let blocks = || e.doc.sections.iter().flat_map(|s| &s.blocks).filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None });
    // A document may begin at the second level.
    let Some(main) = blocks().filter(|p| !line(p).is_empty()).filter_map(|p| p.prop.outline).min() else { return (vec![], false) };
    let mut v: Vec<Lines> = vec![];
    let mut under = 0;
    for p in blocks() {
        let level = match (p.prop.outline, p.prop.num) {
            (Some(o), _) => o - main,
            (None, Some((_, l))) if !v.is_empty() => under + 1 + l.min(8) as u8,
            _ => continue,
        };
        let s = line(p);
        if s.is_empty() {
            continue;
        }
        if p.prop.outline.is_some() {
            under = level;
        }
        let full = v.len() == MAX_SLIDES;
        match (level.checked_sub(1), v.last_mut()) {
            (Some(l), Some(slide)) => slide.1.push((l.min(MAX_OUTLINE_LEVEL), s)),
            _ if full => return (v, true),
            _ => v.push((s, vec![])),
        }
    }
    (v, false)
}
/// A presentation with those slides, as the bytes of a PPTX.
fn presentation_of(v: &[Lines], f: &mut Fonts) -> Result<Vec<u8>, String> {
    let mut e = ::presentation::edit::Editor::blank();
    for (k, (title, lines)) in v.iter().enumerate() {
        // Title and content, or only the title when there is nothing under it: a cover, if it is the first.
        let i = e.new_slide(Some(k), match lines.is_empty() {
            false => 1,
            true if k == 0 => 0,
            true => 4,
        })?;
        e.set_outline(i, &OutlineSlide { title: Some(title.clone()), body: (!lines.is_empty()).then(|| lines.clone()) }, false)?;
        // Letters as small as it takes for them all to fit.
        if let (false, Some(b)) = (lines.is_empty(), e.outline_shapes(i).1) {
            e.refit(i, b, f)?;
        }
    }
    // The one it came with.
    e.delete_slide(0)?;
    e.bytes()
}
/// The slides of a presentation as they go to a document: titles and bullets.
fn lines_of(e: &mut ::presentation::edit::Editor) -> Vec<Lines> {
    let tidy = |s: &str| s.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let mut v = vec![];
    for i in 0..e.num() {
        let o = e.outline(i);
        let title = tidy(&o.title.unwrap_or_default());
        let body: Vec<(u8, String)> = o.body.unwrap_or_default().into_iter().map(|(l, s)| (l, tidy(&s))).filter(|x| !x.1.is_empty()).collect();
        match (title.is_empty(), body.is_empty()) {
            (true, true) => {}
            // So that its bullets do not seem to be of the slide before.
            (true, false) => v.push((trf!("Diapositiva {}", i + 1), body)),
            _ => v.push((title, body)),
        }
    }
    v
}
/// The name of a tab as the name of a file, without its extension.
pub(super) fn file_name(title: &str) -> String {
    let base = title.rsplit_once('.').filter(|x| !x.0.is_empty() && x.1.len() <= 5 && !x.1.contains(' ')).map_or(title, |x| x.0);
    let s: String = base.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c }).take(80).collect();
    let s = s.trim_matches(|c: char| c == '.' || c.is_whitespace()).to_string();
    if s.is_empty() { crate::lang::tr("Sin título").to_string() } else { s }
}

impl App {
    /// Makes a presentation of the outline of the document in view.
    pub(super) fn outline_to_slides(&mut self) {
        if let Err(e) = self.load_word() {
            return self.notify(e);
        }
        let Some(View::Word(v)) = self.view() else { return };
        let Some(e) = v.editor() else { return };
        let (slides, cut) = slides_of(e);
        if slides.is_empty() {
            return self.notify("El documento no tiene títulos: cada Título 1 es una diapositiva, y los de debajo y las listas, sus viñetas");
        }
        let r = presentation_of(&slides, &mut self.fonts);
        self.send_new(r, "pptx");
        if cut {
            self.notify(trf!("Solo se han pasado las primeras {} diapositivas", MAX_SLIDES));
        }
    }
    /// Makes a document of the outline of the presentation in view.
    pub(super) fn outline_to_text(&mut self) {
        if let Err(e) = self.load_slides() {
            return self.notify(e);
        }
        let Some(v) = self.slides() else { return };
        let Some(e) = v.editor.as_mut() else { return };
        let lines = lines_of(e);
        if lines.is_empty() {
            return self.notify("La presentación no tiene títulos ni viñetas que pasar");
        }
        let r = templates::outline_document(&lines, &crate::settings::current()).write().map_err(|e| e.to_string());
        self.send_new(r, "docx");
    }
    /// Opens it as a new file in the program it belongs to.
    pub(super) fn send_new(&mut self, bytes: Result<Vec<u8>, String>, ext: &str) {
        let name = self.tabs.get(self.current).map(|p| file_name(&p.title)).unwrap_or_default();
        self.send_named(bytes, &name, ext);
    }
    pub(super) fn send_named(&mut self, bytes: Result<Vec<u8>, String>, name: &str, ext: &str) {
        match bytes.and_then(|b| templates::to_template(b, ext)).and_then(|(b, ext)| super::impress::media_file::write_to_send(&format!("{name}.{ext}"), &b)) {
            Ok(f) => self.open(f),
            Err(e) => self.notify(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;
    use ::document::edit::Editor;

    fn bench(lines: &[Lines]) -> Bench {
        let mut b = Bench::new();
        let q = templates::outline_document(lines, &crate::settings::Settings::default()).write().unwrap();
        b.app.tab_from_bytes("La célula: partes.docx".into(), "docx", q).unwrap();
        b.paint();
        b
    }
    fn lines(v: &[(&str, &[(u8, &str)])]) -> Vec<Lines> {
        v.iter().map(|(t, l)| (t.to_string(), l.iter().map(|(n, s)| (*n, s.to_string())).collect())).collect()
    }
    fn deck(b: &mut Bench) -> Vec<Lines> {
        b.app.load_slides().unwrap();
        lines_of(b.app.slides().unwrap().editor.as_mut().unwrap())
    }

    #[test]
    fn a_document_as_slides_and_back() {
        let many = [(0, "Una frase larga de las que no caben enteras en una sola línea de la diapositiva"); 14];
        let v = lines(&[("La célula", &[]), ("Mucho", &many), ("Partes & <funciones>", &[(0, "Membrana"), (1, "Lípidos"), (8, "Muy dentro"), (0, "Núcleo")]), ("Fin", &[(0, "Preguntas")])]);
        let mut b = bench(&v);
        b.app.outline_to_slides();
        assert_eq!(b.app.tabs.len(), 2);
        assert_eq!(b.app.tabs[1].title, "La célula  partes 1");
        assert!(b.app.tabs[1].path.as_os_str().is_empty(), "it is a new one");
        assert_eq!(deck(&mut b), v);
        // All of it fits in the slide.
        let e = b.app.slides().unwrap().editor.as_mut().unwrap();
        let body = e.outline_shapes(1).1.unwrap();
        let t = e.draw_shape(1, body, &mut Fonts::default()).unwrap().1.text.unwrap();
        assert!(t.scale < 1. && t.height <= t.bbox[3] + 0.5, "{} {}", t.height, t.bbox[3]);
        b.app.outline_to_text();
        assert_eq!(b.app.tabs.len(), 3);
        let Some(View::Word(w)) = b.app.view() else { panic!() };
        assert_eq!(slides_of(w.editor().unwrap()), (v, false));
    }
    #[test]
    fn headings_under_headings_and_text_between_them() {
        let p = |style: &str, s: &str| format!("<w:p><w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr><w:r><w:t>{s}</w:t></w:r></w:p>");
        let li = |s: &str| format!("<w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr><w:r><w:t>{s}</w:t></w:r></w:p>");
        let body = [
            li("before anything"),
            p("Heading1", "One<w:br/>line"),
            p("Normal", "Only for the reader."),
            p("Heading2", "Inside"),
            li("a point"),
            "<w:p><w:pPr><w:pStyle w:val=\"Heading2\"/></w:pPr><w:r><w:t>Kept</w:t></w:r><w:del w:id=\"9\" w:author=\"a\"><w:r><w:delText> gone</w:delText></w:r></w:del></w:p>".into(),
            p("Heading1", ""),
            p("Heading1", "Two"),
            li("another"),
        ]
        .concat()
        .replace("<w:t>One<w:br/>line</w:t>", "<w:t>One</w:t><w:br/><w:t>line</w:t>");
        let mut q = templates::outline_document(&[], &crate::settings::Settings::default());
        let s = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap().replace("<w:sectPr>", &format!("{body}<w:sectPr>"));
        q.set("word/document.xml", s.into_bytes());
        let e = Editor::from_package(q).unwrap();
        assert_eq!(slides_of(&e).0, lines(&[("One line", &[(0, "Inside"), (1, "a point"), (0, "Kept")]), ("Two", &[(0, "another")])]));
    }
    /// `cargo test --release -p app time_large_outlines -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn time_large_outlines() {
        for (slides, bullets) in [(100, 10), (1000, 10), (1, 1_000), (1, 5_000), (1, 20_000)] {
            let v: Vec<Lines> = (0..slides).map(|k| (format!("Title {k}"), (0..bullets).map(|i| (0, format!("A point of the list with a few words, number {i}"))).collect())).collect();
            let t = testdir::CpuTimer::start();
            let b = presentation_of(&v, &mut Fonts::default()).unwrap();
            println!("{slides} x {bullets}: {:?}, {} bytes", t.elapsed(), b.len());
        }
    }
    #[test]
    fn nothing_to_pass() {
        let mut b = Bench::new();
        b.app.new_document();
        b.app.outline_to_slides();
        assert_eq!(b.app.tabs.len(), 1);
        assert!(b.app.tabs[0].note.as_ref().is_some_and(|n| n.contains("Título 1")));
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.outline_to_text();
        assert_eq!(b.app.tabs.len(), 1);
    }
    #[test]
    fn names_of_files() {
        for (t, n) in [("a/b.docx", "a b"), ("..", "Sin título"), ("Tema 1. La célula", "Tema 1. La célula"), ("C:\\x", "C  x")] {
            assert_eq!(file_name(t), n);
        }
    }
    /// The one of another program goes to its window, as a file that opens untitled.
    #[test]
    fn each_to_its_program() {
        let mut b = bench(&lines(&[("Solo una", &[])]));
        b.app.suite.component = crate::component::Component::Writer;
        b.app.outline_to_slides();
        assert_eq!(b.app.tabs.len(), 1);
        let t = std::time::Instant::now();
        loop {
            if let Some((_, f)) = crate::dispatch::FORWARDED.lock().unwrap().iter().find(|(c, f)| *c == crate::component::Component::Impress && f[0].ends_with("La célula  partes.potx")) {
                assert!(templates::is_template(&f[0]));
                break;
            }
            // Another thread hands it over.
            assert!(t.elapsed().as_secs() < 60);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}
