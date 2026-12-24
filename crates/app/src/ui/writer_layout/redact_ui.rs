//! Redaction: marks what must not be seen, and exports a PDF made from a copy of the document without it.
//! Before writing it, everything that goes in the file is looked at again.
use super::dialog::{Dialog, Target, Value};
use super::*;
use crate::ui::file::Prompt;
use crate::ui::mail_merge::{Oc, What};
use crate::ui::impress::redact::Redaction;
use crate::ui::paper::{Choice, Job, Marks, Origin};
use crate::ui::imposition::{Comments, Content};
use document::redact::{has_marks, redact, Redacted, Secrets, MARK};
use pdf::redact::{said, Pictures};
use layout::After;

/// A PDF that waits for an answer: its document has marks that it would not cover.
struct Waiting {
    tab: u64,
    path: PathBuf,
    signed: bool,
}
#[derive(Default)]
pub(super) struct State {
    waiting: Option<Waiting>,
    /// The next PDF of this tab goes with its marks, as was answered.
    anyway: Option<u64>,
    merge: Option<(u64, What)>,
    /// The redacted PDF being made.
    made: Option<(u64, Redaction)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum RedactOp {
    Menu,
    /// Marks the selection or takes its mark away.
    Toggle,
    /// Every place with some text.
    All,
    Next,
    Clear,
    Export,
    /// Areas of a drawing, with the mouse.
    Drag,
    /// Of a drawing, with the pages that have marks as pictures.
    ExportWhole,
    /// The PDF that was asked for, as it is.
    Anyway,
    /// The same, for the PDFs of a mail merge.
    Merge,
    /// The document by mail, as it is.
    Mail,
}
const IN_A_PDF: &str = "En un PDF normal se ve y se puede copiar.";
const fn order(r: RedactOp) -> Action {
    Action::WriterLayout(Am::Redact(r))
}

impl App {
    pub(in crate::ui) fn redact_option(&self) -> bar::Choice {
        op("Censurar…", "", order(RedactOp::Menu))
    }
    pub(crate) fn has_redaction_marks(&mut self) -> bool {
        if self.in_slides() {
            return self.drawing_has_marks();
        }
        let writer = |a: &Self| matches!(a.tabs.get(a.current).map(|p| &p.view), Some(View::Word(v)) if v.slides.is_none());
        if !writer(self) {
            return false;
        }
        let Some(View::Word(v)) = self.tabs.get(self.current).map(|p| &p.view) else { return false };
        if v.document().is_none() {
            // Just opened, only its pages are there: the marks of the text are seen in them, those of a picture are not.
            let mut drawn = v.pages.iter().flat_map(|p| &p.commands);
            if drawn.clone().any(|c| matches!(c, Command::Rect { color, .. } | Command::Overlay { color, .. } if *color == MARK)) {
                return true;
            }
            if !drawn.any(|c| matches!(c, Command::Image { .. } | Command::Figure(_))) || self.load_word().is_err() {
                return false;
            }
        }
        matches!(self.tabs.get(self.current).map(|p| &p.view), Some(View::Word(v)) if v.document().is_some_and(has_marks))
    }
    fn ask_about_marks(&mut self, detail: &'static str, buttons: Vec<(&'static str, Action)>) {
        self.prompt = Some(Prompt {
            de: self.tabs.get(self.current).map(|p| p.id),
            text: crate::lang::tr(if self.in_slides() { "Hay zonas marcadas para censurar" } else { "Hay texto marcado para censurar" }).to_string(),
            detail: detail.into(),
            buttons,
        });
    }
    /// Every PDF of a tab goes through here: if its marks would not be covered, it is kept until that is answered.
    pub(in crate::ui) fn with_marks_known(&mut self, path: PathBuf, t: Job) -> Option<Job> {
        let tab = self.tabs.get(self.current)?.id;
        if t.redacted.is_some() || self.writer_layout.redaction.anyway.take() == Some(tab) || !self.has_redaction_marks() {
            return Some(t);
        }
        self.imp.pending = Some((tab, t));
        self.writer_layout.redaction.waiting = Some(Waiting { tab, path, signed: false });
        self.ask_about_marks(IN_A_PDF, vec![("Exportar censurado", order(RedactOp::Export)), ("Exportar igualmente", order(RedactOp::Anyway)), ("Cancelar", Action::Cancelled)]);
        None
    }
    /// The PDF that is waiting, if there is one, was going to be signed.
    pub(in crate::ui) fn waits_to_be_signed(&mut self) {
        if let Some(w) = &mut self.writer_layout.redaction.waiting {
            w.signed = true;
        }
    }
    /// The same for the PDFs of a mail merge. `true` if it asked.
    pub(in crate::ui) fn marks_ask_merge(&mut self, id: u64, q: What) -> bool {
        if self.writer_layout.redaction.merge.take() == Some((id, q)) || self.tabs.get(self.current).is_none_or(|p| p.id != id) || !self.has_redaction_marks() {
            return false;
        }
        self.writer_layout.redaction.merge = Some((id, q));
        self.ask_about_marks(IN_A_PDF, vec![("Exportar igualmente", order(RedactOp::Merge)), ("Cancelar", Action::Cancelled)]);
        true
    }
    /// The same before it goes by mail. `true` if it asked.
    pub(in crate::ui) fn marks_ask_mail(&mut self) -> bool {
        if !self.has_redaction_marks() {
            return false;
        }
        self.ask_about_marks("En el archivo se ve y se puede copiar.", vec![("Exportar censurado", order(RedactOp::Export)), ("Enviar igualmente", order(RedactOp::Mail)), ("Cancelar", Action::Cancelled)]);
        true
    }
    /// It was cancelled: what was prepared is not for the next one.
    pub(in crate::ui) fn forget_export(&mut self) {
        self.imp.pending = None;
        self.writer_layout.redaction = State { made: self.writer_layout.redaction.made.take(), ..Default::default() };
    }
    pub(in crate::ui) fn export_started(&mut self, tab: u64, redacted: Option<Redaction>) {
        self.writer_layout.redaction.made = redacted.map(|n| (tab, n));
    }
    /// What to say of a redacted PDF once it is written.
    pub(in crate::ui) fn redaction_done(&mut self, tab: u64) -> String {
        self.writer_layout.redaction.made.take_if(|m| m.0 == tab).map(|m| m.1.said()).unwrap_or_default()
    }
    pub(super) fn redact_cmd(&mut self, r: RedactOp) -> Option<WindowCommand> {
        if r == RedactOp::Mail {
            self.send_mail_now();
            return None;
        }
        // Coming from the question about a normal PDF, it may be going to be signed.
        let signed = matches!(r, RedactOp::Export) && self.writer_layout.redaction.waiting.take().is_some_and(|w| w.signed);
        if self.in_slides() && r != RedactOp::Anyway {
            if signed {
                return self.export_redacted(true, false);
            }
            return self.redact_drawing(r);
        }
        if let Err(e) = if r == RedactOp::Anyway { Ok(()) } else { self.prepare_word() } {
            self.notify(e);
            return None;
        }
        match r {
            RedactOp::Menu => {
                let v = vec![
                    op("Marcar o desmarcar la selección", "", order(RedactOp::Toggle)),
                    op("Marcar un texto en todo el documento…", "", order(RedactOp::All)),
                    op("Ir a la marca siguiente", "", order(RedactOp::Next)),
                    op("Quitar todas las marcas", "", order(RedactOp::Clear)),
                    rule(),
                    op("Exportar un PDF censurado…", "", order(RedactOp::Export)),
                ];
                self.open_menu(self.menu_pos.0, self.menu_pos.1, v);
            }
            RedactOp::Toggle => self.edit_word(|e, s| e.toggle_redaction(s)),
            RedactOp::All => {
                let text = self.vw_layout().map(|v| v.copy()).filter(|s| !s.contains('\n') && s.chars().count() <= 200).unwrap_or_default();
                let tab = self.layout_tab();
                self.open_layout_dialog(Dialog::new("Censurar un texto", Target::Redact, vec![("Texto", Value::Text(TextField::new(&text)))], tab));
            }
            RedactOp::Next => {
                let to = self.vw_layout().and_then(|v| {
                    let at = v.cursor_pos()?;
                    v.with_editor(|e| {
                        let m = e.redaction_marks();
                        // The first one that starts after the cursor, or the first one of all.
                        m.iter().copied().find(|s| e.normalized((at, s.0)) == (at, s.0) && s.1 != at && s.0 != at).or(m.first().copied())
                    })?
                });
                match (to, self.vw_layout()) {
                    (Some(s), Some(v)) => v.go_to_pos(s),
                    _ => self.notify("No hay nada marcado para censurar"),
                }
            }
            RedactOp::Clear => {
                if self.vw_layout().and_then(|v| v.document().map(has_marks)) != Some(true) {
                    self.notify("No hay nada marcado para censurar");
                } else {
                    self.edit_in_background(|e, s| e.clear_redactions(s));
                }
            }
            RedactOp::Export | RedactOp::ExportWhole => return self.export_redacted(signed, false),
            RedactOp::Drag | RedactOp::Mail => {}
            RedactOp::Anyway => {
                let w = self.writer_layout.redaction.waiting.take()?;
                self.writer_layout.redaction.anyway = Some(w.tab);
                let r = if w.signed { self.sign_export_to(w.tab, w.path) } else { self.export_pdf(w.path) };
                self.writer_layout.redaction.anyway = None;
                return r;
            }
            RedactOp::Merge => {
                let q = self.writer_layout.redaction.merge?.1;
                return self.make(Action::MailMerge(Oc::Generate(q)));
            }
        }
        None
    }
    pub(super) fn accept_redact(&mut self, d: &Dialog) -> Result<(), String> {
        let text = d.text(0).to_string();
        if text.trim().is_empty() {
            return Err("escribe el texto que hay que censurar".into());
        }
        let mut n = 0;
        let done = self.edit_in_background(|e, s| {
            let r = e.mark_redactions(s, &text)?;
            n = r.1;
            Ok(r.0)
        });
        if done {
            self.notify(if n >= document::edit::MAX_REDACTIONS { trf!("Marcados: {}; puede quedar alguno más sin marcar", n) } else { trf!("Marcados: {}", n) });
            Ok(())
        } else {
            Err(self.tabs.get_mut(self.current).and_then(|p| p.note.take()).unwrap_or_default())
        }
    }
    pub(in crate::ui) fn export_redacted(&mut self, signed: bool, whole: bool) -> Option<WindowCommand> {
        let (t, name) = match if self.in_slides() { self.redacted_drawing(whole) } else { self.redacted_job() } {
            Ok(x) => x,
            Err(e) => {
                self.notify(e);
                return None;
            }
        };
        let id = self.tabs.get(self.current)?.id;
        self.imp.pending = Some((id, t));
        if signed {
            self.signing.sign_next(id);
        } else {
            self.signing.plain_export();
        }
        let mut w = self.choose_pdf();
        if let Some(WindowCommand::SaveAs { name: n, .. }) = &mut w {
            *n = name;
        }
        w
    }
    /// The PDF of the redacted copy, and the name it is offered with.
    pub(super) fn redacted_job(&mut self) -> Result<(Job, String), String> {
        let p = self.tabs.get(self.current).ok_or("no hay nada que exportar")?;
        let (meta, protected) = (crate::ui::tools::properties::from_tab(p), p.password.is_some());
        let base = p.title.rsplit_once('.').map_or(p.title.as_str(), |x| x.0).to_string();
        let r = match &p.view {
            View::Word(v) => v.document().map(redact),
            _ => None,
        }
        .filter(|r| r.covered > 0)
        .ok_or("No hay nada marcado para censurar")?;
        let Redacted { doc, secrets, mut covered } = r;
        // From the copy, everything: pages, bookmarks and tags. Nothing is read from the file again.
        let mut pages = document_layout(&doc, &mut self.fonts);
        let mut pictures = Pictures::new(&secrets);
        for p in &mut pages {
            pictures.clean(p);
            p.links.retain(|l| !secrets.touch_link(&l.target));
        }
        covered += pictures.covered;
        let seen = pictures.seen();
        let mut fonts = pictures.fonts.take();
        let mut titles = vec![];
        for s in &doc.sections {
            document::paragraphs(&s.blocks, &mut |p| {
                if let Some(n) = p.prop.outline.filter(|n| *n < 9 && p.id != 0) {
                    titles.push((p.id, n + 1));
                }
            });
        }
        let outline = crate::ui::outline::lookup(&pages, &titles, &[]);
        let lang = document::lang::main_language(&doc).unwrap_or_else(|| crate::lang::lang().code().to_string());
        let tags = pdf::tags::from_document(&doc, &lang);
        // What nobody sees on the page says no more than needed: a title, and only if it gives nothing away.
        let safe = |t: &str| !secrets.touch(t) && !t.trim().is_empty();
        let generic = || crate::lang::tr("Documento censurado").to_string();
        let title = [meta.title.trim(), &base].into_iter().find(|t| safe(t)).map_or_else(generic, |t| t.to_string());
        let mut o = pdf::Options::with_title(&title);
        o.created = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().map(|t| t.as_secs());
        let in_outline = outline.titles.iter().any(|a| secrets.are_in(&a.title));
        let in_tags = tags.nodes.iter().filter_map(|n| n.alt.as_deref()).any(|a| secrets.are_in(a));
        if in_outline || in_tags || pages.iter().any(|p| says(p, &secrets, &mut fonts)) {
            return Err("No se ha exportado: queda texto censurado que no se ha podido tapar".into());
        }
        o.tags = Some(Arc::new(tags));
        let name = format!("{} ({}).pdf", if safe(&base) { base } else { generic() }, crate::lang::tr("censurado"));
        let job = Job {
            origin: Origin::Pages(Arc::new(pages), vec![]),
            choice: Choice::All,
            odd: None,
            content: Content::Pages,
            notes: Arc::default(),
            topics: Arc::default(),
            marks: Marks::Text(Some(outline), None, vec![]),
            comments: Comments::No,
            bookmarks: true,
            op: o,
            sheets: None,
            target: crate::ui::paper::Target::Visor,
            protected,
            sign: None,
            show_it: false,
            speech: false,
            notes_page: Default::default(),
            redacted: Some(Redaction::Made(covered, seen)),
        };
        Ok((job, name))
    }
}
fn document_layout(d: &document::Document, f: &mut Fonts) -> Vec<Page> {
    layout::layout(d, f)
}
/// Whether the page still says any of them, in its text, in anything drawn or in a link.
fn says(p: &Page, s: &Secrets, f: &mut Option<Box<Fonts>>) -> bool {
    let mut all = String::new();
    for t in &p.texts {
        all.push_str(&t.shape.text);
        if t.following != After::Nothing {
            all.push(' ');
        }
    }
    // As the PDF will draw it: with what vector pictures have inside, if there were any left.
    let drawn = render::metafile::expand(&p.commands, f);
    let drawn = drawn.as_deref().unwrap_or(&p.commands);
    s.are_in(&all) || s.are_in(&said(drawn)) || drawn.iter().any(|c| matches!(c, Command::Text { shape, .. } if s.are_in(&shape.text))) || p.links.iter().any(|l| s.touch_link(&l.target))
}

#[cfg(test)]
pub(in crate::ui) mod tests {
    use super::super::tools_tests::{accept, bench, set, vw};
    use super::*;
    use std::io::Read;

    /// The streams of a PDF, without compression.
    pub fn inflated(b: &[u8]) -> Vec<Vec<u8>> {
        let find = |from: usize, w: &[u8]| b[from..].windows(w.len()).position(|x| x == w).map(|i| i + from);
        let mut o = vec![];
        let mut at = 0;
        while let Some(i) = find(at, b"stream") {
            let from = i + 6 + b[i + 6..].iter().take_while(|c| matches!(c, b'\r' | b'\n')).count();
            let mut s = vec![];
            if flate2::read::ZlibDecoder::new(&b[from..]).read_to_end(&mut s).is_ok() {
                o.push(s);
            }
            at = find(from, b"endstream").map_or(b.len(), |e| e + 9);
        }
        o
    }
    /// Everything a PDF says: as it is written, its streams inflated, and its texts in hexadecimal.
    pub fn said(b: &[u8]) -> String {
        let mut all = b.to_vec();
        for s in inflated(b) {
            all.push(b'\n');
            all.extend(s);
        }
        let plain = String::from_utf8_lossy(&all).into_owned();
        // UTF-16 strings of the dictionaries.
        let mut o = plain.clone();
        for h in plain.split("<FEFF").skip(1) {
            let h = h.split('>').next().unwrap_or("");
            let v: Vec<u16> = (0..h.len() / 4).filter_map(|i| u16::from_str_radix(&h[i * 4..i * 4 + 4], 16).ok()).collect();
            o.push('\n');
            o.push_str(&String::from_utf16_lossy(&v));
        }
        // And the text of the pages, as any reader takes it out.
        let odg = pdf_import::to_odg(b.to_vec(), None, &Default::default()).ok().expect("it is a valid PDF").odg;
        let x = ooxml::Package::from_bytes(odg).unwrap().part("content.xml").unwrap();
        let mut tag = false;
        for c in String::from_utf8(x).unwrap().replace("<text:s/>", " ").replace("</text:p>", "\n").chars() {
            match c {
                '<' => tag = true,
                '>' => tag = false,
                c if !tag => o.push(c),
                _ => {}
            }
        }
        o
    }

    fn secret_document() -> crate::ui::tests::Bench {
        let mut png = vec![];
        image::RgbImage::from_pixel(8, 8, image::Rgb([200, 10, 10])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let mut b = bench("");
        b.app.edit_word(|e, s| {
            let s = e.paste_text(s, "Informe de Zoraida Quintero\nAcuerdo con zoraida quintero y con Mireia.\nPágina de zoraida")?;
            let first = (e.start(), e.start());
            e.paragraphs_with(first, &document::edit::ParaFormat::Style("+heading 1".into()))?;
            let s = e.insert_image(s, png, "png", 20, 20)?;
            let id = e.object_at(document::edit::TextPos { i: s.0.i - 1, ..s.0 }).unwrap();
            e.set_alt_text(s, id, "Foto de Zoraida Quintero")?;
            e.set_link((s.1, s.1), "https://a.es/zoraida%20quintero", "su página")
        });
        let i = b.app.current;
        b.app.tabs[i].props = Some(Box::new((ooxml::properties::Properties { title: "Caso Zoraida Quintero".into(), author: "Zoraida Quintero".into(), words: "zoraida quintero, acuerdo".into(), ..Default::default() }, false)));
        b.app.tabs[i].title = "Zoraida Quintero.docx".into();
        b.paint();
        b
    }
    pub fn pdf_of(b: &mut crate::ui::tests::Bench) -> (Vec<u8>, String) {
        let (mut t, name) = b.app.redacted_job().unwrap();
        let dir = testdir::TempDir::new("redact");
        let to = dir.path().join("x.pdf");
        t.target = crate::ui::paper::Target::File(to.clone());
        crate::ui::paper::compose(t, "x", &std::sync::atomic::AtomicBool::new(false)).unwrap();
        (std::fs::read(to).unwrap(), name)
    }

    #[test]
    fn nothing_of_it_is_left_in_the_pdf() {
        let mut b = secret_document();
        assert!(!b.app.has_redaction_marks());
        assert!(b.app.redacted_job().is_err());
        b.app.writer_layout_cmd(Am::Redact(RedactOp::All));
        set(&mut b, 0, "zoraida quintero");
        accept(&mut b);
        let (pdf, name) = pdf_of(&mut b);
        assert!(!name.to_lowercase().contains("zoraida"));
        let s = said(&pdf).to_lowercase();
        assert!(s.contains("acuerdo con") && s.contains("mireia") && s.contains("xxxxxxxx") && s.contains("informe de") && s.contains("/structtreeroot") && !s.contains("caso"), "it is read");
        for w in ["zoraida quintero", "zoraida%20", "quintero"] {
            assert!(!s.contains(w), "{w}: {:?}", s.find(w).map(|i| s[i.saturating_sub(60)..].chars().take(120).collect::<String>()));
        }
        // What only says a part of it stays, as it was not marked.
        assert!(s.contains("de zoraida"));
        // The document is as it was.
        assert!(vw(&mut b).document().is_some_and(has_marks));
        b.app.writer_layout_cmd(Am::Redact(RedactOp::Clear));
        assert!(!vw(&mut b).document().is_some_and(has_marks));
    }

    #[test]
    fn marked_by_hand_and_visited() {
        let mut b = secret_document();
        b.app.make(Action::All);
        b.app.writer_layout_cmd(Am::Redact(RedactOp::Toggle));
        b.paint();
        // Everything, also the picture and what is said of it.
        let (pdf, _) = pdf_of(&mut b);
        let s = said(&pdf).to_lowercase();
        for w in ["zoraida", "quintero", "mireia", "acuerdo con", "foto", "informe"] {
            assert!(!s.contains(w), "{w}");
        }
        b.app.writer_layout_cmd(Am::Redact(RedactOp::Next));
        assert!(!vw(&mut b).copy().is_empty());
        b.app.writer_layout_cmd(Am::Redact(RedactOp::Menu));
        assert!(b.app.menu.is_some());
    }

    #[test]
    fn no_pdf_without_asking() {
        let mut b = secret_document();
        let dir = testdir::TempDir::new("redact-ask");
        let (id, to) = (b.app.tabs[b.app.current].id, dir.path().join("x.pdf"));
        b.app.edit_word(|e, s| e.mark_redactions(s, "zoraida quintero").map(|r| r.0));
        // Saving with the extension of a PDF.
        assert!(b.app.save_to(id, to.clone()).is_none());
        assert!(b.app.prompt.is_some() && b.app.imp.pending.is_some());
        b.app.reply(Action::Cancelled);
        assert!(b.app.imp.pending.is_none() && b.app.writer_layout.redaction.waiting.is_none() && !to.exists());
        // Signed too, and it is still going to be signed after the answer.
        b.app.signing.sign_next(id);
        assert!(b.app.signing_event(id, crate::ui::signing::Message::Target(Some(to.clone()))).is_none());
        let p = b.app.prompt.as_ref().unwrap();
        assert_eq!(p.buttons.len(), 3);
        assert!(b.app.reply(order(RedactOp::Anyway)).is_some() && b.app.prompt.is_none());
        // The redacted one does not ask, and says what it did.
        let c = b.app.redact_cmd(RedactOp::Export);
        assert!(matches!(c, Some(WindowCommand::SaveAs { pdf: true, .. })) && b.app.imp.pending.as_ref().is_some_and(|p| matches!(p.1.redacted, Some(Redaction::Made(2, 1)))));
        // A name was not chosen: it does not stay for the next PDF.
        b.app.handle_event(Event::Save(id, None));
        assert!(b.app.imp.pending.is_none());
        b.app.writer_layout.redaction.made = Some((id, Redaction::Made(2, 1)));
        b.app.pdf_done(id, Ok((to, false)), false);
        assert!(b.app.tabs[b.app.current].note.as_ref().is_some_and(|n| n.contains(&trf!("Sitios tapados: {}", 2)) && n.len() > 60));
        assert!(b.app.writer_layout.redaction.made.is_none());
    }
    #[test]
    fn asks_in_a_document_just_opened() {
        let dir = testdir::TempDir::new("redact-open");
        let (from, to) = (dir.path().join("a.docx"), dir.path().join("a.pdf"));
        let mut b = secret_document();
        for (marks, what) in [(false, ""), (true, "the picture"), (true, "mireia")] {
            if what == "mireia" {
                b.app.edit_word(|e, s| e.mark_redactions(s, what).map(|r| r.0));
            } else if marks {
                b.app.edit_word(|e, s| {
                    let at = |i: u32| document::edit::TextPos { i, ..s.0 };
                    let i = (0..e.end_of(s.0.p).i).find(|i| e.object_at(at(*i)).is_some()).expect("a picture");
                    let sel = (at(i), at(i + 1));
                    e.toggle_redaction(sel)?;
                    Ok(s)
                });
            }
            std::fs::write(&from, vw(&mut b).bytes().unwrap()).unwrap();
            let mut c = crate::ui::tests::Bench::new();
            c.app.open(from.clone());
            c.wait();
            assert!(vw(&mut c).document().is_none());
            assert_eq!(c.app.has_redaction_marks(), marks, "{what}");
            let id = c.app.tabs[c.app.current].id;
            if marks {
                assert!(c.app.save_to(id, to.clone()).is_none() && c.app.prompt.is_some() && !to.exists());
                // The answer reads the document to redact it.
                assert!(c.app.reply(order(RedactOp::Export)).is_some() && c.app.imp.pending.as_ref().is_some_and(|p| p.1.redacted.is_some()));
            }
        }
    }
    #[test]
    fn a_mail_merge_asks_too() {
        let mut b = secret_document();
        let id = b.app.tabs[b.app.current].id;
        assert!(!b.app.marks_ask_merge(id, What::Pdf));
        b.app.edit_word(|e, s| e.mark_redactions(s, "mireia").map(|r| r.0));
        assert!(b.app.marks_ask_merge(id, What::Pdf) && b.app.prompt.is_some());
        b.app.reply(Action::Cancelled);
        assert!(b.app.marks_ask_merge(id, What::Folder));
        // Once answered, that one goes on, and only that one.
        assert!(!b.app.marks_ask_merge(id, What::Folder) && b.app.marks_ask_merge(id, What::Folder));
    }
    #[test]
    fn pages_are_looked_at_again() {
        let s = Secrets::new(["zoraida"]);
        let link = |t: &str| Page { links: vec![layout::PageLink { turn: 0., bbox: [0.; 4], target: t.into() }], ..Default::default() };
        let mut f = None;
        assert!(says(&link("https://a.es/zor%61ida"), &s, &mut f) && !says(&link("https://a.es/"), &s, &mut f));
        let svg = |t: &str| Command::Image { x: 0., y: 0., w: 50., h: 50., data: Arc::new(format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"50\" height=\"50\"><text x=\"5\" y=\"20\">{t}</text></svg>").into_bytes()), clip: [0.; 4] };
        let page = |t| Page { width: 90., height: 90., commands: vec![svg(t)], ..Default::default() };
        assert!(says(&page("Zoraida"), &s, &mut f) && !says(&page("Lorena"), &s, &mut f));
    }
}
