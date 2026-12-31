//! Print dialog (with preview) and export-to-PDF dialog with options.
use super::imposition::{self, Comments, Content, Source, Topic};
use crate::sheet_view::pages::SheetPages;
use super::sheets::{Sheets, Side};
use super::outline::Outline;
use super::poster::Poster;
use super::printer::{Sides, Submission, Printers, Paper, Programs, Tray};
use super::paper::{Target, Choice, Done, Marks, Origin, Job, Sent};
use super::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::{channel, Sender};
#[path = "print_extras.rs"]
pub(super) mod extras;

const ROW_H: f32 = 32.;
const LABEL_W: f32 = 116.;
const LEFT_W: f32 = 520.;
/// Side of each thumbnail, in logical pixels.
const SIDE: f32 = 150.;
/// How much wider than the options the dialog gets for the preview, at most.
const PREVIEW_W: f32 = 640.;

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
    /// Spreadsheets: at their size or fitted to pages.
    Fit,
    Tray,
    PerSheet,
    /// A page on several sheets, to glue them.
    Poster,
    /// What the sheets of a poster repeat, and its marks.
    Overlap,
    Images,
    Resolution,
    Bookmarks,
    Links,
    Comments,
    Title,
    Author,
    Subject,
    Keywords,
    Subset,
    Grey,
    Reverse,
    Archive,
    /// Tagged PDF (PDF/UA).
    Tagged,
    /// The form fields, fillable.
    Forms,
    /// The hidden slides too. Only there when there are some.
    Hidden,
    /// Printing: the name of each slide and when it was printed, under it.
    Caption,
    OpenKey,
    OpenAgain,
    OwnerKey,
    OwnerAgain,
    MayPrint,
    MayModify,
    MayAnnotate,
    MayCopy,
    /// A text across every page.
    Watermark,
    /// How the PDF is seen when it is opened: beside the pages, the first page, its size, how
    /// they are arranged, and without anything else.
    Panel,
    OpenAt,
    Zoom,
    Arrangement,
    FullScreen,
    /// The window of the reader: without its menu, without its tools, with the title.
    NoMenu,
    NoTools,
    ShowTitle,
    /// What the speaker says, as a note on each page.
    Speech,
    Transitions,
    /// The PDF is opened once it is made.
    ShowIt,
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
    /// The list of a row with many options.
    RowMenu(u8),
    /// Page of the dialog.
    Pane(u8),
    /// Row and step (printer or copies).
    Step(u8, i8),
    Interleaved,
    /// The marks to cut a poster.
    Marks,
    /// This sheet of the preview, large.
    Sheet(usize),
    /// One sheet of the preview, or many.
    Many,
    /// The sheet that is seen, from nearer.
    Nearer,
    Accept,
    Visor,
    Cancel,
    /// Inside the dialog, nothing else.
    Nothing,
}
/// What arrives from other threads.
pub enum Warning {
    Printers(u64, Printers),
    /// The trays of the printer with that name.
    Trays(u64, String, Vec<Tray>),
    /// Workbook pages for the preview, with each sheet's first page.
    Pages(u64, imposition::Pages, Vec<(String, usize)>),
    Outline(u64, Outline),
    /// The file of a text document has form fields.
    Forms(u64, bool),
    Thumbnail(u64, usize, (u32, u32), Arc<Vec<u8>>),
    Printed(u64, Result<Done, String>),
}

/// Image qualities offered.
const QUALITIES: [Option<u8>; 5] = [None, Some(95), Some(85), Some(75), Some(50)];

const PANELS: [(pdf::Panel, &str); 4] = [(pdf::Panel::Automatic, "Los marcadores, si hay"), (pdf::Panel::Nothing, "Solo las páginas"), (pdf::Panel::Bookmarks, "Marcadores y páginas"), (pdf::Panel::Thumbnails, "Miniaturas y páginas")];
const ZOOMS: [pdf::Zoom; 9] = [pdf::Zoom::Reader, pdf::Zoom::Page, pdf::Zoom::Width, pdf::Zoom::Percent(50), pdf::Zoom::Percent(75), pdf::Zoom::Percent(100), pdf::Zoom::Percent(125), pdf::Zoom::Percent(150), pdf::Zoom::Percent(200)];
const ARRANGEMENTS: [(pdf::Arrangement, &str); 5] = [
    (pdf::Arrangement::Reader, "La del lector"),
    (pdf::Arrangement::Single, "Una página"),
    (pdf::Arrangement::Continuous, "Una tras otra"),
    (pdf::Arrangement::Facing, "De dos en dos"),
    (pdf::Arrangement::Book, "De dos en dos, con la primera sola"),
];

/// What the thumbnail thread sees.
struct Plan {
    generation: u64,
    source: Source,
    sheets: Sheets,
    sides: Vec<Side>,
    grey: bool,
}
struct Request {
    plan: Arc<Plan>,
    sheet: usize,
    px: (u32, u32),
}
/// The first and the last sheet that are seen: those gone by are not painted.
#[derive(Default)]
struct Seen(AtomicU64);
impl Seen {
    fn set(&self, a: usize, b: usize) {
        self.0.store((a as u64) << 32 | (b as u64 & 0xFFFF_FFFF), Relaxed);
    }
    fn has(&self, i: usize) -> bool {
        let v = self.0.load(Relaxed);
        (v >> 32..=v & 0xFFFF_FFFF).contains(&(i as u64))
    }
}

pub(super) struct Dialog {
    mode: Mode,
    class: Class,
    tab: u64,
    stamp: u64,
    /// The rows of the page of the dialog that is seen, out of `panes`.
    rows: Vec<Row>,
    panes: Vec<(&'static str, Vec<Row>)>,
    pane: usize,
    focus: usize,
    /// It is a drawing and not a presentation.
    drawing: bool,
    printers: Option<Printers>,
    printer: usize,
    trays: Vec<Tray>,
    /// Which of them; 0 leaves it to the printer.
    tray: usize,
    copies: u32,
    typed_copies: bool,
    interleaved: bool,
    /// Spreadsheets: active sheet, selection or whole workbook.
    what: u8,
    content: Content,
    scopes: Vec<Scope>,
    scope: Scope,
    page_range: TextField,
    /// Only the odd pages or only the even ones.
    odd: Option<bool>,
    faces: Sides,
    /// One side at a time, turning the paper by hand: fronts or backs.
    by_hand: Option<bool>,
    brochure: bool,
    grey: bool,
    /// Only black and white.
    ink: bool,
    reverse: bool,
    landscape: bool,
    natural: bool,
    paper: Paper,
    per_sheet: u8,
    poster: Option<Poster>,
    /// Of a page alone on the paper, in per cent; 0 fits it. The one of the cells is in their sheets.
    scale: u16,
    quality: usize,
    dpi: u32,
    bookmarks: bool,
    links: bool,
    comments: Comments,
    archive: bool,
    tagged: bool,
    forms: bool,
    hidden: bool,
    caption: bool,
    /// Printing allowed to whoever only has the password to open: 0 no, 1 as a draft, 2 yes.
    may_print: u8,
    may_modify: bool,
    may_annotate: bool,
    may_copy: bool,
    /// Of `PANELS`, `ZOOMS` and `ARRANGEMENTS`.
    panel: usize,
    zoom: usize,
    arrangement: usize,
    full_screen: bool,
    /// Without the menu, without the tools, with the title.
    window: [bool; 3],
    speech: bool,
    /// The slides come in as in the presentation, and leave by themselves.
    transitions: bool,
    show_it: bool,
    open_at: TextField,
    watermark: TextField,
    title: TextField,
    author: TextField,
    subject: TextField,
    keywords: TextField,
    /// To open and to lift the restrictions, each typed twice. Wiped when the dialog closes.
    keys: [TextField; 4],
    // Document data.
    pub(super) font: Option<imposition::Pages>,
    sheets: Vec<(String, usize)>,
    notes: Arc<Vec<presentation::Notes>>,
    notes_page: presentation::NotesPage,
    topics: Arc<Vec<Topic>>,
    current: usize,
    /// Number, from 0, of each of the slides there are, when some are left out.
    numbers: Vec<usize>,
    /// What each slide does in a PDF seen in full screen.
    shows: Vec<pdf::PageShow>,
    selected_doc: Option<(usize, usize)>,
    workbook: Option<(Workbook, bool, usize, Option<::spreadsheet::Range>)>,
    /// The sheets chosen at once, or the one in view.
    group: Vec<usize>,
    requested_pages: u64,
    outline: Option<Outline>,
    error: Option<String>,
    // Preview.
    plan: Option<Arc<Plan>>,
    generation: u64,
    current_job: Arc<AtomicU64>,
    worker: Option<Sender<Request>>,
    /// What the thread has to paint.
    shown: Arc<Seen>,
    finished: HashMap<usize, ((u32, u32), Arc<Vec<u8>>)>,
    requested: HashSet<(usize, (u32, u32))>,
    from: f32,
    preview_height: f32,
    /// The preview is of all the sheets, small, and not of one.
    many: bool,
    /// The one that is seen large.
    sheet: usize,
    /// It is seen from near: the point of it that is in the middle, from 0 to 1.
    near: Option<(f32, f32)>,
    /// Where it was painted, and where the preview begins.
    seen: Rect,
    preview_x: f32,
    /// The first row in sight, when they do not all fit, and the row of the keyboard when last painted.
    top: usize,
    shown_focus: usize,
}
/// Dialog state and what is remembered between uses.
#[derive(Default)]
pub(super) struct State {
    pub dialog: Option<Box<Dialog>>,
    /// PDF job already chosen, waiting for the file name.
    pub pending: Option<(u64, Job)>,
    /// What waits for a print job to end.
    pub waiting: Option<super::printing::Waiting>,
    /// The copy of a form that was just saved, to open it.
    pub form_copy: Option<PathBuf>,
    /// The tabs whose PDF is opened once it is made.
    pub show_it: Vec<u64>,
    next: u64,
    remembered: Option<Kept>,
    /// The last printer used.
    printer: Option<String>,
    /// Where to look for `lp` and `lpstat` (tests swap them).
    pub programs: Programs,
}

impl Drop for Dialog {
    fn drop(&mut self) {
        self.keys.iter_mut().for_each(|k| encryption::wipe(&mut k.text));
    }
}
/// What is remembered of an export for the next one, also in the settings. Never a password.
#[derive(Clone, Debug, PartialEq)]
struct Kept {
    quality: usize,
    dpi: u32,
    bookmarks: bool,
    links: bool,
    comments: Comments,
    archive: bool,
    /// Print, modify, annotate and copy.
    may: [u8; 4],
    tagged: bool,
    /// Hidden slides.
    hidden: bool,
    /// Beside the pages, their size and how they are arranged.
    view: [usize; 3],
    full_screen: bool,
    /// Without the menu, without the tools, with the title.
    window: [bool; 3],
    speech: bool,
    /// The slides come in as in the presentation, and leave by themselves.
    transitions: bool,
    show_it: bool,
}
/// Fields from this one on are passwords.
pub(super) const KEYS: u8 = 7;
const KEPT_KEY: &str = "pdf_opciones";
impl Default for Kept {
    fn default() -> Self {
        Kept { quality: 0, dpi: 300, bookmarks: true, links: true, comments: Comments::No, archive: false, may: [2, 1, 1, 1], tagged: false, hidden: false, view: [0; 3], full_screen: false, window: [false, false, true], speech: false, show_it: false, transitions: true }
    }
}
impl Kept {
    fn text(&self) -> String {
        let comments = Comments::ALL.iter().position(|c| *c == self.comments).unwrap_or(0);
        let mut v = vec![self.quality as u32, self.dpi, self.bookmarks as u32, self.links as u32, comments as u32, self.archive as u32];
        v.extend(self.may.map(u32::from));
        v.extend([self.tagged as u32, self.hidden as u32]);
        v.extend(self.view.map(|x| x as u32));
        v.extend([self.full_screen as u32, self.show_it as u32, self.transitions as u32]);
        v.extend(self.window.map(u32::from));
        v.push(self.speech as u32);
        v.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")
    }
    /// What cannot be understood stays as from the factory.
    fn read(s: &str) -> Kept {
        let v: Vec<Option<u32>> = s.split(' ').take(22).map(|x| x.parse().ok()).collect();
        let n = |i: usize, max: u32| v.get(i).copied().flatten().filter(|x| *x <= max);
        let d = Kept::default();
        Kept {
            quality: n(0, QUALITIES.len() as u32 - 1).map_or(d.quality, |x| x as usize),
            dpi: n(1, 600).filter(|x| RESOLUTIONS.contains(x)).unwrap_or(d.dpi),
            bookmarks: n(2, 1).map_or(d.bookmarks, |x| x == 1),
            links: n(3, 1).map_or(d.links, |x| x == 1),
            comments: n(4, 3).map_or(d.comments, |x| Comments::ALL[x as usize]),
            archive: n(5, 1).map_or(d.archive, |x| x == 1),
            may: std::array::from_fn(|i| n(6 + i, d.may[i] as u32).map_or(d.may[i], |x| x as u8)),
            tagged: n(10, 1).map_or(d.tagged, |x| x == 1),
            hidden: n(11, 1).map_or(d.hidden, |x| x == 1),
            view: std::array::from_fn(|i| n(12 + i, [PANELS.len(), ZOOMS.len(), ARRANGEMENTS.len()][i] as u32 - 1).unwrap_or(0) as usize),
            full_screen: n(15, 1) == Some(1),
            show_it: n(16, 1) == Some(1),
            transitions: n(17, 1) != Some(0),
            window: std::array::from_fn(|i| n(18 + i, 1).map_or(d.window[i], |x| x == 1)),
            speech: n(21, 1) == Some(1),
        }
    }
}
const RESOLUTIONS: [u32; 5] = [600, 300, 200, 150, 75];
const PER_SHEET: [u8; 6] = [1, 2, 4, 6, 9, 16];
/// The scales offered, besides the size it has.
const SCALES: [u16; 10] = [50, 70, 75, 80, 90, 110, 125, 141, 150, 200];
/// Sheets across of the widest poster.
const WIDEST: u8 = 8;
/// What its sheets repeat, in millimetres.
const OVERLAPS: [u8; 4] = [0, 5, 10, 15];
const CONTENTS: [Content; 9] = [Content::Pages, Content::Notes, Content::Booklet(1), Content::Booklet(2), Content::Booklet(3), Content::Booklet(4), Content::Booklet(6), Content::Booklet(9), Content::Outline];

impl Dialog {
    fn kept(&self) -> Kept {
        Kept {
            quality: self.quality,
            dpi: self.dpi,
            bookmarks: self.bookmarks,
            links: self.links,
            comments: self.comments,
            archive: self.archive,
            may: [self.may_print, self.may_modify as u8, self.may_annotate as u8, self.may_copy as u8],
            tagged: self.tagged,
            hidden: self.hidden,
            view: [self.panel, self.zoom, self.arrangement],
            full_screen: self.full_screen,
            window: self.window,
            speech: self.speech,
            show_it: self.show_it,
            transitions: self.transitions,
        }
    }
    fn rows_have(&self, f: Row) -> bool {
        self.panes.iter().any(|p| p.1.contains(&f))
    }
    fn printer_name(&self) -> Option<&str> {
        self.printers.as_ref()?.list.get(self.printer).map(|p| p.name.as_str())
    }
    fn show_pane(&mut self, i: usize) {
        let i = i.min(self.panes.len() - 1);
        if i != self.pane {
            (self.pane, self.focus, self.top, self.rows) = (i, 0, 0, self.panes[i].1.clone());
        }
    }
    /// Goes to a row, wherever it is.
    fn focus_row(&mut self, f: Row) {
        if let Some(i) = self.panes.iter().position(|p| p.1.contains(&f)) {
            self.show_pane(i);
            self.focus = self.rows.iter().position(|x| *x == f).unwrap_or(0);
        }
    }
    /// The places offered for the comments.
    fn comment_places(&self) -> &'static [Comments] {
        match (self.mode, self.class) {
            (Mode::Print, _) => &[Comments::No, Comments::Margin, Comments::End, Comments::Only],
            (_, Class::Text) => &[Comments::No, Comments::Notes, Comments::Margin, Comments::End],
            _ => &[Comments::No, Comments::Notes],
        }
    }
    /// These have too many options, or too long, to be all in sight.
    fn drops(f: Row) -> bool {
        matches!(f, Row::Content | Row::Sides | Row::Fit | Row::Tray | Row::Comments | Row::Images | Row::Poster | Row::Panel | Row::Zoom | Row::Arrangement)
    }
    fn field(&mut self, k: u8) -> Option<&mut TextField> {
        match k {
            0 => Some(&mut self.page_range),
            1 => Some(&mut self.title),
            2 => Some(&mut self.author),
            3 => Some(&mut self.subject),
            4 => Some(&mut self.keywords),
            5 => Some(&mut self.open_at),
            6 => Some(&mut self.watermark),
            KEYS..=10 => Some(&mut self.keys[(k - KEYS) as usize]),
            _ => None,
        }
    }
    fn field_of(f: Row) -> Option<u8> {
        match f {
            Row::Pages => Some(0),
            Row::Title => Some(1),
            Row::Author => Some(2),
            Row::Subject => Some(3),
            Row::Keywords => Some(4),
            Row::OpenAt => Some(5),
            Row::Watermark => Some(6),
            Row::OpenKey => Some(KEYS),
            Row::OpenAgain => Some(KEYS + 1),
            Row::OwnerKey => Some(KEYS + 2),
            Row::OwnerAgain => Some(KEYS + 3),
            _ => None,
        }
    }
    fn row(&self) -> Row {
        self.rows[self.focus.min(self.rows.len() - 1)]
    }
    fn scope_name(&self, a: Scope) -> &'static str {
        match (a, self.class) {
            (Scope::All, _) => "Todas",
            (Scope::Current, Class::Slides) if !self.drawing => "La que se ve",
            (Scope::Current, _) => "La actual",
            (Scope::Selection, _) => "Lo elegido",
            (Scope::PageRange, _) => "Estas:",
        }
    }
    /// Options of a pick-one row, and the chosen one.
    fn options(&self, f: Row) -> Option<(Vec<String>, usize)> {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        Some(match f {
            Row::What => (v(&[if self.group.len() > 1 { "Hojas elegidas" } else { "Hoja activa" }, "Selección", "Todo el libro"]), self.what as usize),
            Row::Content => (
                CONTENTS
                    .iter()
                    .map(|c| match c {
                        Content::Pages => crate::lang::tr("Diapositivas").to_string(),
                        Content::Notes => crate::lang::tr("Diapositivas con notas").to_string(),
                        Content::Booklet(3) => crate::lang::tr("Documento: 3 por página, con renglones").to_string(),
                        Content::Booklet(n) => trf!("Documento: {} por página", n),
                        Content::Outline => crate::lang::tr("Esquema").to_string(),
                    })
                    .collect(),
                CONTENTS.iter().position(|c| *c == self.content).unwrap_or(0),
            ),
            Row::Subset => (
                v(&["Todas", "Impares", "Pares"]),
                match self.odd {
                    None => 0,
                    Some(true) => 1,
                    Some(false) => 2,
                },
            ),
            Row::Comments => {
                let places = self.comment_places();
                let name = |c: &Comments| match c {
                    Comments::No => "No",
                    Comments::Notes => "Como notas del PDF",
                    Comments::Margin => "En el margen",
                    Comments::End => "Al final del documento",
                    Comments::Only => "Solo los comentarios",
                };
                (places.iter().map(|c| name(c).to_string()).collect(), places.iter().position(|c| *c == self.comments).unwrap_or(0))
            }
            Row::Panel => (v(&PANELS.map(|p| p.1)), self.panel),
            Row::Zoom => (
                ZOOMS.iter().map(|z| match z {
                    pdf::Zoom::Reader => crate::lang::tr("El del lector").to_string(),
                    pdf::Zoom::Page => crate::lang::tr("La página entera").to_string(),
                    pdf::Zoom::Width => crate::lang::tr("El ancho de la página").to_string(),
                    pdf::Zoom::Percent(k) => crate::regional::percent(k),
                }).collect(),
                self.zoom,
            ),
            Row::Arrangement => (v(&ARRANGEMENTS.map(|a| a.1)), self.arrangement),
            Row::MayPrint => (v(&["No", "En baja calidad", "Sí"]), self.may_print as usize),
            Row::Pages => (self.scopes.iter().map(|a| self.scope_name(*a).to_string()).collect(), self.scopes.iter().position(|a| *a == self.scope).unwrap_or(0)),
            Row::Sides => (
                v(&["Una cara", "Doble cara, por el borde largo", "Doble cara, por el borde corto", "Solo los anversos", "Solo los reversos"]),
                match self.by_hand {
                    None => self.faces as usize,
                    Some(true) => 3,
                    Some(false) => 4,
                },
            ),
            Row::Orientation => (v(&[crate::lang::trc("papel", "Vertical"), crate::lang::trc("papel", "Horizontal")]), self.landscape as usize),
            Row::Paper => (Paper::ALL.iter().map(|p| p.name().to_string()).collect(), Paper::ALL.iter().position(|p| *p == self.paper).unwrap_or(0)),
            Row::Fit if self.class != Class::Sheet => {
                let mut all = v(&["Ajustar al papel", "Tamaño real"]);
                all.extend(SCALES.map(|n| crate::regional::percent(n)));
                let now = match self.scale {
                    0 => 0,
                    n => SCALES.iter().position(|x| *x == n).map_or(1, |i| i + 2),
                };
                (all, now)
            }
            Row::Fit => {
                let p = self.workbook.as_ref().and_then(|w| w.0.sheets.get(if self.what == 2 { 0 } else { w.2 }).map(|h| (h.print.fit, h.print.scale)));
                let mut v = v(&["Tamaño real", "Ajustar las columnas a una página", "Ajustar la hoja a una página"]);
                let own = v.len() + SCALES.len();
                v.extend(SCALES.map(|n| crate::regional::percent(n)));
                let looks: Vec<_> = self.workbook.iter().flat_map(|w| w.0.sheets.iter().enumerate()).filter(|(i, _)| self.what == 2 || self.what == 0 && self.group.contains(i)).map(|(_, h)| (h.print.fit, h.print.scale)).collect();
                let several = looks.windows(2).any(|p| p[0] != p[1]);
                let now = match p {
                    // Until one is chosen for all of them.
                    _ if several => {
                        v.push(crate::lang::tr("La de cada hoja").into());
                        own
                    }
                    Some((Some((1, 0)), _)) => 1,
                    Some((Some((1, 1)), _)) => 2,
                    Some((None, 1.)) | None => 0,
                    // Something else that the sheet has: it is seen, and stays until another is chosen.
                    Some((None, k)) if SCALES.iter().any(|n| (k * 100. - *n as f32).abs() < 0.01) => 3 + SCALES.iter().position(|n| (k * 100. - *n as f32).abs() < 0.01).unwrap_or(0),
                    Some((fit, scale)) => {
                        v.push(if fit.is_some() { crate::lang::tr("Ajustar a páginas").into() } else { crate::regional::percent((scale * 100.).round()) });
                        own
                    }
                };
                (v, now)
            }
            Row::Tray => (std::iter::once(crate::lang::tr("Automática").to_string()).chain(self.trays.iter().map(|t| t.name.clone())).collect(), self.tray),
            Row::PerSheet => {
                let mut v: Vec<String> = PER_SHEET.iter().map(u8::to_string).collect();
                v.push("Folleto".into());
                (v, if self.brochure { PER_SHEET.len() } else { PER_SHEET.iter().position(|n| *n == self.per_sheet).unwrap_or(0) })
            }
            Row::Poster => {
                let mut v = vec![crate::lang::tr("No").to_string(), crate::lang::tr("A su tamaño").to_string()];
                v.extend((2..=WIDEST).map(|n| trf!("{} hojas a lo ancho", n)));
                (v, self.poster.map_or(0, |p| if p.wide == 0 { 1 } else { p.wide as usize }))
            }
            Row::Overlap => (OVERLAPS.iter().map(|n| format!("{n} mm")).collect(), self.poster.and_then(|p| OVERLAPS.iter().position(|n| *n == p.overlap)).unwrap_or(0)),
            // Without greys: black letters and lines, and white fills.
            Row::Grey => (v(&["Con sus colores", "Escala de grises", "Blanco y negro"]), if self.ink { 2 } else { self.grey as usize }),
            Row::Images => (QUALITIES.iter().map(|c| c.map_or("Sin pérdidas".into(), |q| format!("JPEG {}", crate::regional::percent(q)))).collect(), self.quality),
            Row::Resolution => (RESOLUTIONS.iter().map(|d| trf!("{} ppp", d)).collect(), RESOLUTIONS.iter().position(|d| *d == self.dpi).unwrap_or(1)),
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
                self.content = CONTENTS[i];
                // Notes pages and handouts are portrait A4; slides are landscape.
                self.landscape = i == 0 && self.natural;
            }
            Row::Pages => self.scope = self.scopes[i],
            Row::Sides => {
                self.faces = [Sides::OneCell, Sides::LongEdge, Sides::ShortEdge, Sides::OneCell, Sides::OneCell][i];
                self.by_hand = [None, None, None, Some(true), Some(false)][i];
            }
            Row::Subset => self.odd = [None, Some(true), Some(false)][i],
            Row::Comments => self.comments = self.comment_places()[i],
            Row::MayPrint => self.may_print = i as u8,
            Row::Orientation => self.landscape = i == 1,
            Row::Paper => self.paper = Paper::ALL[i],
            Row::Fit if self.class != Class::Sheet => {
                self.scale = match i {
                    0 => 0,
                    1 => 100,
                    _ => SCALES[i - 2],
                };
                if i > 0 {
                    // Several on a sheet, or one on several, have their own size.
                    self.set_poster(None);
                    if self.brochure {
                        self.faces = Sides::OneCell;
                    }
                    (self.per_sheet, self.brochure) = (1, false);
                }
            }
            Row::Fit => {}
            Row::Tray => self.tray = i,
            Row::PerSheet => {
                let was = self.brochure;
                self.brochure = i == PER_SHEET.len();
                self.per_sheet = PER_SHEET.get(i).copied().unwrap_or(1);
                if i > 0 {
                    self.set_poster(None);
                    self.scale = 0;
                }
                // A brochure is folded: both sides, turned by the short edge.
                if self.brochure && !was {
                    (self.faces, self.by_hand) = (Sides::ShortEdge, None);
                } else if was && !self.brochure {
                    self.faces = Sides::OneCell;
                }
            }
            Row::Poster => {
                let was = self.poster.unwrap_or(Poster { wide: 0, overlap: 10, marks: true });
                self.set_poster(i.checked_sub(1).map(|n| Poster { wide: if n == 0 { 0 } else { n as u8 + 1 }, ..was }));
                if i > 0 {
                    // One piece per sheet, on one side.
                    (self.per_sheet, self.brochure, self.faces, self.by_hand) = (1, false, Sides::OneCell, None);
                    self.scale = 0;
                }
            }
            Row::Overlap => {
                if let Some(p) = &mut self.poster {
                    p.overlap = OVERLAPS[i];
                }
            }
            Row::Grey => (self.grey, self.ink) = (i == 1, i == 2),
            Row::Images => self.quality = i,
            Row::Panel => self.panel = i,
            Row::Zoom => self.zoom = i,
            Row::Arrangement => self.arrangement = i,
            Row::Resolution => self.dpi = RESOLUTIONS[i],
            _ => {}
        }
        if matches!(f, Row::Orientation | Row::Paper | Row::Fit) {
            self.lay_out(f, i);
        }
        !matches!(f, Row::Images | Row::Resolution | Row::MayPrint | Row::Tray | Row::Panel | Row::Zoom | Row::Arrangement)
    }
    /// The cells of a workbook are shared out again for the paper chosen here: only for this
    /// time, the sheets of the document stay as they were.
    fn lay_out(&mut self, f: Row, i: usize) {
        let (landscape, paper) = (self.landscape, self.paper.sizes());
        let Some((w, ..)) = self.workbook.as_mut() else { return };
        for h in &mut w.sheets {
            let p = &mut Arc::make_mut(h).print;
            match f {
                Row::Fit if i < 3 => (p.fit, p.scale) = ([None, Some((1, 0)), Some((1, 1))][i], 1.),
                Row::Fit => {
                    if let Some(n) = SCALES.get(i - 3) {
                        (p.fit, p.scale) = (None, *n as f32 / 100.);
                    }
                }
                Row::Paper => p.paper = if p.paper.0 > p.paper.1 { (paper.1, paper.0) } else { paper },
                _ => p.paper = if landscape == (p.paper.0 > p.paper.1) { p.paper } else { (p.paper.1, p.paper.0) },
            }
        }
    }
    /// The row of the trays is only there when there is something to choose.
    fn set_trays(&mut self, v: Vec<Tray>) {
        (self.trays, self.tray) = (v, 0);
        let row = self.row();
        for rows in self.panes.iter_mut().map(|p| &mut p.1).chain([&mut self.rows]) {
            rows.retain(|f| *f != Row::Tray);
            if let Some(i) = rows.iter().position(|f| *f == Row::Paper).filter(|_| !self.trays.is_empty()) {
                rows.insert(i + 1, Row::Tray);
            }
        }
        self.focus = self.rows.iter().position(|f| *f == row).unwrap_or(0);
    }
    /// The row of the overlap is only there with a poster.
    fn set_poster(&mut self, p: Option<Poster>) {
        self.poster = p;
        let row = self.row();
        for rows in self.panes.iter_mut().map(|p| &mut p.1).chain([&mut self.rows]) {
            rows.retain(|f| *f != Row::Overlap);
            if let Some(i) = rows.iter().position(|f| *f == Row::Poster).filter(|_| p.is_some()) {
                rows.insert(i + 1, Row::Overlap);
            }
        }
        self.focus = self.rows.iter().position(|f| *f == row).unwrap_or(0);
    }
    fn mark(&mut self, f: Row) -> Option<&mut bool> {
        match f {
            Row::Bookmarks => Some(&mut self.bookmarks),
            Row::Links => Some(&mut self.links),
            Row::Reverse => Some(&mut self.reverse),
            Row::Archive => Some(&mut self.archive),
            Row::Tagged => Some(&mut self.tagged),
            Row::Forms => Some(&mut self.forms),
            Row::Hidden => Some(&mut self.hidden),
            Row::Caption => Some(&mut self.caption),
            Row::FullScreen => Some(&mut self.full_screen),
            Row::NoMenu => Some(&mut self.window[0]),
            Row::NoTools => Some(&mut self.window[1]),
            Row::ShowTitle => Some(&mut self.window[2]),
            Row::Speech => Some(&mut self.speech),
            Row::Transitions => Some(&mut self.transitions),
            Row::ShowIt => Some(&mut self.show_it),
            Row::MayModify => Some(&mut self.may_modify),
            Row::MayAnnotate => Some(&mut self.may_annotate),
            Row::MayCopy => Some(&mut self.may_copy),
            _ => None,
        }
    }
    /// The password and permissions asked for, or what is wrong with them and where.
    fn lock(&self) -> Result<Option<Arc<pdf::lock::Keys>>, (Row, &'static str)> {
        let [open, open2, owner, owner2] = &self.keys;
        if self.mode == Mode::Print || self.keys.iter().all(|k| k.text.is_empty()) {
            return Ok(None);
        }
        if self.archive {
            return Err((Row::OpenKey, "un archivo PDF/A no puede llevar contraseña"));
        }
        if open.text != open2.text {
            return Err((Row::OpenAgain, "las contraseñas no coinciden"));
        }
        if owner.text != owner2.text {
            return Err((Row::OwnerAgain, "las contraseñas no coinciden"));
        }
        if open.text == owner.text {
            return Err((Row::OwnerKey, "la contraseña de permisos tiene que ser otra"));
        }
        use pdf::lock::{Keys, Permissions, Print};
        let password = |k: &TextField| (!k.text.is_empty()).then(|| encryption::Password::take(&mut k.text.clone()));
        let (open, owner) = (password(open), password(owner));
        let may = if owner.is_some() {
            Permissions { print: [Print::No, Print::Draft, Print::Full][self.may_print.min(2) as usize], modify: self.may_modify, annotate: self.may_annotate, copy: self.may_copy }
        } else {
            Permissions::ALL
        };
        Keys::new(open.as_ref(), owner.as_ref(), may).map(|k| Some(Arc::new(k))).map_err(|_| (Row::OpenKey, "la contraseña es demasiado larga o tiene caracteres que no valen"))
    }
    /// The page the PDF opens at, from 0, if it is one it can have.
    fn open_page(&self) -> Option<usize> {
        let s = self.open_at.text.trim();
        let page = if s.is_empty() { 1 } else { s.parse::<usize>().ok().filter(|n| *n > 0)? };
        // Those of a workbook are not counted until it is made.
        let total = self.source_total().and_then(|_| self.selected().ok()).map(|v| v.len());
        total.is_none_or(|n| page <= n.max(1)).then_some(page - 1)
    }
    fn source_total(&self) -> Option<usize> {
        self.font.as_ref().map(|f| f.len())
    }
    /// Its pages are slides, and that is how they are called.
    fn of_slides(&self) -> bool {
        self.class == Class::Slides && !self.drawing
    }
    /// Source pages that come out, or why it is not known.
    fn selected(&self) -> Result<Vec<usize>, String> {
        let v = imposition::parity(self.chosen()?, self.odd);
        match (v.is_empty(), self.odd) {
            (true, Some(true)) if self.of_slides() => Err("no hay diapositivas impares entre las elegidas".into()),
            (true, Some(false)) if self.of_slides() => Err("no hay diapositivas pares entre las elegidas".into()),
            (true, Some(true)) => Err("no hay páginas impares entre las elegidas".into()),
            (true, Some(false)) => Err("no hay páginas pares entre las elegidas".into()),
            _ => Ok(v),
        }
    }
    fn chosen(&self) -> Result<Vec<usize>, String> {
        let n = self.source_total().ok_or("")?;
        match self.scope {
            Scope::All => Ok((0..n).collect()),
            Scope::Current => Ok(vec![self.current.min(n.saturating_sub(1))]),
            Scope::Selection => Ok(self.selected_doc.map_or(vec![], |(a, b)| (a..=b.min(n.saturating_sub(1))).collect())),
            Scope::PageRange if self.numbers.is_empty() => imposition::page_range(&self.page_range.text, n, self.of_slides()),
            // By the number each slide has in the presentation.
            Scope::PageRange => {
                let v = imposition::page_range(&self.page_range.text, self.numbers.last().map_or(0, |i| i + 1), true)?;
                let v: Vec<usize> = v.into_iter().filter_map(|i| self.numbers.binary_search(&i).ok()).collect();
                if v.is_empty() { Err("las diapositivas elegidas están ocultas".into()) } else { Ok(v) }
            }
        }
    }
    /// How the pages go on the paper.
    fn paper_layout(&self) -> Sheets {
        let own = self.content == Content::Pages;
        Sheets {
            per_sheet: self.per_sheet,
            brochure: self.brochure,
            paper: self.paper.sizes(),
            landscape: self.landscape,
            // Notes pages and handouts come out portrait whatever the slides are.
            forced: self.landscape != (self.natural && own),
            // Slides are painted to the edge, where printers do not reach.
            margin: if self.class == Class::Slides && own { 14. } else { 0. },
            reverse: self.reverse,
            duplex: self.faces != Sides::OneCell,
            only: self.by_hand,
            poster: self.poster,
            scale: self.scale,
            ink: self.ink,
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
            Ok(_) if self.mode == Mode::Pdf => {}
            Ok(selected) => {
                let mut source = Source::new(font, self.notes.clone(), self.notes_page.clone(), &self.topics, selected, self.content, self.comments, &mut Fonts::default());
                let sheets = self.paper_layout();
                source.for_paper(&sheets);
                let sides = sheets.sides(source.count());
                self.plan = Some(Arc::new(Plan { generation: self.generation, source, sheets, sides, grey: self.grey || self.ink }));
            }
            Err(e) => self.error = Some(e),
        }
        self.from = self.from.min(self.preview_height);
        self.see(self.sheet);
    }
    /// Goes to a sheet of the preview.
    fn see(&mut self, i: usize) {
        self.sheet = i.min(self.paper_sheets().saturating_sub(1));
    }
    /// The thread leaves the other ones, which are asked for again if they come back.
    fn show(&mut self, a: usize, b: usize) {
        self.shown.set(a, b);
        self.requested.retain(|r| (a..=b).contains(&r.0));
    }
    /// Sides of paper that come out.
    fn paper_sheets(&self) -> usize {
        self.plan.as_ref().map_or(0, |p| p.sides.len())
    }
}

/// Paints one side of the paper with its pages, in the thumbnail thread.
fn thumbnail(p: &Plan, sheet: usize, (w, h): (u32, u32), painter: &mut Painter, f: &mut Fonts) -> Option<Vec<u8>> {
    let mut px = vec![0xFFFFFFu32; w as usize * h as usize];
    let mut page = p.sheets.compose(p.sides.get(sheet)?, &p.source, f);
    let mut l = Canvas::new(&mut px, w as usize, h as usize);
    // The page may be turned with respect to the others.
    let (k, x, y) = imposition::fit((page.width, page.height), [0., 0., w as f32, h as f32]);
    l.push_clip(x, y, page.width * k, page.height * k);
    // Letters of less than a pixel are not painted: a stroke stands for them.
    for c in &mut page.commands {
        if let Command::Text { x, y, size, color, shape, rotation: 0. } = c {
            if *size * k < 1. {
                let mix = |s: u32| ((*color >> s & 255) + 2 * 255) / 3 << s;
                *c = Command::Rect { x: *x, y: *y - *size * 0.5, w: shape.width * *size, h: *size * 0.5, color: mix(16) | mix(8) | mix(0) };
            }
        }
    }
    painter.paint(&mut l, &page.commands, k, x, y);
    l.pop_clip();
    if p.grey {
        render::canvas::greyscale(&mut px);
    }
    let rgb = render::canvas::rgb8(&px);
    render::image_write::png_with(&rgb, w, h, image::ExtendedColorType::Rgb8, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::NoFilter)
}

/// Thread that paints the requested thumbnails, skipping those no longer shown.
fn worker(em: EventSender, current_job: Arc<AtomicU64>, shown: Arc<Seen>) -> Option<Sender<Request>> {
    let (tx, rx) = channel::<Request>();
    let thread = move || {
        let (mut painter, mut f) = (Painter::default(), Fonts::default());
        while let Ok(p) = rx.recv() {
            let mut queue = vec![p];
            queue.extend(rx.try_iter());
            for p in queue {
                if p.plan.generation != current_job.load(Relaxed) || !shown.has(p.sheet) {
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

/// What a row is called.
impl App {
    /// What a row says, with what is chosen in it, and whether it has the keyboard.
    pub(super) fn print_row(&self, i: u8) -> Option<(String, bool)> {
        let d = self.imp.dialog.as_ref()?;
        let f = *d.rows.get(i as usize)?;
        let name = crate::lang::tr(tag(d, f)).to_string();
        let now = d.options(f).and_then(|(v, k)| v.get(k).cloned()).filter(|s| !s.is_empty());
        Some((now.map_or(name.clone(), |s| format!("{name}: {}", crate::lang::tr(&s))), d.focus == i as usize && !self.ring_shown))
    }
}
fn tag(d: &Dialog, f: Row) -> &'static str {
    match f {
        Row::Printer => "Impresora",
        Row::Copies => "Copias",
        Row::What => "Imprimir",
        Row::Content => "Contenido",
        Row::Pages if d.class == Class::Slides && !d.drawing => "Diapositivas",
        Row::Pages => "Páginas",
        Row::Sides => "Caras",
        Row::Orientation => "Orientación",
        Row::Paper => "Papel",
        Row::Fit => "Escala",
        Row::Tray => "Bandeja",
        Row::PerSheet => "Por hoja",
        Row::Poster => "Cartel",
        Row::Overlap => "Solape",
        Row::Images => "Imágenes",
        Row::Resolution => "Resolución",
        Row::Subset => "Incluir",
        Row::Grey => "Color",
        Row::Comments => "Comentarios",
        Row::Bookmarks | Row::Links | Row::Reverse | Row::Archive | Row::Tagged | Row::Forms | Row::Hidden | Row::Caption | Row::MayModify | Row::MayAnnotate | Row::MayCopy | Row::NoMenu | Row::NoTools | Row::ShowTitle | Row::Speech | Row::FullScreen | Row::Transitions | Row::ShowIt => "",
        Row::Watermark => "Marca de agua",
        Row::Panel => "Al abrirlo",
        Row::OpenAt => "En la página",
        Row::Zoom => "Tamaño",
        Row::Arrangement => "Páginas",
        Row::OpenKey => "Clave para abrir",
        Row::OwnerKey => "Clave de permisos",
        Row::OpenAgain | Row::OwnerAgain => "Repetir",
        Row::MayPrint => "Imprimir",
        Row::Keywords => "Palabras clave",
        Row::Title => "Título",
        Row::Author => "Autor",
        Row::Subject => "Asunto",
    }
}
impl App {
    pub(super) fn open_print(&mut self, mode: Mode) {
        let Some(p) = self.tabs.get_mut(self.current) else { return };
        if p.is_loading {
            self.notify("Espera a que termine de leerse");
            return;
        }
        self.load_to_print(mode == Mode::Print);
        self.as_printed();
        let kept = self.imp.remembered.get_or_insert_with(|| crate::settings::current().value(KEPT_KEY).map(Kept::read).unwrap_or_default()).clone();
        let Some(p) = self.tabs.get_mut(self.current) else { return };
        let about = if mode == Mode::Pdf { super::tools::properties::for_pdf(p) } else { Default::default() };
        let (mut topics, mut drawing, mut has_hidden) = (vec![], false, false);
        let (mut numbers, mut shows) = (vec![], vec![]);
        let mut notes_page = presentation::NotesPage::default();
        let mut has_comments = false;
        let (class, font, notes, current, selected_doc, workbook) = match &mut p.view {
            // Slides being edited are drawn now (they are cached), with the notes being typed.
            View::Slides(v) => {
                drawing = v.is_drawing();
                has_hidden = v.shown().len() < v.num();
                let s = extras::slides(v, mode == Mode::Pdf && kept.hidden, false, mode == Mode::Print, &mut self.fonts);
                has_comments = (0..v.num()).any(|i| !v.comments_of(i).is_empty());
                topics = s.topics;
                (numbers, shows) = (s.numbers, s.shows);
                notes_page = s.notes_page;
                (Class::Slides, Some(Arc::new(s.pages) as imposition::Pages), Arc::new(s.notes), s.current, None, None)
            }
            View::Word(v) => {
                let notes = Arc::default();
                (if v.slides.is_some() { Class::Slides } else { Class::Text }, Some(Arc::new(v.pages.clone()) as imposition::Pages), notes, v.current_page(), v.selected_pages(), None)
            }
            View::Sheet(v) => {
                // A merged cell is one cell: it is not a selection to print.
                let one = |r: &::spreadsheet::Range| r.f0 == r.f1 && r.c0 == r.c1 || v.sheet().is_some_and(|h| h.merged_at(r.f0, r.c0) == Some(*r));
                let sel = v.selection().map(|s| s.0).filter(|r| !one(r));
                (Class::Sheet, None, Arc::default(), 0, None, Some((v.workbook.clone(), p.editor.is_some(), v.idx, sel)))
            }
            _ => return,
        };
        let has_speech = class == Class::Slides && !drawing && notes.iter().any(|n: &presentation::Notes| !n.text.trim().is_empty());
        let has_forms = mode == Mode::Pdf && class == Class::Text && extras::has_forms(&self.tabs[self.current]);
        let p = &self.tabs[self.current];
        let title = match about.title.trim() {
            "" => p.title.rsplit_once('.').map_or(p.title.as_str(), |x| x.0).to_string(),
            t => t.to_string(),
        };
        let (tab, path, edited) = (p.id, p.path.clone(), matches!(&p.view, View::Word(v) if v.is_editing()));
        self.imp.next += 1;
        let stamp = self.imp.next;
        let mut rows = vec![];
        if mode == Mode::Print {
            rows.extend([Row::Printer, Row::Copies]);
        }
        match class {
            Class::Sheet => rows.push(Row::What),
            Class::Slides if !drawing => rows.push(Row::Content),
            _ => {}
        }
        rows.extend([Row::Pages, Row::Subset]);
        if has_hidden {
            rows.push(Row::Hidden);
        }
        let panes = if mode == Mode::Print {
            if class == Class::Text {
                rows.push(Row::Comments);
            }
            rows.extend([Row::Sides, Row::Orientation, Row::Paper]);
            rows.extend([Row::Fit, Row::PerSheet]);
            // The cells of a sheet are shared out by themselves.
            if class != Class::Sheet {
                rows.push(Row::Poster);
            }
            // Not in a drawing: the strip would change its scale on paper.
            if class == Class::Slides && !drawing {
                rows.push(Row::Caption);
            }
            rows.extend([Row::Grey, Row::Reverse]);
            vec![("", rows)]
        } else {
            if class == Class::Sheet {
                rows.push(Row::Fit);
            }
            rows.extend([Row::Images, Row::Resolution]);
            if class != Class::Slides || has_comments {
                rows.push(Row::Comments);
            }
            if has_speech {
                rows.push(Row::Speech);
            }
            rows.extend([Row::Bookmarks, Row::Links, Row::Archive, Row::Tagged]);
            if has_forms {
                rows.push(Row::Forms);
            } else if class == Class::Text && !edited {
                // Whether it has fields is known by reading the file, meanwhile.
                extras::look_for_forms(path.clone(), self.sender.clone(), stamp);
            }
            rows.push(Row::Watermark);
            let general = crate::lang::trc("ficha", "General");
            let mut view = vec![Row::Panel, Row::OpenAt, Row::Zoom, Row::Arrangement, Row::ShowTitle, Row::NoMenu, Row::NoTools, Row::FullScreen, Row::ShowIt];
            if !shows.is_empty() {
                view.insert(view.len() - 1, Row::Transitions);
            }
            vec![
                (general, rows),
                ("Vista", view),
                ("Metadatos", vec![Row::Title, Row::Author, Row::Subject, Row::Keywords]),
                ("Seguridad", vec![Row::OpenKey, Row::OpenAgain, Row::OwnerKey, Row::OwnerAgain, Row::MayPrint, Row::MayModify, Row::MayAnnotate, Row::MayCopy]),
            ]
        };
        let scopes = match class {
            Class::Text if selected_doc.is_some() => vec![Scope::All, Scope::Current, Scope::Selection, Scope::PageRange],
            Class::Text | Class::Slides => vec![Scope::All, Scope::Current, Scope::PageRange],
            Class::Sheet => vec![Scope::All, Scope::PageRange],
        };
        let first_line = font.as_ref().and_then(|f| f.size(0));
        let natural = first_line.is_some_and(|(w, h)| w > h);
        let group = match self.view() {
            Some(View::Sheet(v)) => v.chosen_sheets().into_iter().collect::<std::collections::BTreeSet<_>>().into_iter().collect(),
            _ => vec![],
        };
        // The rest are often lists behind it: an invoice does not go out with all the customers.
        let has_area = matches!(self.view(), Some(View::Sheet(v)) if !v.workbook.print_area(v.idx).0.is_empty());
        let mut d = Dialog {
            mode,
            class,
            tab,
            stamp,
            rows: panes[0].1.clone(),
            panes,
            pane: 0,
            focus: 0,
            drawing,
            printers: None,
            printer: 0,
            trays: vec![],
            tray: 0,
            copies: 1,
            typed_copies: false,
            interleaved: true,
            // Printing: the sheet in view; exporting: the whole workbook, unless the sheet says what is printed of it.
            what: if mode == Mode::Print || group.len() > 1 || has_area { 0 } else { 2 },
            content: Content::Pages,
            scopes,
            scope: Scope::All,
            page_range: TextField::default(),
            odd: None,
            faces: Sides::OneCell,
            by_hand: None,
            brochure: false,
            grey: false,
            ink: false,
            reverse: false,
            landscape: natural,
            natural,
            paper: first_line.map_or(Paper::A4, |(w, h)| Paper::from_size(w, h)),
            per_sheet: 1,
            poster: None,
            scale: 0,
            quality: kept.quality,
            dpi: kept.dpi,
            bookmarks: kept.bookmarks,
            links: kept.links,
            comments: Comments::No,
            archive: kept.archive,
            tagged: kept.tagged,
            // Like LibreOffice: on when the document has fields.
            forms: has_forms,
            hidden: mode == Mode::Pdf && kept.hidden,
            caption: false,
            may_print: kept.may[0],
            may_modify: kept.may[1] == 1,
            may_annotate: kept.may[2] == 1,
            may_copy: kept.may[3] == 1,
            panel: kept.view[0],
            zoom: kept.view[1],
            arrangement: kept.view[2],
            full_screen: kept.full_screen,
            window: kept.window,
            speech: kept.speech,
            show_it: kept.show_it,
            transitions: kept.transitions,
            shows,
            open_at: TextField::new("1"),
            watermark: TextField::default(),
            title: TextField::new(&title),
            author: TextField::new(about.author.trim()),
            subject: TextField::new(about.subject.trim()),
            keywords: TextField::new(about.words.trim()),
            keys: Default::default(),
            font,
            sheets: vec![],
            notes,
            notes_page,
            topics: Arc::new(topics),
            current,
            numbers,
            selected_doc,
            workbook,
            group,
            // Unique across dialogs: late results from a closed one are ignored.
            requested_pages: stamp << 20,
            outline: None,
            error: None,
            plan: None,
            generation: stamp << 20,
            current_job: Arc::new(AtomicU64::new(stamp << 20)),
            worker: None,
            shown: Default::default(),
            finished: HashMap::new(),
            requested: HashSet::new(),
            from: 0.,
            preview_height: 0.,
            many: false,
            sheet: 0,
            near: None,
            seen: [0.; 4],
            preview_x: 0.,
            top: 0,
            shown_focus: 0,
        };
        if mode == Mode::Pdf && d.comment_places().contains(&kept.comments) {
            d.comments = kept.comments;
        }
        // What was noted on a PDF goes on in the one made of it.
        if mode == Mode::Pdf && has_comments && crate::formats::pdf(&self.tabs[self.current].path) {
            d.comments = Comments::Notes;
        }
        let em = self.sender.clone();
        if mode == Mode::Print {
            let prog = self.imp.programs.clone();
            let e = em.clone();
            std::thread::spawn(move || e(Event::Printer(Warning::Printers(stamp, prog.printers()))));
            d.worker = worker(em.clone(), d.current_job.clone(), d.shown.clone());
            self.request_pages(&mut d);
        } else if class == Class::Text && !edited && (d.bookmarks || d.links) {
            // Headings are found while the user picks options.
            std::thread::spawn(move || {
                let r = catch_unwind(AssertUnwindSafe(|| std::fs::read(&path).map_err(ooxml::why_not_read).and_then(super::outline::from_file)));
                em(Event::Printer(Warning::Outline(stamp, r.ok().and_then(Result::ok).unwrap_or_default())));
            });
        }
        d.redo();
        (self.menu, self.help, self.focus) = (None, None, None);
        self.imp.dialog = Some(Box::new(d));
    }
    /// Asked apart and only for the printer in sight: some take their time to answer.
    fn request_trays(&self) {
        let Some(d) = self.imp.dialog.as_ref() else { return };
        let Some(name) = d.printer_name().map(str::to_string) else { return };
        let (stamp, em, prog) = (d.stamp, self.sender.clone(), self.imp.programs.clone());
        std::thread::spawn(move || {
            let v = prog.trays(&name);
            em(Event::Printer(Warning::Trays(stamp, name, v)));
        });
    }
    /// For a workbook, preview pages are built in another thread.
    fn request_pages(&self, d: &mut Dialog) {
        let Some((workbook, edited, idx, sel)) = d.workbook.clone() else { return };
        d.requested_pages += 1;
        d.font = None;
        let (n, em, file) = (d.requested_pages, self.sender.clone(), self.tabs.get(self.current).map(|p| p.title.clone()).unwrap_or_default());
        let sheets: Vec<usize> = match d.what {
            2 => (0..workbook.sheets.len()).filter(|i| !workbook.sheets[*i].hidden).collect(),
            0 if !d.group.is_empty() => d.group.clone(),
            _ => vec![idx],
        };
        let only = if d.what == 1 { sel } else { None };
        std::thread::spawn(move || {
            let names: Vec<String> = workbook.sheets.iter().map(|h| h.name.clone()).collect();
            let r = catch_unwind(AssertUnwindSafe(|| SheetPages::new(workbook, edited, &sheets, &file, &AtomicBool::new(false), only)));
            let (p, h): (imposition::Pages, _) = match r {
                Ok(p) => {
                    let h = p.first.iter().filter_map(|(i, k)| Some((names.get(*i)?.clone(), *k))).collect();
                    (Arc::new(p), h)
                }
                Err(_) => (Arc::new(Vec::<Page>::new()), vec![]),
            };
            em(Event::Printer(Warning::Pages(n, p, h)));
        });
    }
    pub(super) fn print_notice(&mut self, a: Warning) -> Option<WindowCommand> {
        if let Warning::Printed(id, r) = a {
            return self.printed(id, r);
        }
        self.dialog_notice(a);
        None
    }
    /// A job ended.
    fn printed(&mut self, id: u64, r: Result<Done, String>) -> Option<WindowCommand> {
        let printed = matches!(&r, Ok((_, _, Sent::Printer(..))));
        // Before anything is opened: the tab may have gone, or be about to.
        if let Some(p) = self.tabs.iter_mut().find(|p| p.id == id) {
            (p.conversion, p.printing) = (None, false);
        }
        let stopped = self.print_stopped(id);
        let note = match r {
            Ok((f, _, Sent::Refused(why))) => {
                // Without a tab there is nobody to print it for.
                let of = if stopped { u64::MAX } else { id };
                if self.password_printed(of, &f) {
                    match crate::outside::open(f.as_os_str()) {
                        Ok(()) => trf!("La impresora no lo admite ({}): se abre en el visor de PDF", crate::lang::message(&why)),
                        Err(_) => trf!("No se ha impreso: {}", why),
                    }
                } else {
                    trf!("No se ha impreso: {}", why)
                }
            }
            Ok((_, cut, Sent::Printer(imp, work))) => {
                let rest = if cut { super::paper::CUT } else { "" };
                let t = if work.is_empty() { String::new() } else { trf!(" (trabajo {})", work) };
                trf!("Enviado a {}{}{}", imp, t, crate::lang::tr(rest))
            }
            Ok(_) => "Enviado a la impresora".into(),
            Err(e) => trf!("No se ha impreso: {}", e),
        };
        if let Some(p) = self.tabs.iter_mut().find(|p| p.id == id) {
            p.note = Some(note);
        }
        self.print_ended(id, printed)
    }
    #[cfg(test)]
    pub(super) fn print_focus_password(&mut self) {
        self.imp.dialog.as_mut().unwrap().focus_row(Row::OpenKey);
    }
    fn dialog_notice(&mut self, a: Warning) {
        let Some(d) = self.imp.dialog.as_mut() else { return };
        match a {
            Warning::Printers(s, i) if s == d.stamp => {
                // The one used last time, or the system's.
                d.printer = self.imp.printer.as_ref().and_then(|n| i.list.iter().position(|p| p.name == *n)).unwrap_or(0);
                d.printers = Some(i);
                self.request_trays();
            }
            Warning::Trays(s, name, v) if s == d.stamp && d.printer_name() == Some(name.as_str()) => d.set_trays(v),
            Warning::Pages(n, p, h) if n == d.requested_pages => {
                if d.class == Class::Sheet && d.font.is_none() {
                    if let Some((w, h)) = p.size(0) {
                        (d.natural, d.landscape, d.paper) = (w > h, w > h, Paper::from_size(w, h));
                    }
                    (d.font, d.sheets) = (Some(p), h);
                    d.redo();
                }
            }
            Warning::Outline(s, e) if s == d.stamp => d.outline = Some(e),
            Warning::Forms(s, true) if s == d.stamp => d.offer_forms(),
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
            c.put(&s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(300).collect::<String>());
            if f == Row::Pages {
                d.scope = Scope::PageRange;
                d.redo();
            }
            d.error = d.error.take().filter(|_| f == Row::Pages);
        }
        true
    }
    pub(super) fn print_wheel(&mut self, dy: f64) {
        let Some(d) = self.imp.dialog.as_mut() else { return };
        let options = d.mode == Mode::Pdf || self.mouse.0 < d.preview_x;
        if options {
            // Painting keeps it within what there is.
            d.top = (d.top as i64 + self.wheel.rows(("print", 0), dy, 1)).max(0) as usize;
        } else if d.many {
            d.from = (d.from + dy as f32 * 0.6).clamp(0., d.preview_height.max(0.));
        } else if let Some((_, y)) = &mut d.near {
            *y = (*y + dy as f32 * 0.6 / d.seen[3].max(1.)).clamp(0., 1.);
        } else {
            let i = d.sheet as i64 + self.wheel.rows(("print", 1), dy, 1).signum();
            d.see(i.max(0) as usize);
        }
    }
    fn close_print(&mut self) {
        if let Some(d) = self.imp.dialog.take() {
            if d.mode == Mode::Pdf {
                self.imp.remembered = Some(d.kept());
            }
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
                    if d.class == Class::Sheet && (row == Row::What && d.what != before || matches!(row, Row::Orientation | Row::Paper | Row::Fit)) {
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
                if matches!(row, Row::Hidden | Row::Caption) {
                    self.reread_slides();
                    return None;
                }
                if matches!(row, Row::Reverse) {
                    d.redo();
                }
            }
            Press::Pane(i) => d.show_pane(i as usize),
            Press::RowMenu(f) => {
                let row = *d.rows.get(f as usize)?;
                d.focus = f as usize;
                let (v, now) = d.options(row)?;
                let v = v.into_iter().enumerate().map(|(k, s)| bar::op(format!("{}{}", if k == now { "✓ " } else { "     " }, crate::lang::tr(&s)), "", Action::PrintDialog(Press::Choice(f, k as u8)))).collect();
                let c = self.areas.iter().find(|z| z.1 == Action::PrintDialog(p)).map(|z| z.0)?;
                self.open_menu(c[0], c[1] + c[3] + 1., v);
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
                            d.set_trays(vec![]);
                            self.request_trays();
                        }
                    }
                    _ => {}
                }
            }
            Press::Interleaved => d.interleaved = !d.interleaved,
            Press::Marks => {
                if let Some(p) = &mut d.poster {
                    p.marks = !p.marks;
                }
                d.redo();
            }
            Press::Sheet(i) => {
                (d.many, d.near) = (false, None);
                d.see(i);
            }
            Press::Many => (d.many, d.near) = (!d.many, None),
            Press::Nearer => {
                let [x, y, w, h] = d.seen;
                let (mx, my) = self.mouse;
                d.near = d.near.is_none().then_some((((mx - x) / w.max(1.)).clamp(0., 1.), ((my - y) / h.max(1.)).clamp(0., 1.)));
            }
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
                d.focus_row(Row::Pages);
                return None;
            }
        }
        let lock = match self.imp.dialog.as_ref()?.lock() {
            Ok(k) => k,
            Err((f, e)) => {
                let d = self.imp.dialog.as_mut()?;
                d.error = Some(e.into());
                d.focus_row(f);
                return None;
            }
        };
        // The page it opens at is one of those that go.
        let d = self.imp.dialog.as_ref()?;
        if d.mode == Mode::Pdf && d.open_page().is_none() {
            let d = self.imp.dialog.as_mut()?;
            d.error = Some("la página en la que se abre tiene que ser una de las que salen".into());
            d.focus_row(Row::OpenAt);
            return None;
        }
        let mark = std::mem::take(&mut self.imp.dialog.as_mut()?.watermark.text);
        let mark = Some(mark.trim()).filter(|m| !m.is_empty()).map(|m| {
            let face = self.fonts.find("Carlito", true, false);
            self.fonts.shape_text(&face, m)
        });
        let d = self.imp.dialog.as_ref()?;
        let printer = d.printer_name().map(str::to_string);
        let target = match (d.mode, printer) {
            (Mode::Pdf, _) => Target::Visor,
            (Mode::Print, Some(imp)) if !visor => Target::Printer(
                Submission {
                    printer: imp,
                    copies: d.copies,
                    interleaved: d.interleaved,
                    faces: d.faces,
                    paper: d.paper,
                    tray: d.tray.checked_sub(1).and_then(|i| d.trays.get(i)).map(|t| t.id.clone()),
                    grey: d.grey || d.ink,
                    title: self.tabs[self.current].title.clone(),
                },
                self.imp.programs.clone(),
            ),
            // No printers (yet): open it in the viewer.
            (Mode::Print, _) => Target::Visor,
        };
        let (tagged, forms) = (d.mode == Mode::Pdf && d.tagged, d.mode == Mode::Pdf && d.forms);
        let mut t = self.job_for(d, target)?;
        (t.op.lock, t.op.watermark) = (lock, mark);
        let (mode, tab, kept) = (d.mode, d.tab, d.kept());
        if tagged || forms {
            self.pdf_extras(&mut t, tagged, forms);
        }
        if let Target::Printer(e, _) = &t.target {
            self.imp.printer = Some(e.printer.clone());
        }
        self.close_print();
        if mode == Mode::Pdf {
            let kept = kept.text();
            if crate::settings::current().value(KEPT_KEY) != Some(kept.as_str()) {
                // Not being able to remember it is no reason to bother.
                let _ = crate::settings::change(|a| a.set(KEPT_KEY, kept));
            }
            self.imp.pending = Some((tab, t));
            // Meant for everybody: what would get in their way, while it can still be put right.
            if tagged && self.ask_before_export() {
                return None;
            }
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
                let sheets = match d.what {
                    2 => (0..workbook.sheets.len()).filter(|i| !workbook.sheets[*i].hidden).collect(),
                    0 if !d.group.is_empty() => d.group.clone(),
                    _ => vec![*idx],
                };
                Origin::Workbook { workbook: workbook.clone(), edited: *edited, sheets, only: if d.what == 1 { *sel } else { None } }
            }
            _ => return None,
        };
        let choice = match d.scope {
            Scope::All => Choice::All,
            Scope::PageRange if d.numbers.is_empty() => Choice::PageRange(d.page_range.text.clone()),
            _ => Choice::List(d.chosen().unwrap_or_default()),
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
            Class::Slides => Marks::Slides(d.drawing),
            Class::Text => Marks::Nothing,
        };
        let mut op = pdf::Options::with_title(d.title.text.trim());
        if pdf_ {
            op.author = d.author.text.trim().into();
            op.subject = d.subject.text.trim().into();
            op.keywords = d.keywords.text.trim().into();
            op.created = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().map(|t| t.as_secs());
            op.archive = d.archive;
            op.links = d.links;
            op.view = pdf::View { panel: PANELS[d.panel].0, page: d.open_page().unwrap_or(0), zoom: ZOOMS[d.zoom], arrangement: ARRANGEMENTS[d.arrangement].0, full_screen: d.full_screen, no_menu: d.window[0], no_tools: d.window[1], file_name: !d.window[2] };
            op.show = if d.transitions { d.shows.clone() } else { vec![] };
            op.images = pdf::Images { quality: QUALITIES[d.quality].map_or(pdf::Quality::Lossless, pdf::Quality::Jpeg), dpi: d.dpi };
        }
        op.grey = d.grey || d.ink;
        let sheets = (!pdf_).then(|| d.paper_layout());
        Some(Job { origin, choice, odd: d.odd, content: d.content, notes: d.notes.clone(), notes_page: d.notes_page.clone(), topics: d.topics.clone(), marks, comments: d.comments, bookmarks: pdf_ && d.bookmarks, op, sheets, target, protected: p.password.is_some(), sign: None, redacted: None, show_it: pdf_ && d.show_it, speech: pdf_ && d.speech && d.rows_have(Row::Speech) })
    }

    /// The title, author, subject and keywords in the dialog.
    #[cfg(test)]
    pub(super) fn pdf_metadata(&self) -> [&str; 4] {
        let d = self.imp.dialog.as_ref().unwrap();
        [&d.title.text, &d.author.text, &d.subject.text, &d.keywords.text]
    }
    /// It is not known yet which printers there are: the buttons change with that.
    #[cfg(test)]
    pub(super) fn waits_for_printers(&self) -> bool {
        self.imp.dialog.as_ref().is_some_and(|d| d.mode == Mode::Print && d.printers.is_none())
    }
    /// Whether the first row has the keyboard, or the last one.
    pub(super) fn print_ends(&self, back: bool) -> bool {
        self.imp.dialog.as_ref().is_some_and(|d| d.focus == if back { 0 } else { d.rows.len().saturating_sub(1) })
    }
    /// From the buttons to the first row, or back to the last one.
    pub(super) fn print_from_the(&mut self, back: bool) {
        if let Some(d) = &mut self.imp.dialog {
            d.focus = if back { d.rows.len().saturating_sub(1) } else { 0 };
        }
    }
    pub(super) fn print_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<WindowCommand> {
        let d = self.imp.dialog.as_mut()?;
        let row = d.row();
        let n = d.rows.len();
        match k {
            Key::Esc => self.close_print(),
            Key::Enter => return self.accept_print(false),
            Key::Tab | Key::PageDown | Key::PageUp if m.ctrl && d.panes.len() > 1 => {
                let n = d.panes.len();
                let back = m.shift || k == Key::PageUp;
                d.show_pane((d.pane + if back { n - 1 } else { 1 }) % n);
            }
            Key::Tab if m.shift => d.focus = (d.focus + n - 1) % n,
            Key::Tab | Key::Down => d.focus = (d.focus + 1) % n,
            Key::Up => d.focus = (d.focus + n - 1) % n,
            Key::PageDown if d.many => d.from = (d.from + 300.).min(d.preview_height),
            Key::PageUp if d.many => d.from = (d.from - 300.).max(0.),
            Key::PageDown => d.see(d.sheet + 1),
            Key::PageUp => d.see(d.sheet.saturating_sub(1)),
            Key::Char('v') if m.ctrl => return Some(WindowCommand::Paste),
            _ => {
                // On the pages row, arrows change the option and typing goes to the range.
                let to_field = match row {
                    Row::Title | Row::Author | Row::Subject | Row::Keywords | Row::Watermark | Row::OpenAt | Row::OpenKey | Row::OpenAgain | Row::OwnerKey | Row::OwnerAgain => true,
                    Row::Pages => !m.ctrl && (matches!(k, Key::Backspace | Key::Delete | Key::Home | Key::End) || text.is_some_and(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | ',' | ';' | ' ')))),
                    _ => false,
                };
                if let Some(c) = Dialog::field_of(row).filter(|_| to_field) {
                    let f = d.field(c)?;
                    let before = f.text.clone();
                    f.key(k, m, text);
                    if c >= KEYS || row == Row::OpenAt {
                        d.error = None;
                    }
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
                    (Row::Overlap, Key::Char(' '), _) => return self.click_print(Press::Marks),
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
        o.push(Command::Rect { x, y, w, h: 24., color: if on { t.button } else if over { t.over } else { t.field } });
        o.extend(render::frame(x, y, w, 24., 1., if on { t.button } else { t.line }));
        if on && focus {
            o.extend(render::frame(x - 2., y - 2., w + 4., 28., 1.5, t.text));
        }
        self.label(o, s, x + 9., y + 12., 13., if on { 0xFFFFFF } else { t.text }, false);
        match (a, s) {
            (Action::PrintDialog(Press::Choice(..)), _) => access::check(c, on, true),
            (_, "‹") => access::named(c, "Anterior"),
            (_, "›") => access::named(c, "Siguiente"),
            (_, "−") => access::named(c, "Menos"),
            (_, "+") => access::named(c, "Más"),
            _ => {}
        }
        self.areas.push((c, a));
        w
    }
    pub(super) fn paint_print(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(mut d) = self.imp.dialog.take() else { return };
        let preview = d.mode == Mode::Print;
        let width = if preview { (LEFT_W + PREVIEW_W).min(aw - 16.) } else { LEFT_W.min(aw - 16.) };
        // All the pages of the dialog are as tall as the tallest: it does not jump.
        let (most, tabs) = (d.panes.iter().map(|p| p.1.len()).max().unwrap_or(0), if d.panes.len() > 1 { 34. } else { 0. });
        // With a sheet of paper beside them, as tall as it needs to be read.
        let least = if preview { 780. } else { 0. };
        let height = (58. + tabs + most as f32 * ROW_H + 96.).max(least).min(ah - 16.).max(200.);
        let (x, y) = (((aw - width) / 2.).max(4.).round(), ((ah - height) / 2.).max(4.).round());
        // Modal: nothing outside can be clicked.
        self.areas.push(([0., 0., aw, ah], Action::PrintDialog(Press::Nothing)));
        o.push(Command::Overlay { x: 0., y: 0., w: aw, h: ah, color: 0, alpha: 0.12 });
        o.push(Command::Overlay { x: x + 2., y: y + 3., w: width, h: height, color: 0, alpha: 0.18 });
        o.push(Command::Rect { x, y, w: width, h: height, color: t.bar });
        o.extend(render::frame(x, y, width, height, 1., t.line));
        self.areas.push(([x, y, width, height], Action::PrintDialog(Press::Nothing)));
        let name = if preview { "Imprimir" } else { "Exportar como PDF" };
        self.label(o, name, x + 16., y + 22., 17., t.text, false);
        let face = self.fonts.find("Carlito", false, false);
        let rows: Vec<Row> = d.panes.iter().flat_map(|p| p.1.iter().copied()).collect();
        let label_w = rows.into_iter().map(|f| self.width(tag(&d, f), SIZE, false) + 18.).fold(LABEL_W, f32::max).min(200.);
        let left = if preview { LEFT_W.min(width) } else { width };
        if tabs > 0. {
            let mut xx = x + 16.;
            for (i, (s, _)) in d.panes.iter().enumerate() {
                let w = self.width(s, SIZE, false) + 24.;
                let c = [xx, y + 44., w, 28.];
                if i == d.pane {
                    o.push(Command::Rect { x: c[0], y: c[1], w, h: c[3], color: t.field });
                    o.push(Command::Rect { x: c[0], y: c[1] + c[3] - 2., w, h: 2., color: t.accent });
                } else if inside(c, self.mouse.0, self.mouse.1) {
                    o.push(Command::Rect { x: c[0], y: c[1], w, h: c[3], color: t.over });
                }
                self.label(o, s, xx + 12., c[1] + 14., SIZE, t.text, false);
                access::tab(c, i == d.pane);
                self.areas.push((c, Action::PrintDialog(Press::Pane(i as u8))));
                xx += w;
            }
            o.push(Command::Rect { x: x + 12., y: y + 72., w: width - 24., h: 1. / self.e, color: t.line });
        }
        // The notice over the buttons: the rows end where it begins.
        let mut end = y + height - 52.;
        let yb = y + height - 44.;
        let no_printer = preview && d.printers.as_ref().is_some_and(|i| i.list.is_empty());
        let warning = match (&d.error, no_printer) {
            (Some(e), _) if !e.is_empty() => Some((e.clone(), true)),
            _ if d.panes[d.pane].0 == "Seguridad" => Some(("Los permisos se aplican si hay contraseña de permisos.".to_string(), false)),
            (_, true) => Some(("No hay impresoras: puedes abrirlo en el visor de PDF e imprimir desde ahí.".to_string(), false)),
            _ => None,
        };
        if let Some((s, error)) = warning {
            let lines = self.lines(crate::lang::tr(&s), left - 36., 13., 2);
            let more = (lines.len() - 1) as f32 * 15.;
            end = yb - 30. - more;
            if error {
                o.push(Command::Rect { x: x + 12., y: yb - 28. - more, w: left - 24., h: 22. + more, color: t.warning });
            }
            for (i, l) in lines.iter().enumerate() {
                self.raw_clipped(o, l, x + 18., yb - 17. - more + i as f32 * 15., left - 36., 13., t.text);
            }
        }
        // Those that do not fit are reached with the wheel, or with the keyboard.
        let (first_y, n) = (y + 48. + tabs, d.rows.len());
        let fit = (((end - first_y) / ROW_H) as usize).max(1);
        if d.shown_focus != d.focus {
            d.top = d.top.min(d.focus).max((d.focus + 1).saturating_sub(fit));
            d.shown_focus = d.focus;
        }
        d.top = d.top.min(n.saturating_sub(fit));
        if n > fit {
            let h = fit as f32 * ROW_H - 2.;
            let g = (h * fit as f32 / n as f32).max(20.);
            o.push(Command::Rect { x: x + left - 5., y: first_y + d.top as f32 / (n - fit) as f32 * (h - g), w: 4., h: g, color: t.handle });
        }
        for (i, f) in d.rows.clone().into_iter().enumerate().skip(d.top).take(fit) {
            let fy = first_y + (i - d.top) as f32 * ROW_H;
            let focus = d.focus == i && !self.ring_shown;
            if focus {
                o.push(Command::Rect { x: x + 6., y: fy, w: left - 12., h: ROW_H - 2., color: t.over });
                o.push(Command::Rect { x: x + 6., y: fy, w: 3., h: ROW_H - 2., color: t.accent });
            }
            let tag = tag(&d, f);
            self.label(o, tag, x + 16., fy + ROW_H / 2. - 1., SIZE, t.text, false);
            let ox = x + label_w + 8.;
            let oy = fy + 3.;
            let row = i as u8;
            self.areas.push(([x + 6., fy, left - 12., ROW_H - 2.], Action::PrintDialog(Press::Choice(row, u8::MAX))));
            // Those that do not fit beside each other, in a list too.
            let room = left - label_w - 24.;
            let fits = |a: &mut App, v: &[String]| v.iter().map(|s| a.width(s, 13., false) + 22.).sum::<f32>() <= room;
            if let Some((v, sel)) = d.options(f).filter(|(v, _)| Dialog::drops(f) || !matches!(f, Row::Pages | Row::Overlap) && !fits(self, v)) {
                let s = v.get(sel).cloned().unwrap_or_default();
                let c = [ox, oy, (left - label_w - 32.).min(300.), 24.];
                let over = inside(c, self.mouse.0, self.mouse.1);
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if over { t.over } else { t.field } });
                o.extend(render::frame(c[0], c[1], c[2], c[3], 1., if focus { t.accent } else { t.handle }));
                self.clipped(o, &s, c[0] + 8., oy + 12., c[2] - 28., 13., t.text);
                let ax = c[0] + c[2] - 12.;
                o.push(Command::Polygon { points: vec![(ax - 4., oy + 10.), (ax + 4., oy + 10.), (ax, oy + 15.)], color: t.muted });
                access::combo(c);
                self.areas.push((c, Action::PrintDialog(Press::RowMenu(row))));
                continue;
            }
            if let Some((v, sel)) = d.options(f) {
                let mut xx = ox;
                for (j, s) in v.iter().enumerate() {
                    xx += self.pill(o, s, xx, oy, j == sel, focus, Action::PrintDialog(Press::Choice(row, j as u8)), t) + 4.;
                }
                if let (Row::Overlap, Some(p)) = (f, d.poster) {
                    xx += 10.;
                    self.paint_check(o, [xx, oy + 5., 14., 14.], p.marks, t);
                    let w = self.label(o, "Marcas de corte", xx + 20., oy + 12., 13., t.text, false);
                    self.areas.push(([xx - 4., oy, w + 28., 24.], Action::PrintDialog(Press::Marks)));
                }
                if f == Row::Pages {
                    // The range field, right of the last option.
                    let w = (x + left - 16. - xx).max(60.);
                    let c = [xx, oy, w, 24.];
                    o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
                    let active = d.scope == Scope::PageRange;
                    o.extend(render::frame(c[0], c[1], c[2], c[3], 1., if active && focus { t.accent } else { t.handle }));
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
                        Some(i) if i.list.is_empty() => (i.failure.clone().map_or("No hay ninguna impresora".to_string(), |e| trf!("Sin impresoras: {}", crate::lang::message(&e))), None),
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
                    let w = self.width(&s, SIZE, false).min(left - label_w - if any || state.is_some() { 120. } else { 36. });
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
                Row::Bookmarks | Row::Links | Row::Reverse | Row::Archive | Row::Tagged | Row::Forms | Row::Hidden | Row::Caption | Row::MayModify | Row::MayAnnotate | Row::MayCopy | Row::NoMenu | Row::NoTools | Row::ShowTitle | Row::Speech | Row::FullScreen | Row::Transitions | Row::ShowIt => {
                    let s = match (f, d.class) {
                        (Row::Bookmarks, _) if d.drawing => "Marcadores con las páginas",
                        (Row::Bookmarks, Class::Text) => "Marcadores con los títulos",
                        (Row::Bookmarks, Class::Sheet) => "Marcadores con las hojas",
                        (Row::Bookmarks, _) => "Marcadores con las diapositivas",
                        (Row::Links, _) => "Enlaces activos (web e índice)",
                        (Row::Reverse, _) => "Orden inverso",
                        (Row::Archive, _) => "Archivo de larga duración (PDF/A-2b)",
                        (Row::Tagged, _) => "Accesibilidad universal (PDF/UA)",
                        (Row::Forms, _) => "Crear formulario PDF",
                        (Row::Hidden, _) => "Diapositivas ocultas",
                        (Row::Caption, _) => "Nombre, fecha y hora al pie",
                        (Row::FullScreen, _) => "A pantalla completa",
                        (Row::ShowTitle, _) => "El título del documento en la ventana",
                        (Row::NoMenu, _) => "Ocultar el menú del visor",
                        (Row::NoTools, _) => "Ocultar las herramientas del visor",
                        (Row::Speech, _) => "Notas del orador como notas del PDF",
                        (Row::Transitions, _) => "Transiciones y tiempos de las diapositivas",
                        (Row::ShowIt, _) => "Ver el PDF al terminar",
                        (Row::MayModify, _) => "Permitir cambiar el documento",
                        (Row::MayAnnotate, _) => "Permitir comentar y rellenar formularios",
                        _ => "Permitir copiar texto e imágenes",
                    };
                    let on = d.mark(f).is_some_and(|m| *m);
                    self.paint_check(o, [x + 16., oy + 5., 14., 14.], on, t);
                    self.label(o, s, x + 38., oy + 12., SIZE, t.text, false);
                    self.areas.push(([x + 6., fy, left - 12., ROW_H - 2.], Action::PrintDialog(Press::Toggle(row))));
                }
                Row::Title | Row::Author | Row::Subject | Row::Keywords | Row::Watermark | Row::OpenAt | Row::OpenKey | Row::OpenAgain | Row::OwnerKey | Row::OwnerAgain => {
                    let k = Dialog::field_of(f).unwrap_or(1);
                    let c = [ox, oy, left - label_w - 32., 24.];
                    o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
                    o.extend(render::frame(c[0], c[1], c[2], c[3], 1., if focus { t.accent } else { t.handle }));
                    let field = d.field(k).cloned().unwrap_or_default();
                    if k >= KEYS {
                        // Dots, one per character, and not among the fields a click finds text in.
                        let at = |i: usize| field.text.get(..i).map_or(0, |s| s.chars().count()) * '•'.len_utf8();
                        let dots = TextField::at("•".repeat(field.text.chars().count()), at(field.cur), at(field.anchor));
                        if focus {
                            self.compose.secret = true;
                            self.paint_field(o, &dots, [c[0] + 6., c[1] + 1., c[2] - 12., c[3] - 2.], &face, 13., t.text, t);
                        } else {
                            self.raw_clipped(o, &dots.text, c[0] + 6., c[1] + 12., c[2] - 12., 13., t.text);
                        }
                        let mut field = field;
                        encryption::wipe(&mut field.text);
                    } else {
                        self.dialog_field(o, &field, c, focus, FieldId::Print(k), &face, t);
                    }
                    self.areas.push((c, Action::TextField(FieldId::Print(k))));
                }
                _ => {}
            }
        }
        // The buttons at the bottom.
        let primary = match d.mode {
            Mode::Pdf => "Exportar…",
            Mode::Print if no_printer => "Abrir en el visor de PDF",
            Mode::Print => "Imprimir",
        };
        let mut xb = x + 12.;
        let w = self.width(primary, SIZE, true) + 28.;
        o.push(Command::Rect { x: xb, y: yb, w, h: 30., color: t.button });
        self.label(o, primary, xb + 14., yb + 15., SIZE, 0xFFFFFF, false);
        self.areas.push(([xb, yb, w, 30.], Action::PrintDialog(Press::Accept)));
        xb += w + 8.;
        if preview && !no_printer {
            xb += self.button(o, "Abrir en el visor", xb, yb, 30., Action::PrintDialog(Press::Visor), t) + 4.;
        }
        self.dialog_button(o, "Cancelar", xb, yb, false, Action::PrintDialog(Press::Cancel), t);
        if preview && width > left + 120. {
            self.paint_preview_pane(o, &mut d, [x + left, y + 12., width - left - 12., height - 24.], t);
        }
        self.imp.dialog = Some(d);
    }
    /// Thumbnails of the visible paper sheets; missing ones are requested from the thread.
    fn paint_preview_pane(&mut self, o: &mut Vec<Command>, d: &mut Dialog, c: Rect, t: &Theme) {
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.workspace });
        d.preview_x = c[0];
        let n = d.paper_sheets();
        let title = match (&d.plan, d.font.is_some()) {
            (_, false) => crate::lang::tr("Preparando la vista previa…").to_string(),
            (None, _) => crate::lang::tr("Nada que imprimir").to_string(),
            (Some(p), _) => match p.sheets.papers(n) {
                1 if n == 1 => crate::lang::tr("1 hoja de papel").to_string(),
                h if h == n => trf!("{} hojas de papel", n),
                1 => crate::lang::tr("1 hoja de papel, por las dos caras").to_string(),
                h => trf!("{} hojas de papel, por las dos caras", h),
            },
        };
        let copies = if d.copies > 1 { trf!(" × {} copias", d.copies) } else { String::new() };
        self.raw_clipped(o, &format!("{title}{copies}"), c[0] + 10., c[1] + 14., c[2] - 14., 13., t.muted);
        let Some(plan) = d.plan.clone().filter(|_| n > 0) else { return };
        let (hw, hh) = plan.sheets.size();
        // Below, which one it is and the way to see many.
        let many = "Varias a la vez";
        let w = self.width(many, 13., false) + 18.;
        let turns = self.width(&trf!("{} de {}", n, n), 13., false) + 90.;
        // In a narrow window, one over the other.
        let low = if w + turns > c[2] - 20. { 62. } else { 34. };
        let c = [c[0], c[1], c[2], c[3] - low];
        let by = c[1] + c[3] + 5.;
        self.pill(o, many, c[0] + c[2] - w - 10., by + low - 34., d.many, false, Action::PrintDialog(Press::Many), t);
        if !d.many {
            let mut x = c[0] + 10.;
            x += self.pill(o, "‹", x, by, false, false, Action::PrintDialog(Press::Sheet(d.sheet.saturating_sub(1))), t) + 8.;
            x += self.label(o, &trf!("{} de {}", d.sheet + 1, n), x, by + 12., 13., t.text, false) + 8.;
            self.pill(o, "›", x, by, false, false, Action::PrintDialog(Press::Sheet((d.sheet + 1).min(n - 1))), t);
            return self.paint_large_sheet(o, d, &plan, [c[0] + 10., c[1] + 28., c[2] - 20., c[3] - 34.], t);
        }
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
        d.show(first_line * cols, last * cols);
        for f in first_line..last {
            for col in 0..cols {
                let i = f * cols + col;
                if i >= n {
                    break;
                }
                let bx = c[0] + margin + col as f32 * step_x + (step_x - tw) / 2.;
                let by = top + f as f32 * step_y - d.from + (SIDE - th) / 2. + 4.;
                if let Some((from, h)) = Some((by.max(top), (by + th).min(top + seen))).filter(|v| v.1 > v.0) {
                    self.areas.push(([bx, from, tw, h - from], Action::PrintDialog(Press::Sheet(i))));
                }
                o.push(Command::Overlay { x: bx + 2., y: by + 2., w: tw, h: th, color: 0, alpha: 0.2 });
                o.push(Command::Rect { x: bx, y: by, w: tw, h: th, color: 0xFFFFFF });
                match d.finished.get(&i).filter(|h| h.0 == px) {
                    Some((_, b)) => o.push(Command::Image { x: bx, y: by, w: tw, h: th, data: b.clone(), clip: [0.; 4] }),
                    None => {
                        self.label(o, "…", bx + tw / 2., by + th / 2., 14., 0x707070, true);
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
    /// One sheet, as large as it fits in `c`, or from near.
    fn paint_large_sheet(&mut self, o: &mut Vec<Command>, d: &mut Dialog, plan: &Arc<Plan>, c: Rect, t: &Theme) {
        let (hw, hh) = plan.sheets.size();
        let whole = (c[2] / hw).min(c[3] / hh);
        // From near, at the size of the paper on the screen or twice what fits.
        let k = if d.near.is_some() { (whole * 2.).max(96. / 72.) } else { whole };
        let (w, h) = ((hw * k).round().max(1.), (hh * k).round().max(1.));
        let at = |from: f32, room: f32, side: f32, near: f32| if side <= room { from + (room - side) / 2. } else { (from + room / 2. - side * near).clamp(from + room - side, from) };
        let (nx, ny) = d.near.unwrap_or((0.5, 0.5));
        let (x, y) = (at(c[0], c[2], w, nx).round(), at(c[1], c[3], h, ny).round());
        d.seen = [x, y, w, h];
        o.push(Command::Clip { x: c[0] - 4., y: c[1] - 4., w: c[2] + 8., h: c[3] + 8. });
        o.push(Command::Overlay { x: x + 2., y: y + 2., w, h, color: 0, alpha: 0.2 });
        o.push(Command::Rect { x, y, w, h, color: 0xFFFFFF });
        let px = ((w * self.e).round().max(1.) as u32, (h * self.e).round().max(1.) as u32);
        d.show(d.sheet, d.sheet);
        // Until it arrives, the one there is of another size.
        let there = d.finished.get(&d.sheet);
        match there {
            Some((_, b)) => o.push(Command::Image { x, y, w, h, data: b.clone(), clip: [0.; 4] }),
            None => {
                self.label(o, "…", x + w / 2., y + h / 2., 14., 0x707070, true);
            }
        }
        if there.is_none_or(|v| v.0 != px) && d.requested.insert((d.sheet, px)) {
            if let Some(tx) = &d.worker {
                let _ = tx.send(Request { plan: plan.clone(), sheet: d.sheet, px });
            }
        }
        o.extend(render::frame(x, y, w, h, 1., t.sheet_border));
        o.push(Command::EndClip);
        access::named(c, "Ampliar");
        self.areas.push((c, Action::PrintDialog(Press::Nearer)));
        // Large ones take room: only the last ones seen stay.
        let now = d.sheet;
        d.finished.retain(|i, _| i.abs_diff(now) <= 2);
    }
}

#[cfg(all(test, unix))]
#[path = "print_tests.rs"]
mod tests;
