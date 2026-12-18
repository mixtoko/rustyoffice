//! Print dialog (CUPS, with preview) and export-to-PDF dialog with options.
use super::imposition::{self, Content};
use super::outline::Outline;
use super::printer::{Sides, Submission, Printers, Paper, Programs};
use super::paper::{Target, Choice, Done, Marks, Origin, Job};
use super::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::{channel, Sender};

const ROW_H: f32 = 32.;
const LABEL_W: f32 = 116.;
const LEFT_W: f32 = 520.;
/// Side of each thumbnail, in logical pixels.
const SIDE: f32 = 150.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Mode {
    Print,
    Pdf,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Class {
    Text,
    Sheet,
    Slides,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Row {
    Printer,
    Copies,
    What,
    Content,
    Pages,
    Sides,
    Orientation,
    Paper,
    PerSheet,
    Images,
    Resolution,
    Bookmarks,
    Links,
    Comments,
    Title,
    Author,
    Subject,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Scope {
    All,
    Current,
    Selection,
    PageRange,
}
/// What is clicked in the dialog.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Press {
    /// Row and option.
    Choice(u8, u8),
    Toggle(u8),
    /// Row and step (printer or copies).
    Step(u8, i8),
    Interleaved,
    Accept,
    Visor,
    Cancel,
    /// Inside the dialog, nothing else.
    Nothing,
}
/// What arrives from other threads.
pub enum Warning {
    Printers(u64, Printers),
    /// Workbook pages for the preview, with each sheet's first page.
    Pages(u64, Arc<Vec<Page>>, Vec<(String, usize)>),
    Outline(u64, Outline),
    Thumbnail(u64, usize, (u32, u32), Arc<Vec<u8>>),
    Printed(u64, Result<Done, String>),
}

/// Image qualities offered.
const QUALITIES: [Option<u8>; 5] = [None, Some(95), Some(85), Some(75), Some(50)];

/// What the thumbnail thread sees.
struct Plan {
    generation: u64,
    font: Arc<Vec<Page>>,
    notes: Arc<Vec<String>>,
    selected: Vec<usize>,
    content: Content,
    per_sheet: u8,
    sheet: (f32, f32),
}
struct Request {
    plan: Arc<Plan>,
    sheet: usize,
    px: (u32, u32),
}

pub(super) struct Dialog {
    mode: Mode,
    class: Class,
    tab: u64,
    stamp: u64,
    rows: Vec<Row>,
    focus: usize,
    printers: Option<Printers>,
    printer: usize,
    copies: u32,
    typed_copies: bool,
    interleaved: bool,
    /// Spreadsheets: active sheet, selection or whole workbook.
    what: u8,
    content: Content,
    scopes: Vec<Scope>,
    scope: Scope,
    page_range: TextField,
    faces: Sides,
    landscape: bool,
    natural: bool,
    paper: Paper,
    per_sheet: u8,
    quality: usize,
    dpi: u32,
    bookmarks: bool,
    links: bool,
    comments: bool,
    title: TextField,
    author: TextField,
    subject: TextField,
    // Document data.
    font: Option<Arc<Vec<Page>>>,
    sheets: Vec<(String, usize)>,
    notes: Arc<Vec<String>>,
    current: usize,
    selected_doc: Option<(usize, usize)>,
    workbook: Option<(Workbook, bool, usize, Option<::spreadsheet::Range>)>,
    requested_pages: u64,
    outline: Option<Outline>,
    error: Option<String>,
    // Preview.
    plan: Option<Arc<Plan>>,
    generation: u64,
    current_job: Arc<AtomicU64>,
    worker: Option<Sender<Request>>,
    finished: HashMap<usize, ((u32, u32), Arc<Vec<u8>>)>,
    requested: HashSet<(usize, (u32, u32))>,
    from: f32,
    preview_height: f32,
}
/// Dialog state and what is remembered between uses.
#[derive(Default)]
pub(super) struct State {
    pub dialog: Option<Box<Dialog>>,
    /// PDF job already chosen, waiting for the file name.
    pub pending: Option<(u64, Job)>,
    next: u64,
    remembered: Option<(usize, u32, bool, bool, bool)>,
    /// Where to look for `lp` and `lpstat` (tests swap them).
    pub programs: Programs,
}

impl Dialog {
    fn field(&mut self, k: u8) -> Option<&mut TextField> {
        match k {
            0 => Some(&mut self.page_range),
            1 => Some(&mut self.title),
            2 => Some(&mut self.author),
            3 => Some(&mut self.subject),
            _ => None,
        }
    }
    fn field_of(f: Row) -> Option<u8> {
        match f {
            Row::Pages => Some(0),
            Row::Title => Some(1),
            Row::Author => Some(2),
            Row::Subject => Some(3),
            _ => None,
        }
    }
    fn row(&self) -> Row {
        self.rows[self.focus.min(self.rows.len() - 1)]
    }
    fn scope_name(&self, a: Scope) -> &'static str {
        match (a, self.class) {
            (Scope::All, _) => "Todas",
            (Scope::Current, Class::Slides) => "La que se ve",
            (Scope::Current, _) => "La actual",
            (Scope::Selection, _) => "Lo elegido",
            (Scope::PageRange, _) => "Estas:",
        }
    }
    /// Options of a pick-one row, and the chosen one.
    fn options(&self, f: Row) -> Option<(Vec<String>, usize)> {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        Some(match f {
            Row::What => (v(&["Hoja activa", "Selección", "Todo el libro"]), self.what as usize),
            Row::Content => (
                v(&["Diapositivas", "Con notas", "3 por página", "6 por página"]),
                match self.content {
                    Content::Pages => 0,
                    Content::Notes => 1,
                    Content::Booklet(3) => 2,
                    Content::Booklet(_) => 3,
                },
            ),
            Row::Pages => (self.scopes.iter().map(|a| self.scope_name(*a).to_string()).collect(), self.scopes.iter().position(|a| *a == self.scope).unwrap_or(0)),
            Row::Sides => (v(&["Una cara", "Doble: borde largo", "Doble: borde corto"]), self.faces as usize),
            Row::Orientation => (v(&[crate::lang::trc("papel", "Vertical"), crate::lang::trc("papel", "Horizontal")]), self.landscape as usize),
            Row::Paper => (Paper::ALL.iter().map(|p| p.name().to_string()).collect(), Paper::ALL.iter().position(|p| *p == self.paper).unwrap_or(0)),
            Row::PerSheet => (v(&["1", "2", "4"]), [1, 2, 4].iter().position(|n| *n == self.per_sheet).unwrap_or(0)),
            Row::Images => (QUALITIES.iter().map(|c| c.map_or("Sin pérdidas".into(), |q| format!("JPEG {q} %"))).collect(), self.quality),
            Row::Resolution => (v(&["300 ppp", "150 ppp"]), (self.dpi == 150) as usize),
            _ => return None,
        })
    }
    /// Sets an option. True if it changes what gets printed.
    fn set(&mut self, f: Row, i: usize) -> bool {
        let Some((v, _)) = self.options(f) else { return false };
        let i = i.min(v.len() - 1);
        match f {
            Row::What => self.what = i as u8,
            Row::Content => {
                self.content = [Content::Pages, Content::Notes, Content::Booklet(3), Content::Booklet(6)][i];
                // Notes pages and handouts are portrait A4; slides are landscape.
                self.landscape = i == 0;
            }
            Row::Pages => self.scope = self.scopes[i],
            Row::Sides => self.faces = [Sides::OneCell, Sides::LongEdge, Sides::ShortEdge][i],
            Row::Orientation => self.landscape = i == 1,
            Row::Paper => self.paper = Paper::ALL[i],
            Row::PerSheet => self.per_sheet = [1, 2, 4][i],
            Row::Images => self.quality = i,
            Row::Resolution => self.dpi = if i == 1 { 150 } else { 300 },
            _ => {}
        }
        !matches!(f, Row::Sides | Row::Images | Row::Resolution)
    }
    fn mark(&mut self, f: Row) -> Option<&mut bool> {
        match f {
            Row::Bookmarks => Some(&mut self.bookmarks),
            Row::Links => Some(&mut self.links),
            Row::Comments => Some(&mut self.comments),
            _ => None,
        }
    }
    fn source_total(&self) -> Option<usize> {
        self.font.as_ref().map(|f| f.len())
    }
    /// Source pages that come out, or why it is not known.
    fn selected(&self) -> Result<Vec<usize>, String> {
        let n = self.source_total().ok_or("")?;
        match self.scope {
            Scope::All => Ok((0..n).collect()),
            Scope::Current => Ok(vec![self.current.min(n.saturating_sub(1))]),
            Scope::Selection => Ok(self.selected_doc.map_or(vec![], |(a, b)| (a..=b.min(n.saturating_sub(1))).collect())),
            Scope::PageRange => imposition::page_range(&self.page_range.text, n),
        }
    }
    /// Paper sheet as seen: turned when two pages go on it.
    fn sheet(&self) -> (f32, f32) {
        let (w, h) = self.paper.sizes();
        let (w, h) = if self.landscape { (h, w) } else { (w, h) };
        if self.per_sheet == 2 {
            (h, w)
        } else {
            (w, h)
        }
    }
    /// Rebuilds what the preview shows after an option changes.
    fn redo(&mut self) {
        self.error = None;
        self.generation += 1;
        self.current_job.store(self.generation, Relaxed);
        self.finished.clear();
        self.requested.clear();
        self.plan = None;
        let Some(font) = self.font.clone() else { return };
        match self.selected() {
            Ok(selected) => {
                self.plan = Some(Arc::new(Plan { generation: self.generation, font, notes: self.notes.clone(), selected, content: self.content, per_sheet: self.per_sheet, sheet: self.sheet() }));
            }
            Err(e) => self.error = Some(e),
        }
        self.from = self.from.min(self.preview_height);
    }
    fn paper_sheets(&self) -> usize {
        self.plan.as_ref().map_or(0, |p| p.content.how_many(p.selected.len()).div_ceil(p.per_sheet.max(1) as usize))
    }
}

/// Paints one paper sheet with its pages, in the thumbnail thread.
fn thumbnail(p: &Plan, sheet: usize, (w, h): (u32, u32), painter: &mut Painter, f: &mut Fonts) -> Option<Vec<u8>> {
    let mut px = vec![0xFFFFFFu32; w as usize * h as usize];
    let mut l = Canvas::new(&mut px, w as usize, h as usize);
    let n = p.per_sheet.max(1) as usize;
    for (j, c) in imposition::dispatch(p.per_sheet).iter().enumerate() {
        let i = sheet * n + j;
        let Some(page_idx) = imposition::output(&p.font, &p.notes, &p.selected, p.content, i, f) else { break };
        // A small margin, like the printer leaves.
        let bbox = [c[0] * w as f32, c[1] * h as f32, c[2] * w as f32, c[3] * h as f32];
        let m = bbox[2].min(bbox[3]) * 0.03;
        let (k, x, y) = imposition::fit((page_idx.width, page_idx.height), [bbox[0] + m, bbox[1] + m, bbox[2] - 2. * m, bbox[3] - 2. * m]);
        l.push_clip(x, y, page_idx.width * k, page_idx.height * k);
        painter.paint(&mut l, &page_idx.commands, k, x, y);
        l.pop_clip();
        if n > 1 {
            l.line((x, y), (x + page_idx.width * k, y), 1., 0xD0D0D0, render::Dash::Solid);
        }
    }
    let rgb: Vec<u8> = px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    let mut b = vec![];
    let e = image::codecs::png::PngEncoder::new_with_quality(&mut b, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::NoFilter);
    image::ImageEncoder::write_image(e, &rgb, w, h, image::ExtendedColorType::Rgb8).ok()?;
    Some(b)
}

/// Thread that paints the requested thumbnails, skipping those no longer shown.
fn worker(em: EventSender, current_job: Arc<AtomicU64>) -> Option<Sender<Request>> {
    let (tx, rx) = channel::<Request>();
    let thread = move || {
        let (mut painter, mut f) = (Painter::default(), Fonts::default());
        while let Ok(p) = rx.recv() {
            let mut queue = vec![p];
            queue.extend(rx.try_iter());
            for p in queue {
                if p.plan.generation != current_job.load(Relaxed) {
                    continue;
                }
                let r = catch_unwind(AssertUnwindSafe(|| thumbnail(&p.plan, p.sheet, p.px, &mut painter, &mut f)));
                if let Ok(Some(b)) = r {
                    em(Event::Printer(Warning::Thumbnail(p.plan.generation, p.sheet, p.px, Arc::new(b))));
                }
            }
        }
    };
    std::thread::Builder::new().name("miniaturas".into()).spawn(thread).ok()?;
    Some(tx)
}

impl App {
    pub(super) fn open_print(&mut self, mode: Mode) {
        let Some(p) = self.tabs.get_mut(self.current) else { return };
        if p.is_loading {
            self.notify("Espera a que termine de leerse");
            return;
        }
        let (class, font, notes, current, selected_doc, workbook) = match &mut p.view {
            // Slides being edited are drawn now (they are cached), with the notes being typed.
            View::Slides(v) => {
                let notes = Arc::new((0..v.num()).map(|i| v.notes_of(i)).collect());
                (Class::Slides, Some(Arc::new(v.every(&mut self.fonts))), notes, v.current, None, None)
            }
            View::Word(v) => {
                let notes = Arc::<Vec<String>>::default();
                (if v.slides.is_some() { Class::Slides } else { Class::Text }, Some(Arc::new(v.pages.clone())), notes, v.current_page(), v.selected_pages(), None)
            }
            View::Sheet(v) => {
                let sel = v.selection().map(|s| s.0).filter(|r| r.f0 != r.f1 || r.c0 != r.c1);
                (Class::Sheet, None, Arc::default(), 0, None, Some((v.workbook.clone(), p.editor.is_some(), v.idx, sel)))
            }
            _ => return,
        };
        let p = &self.tabs[self.current];
        let title = p.title.rsplit_once('.').map_or(p.title.as_str(), |x| x.0).to_string();
        let (tab, path, edited) = (p.id, p.path.clone(), matches!(&p.view, View::Word(v) if v.is_editing()));
        self.imp.next += 1;
        let stamp = self.imp.next;
        let mut rows = vec![];
        if mode == Mode::Print {
            rows.extend([Row::Printer, Row::Copies]);
        }
        match class {
            Class::Sheet => rows.push(Row::What),
            Class::Slides => rows.push(Row::Content),
            Class::Text => {}
        }
        rows.push(Row::Pages);
        if mode == Mode::Print {
            rows.extend([Row::Sides, Row::Orientation, Row::Paper, Row::PerSheet]);
        } else {
            rows.extend([Row::Images, Row::Resolution, Row::Bookmarks, Row::Links]);
            if class != Class::Slides {
                rows.push(Row::Comments);
            }
            rows.extend([Row::Title, Row::Author, Row::Subject]);
        }
        let scopes = match class {
            Class::Text if selected_doc.is_some() => vec![Scope::All, Scope::Current, Scope::Selection, Scope::PageRange],
            Class::Text | Class::Slides => vec![Scope::All, Scope::Current, Scope::PageRange],
            Class::Sheet => vec![Scope::All, Scope::PageRange],
        };
        let first_line = font.as_ref().and_then(|f| f.first()).map(|g| (g.width, g.height));
        let natural = first_line.is_some_and(|(w, h)| w > h);
        let (quality, dpi, bookmarks, links, comments) = self.imp.remembered.unwrap_or((0, 300, true, true, false));
        let mut d = Dialog {
            mode,
            class,
            tab,
            stamp,
            rows,
            focus: 0,
            printers: None,
            printer: 0,
            copies: 1,
            typed_copies: false,
            interleaved: true,
            // Printing: the sheet in view; exporting: the whole workbook, as before.
            what: if mode == Mode::Print { 0 } else { 2 },
            content: Content::Pages,
            scopes,
            scope: Scope::All,
            page_range: TextField::default(),
            faces: Sides::OneCell,
            landscape: natural,
            natural,
            paper: first_line.map_or(Paper::A4, |(w, h)| Paper::from_size(w, h)),
            per_sheet: 1,
            quality: quality.min(QUALITIES.len() - 1),
            dpi,
            bookmarks,
            links,
            comments,
            title: TextField::new(&title),
            author: TextField::default(),
            subject: TextField::default(),
            font,
            sheets: vec![],
            notes,
            current,
            selected_doc,
            workbook,
            // Unique across dialogs: late results from a closed one are ignored.
            requested_pages: stamp << 20,
            outline: None,
            error: None,
            plan: None,
            generation: stamp << 20,
            current_job: Arc::new(AtomicU64::new(stamp << 20)),
            worker: None,
            finished: HashMap::new(),
            requested: HashSet::new(),
            from: 0.,
            preview_height: 0.,
        };
        if d.class == Class::Sheet && d.workbook.as_ref().is_some_and(|l| l.3.is_some()) && mode == Mode::Print {
            // With several cells selected, LibreOffice offers to print the selection.
            d.what = 1;
        }
        let em = self.sender.clone();
        if mode == Mode::Print {
            let prog = self.imp.programs.clone();
            let e = em.clone();
            std::thread::spawn(move || e(Event::Printer(Warning::Printers(stamp, prog.printers()))));
            d.worker = worker(em.clone(), d.current_job.clone());
            self.request_pages(&mut d);
        } else if class == Class::Text && !edited && (d.bookmarks || d.links) {
            // Headings are found while the user picks options.
            std::thread::spawn(move || {
                let r = catch_unwind(AssertUnwindSafe(|| std::fs::read(&path).map_err(|e| e.to_string()).and_then(super::outline::from_file)));
                em(Event::Printer(Warning::Outline(stamp, r.ok().and_then(Result::ok).unwrap_or_default())));
            });
        }
        d.redo();
        (self.menu, self.help, self.focus) = (None, None, None);
        self.imp.dialog = Some(Box::new(d));
    }
    /// For a workbook, preview pages are built in another thread.
    fn request_pages(&self, d: &mut Dialog) {
        let Some((workbook, edited, idx, sel)) = d.workbook.clone() else { return };
        d.requested_pages += 1;
        d.font = None;
        let (n, em, file) = (d.requested_pages, self.sender.clone(), self.tabs.get(self.current).map(|p| p.title.clone()).unwrap_or_default());
        let sheets: Vec<usize> = match d.what {
            2 => (0..workbook.sheets.len()).filter(|i| !workbook.sheets[*i].hidden).collect(),
            _ => vec![idx],
        };
        let only = if d.what == 1 { sel } else { None };
        std::thread::spawn(move || {
            let names: Vec<String> = workbook.sheets.iter().map(|h| h.name.clone()).collect();
            let r = catch_unwind(AssertUnwindSafe(|| SheetView::pages_with(workbook, edited, &sheets, &file, &mut Fonts::default(), &AtomicBool::new(false), only)));
            let (p, _, first) = r.unwrap_or_default();
            let h = first.into_iter().filter_map(|(i, k)| Some((names.get(i)?.clone(), k))).collect();
            em(Event::Printer(Warning::Pages(n, Arc::new(p), h)));
        });
    }
    pub(super) fn print_notice(&mut self, a: Warning) {
        if let Warning::Printed(id, r) = a {
            let Some(p) = self.tabs.iter_mut().find(|p| p.id == id) else { return };
            p.conversion = None;
            p.note = Some(match r {
                Ok((_, cut, Some((imp, work)))) => {
                    let rest = if cut { " (solo las primeras 3000 páginas)" } else { "" };
                    let t = if work.is_empty() { String::new() } else { trf!(" (trabajo {})", work) };
                    trf!("Enviado a {}{}{}", imp, t, crate::lang::tr(rest))
                }
                Ok(_) => "Enviado a la impresora".into(),
                Err(e) => trf!("No se ha impreso: {}", e),
            });
            return;
        }
        let Some(d) = self.imp.dialog.as_mut() else { return };
        match a {
            Warning::Printers(s, i) if s == d.stamp => {
                d.printer = 0;
                d.printers = Some(i);
            }
            Warning::Pages(n, p, h) if n == d.requested_pages => {
                if d.class == Class::Sheet && d.font.is_none() {
                    if let Some(g) = p.first() {
                        (d.natural, d.landscape, d.paper) = (g.width > g.height, g.width > g.height, Paper::from_size(g.width, g.height));
                    }
                    (d.font, d.sheets) = (Some(p), h);
                    d.redo();
                }
            }
            Warning::Outline(s, e) if s == d.stamp => d.outline = Some(e),
            Warning::Thumbnail(g, i, px, b) if g == d.generation => {
                d.requested.remove(&(i, px));
                d.finished.insert(i, (px, b));
            }
            _ => {}
        }
    }
    pub(super) fn print_field(&mut self, k: u8) -> Option<&mut TextField> {
        self.imp.dialog.as_mut()?.field(k)
    }
    /// A dialog field was clicked.
    pub(super) fn print_focus(&mut self, k: u8) {
        let Some(d) = self.imp.dialog.as_mut() else { return };
        if let Some(i) = d.rows.iter().position(|f| Dialog::field_of(*f) == Some(k)) {
            d.focus = i;
        }
        if k == 0 && d.scope != Scope::PageRange {
            d.scope = Scope::PageRange;
            d.redo();
        }
    }
    pub(super) fn paste_print(&mut self, s: &str) -> bool {
        let Some(d) = self.imp.dialog.as_mut() else { return false };
        let f = d.row();
        if let Some(c) = Dialog::field_of(f).and_then(|k| d.field(k)) {
            c.insert(&s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(300).collect::<String>());
            if f == Row::Pages {
                d.scope = Scope::PageRange;
                d.redo();
            }
        }
        true
    }
    pub(super) fn print_wheel(&mut self, dy: f64) {
        if let Some(d) = self.imp.dialog.as_mut() {
            d.from = (d.from + dy as f32 * 0.6).clamp(0., d.preview_height.max(0.));
        }
    }
    fn close_print(&mut self) {
        if let Some(d) = self.imp.dialog.take() {
            self.imp.remembered = Some((d.quality, d.dpi, d.bookmarks, d.links, d.comments));
        }
        self.painter.clear_images();
    }
    pub(super) fn click_print(&mut self, p: Press) -> Option<WindowCommand> {
        let d = self.imp.dialog.as_mut()?;
        match p {
            Press::Nothing => {}
            Press::Cancel => self.close_print(),
            Press::Choice(f, i) => {
                let row = *d.rows.get(f as usize)?;
                d.focus = f as usize;
                // Clicking the row outside its options only focuses it.
                if i == u8::MAX {
                    return None;
                }
                let before = d.what;
                if d.set(row, i as usize) {
                    if row == Row::What && d.what != before {
                        self.recalc_workbook();
                    }
                    if let Some(d) = self.imp.dialog.as_mut() {
                        d.redo();
                    }
                }
            }
            Press::Toggle(f) => {
                let row = *d.rows.get(f as usize)?;
                d.focus = f as usize;
                if let Some(m) = d.mark(row) {
                    *m = !*m;
                }
            }
            Press::Step(f, s) => {
                let row = *d.rows.get(f as usize)?;
                d.focus = f as usize;
                match row {
                    Row::Copies => d.copies = (d.copies as i64 + s as i64).clamp(1, 999) as u32,
                    Row::Printer => {
                        let n = d.printers.as_ref().map_or(0, |i| i.list.len());
                        if n > 0 {
                            d.printer = (d.printer as i64 + s as i64).rem_euclid(n as i64) as usize;
                        }
                    }
                    _ => {}
                }
            }
            Press::Interleaved => d.interleaved = !d.interleaved,
            Press::Accept => return self.accept_print(false),
            Press::Visor => return self.accept_print(true),
        }
        None
    }
    fn recalc_workbook(&mut self) {
        let Some(mut d) = self.imp.dialog.take() else { return };
        self.request_pages(&mut d);
        self.imp.dialog = Some(d);
    }
    /// Does what was chosen. `visor`: open the PDF instead of sending it to the printer.
    fn accept_print(&mut self, visor: bool) -> Option<WindowCommand> {
        let d = self.imp.dialog.as_ref()?;
        if self.tabs.get(self.current).is_none_or(|p| p.id != d.tab) {
            self.close_print();
            return None;
        }
        // A mistyped range is reported without closing.
        if d.scope == Scope::PageRange && d.source_total().is_some() {
            if let Err(e) = d.selected() {
                let d = self.imp.dialog.as_mut()?;
                d.error = Some(e);
                d.focus = d.rows.iter().position(|f| *f == Row::Pages).unwrap_or(0);
                return None;
            }
        }
        let printer = d.printers.as_ref().and_then(|i| i.list.get(d.printer)).map(|i| i.name.clone());
        let target = match (d.mode, printer) {
            (Mode::Pdf, _) => Target::Visor,
            (Mode::Print, Some(imp)) if !visor => Target::Printer(
                Submission {
                    printer: imp,
                    copies: d.copies,
                    interleaved: d.interleaved,
                    faces: d.faces,
                    // Notes pages and handouts come out portrait whatever the slides are.
                    landscape: (d.landscape != (d.natural && d.content == Content::Pages)).then_some(d.landscape),
                    paper: d.paper,
                    per_sheet: d.per_sheet,
                    title: self.tabs[self.current].title.clone(),
                },
                self.imp.programs.clone(),
            ),
            // No printers (yet): open it in the viewer.
            (Mode::Print, _) => Target::Visor,
        };
        let t = self.job_for(d, target)?;
        let (mode, tab) = (d.mode, d.tab);
        self.close_print();
        if mode == Mode::Pdf {
            self.imp.pending = Some((tab, t));
            return self.choose_pdf();
        }
        self.run_job(t);
        None
    }
    fn job_for(&self, d: &Dialog, target: Target) -> Option<Job> {
        let p = self.tabs.get(self.current)?;
        let origin = match (&d.font, &d.workbook) {
            (Some(f), _) => Origin::Pages(f.clone(), d.sheets.clone()),
            (None, Some((workbook, edited, idx, sel))) => {
                let sheets = if d.what == 2 { (0..workbook.sheets.len()).filter(|i| !workbook.sheets[*i].hidden).collect() } else { vec![*idx] };
                Origin::Workbook { workbook: workbook.clone(), edited: *edited, sheets, only: if d.what == 1 { *sel } else { None } }
            }
            _ => return None,
        };
        let choice = match d.scope {
            Scope::All => Choice::All,
            Scope::PageRange => Choice::PageRange(d.page_range.text.clone()),
            _ => Choice::List(d.selected().unwrap_or_default()),
        };
        let pdf_ = d.mode == Mode::Pdf;
        let marks = match d.class {
            // Headings also give the targets of the index links.
            Class::Text if pdf_ && (d.bookmarks || d.links) => {
                let edited: Vec<(u32, String)> = match &p.view {
                    View::Word(v) => v.document().map(|doc| {
                        let mut t = vec![];
                        for s in &doc.sections {
                            document::paragraphs(&s.blocks, &mut |x| {
                                if x.id != 0 && !x.prop.style.is_empty() {
                                    t.push((x.id, x.prop.style.clone()));
                                }
                            });
                        }
                        t
                    }),
                    _ => None,
                }
                .unwrap_or_default();
                let ready = if edited.is_empty() { d.outline.clone() } else { None };
                Marks::Text(ready, Some(p.path.clone()), edited)
            }
            _ if !pdf_ || !d.bookmarks => Marks::Nothing,
            Class::Sheet => Marks::Sheets,
            Class::Slides => Marks::Slides,
            Class::Text => Marks::Nothing,
        };
        let mut op = pdf::Options::with_title(d.title.text.trim());
        if pdf_ {
            op.author = d.author.text.trim().into();
            op.subject = d.subject.text.trim().into();
            op.links = d.links;
            op.images = pdf::Images { quality: QUALITIES[d.quality].map_or(pdf::Quality::Lossless, pdf::Quality::Jpeg), dpi: d.dpi };
        }
        Some(Job { origin, choice, content: d.content, notes: d.notes.clone(), marks, comments: pdf_ && d.comments, bookmarks: pdf_ && d.bookmarks, op, target })
    }

    pub(super) fn print_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<WindowCommand> {
        let d = self.imp.dialog.as_mut()?;
        let row = d.row();
        let n = d.rows.len();
        match k {
            Key::Esc => self.close_print(),
            Key::Enter => return self.accept_print(false),
            Key::Tab if m.shift => d.focus = (d.focus + n - 1) % n,
            Key::Tab | Key::Down => d.focus = (d.focus + 1) % n,
            Key::Up => d.focus = (d.focus + n - 1) % n,
            Key::PageDown => d.from = (d.from + 300.).min(d.preview_height),
            Key::PageUp => d.from = (d.from - 300.).max(0.),
            Key::Char('v') if m.ctrl => return Some(WindowCommand::Paste),
            _ => {
                // On the pages row, arrows change the option and typing goes to the range.
                let to_field = match row {
                    Row::Title | Row::Author | Row::Subject => true,
                    Row::Pages => !m.ctrl && (matches!(k, Key::Backspace | Key::Delete | Key::Home | Key::End) || text.is_some_and(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | ',' | ';' | ' ')))),
                    _ => false,
                };
                if let Some(c) = Dialog::field_of(row).filter(|_| to_field) {
                    let f = d.field(c)?;
                    let before = f.text.clone();
                    f.key(k, m, text);
                    if c == 0 && (d.page_range.text != before || d.scope != Scope::PageRange) {
                        d.scope = Scope::PageRange;
                        d.redo();
                    }
                    d.typed_copies = false;
                    return None;
                }
                let i = d.focus as u8;
                let step = match k {
                    Key::Left => -1,
                    Key::Right => 1,
                    Key::Char('+') => 1,
                    Key::Char('-') => -1,
                    _ => 0,
                };
                if let Some((v, current)) = d.options(row).filter(|_| step != 0) {
                    let j = (current as i64 + step).clamp(0, v.len() as i64 - 1) as u8;
                    return self.click_print(Press::Choice(i, j));
                }
                match (row, k, text) {
                    (Row::Printer | Row::Copies, _, _) if step != 0 => return self.click_print(Press::Step(i, step as i8)),
                    (Row::Copies, Key::Char(' '), _) => d.interleaved = !d.interleaved,
                    (Row::Copies, _, Some(t)) if t.len() == 1 && t.as_bytes()[0].is_ascii_digit() => {
                        let c = (t.as_bytes()[0] - b'0') as u32;
                        d.copies = if d.typed_copies { (d.copies * 10 + c).min(999) } else { c }.max(1);
                        d.typed_copies = true;
                        return None;
                    }
                    (_, Key::Char(' '), _) if d.mark(row).is_some() => return self.click_print(Press::Toggle(i)),
                    _ => {}
                }
            }
        }
        if let Some(d) = self.imp.dialog.as_mut() {
            d.typed_copies = false;
        }
        None
    }

    // ---------- Drawing ----------

    /// Text field: with caret and editing only when focused.
    #[allow(clippy::too_many_arguments)]
    fn dialog_field(&mut self, o: &mut Vec<Command>, field: &TextField, c: Rect, focus: bool, which: FieldId, face: &Arc<render::Face>, t: &Theme) {
        if focus {
            let e = self.paint_field(o, field, [c[0] + 6., c[1] + 1., c[2] - 12., c[3] - 2.], face, 13., t.text, t);
            self.drawn_fields.push((which, e));
        } else {
            o.push(Command::Clip { x: c[0], y: c[1], w: c[2] - 4., h: c[3] });
            self.raw_label(o, &field.text, c[0] + 6., c[1] + 12., 13., t.text, false);
            o.push(Command::EndClip);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn pill(&mut self, o: &mut Vec<Command>, s: &str, x: f32, y: f32, on: bool, focus: bool, a: Action, t: &Theme) -> f32 {
        let w = self.width(s, 13., false) + 18.;
        let c = [x, y, w, 24.];
        let over = inside(c, self.mouse.0, self.mouse.1);
        o.push(Command::Rect { x, y, w, h: 24., color: if on { t.accent } else if over { t.over } else { t.field } });
        o.extend(render::frame(x, y, w, 24., 1., if on { t.accent } else { t.line }));
        if on && focus {
            o.extend(render::frame(x - 2., y - 2., w + 4., 28., 1.5, t.text));
        }
        self.label(o, s, x + 9., y + 12., 13., if on { 0xFFFFFF } else { t.text }, false);
        self.areas.push((c, a));
        w
    }
    pub(super) fn paint_print(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(mut d) = self.imp.dialog.take() else { return };
        let preview = d.mode == Mode::Print;
        let width = if preview { (LEFT_W + 360.).min(aw - 16.) } else { LEFT_W.min(aw - 16.) };
        let height = (58. + d.rows.len() as f32 * ROW_H + 96.).min(ah - 16.).max(200.);
        let (x, y) = (((aw - width) / 2.).max(4.).round(), ((ah - height) / 2.).max(4.).round());
        // Modal: nothing outside can be clicked.
        self.areas.push(([0., 0., aw, ah], Action::PrintDialog(Press::Nothing)));
        o.push(Command::Overlay { x: 0., y: 0., w: aw, h: ah, color: 0, alpha: 0.3 });
        o.push(Command::Overlay { x: x + 2., y: y + 3., w: width, h: height, color: 0, alpha: 0.18 });
        o.push(Command::Rect { x, y, w: width, h: height, color: t.bar });
        o.extend(render::frame(x, y, width, height, 1., t.line));
        self.areas.push(([x, y, width, height], Action::PrintDialog(Press::Nothing)));
        let name = if preview { "Imprimir" } else { "Exportar como PDF" };
        self.label(o, name, x + 16., y + 22., 17., t.text, false);
        let face = self.fonts.find("Carlito", false, false);
        let left = if preview { LEFT_W.min(width) } else { width };
        for (i, f) in d.rows.clone().into_iter().enumerate() {
            let fy = y + 48. + i as f32 * ROW_H;
            if fy + ROW_H > y + height - 56. {
                break;
            }
            let focus = d.focus == i;
            if focus {
                o.push(Command::Rect { x: x + 6., y: fy, w: left - 12., h: ROW_H - 2., color: t.over });
                o.push(Command::Rect { x: x + 6., y: fy, w: 3., h: ROW_H - 2., color: t.accent });
            }
            let tag = match f {
                Row::Printer => "Impresora",
                Row::Copies => "Copias",
                Row::What => "Imprimir",
                Row::Content => "Contenido",
                Row::Pages if d.class == Class::Slides => "Diapositivas",
                Row::Pages => "Páginas",
                Row::Sides => "Caras",
                Row::Orientation => "Orientación",
                Row::Paper => "Papel",
                Row::PerSheet => "Por hoja",
                Row::Images => "Imágenes",
                Row::Resolution => "Resolución",
                Row::Bookmarks | Row::Links | Row::Comments => "",
                Row::Title => "Título",
                Row::Author => "Autor",
                Row::Subject => "Asunto",
            };
            self.label(o, tag, x + 16., fy + ROW_H / 2. - 1., SIZE, t.text, false);
            let ox = x + LABEL_W + 8.;
            let oy = fy + 3.;
            let row = i as u8;
            self.areas.push(([x + 6., fy, left - 12., ROW_H - 2.], Action::PrintDialog(Press::Choice(row, u8::MAX))));
            if let Some((v, sel)) = d.options(f) {
                let mut xx = ox;
                for (j, s) in v.iter().enumerate() {
                    xx += self.pill(o, s, xx, oy, j == sel, focus, Action::PrintDialog(Press::Choice(row, j as u8)), t) + 4.;
                }
                if f == Row::Pages {
                    // The range field, right of the last option.
                    let w = (x + left - 16. - xx).max(60.);
                    let c = [xx, oy, w, 24.];
                    o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
                    let active = d.scope == Scope::PageRange;
                    o.extend(render::frame(c[0], c[1], c[2], c[3], 1., if active && focus { t.accent } else { t.line }));
                    let field = d.page_range.clone();
                    if field.text.is_empty() && !(active && focus) {
                        self.label(o, "1-3, 5", c[0] + 6., c[1] + 12., 13., t.muted, false);
                    } else {
                        self.dialog_field(o, &field, c, active && focus, FieldId::Print(0), &face, t);
                    }
                    self.areas.push((c, Action::TextField(FieldId::Print(0))));
                }
                continue;
            }
            match f {
                Row::Printer => {
                    let (s, state) = match &d.printers {
                        None => ("Buscando impresoras…".to_string(), None),
                        Some(i) if i.list.is_empty() => (i.failure.clone().map_or("No hay ninguna impresora".to_string(), |e| trf!("Sin impresoras: {}", e)), None),
                        Some(i) => {
                            let p = &i.list[d.printer.min(i.list.len() - 1)];
                            let default_mark = if i.default.as_ref() == Some(&p.name) { crate::lang::tr(" (predeterminada)") } else { "" };
                            (format!("{}{default_mark}", p.name), p.state.clone())
                        }
                    };
                    let any = d.printers.as_ref().is_some_and(|i| i.list.len() > 1);
                    let mut xx = ox;
                    if any {
                        xx += self.pill(o, "‹", xx, oy, false, false, Action::PrintDialog(Press::Step(row, -1)), t) + 4.;
                    }
                    let w = self.width(&s, SIZE, false).min(left - LABEL_W - 120.);
                    self.clipped(o, &s, xx + 4., oy + 12., w + 2., SIZE, t.text);
                    xx += w + 12.;
                    if any {
                        xx += self.pill(o, "›", xx, oy, false, false, Action::PrintDialog(Press::Step(row, 1)), t) + 4.;
                    }
                    if let Some(e) = state {
                        self.label(o, &e, xx + 6., oy + 12., 13., t.muted, false);
                    }
                }
                Row::Copies => {
                    let mut xx = ox;
                    xx += self.pill(o, "−", xx, oy, false, false, Action::PrintDialog(Press::Step(row, -1)), t) + 4.;
                    self.label(o, &d.copies.to_string(), xx + 18., oy + 12., SIZE, t.text, true);
                    xx += 40.;
                    xx += self.pill(o, "+", xx, oy, false, false, Action::PrintDialog(Press::Step(row, 1)), t) + 18.;
                    self.paint_check(o, [xx, oy + 5., 14., 14.], d.interleaved, t);
                    self.label(o, "Intercaladas", xx + 20., oy + 12., 13., if d.copies > 1 { t.text } else { t.muted }, false);
                    self.areas.push(([xx - 4., oy, 120., 24.], Action::PrintDialog(Press::Interleaved)));
                }
                Row::Bookmarks | Row::Links | Row::Comments => {
                    let s = match (f, d.class) {
                        (Row::Bookmarks, Class::Text) => "Marcadores con los títulos",
                        (Row::Bookmarks, Class::Sheet) => "Marcadores con las hojas",
                        (Row::Bookmarks, _) => "Marcadores con las diapositivas",
                        (Row::Links, _) => "Enlaces activos (web e índice)",
                        _ => "Comentarios como notas del PDF",
                    };
                    let on = d.mark(f).is_some_and(|m| *m);
                    self.paint_check(o, [x + 16., oy + 5., 14., 14.], on, t);
                    self.label(o, s, x + 38., oy + 12., SIZE, t.text, false);
                    self.areas.push(([x + 6., fy, left - 12., ROW_H - 2.], Action::PrintDialog(Press::Toggle(row))));
                }
                Row::Title | Row::Author | Row::Subject => {
                    let k = Dialog::field_of(f).unwrap_or(1);
                    let c = [ox, oy, left - LABEL_W - 32., 24.];
                    o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
                    o.extend(render::frame(c[0], c[1], c[2], c[3], 1., if focus { t.accent } else { t.line }));
                    let field = d.field(k).cloned().unwrap_or_default();
                    self.dialog_field(o, &field, c, focus, FieldId::Print(k), &face, t);
                    self.areas.push((c, Action::TextField(FieldId::Print(k))));
                }
                _ => {}
            }
        }
        // Notice, and the buttons at the bottom.
        let yb = y + height - 44.;
        let no_printer = preview && d.printers.as_ref().is_some_and(|i| i.list.is_empty());
        let warning = match (&d.error, no_printer) {
            (Some(e), _) if !e.is_empty() => Some((e.clone(), true)),
            (_, true) => Some(("No hay impresoras de CUPS: puedes abrirlo en el visor de PDF e imprimir desde ahí.".to_string(), false)),
            _ => None,
        };
        if let Some((s, error)) = warning {
            if error {
                o.push(Command::Rect { x: x + 12., y: yb - 28., w: left - 24., h: 22., color: t.warning });
            }
            self.clipped(o, &s, x + 18., yb - 17., left - 36., 13., t.text);
        }
        let primary = match d.mode {
            Mode::Pdf => "Exportar…",
            Mode::Print if no_printer => "Abrir en el visor de PDF",
            Mode::Print => "Imprimir",
        };
        let mut xb = x + 12.;
        let w = self.width(primary, SIZE, true) + 28.;
        o.push(Command::Rect { x: xb, y: yb, w, h: 30., color: t.accent });
        self.label(o, primary, xb + 14., yb + 15., SIZE, 0xFFFFFF, false);
        self.areas.push(([xb, yb, w, 30.], Action::PrintDialog(Press::Accept)));
        xb += w + 8.;
        if preview && !no_printer {
            xb += self.button(o, "Abrir en el visor", xb, yb, 30., Action::PrintDialog(Press::Visor), t) + 4.;
        }
        self.button(o, "Cancelar", xb, yb, 30., Action::PrintDialog(Press::Cancel), t);
        if preview && width > left + 120. {
            self.paint_preview_pane(o, &mut d, [x + left, y + 12., width - left - 12., height - 24.], t);
        }
        self.imp.dialog = Some(d);
    }
    /// Thumbnails of the visible paper sheets; missing ones are requested from the thread.
    fn paint_preview_pane(&mut self, o: &mut Vec<Command>, d: &mut Dialog, c: Rect, t: &Theme) {
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.workspace });
        let n = d.paper_sheets();
        let title = match (&d.plan, d.font.is_some()) {
            (_, false) => "Preparando la vista previa…".to_string(),
            (None, _) => "Nada que imprimir".to_string(),
            (Some(_), _) if n == 1 => "1 hoja de papel".to_string(),
            _ => trf!("{} hojas de papel", n),
        };
        let copies = if d.copies > 1 { trf!(" × {} copias", d.copies) } else { String::new() };
        self.label(o, &format!("{title}{copies}"), c[0] + 10., c[1] + 14., 13., t.muted, false);
        let Some(plan) = d.plan.clone() else { return };
        let (hw, hh) = plan.sheet;
        let k = (SIDE / hw).min(SIDE / hh);
        let (tw, th) = ((hw * k).round(), (hh * k).round());
        let (step_x, step_y) = (SIDE + 14., SIDE + 26.);
        let cols = ((c[2] - 10.) / step_x).floor().max(1.) as usize;
        let rows = n.div_ceil(cols);
        let top = c[1] + 30.;
        let seen = c[3] - 34.;
        d.preview_height = (rows as f32 * step_y - seen + 10.).max(0.);
        d.from = d.from.min(d.preview_height);
        o.push(Command::Clip { x: c[0], y: top, w: c[2], h: seen });
        let first_line = (d.from / step_y).floor() as usize;
        let last = (((d.from + seen) / step_y).ceil() as usize).min(rows);
        let px = ((tw * self.e).round().max(1.) as u32, (th * self.e).round().max(1.) as u32);
        let margin = (c[2] - cols as f32 * step_x) / 2.;
        for f in first_line..last {
            for col in 0..cols {
                let i = f * cols + col;
                if i >= n {
                    break;
                }
                let bx = c[0] + margin + col as f32 * step_x + (step_x - tw) / 2.;
                let by = top + f as f32 * step_y - d.from + (SIDE - th) / 2. + 4.;
                o.push(Command::Overlay { x: bx + 2., y: by + 2., w: tw, h: th, color: 0, alpha: 0.2 });
                o.push(Command::Rect { x: bx, y: by, w: tw, h: th, color: 0xFFFFFF });
                match d.finished.get(&i).filter(|h| h.0 == px) {
                    Some((_, b)) => o.push(Command::Image { x: bx, y: by, w: tw, h: th, data: b.clone(), clip: [0.; 4] }),
                    None => {
                        self.label(o, "…", bx + tw / 2., by + th / 2., 14., 0x909090, true);
                        if d.requested.insert((i, px)) {
                            if let Some(tx) = &d.worker {
                                let _ = tx.send(Request { plan: plan.clone(), sheet: i, px });
                            }
                        }
                    }
                }
                o.extend(render::frame(bx, by, tw, th, 1., t.sheet_border));
                self.label(o, &(i + 1).to_string(), bx + tw / 2., top + f as f32 * step_y - d.from + SIDE + 14., 12., t.muted, true);
            }
        }
        o.push(Command::EndClip);
        // Do not hold memory for those no longer shown.
        if d.finished.len() > 4 * cols * (last - first_line + 2) {
            let (a, b) = (first_line.saturating_sub(2) * cols, (last + 2) * cols);
            d.finished.retain(|i, _| (a..b).contains(i));
        }
    }
}

#[cfg(all(test, unix))]
#[path = "print_tests.rs"]
mod tests;
