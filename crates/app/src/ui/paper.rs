//! Export to PDF and print: the job done in another thread.
use super::imposition::{self, Comments, Content, Source, Topic};
use super::sheets::Sheets;
use super::outline::Outline;
use super::printer::{Submission, Programs};
use super::*;
use crate::sheet_view::pages::SheetPages;
use layout::PageList;
use std::collections::HashMap;

/// What is needed to lay out the pages in another thread.
#[derive(Clone)]
pub(super) enum Origin {
    /// Ready pages and, for a workbook, each sheet's name and first page.
    Pages(imposition::Pages, Vec<(String, usize)>),
    Workbook { workbook: Workbook, edited: bool, sheets: Vec<usize>, only: Option<::spreadsheet::Range> },
}
/// Which source pages come out.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Choice {
    All,
    List(Vec<usize>),
    /// As typed by the user, from 1.
    PageRange(String),
}
/// Where the PDF bookmarks come from.
pub(super) enum Marks {
    Nothing,
    /// Text headings: already placed, to be read from the file or, when editing, the styled paragraphs.
    Text(Option<Outline>, Option<PathBuf>, Vec<(u32, String)>),
    Sheets,
    /// `true` for the pages of a drawing.
    Slides(bool),
}
pub(super) enum Target {
    File(PathBuf),
    /// To the system PDF viewer, to print from there.
    Visor,
    Printer(Submission, Programs),
    /// Nowhere: one of its pages is only looked at, and how many there are.
    Look(usize, Box<dyn Fn(usize, Option<&Page>) + Send>),
}
pub(super) struct Job {
    pub origin: Origin,
    pub choice: Choice,
    /// Of those, only the odd pages or the even ones.
    pub odd: Option<bool>,
    pub content: Content,
    /// Notes of each slide.
    pub notes: Arc<Vec<presentation::Notes>>,
    pub notes_page: presentation::NotesPage,
    /// Of a redacted document.
    pub redacted: Option<super::impress::redact::Redaction>,
    /// Text of each slide, for the outline.
    pub topics: Arc<Vec<Topic>>,
    pub marks: Marks,
    pub comments: Comments,
    /// Outline in the PDF; `marks` may still be read for the internal link targets.
    pub bookmarks: bool,
    pub op: pdf::Options,
    /// How the pages go on the paper, when printing.
    pub sheets: Option<Sheets>,
    pub target: Target,
    /// The document has a password: a PDF of it does not stay in the cache.
    pub protected: bool,
    /// It is opened in the PDF viewer once it is written.
    pub show_it: bool,
    /// The notes of the speaker, as notes of the PDF.
    pub speech: bool,
    /// Signs the PDF before it is written (`signing`).
    pub sign: Option<Signer>,
}

/// What signs a PDF once it is made.
pub(super) type Signer = Box<dyn FnOnce(Vec<u8>) -> Result<Vec<u8>, String> + Send>;

/// Said after the name of the file when the sheets have more pages than are made.
pub(super) const CUT: &str = " (solo las primeras 20000 páginas)";

impl App {
    /// Opens the PDF export options; the file is chosen afterwards.
    pub(super) fn request_pdf(&mut self) -> Option<WindowCommand> {
        self.signing.plain_export();
        self.pdf_saves = None;
        self.confirm_cell(0, 0);
        self.open_print(super::print::Mode::Pdf);
        None
    }
    /// The save dialog, for a PDF.
    pub(super) fn choose_pdf(&mut self) -> Option<WindowCommand> {
        let p = self.tabs.get(self.current)?;
        if p.is_loading {
            self.notify("Espera a que termine de leerse");
            return None;
        }
        let text = self.proposed_name();
        let p = self.tabs.get(self.current)?;
        let base = text.as_deref().unwrap_or_else(|| p.title.rsplit_once('.').map_or(p.title.as_str(), |x| x.0));
        let folder = p.path.parent().filter(|d| d.is_absolute()).map(Path::to_path_buf);
        // A signed one comes back to be signed.
        let purpose = if self.signing.signs_export(p.id) { SavePurpose::SignedPdf } else { SavePurpose::Plain };
        self.wants_pdf = purpose == SavePurpose::Plain;
        Some(WindowCommand::SaveAs { id: p.id, name: format!("{base}.pdf"), folder, pdf: true, purpose })
    }
    /// The plain job: every page (in a workbook, the visible sheets or the one in view).
    pub(super) fn basic_job(&mut self, target: Target) -> Option<Job> {
        let prints = !matches!(target, Target::File(_));
        self.load_to_print(prints);
        self.as_printed();
        let p = self.tabs.get_mut(self.current)?;
        let base = p.title.rsplit_once('.').map_or(p.title.as_str(), |x| x.0).to_string();
        let mut op = pdf::Options::with_title(&base);
        if !prints {
            let about = super::tools::properties::for_pdf(p);
            if !about.title.trim().is_empty() {
                op.title = about.title.trim().into();
            }
            (op.author, op.subject, op.keywords) = (about.author.trim().into(), about.subject.trim().into(), about.words.trim().into());
        }
        // A PDF saved again keeps what was noted on it.
        let noted = !prints && crate::formats::pdf(&p.path);
        let mut comments = Comments::No;
        let (origin, notes) = match &mut p.view {
            View::Word(v) => (Origin::Pages(Arc::new(v.pages.clone()), vec![]), Arc::default()),
            View::Slides(v) => {
                let shown = v.shown();
                op.show = super::print::extras::shows(v, &shown);
                let mut pages = v.every(prints, &mut self.fonts);
                super::print::extras::link_slides(v, &mut pages, &shown);
                if noted && super::print::extras::with_comments(v, &mut pages, &shown) {
                    comments = Comments::Notes;
                }
                (Origin::Pages(Arc::new(pages), vec![]), Arc::new(shown.into_iter().map(|i| v.rich_notes_of(i)).collect()))
            }
            View::Sheet(v) => {
                let visible = (0..v.workbook.sheets.len()).filter(|i| !v.workbook.sheets[*i].hidden).collect();
                // When printing, only the sheet in view.
                let sheets = if prints { vec![v.idx] } else { visible };
                (Origin::Workbook { workbook: v.workbook.clone(), edited: p.editor.is_some(), sheets, only: None }, Arc::default())
            }
            _ => return None,
        };
        Some(Job { origin, choice: Choice::All, odd: None, content: Content::Pages, notes, notes_page: Default::default(), redacted: None, topics: Arc::default(), marks: Marks::Nothing, comments, bookmarks: false, op, sheets: None, target, protected: p.password.is_some(), sign: None, show_it: false, speech: false })
    }
    /// Runs the job in another thread.
    pub(super) fn run_job(&mut self, t: Job) {
        let em = self.sender.clone();
        let Some(p) = self.tabs.get_mut(self.current) else { return };
        if p.is_loading {
            p.note = Some("Espera a que termine de leerse".into());
            return;
        }
        if p.conversion.is_some() {
            p.note = Some("Espera a que termine el PDF anterior".into());
            return;
        }
        let c = Arc::new(AtomicBool::new(false));
        (p.conversion, p.note, p.pdf) = (Some(c.clone()), None, true);
        p.printing = matches!(t.target, Target::Printer(..));
        let (id, file, redacted) = (p.id, p.title.clone(), t.redacted.clone());
        self.imp.show_it.retain(|i| *i != id);
        self.imp.show_it.extend(t.show_it.then_some(id));
        let thread = move || {
            let prints = matches!(t.target, Target::Visor);
            let to_lp = matches!(t.target, Target::Printer(..));
            let r = catch_unwind(AssertUnwindSafe(|| compose(t, &file, &c))).unwrap_or_else(|_| Err("hay algo en el archivo que no se puede pasar a PDF".into()));
            if to_lp {
                em(Event::Printer(super::print::Warning::Printed(id, r)));
            } else {
                em(Event::Pdf(id, r.map(|x| (x.0, x.1)), prints));
            }
            crate::platform::release_memory();
        };
        if std::thread::Builder::new().stack_size(16 << 20).spawn(thread).is_err() {
            (p.conversion, p.printing) = (None, false);
        }
        self.export_started(id, redacted);
    }
    pub(super) fn export_pdf(&mut self, path: PathBuf) -> Option<WindowCommand> {
        if let Some(t) = self.pdf_job(path) {
            self.run_job(t);
            self.pdf_begins();
        }
        None
    }
    /// The export of the current tab to `path`: with the dialog options, if they were just
    /// chosen for this tab.
    pub(super) fn pdf_job(&mut self, path: PathBuf) -> Option<Job> {
        let id = self.tabs.get(self.current)?.id;
        let t = match self.imp.pending.take() {
            Some((i, mut t)) if i == id => {
                t.target = Target::File(path.clone());
                t
            }
            _ => self.basic_job(Target::File(path.clone()))?,
        };
        // The original stays as it is, also when it is a PDF.
        if t.redacted.is_some() && self.tabs.iter().any(|p| same_file(&p.path, &path)) {
            self.notify("Ese archivo está abierto: elige otro para el PDF censurado");
            return None;
        }
        self.with_marks_known(path, t)
    }
    /// For the command line: with its form fields, or as it is on paper.
    pub fn export(&mut self, path: PathBuf, forms: bool) {
        if let Some(mut t) = self.basic_job(Target::File(path)) {
            // As its dialog does if nothing is changed: a form is still one.
            if forms && self.tabs.get(self.current).is_some_and(|p| super::print::extras::goes_with_forms(p)) {
                self.pdf_extras(&mut t, false, true);
            }
            self.run_job(t);
        }
    }
    /// Failure of the last export.
    pub fn result(&self) -> Result<(), String> {
        match self.tabs.first().and_then(|p| p.note.as_deref()) {
            Some(n) if n.starts_with("PDF: ") => Err(n[5..].to_string()),
            _ => Ok(()),
        }
    }
    pub(super) fn print(&mut self) {
        self.confirm_cell(0, 0);
        self.open_print(super::print::Mode::Print);
    }
    /// What to say on the command line when the last export left pages out.
    pub fn export_was_cut(&self) -> Option<&str> {
        self.tabs.first().and_then(|p| p.note.as_deref()).filter(|n| n.ends_with(crate::lang::tr(CUT)))
    }
    pub(super) fn pdf_done(&mut self, id: u64, r: Result<(PathBuf, bool), String>, prints: bool) -> Option<WindowCommand> {
        if let (true, Ok((f, _))) = (prints, &r) {
            if !self.password_printed(id, f) {
                return None;
            }
        }
        // It is said where it is all the same, also when there is nothing to open it with.
        if let (Ok((f, _)), true) = (&r, !prints && self.imp.show_it.contains(&id)) {
            let _ = crate::outside::open(f.as_os_str());
        }
        self.imp.show_it.retain(|i| *i != id);
        let signed = self.signing.exported(id);
        let redacted = self.redaction_done(id);
        let Some(p) = self.tabs.iter_mut().find(|p| p.id == id) else { return None };
        let done = r.is_ok();
        p.conversion = None;
        p.note = Some(match r {
            Ok((f, cut)) => {
                let rest = format!("{redacted}{}", if cut { crate::lang::tr(CUT) } else { "" });
                if signed {
                    trf!("Exportado y firmado en {}{}", f.file_name().unwrap_or_default().to_string_lossy(), rest)
                } else if prints {
                    match crate::outside::open(f.as_os_str()) {
                        Ok(()) => trf!("Abierto en el visor de PDF: imprime desde ahí{}", rest),
                        Err(e) => e,
                    }
                } else {
                    trf!("Exportado a {}{}", f.file_name().unwrap_or_default().to_string_lossy(), rest)
                }
            }
            Err(e) => format!("PDF: {e}"),
        });
        let following = self.pdf_saved(id, done);
        self.print_ended(id, done).or(following)
    }
}

pub(super) fn same_file(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}
/// First text of a page, to name its bookmark.
fn first_text(p: &Page) -> Option<String> {
    let t = p.texts.iter().map(|t| t.shape.text.trim()).find(|t| !t.is_empty())?;
    Some(t.chars().take(80).collect())
}

/// Where the pages went besides the PDF.
pub enum Sent {
    Nowhere,
    /// Printer and job id.
    Printer(String, String),
    /// The printer did not take them, and why: the PDF is there to be printed from the viewer.
    Refused(String),
}
/// Path of the PDF, whether it was truncated and, if printed, how it went.
pub(super) type Done = (PathBuf, bool, Sent);

pub(super) fn compose(t: Job, file: &str, c: &AtomicBool) -> Result<Done, String> {
    let t = super::impress::redact::applied(t, c)?;
    let (font, sheets, cut) = match t.origin {
        Origin::Pages(p, h) => (p, h, false),
        Origin::Workbook { workbook, edited, sheets, only } => {
            let names: Vec<String> = workbook.sheets.iter().map(|h| h.name.clone()).collect();
            let p = SheetPages::new(workbook, edited, &sheets, file, c, only);
            let h = p.first.iter().filter_map(|(i, k)| Some((names.get(*i)?.clone(), *k))).collect();
            let cut = p.cut;
            (Arc::new(p) as imposition::Pages, h, cut)
        }
    };
    let n = font.len();
    let selected: Vec<usize> = match t.choice {
        Choice::All => (0..n).collect(),
        Choice::List(v) => v.into_iter().filter(|i| *i < n).collect(),
        Choice::PageRange(s) => imposition::page_range(&s, n, matches!(t.marks, Marks::Slides(false)))?,
    };
    let selected = imposition::parity(selected, t.odd);
    if selected.is_empty() && !c.load(Relaxed) {
        return Err("no hay nada que imprimir".into());
    }
    let mut f = Fonts::default();
    let speech = t.notes.clone();
    let mut out = Source::new(font.clone(), t.notes, t.notes_page, &t.topics, selected.clone(), t.content, t.comments, &mut f);
    // Output page of each source page (its first appearance).
    let mut source: HashMap<usize, usize> = HashMap::new();
    for (k, i) in selected.iter().enumerate() {
        source.entry(*i).or_insert(out.place(k));
    }
    let direct = t.content == Content::Pages && t.comments != Comments::Margin;
    let mut op = t.op;
    // What the slides do, by the pages that come out.
    op.show = match t.content {
        // The pages of the comments on their own are no slides.
        Content::Pages if t.comments != Comments::Only => selected.iter().map(|i| op.show.get(*i).copied().unwrap_or_default()).collect(),
        _ => vec![],
    };
    // The slides that others lead to, by the pages that come out.
    if t.content == Content::Pages && t.comments != Comments::Only {
        op.targets = source.iter().map(|(i, k)| (super::print::extras::page_target(*i), (*k, 0.))).collect();
    }
    match t.marks {
        Marks::Nothing => {}
        Marks::Text(ready, file, edited) => {
            let e = match (ready, file) {
                (Some(e), _) => e,
                (None, r) if !edited.is_empty() => super::outline::from_edited(&edited, r.as_deref(), font.ready().unwrap_or(&[])),
                (None, Some(r)) => std::fs::read(r).map_err(ooxml::why_not_read).and_then(super::outline::from_file).unwrap_or_default(),
                _ => Outline::default(),
            };
            let set = |p: usize, y: f32| if direct { source.get(&p).map(|q| (*q, y)) } else { source.get(&p).map(|q| (*q, 0.)) };
            if t.bookmarks {
                op.bookmarks = e.titles.iter().filter_map(|a| set(a.page, a.y).map(|(page, y)| pdf::Bookmark { title: a.title.clone(), level: a.level, page, y })).collect();
            }
            op.targets = e.targets.into_iter().filter_map(|(k, (p, y))| Some((k, set(p, y)?))).collect();
        }
        Marks::Sheets => {
            op.bookmarks = sheets.iter().filter_map(|(name, p)| {
                // The first chosen page of that sheet.
                let end = sheets.iter().map(|h| h.1).filter(|q| q > p).min().unwrap_or(n);
                let q = (*p..end).filter_map(|i| source.get(&i)).min()?;
                Some(pdf::Bookmark { title: name.clone(), level: 1, page: *q, y: 0. })
            }).collect();
        }
        // An outline has no slides to go to.
        Marks::Slides(_) if t.content == Content::Outline => {}
        Marks::Slides(drawing) => {
            op.bookmarks = selected.iter().enumerate().map(|(k, i)| {
                let title = font.page(*i).and_then(|p| first_text(&p)).map_or(if drawing { trf!("Página {}", i + 1) } else { trf!("Diapositiva {}", i + 1) }, |s| format!("{}. {s}", i + 1));
                pdf::Bookmark { title, level: 1, page: out.place(k), y: 0. }
            }).collect();
        }
    }
    if t.comments == Comments::Notes && direct {
        // One note per comment, where it starts, signed by its author.
        let ready = font.ready().unwrap_or(&[]);
        op.notes = selected.iter().enumerate().filter_map(|(k, i)| Some((k, ready.get(*i)?))).flat_map(|(k, p)| p.balloons.iter().map(move |g| {
            let c = &g.data;
            // Those of a slide are at a point; those of a text go past the beginning of what they are about.
            let past = if g.h > 0. { 14. } else { 0. };
            pdf::Note { page: k, bbox: [g.x, g.y, past, g.h.max(14.)], author: c.author.clone(), text: c.text.clone() }
        })).collect();
    }
    if t.speech && t.content == Content::Pages {
        // In the corner, where they hide nothing.
        op.notes.extend(selected.iter().enumerate().filter_map(|(k, i)| {
            let text = speech.get(*i)?.text.trim();
            (!text.is_empty()).then(|| pdf::Note { page: k, bbox: [4., 4., 14., 14.], author: String::new(), text: text.into() })
        }));
    }
    if let Some(s) = &t.sheets {
        out.for_paper(s);
    }
    if out.count() == 0 && !c.load(Relaxed) {
        return Err(if t.comments == Comments::Only { "no hay comentarios en esas páginas".into() } else { "no hay nada que imprimir".into() });
    }
    // Pages are only copied when they do not all come out as they are, and they are made while
    // the ones before them are written.
    let composed = match &t.sheets {
        _ if c.load(Relaxed) => return Err("cancelado".into()),
        None if out.as_is() => None,
        Some(s) if out.as_is() && s.changes_nothing(&*font) => None,
        s => Some(super::sheets::Composed::new(&out, s.as_ref())),
    };
    font.go_ahead(composed.as_ref().map_or_else(|| (0..n).collect(), |c| c.order()));
    let pages: &dyn PageList = match &composed {
        Some(c) => c,
        None => &*font,
    };
    if let Target::Look(i, f) = &t.target {
        f(pages.len(), pages.page(*i).as_deref());
        return Ok((PathBuf::new(), cut, Sent::Nowhere));
    }
    let mut refused = None;
    if let Target::Printer(e, prog) = &t.target {
        use super::printer::Failure;
        // Where the program prints by itself, there is no PDF to make.
        match prog.allowed().then(|| crate::platform::own_print(e, pages, &|| c.load(Relaxed))).flatten() {
            Some(Ok(job)) => return Ok((PathBuf::new(), cut, Sent::Printer(e.printer.clone(), job))),
            Some(Err(Failure::Before(m))) if prog.falls_back() => refused = Some(m),
            Some(Err(Failure::Before(m) | Failure::Midway(m))) => return Err(m),
            None => {}
        }
    }
    let b = pdf::create_from(pages, &op, c).filter(|_| !c.load(Relaxed)).ok_or("cancelado")?;
    let b = match t.sign {
        Some(s) => s(b)?,
        None => b,
    };
    let base = file.rsplit_once('.').map_or(file, |x| x.0);
    let path = match &t.target {
        Target::File(r) => r.clone(),
        _ if t.protected => {
            // Marked before there is anything in it, whatever happens next.
            let f = libreoffice::new_dir().map_err(|e| e.to_string())?.join("copy.pdf");
            crate::encrypted::mark_protected_copy(&f).map_err(|e| trf!("no se ha guardado: {}", e))?;
            f.with_file_name(format!("{}.pdf", crate::platform::rules::file_name(base, cfg!(windows))))
        }
        _ => libreoffice::new_dir().map_err(|e| e.to_string())?.join(format!("{}.pdf", crate::platform::rules::file_name(base, cfg!(windows)))),
    };
    ooxml::save_atomic(&path, &b).map_err(|e| trf!("no se ha guardado: {}", e))?;
    let sent = match &t.target {
        Target::Printer(..) if refused.is_some() => Sent::Refused(refused.unwrap_or_default()),
        Target::Printer(e, prog) => {
            let r = match prog.send(e, &path) {
                Err(m) if prog.falls_back() => return Ok((path, cut, Sent::Refused(m))),
                r => r,
            };
            // CUPS already has its own copy.
            let _ = std::fs::remove_file(&path);
            // And its folder, which only held it (fails harmlessly if anything else is there).
            let _ = path.parent().map(std::fs::remove_dir);
            crate::encrypted::remove_protected_copy(&path);
            Sent::Printer(e.printer.clone(), r?)
        }
        _ => Sent::Nowhere,
    };
    Ok((path, cut, sent))
}
