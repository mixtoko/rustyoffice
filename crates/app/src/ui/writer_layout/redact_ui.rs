//! Redaction: marks what must not be seen, and exports a PDF made from a copy of the document without it.
//! Before writing it, everything that goes in the file is looked at again.
use super::dialog::{Dialog, Target, Value};
use super::*;
use crate::ui::file::Prompt;
use crate::ui::paper::{Choice, Job, Marks, Origin};
use crate::ui::imposition::{Comments, Content};
use document::redact::{has_marks, redact, Redacted, Secrets};
use layout::After;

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
}
const fn order(r: RedactOp) -> Action {
    Action::WriterLayout(Am::Redact(r))
}

impl App {
    pub(in crate::ui) fn redact_option(&self) -> bar::Choice {
        op("Censurar…", "", order(RedactOp::Menu))
    }
    /// A PDF is about to be made of a document with marks: says that they are not covered in it. `true` if it asked.
    pub(in crate::ui) fn ask_about_marks(&mut self) -> bool {
        let View::Word(v) = (match self.tabs.get(self.current) {
            Some(p) => &p.view,
            None => return false,
        }) else {
            return false;
        };
        if v.slides.is_some() || !v.document().is_some_and(has_marks) {
            return false;
        }
        self.prompt = Some(Prompt {
            de: self.tabs.get(self.current).map(|p| p.id),
            text: crate::lang::tr("Hay texto marcado para censurar").to_string(),
            detail: "En un PDF normal se ve y se puede copiar.".into(),
            buttons: vec![("Exportar censurado", order(RedactOp::Export)), ("Exportar igualmente", Action::WriterLayout(Am::Check(check_ui::CheckOp::Export))), ("Cancelar", Action::Cancelled)],
        });
        true
    }
    pub(super) fn redact_cmd(&mut self, r: RedactOp) -> Option<WindowCommand> {
        if let Err(e) = self.prepare_word() {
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
            RedactOp::Export => return self.export_redacted(),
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
            self.notify(trf!("Marcados: {}", n));
            Ok(())
        } else {
            Err(self.tabs.get_mut(self.current).and_then(|p| p.note.take()).unwrap_or_default())
        }
    }
    fn export_redacted(&mut self) -> Option<WindowCommand> {
        let (t, name) = match self.redacted_job() {
            Ok(x) => x,
            Err(e) => {
                self.notify(e);
                return None;
            }
        };
        self.imp.pending = Some((self.tabs.get(self.current)?.id, t));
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
        let Redacted { doc, secrets, .. } = r;
        // From the copy, everything: pages, bookmarks and tags. Nothing is read from the file again.
        let pages = document_layout(&doc, &mut self.fonts);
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
        if in_outline || in_tags || pages.iter().any(|p| says(p, &secrets)) {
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
            notes_page: Default::default(),
        };
        Ok((job, name))
    }
}
fn document_layout(d: &document::Document, f: &mut Fonts) -> Vec<Page> {
    layout::layout(d, f)
}
/// Whether the page still says any of them, in its text, in anything drawn or in a link.
fn says(p: &Page, s: &Secrets) -> bool {
    let mut all = String::new();
    for t in &p.texts {
        all.push_str(&t.shape.text);
        if t.following != After::Nothing {
            all.push(' ');
        }
    }
    s.are_in(&all) || p.commands.iter().any(|c| matches!(c, Command::Text { shape, .. } if s.are_in(&shape.text)))
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::tools_tests::{accept, bench, set, vw};
    use super::*;
    use std::io::Read;

    /// Everything a PDF says: as it is written, its streams inflated, and its texts in hexadecimal.
    pub fn said(b: &[u8]) -> String {
        let find = |from: usize, w: &[u8]| b[from..].windows(w.len()).position(|x| x == w).map(|i| i + from);
        let mut all = b.to_vec();
        let mut at = 0;
        while let Some(i) = find(at, b"stream") {
            let from = i + 6 + b[i + 6..].iter().take_while(|c| matches!(c, b'\r' | b'\n')).count();
            let mut s = vec![];
            if flate2::read::ZlibDecoder::new(&b[from..]).read_to_end(&mut s).is_ok() {
                all.push(b'\n');
                all.extend(s);
            }
            at = find(from, b"endstream").map_or(b.len(), |e| e + 9);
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
        assert!(!b.app.ask_about_marks());
        assert!(b.app.redacted_job().is_err());
        b.app.writer_layout_cmd(Am::Redact(RedactOp::All));
        set(&mut b, 0, "zoraida quintero");
        accept(&mut b);
        // An ordinary PDF warns: it would be there for anybody to read.
        assert!(b.app.ask_about_marks() && b.app.prompt.take().is_some());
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
}
