//! State of the application and its interface, independent of the window.
mod agent;
mod file;
mod proposed_name;
mod apart;
mod numbered;
mod agents;
mod help;
mod guide;
mod bar;
mod crop;
mod note;
mod paste_look;
mod as_picture;
mod menus;
mod objects;
mod objects_pane;
mod draw_over;
mod pencil;
mod picker;
mod keys;
mod letters;
mod lists;
mod brush;
mod clipboard;
mod chart_clip;
mod chart_parts;
mod cell_undo;
pub(crate) mod clip_io;
pub(crate) mod pictures;
mod drop_files;
mod held;
mod common;
mod gallery;
mod measures;
mod preferences;
mod recover;
mod later;
mod save_behind;
mod saved_name;
mod unaccepted;
mod imposition;
mod pointing;
mod poster;
mod sheets;
mod dialog;
mod outline;
mod notes_send;
mod outline_send;
pub(crate) mod printer;
pub(crate) mod strips;
pub(crate) mod menubar;
mod compose;
mod printing;
mod print;
mod data;
mod data_tools;
mod trace;
mod pivot;
mod pivot_design;
mod advised_charts;
mod group;
mod habits;
mod import;
mod goal;
mod filter;
mod filter_tree;
pub(crate) mod trouble;
mod ring;
mod link_dialog;
mod writer;
mod formulas;
mod formula_value;
mod fill_options;
mod area;
mod arrays;
#[cfg(test)]
mod r1c1_tests;
mod equation;
mod embedded;
mod save_picture;
mod sheet;
pub(crate) mod prose;
mod rich_text;
mod csv_band;
mod object_clip;
mod writer_clip;
mod writer_paste_special;
mod wheel;
mod shape_clip;
mod shape_letters;
mod shape_links;
mod in_place;
mod sheet_text;
mod sheet_equations;
mod shape_find;
#[cfg(test)]
mod arts_tests;
#[cfg(test)]
mod sheet_text_tests;
pub(crate) mod text_moves;
mod sheet_group;
mod sheet_tabs;
mod filling;
mod slicers;
mod controls;
mod console;
mod slides;
pub(crate) use slides::sound::allow as allow_show_sounds;
pub(crate) use impress::wrap::wrap as wrap_text;
mod autocorrect;
mod writer_layout;
pub(crate) use writer_layout::angle_to;
pub(crate) mod shared;
mod spelling;
#[cfg(any(test, feature = "typing"))]
pub mod typing;
pub use agent::picture_of;
pub(crate) use agent::Open;
pub(crate) use impress::placing::Fit;
mod paper;
mod pdf_save;
mod modify;
mod password;
pub(crate) mod signing;
mod signing_box;
pub use password::SavePurpose;
mod impress;
pub(crate) use impress::clip_files::wait_for_the_last;
pub(crate) mod suite;
mod word;
mod updating;
mod mail_merge;
mod compare;
#[cfg(test)]
mod compare_tests;
/// Find options and results, and the other tools every app shares.
mod tabs;
pub mod moving;
pub mod windows;
mod tools;
mod calc_tools;
mod calc_cells;
mod cell_list;
mod calc_more;
mod calc_handy;
mod calc_view;
mod calc_quick;
mod formula_refs;
mod cameras;
mod calc_audit;
mod calc_changes;
pub(crate) use calc_changes::change_said;
pub(crate) use shared::threads::told;
mod calc_tables;
mod my_bars;
mod page_edges;
mod ribbon;
pub use ribbon::offer;
pub(crate) mod access;
mod locale_ui;
pub(crate) use tools::contrast::theme as theme_for;
pub(crate) use tools::properties::outgoing_or_none;
pub(crate) use mail_merge::dialog as merge_dialog;
pub(crate) use mail_merge::chosen as merge_file;
pub(crate) use compare::{chosen as compare_file, dialog as compare_dialog};
use crate::text_field::TextField;
use crate::sheet_view::SheetView;
use crate::word_view::WordView;
use crate::{inside, libreoffice, Rect, Theme, DARK};
use render::{Fonts, Canvas, Command, Painter};
use ::spreadsheet::Workbook;
use layout::Page;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use file::After;
pub(crate) use bar::Appearance;
pub(crate) use impress::MEDIA_EXTENSIONS;
pub use impress::deck::FilesFor;
pub(crate) use pictures::IMAGE_EXTENSIONS;
use bar::{op, rule};

pub enum Event {
    Open(Vec<PathBuf>),
    /// Files dropped on the window, and where, if the system says.
    Dropped(Vec<PathBuf>, Option<(f32, f32)>),
    Workbook(u64, Workbook),
    /// How a CSV has been read, sent just before it.
    Reading(u64, Box<::spreadsheet::csv_reading::Reading>),
    /// A CSV read with the options that were chosen.
    Imported(u64, Result<Box<(Workbook, ::spreadsheet::edit::Editor)>, String>),
    /// The language of the text that does not say it, if it is not the usual one.
    Guess(u64, Option<Arc<str>>),
    /// Its pages, and where the cursor begins.
    Word(u64, Vec<Page>, Option<Box<crate::word_view::opening::Opening>>),
    /// The first styles of a text, with their letters, for the gallery. After its pages, which do not wait for it.
    Looks(u64, Vec<(&'static str, document::PropC)>),
    Slides(u64, presentation::Presentation),
    /// Reading finished, with its warnings.
    Ready(u64, Vec<String>),
    /// Why a file has not been opened, just before `RegexError`.
    Trouble(u64, Box<trouble::Trouble>),
    RegexError(u64, String),
    /// What the file being read says about changing it.
    Modify(u64, encryption::modify::Modify),
    /// Something `ui::shared` left for another thread.
    Shared(shared::Message),
    /// Answer to check number so-and-so of a password to modify: the password, if it is right.
    ModifyChecked(u64, u64, Option<encryption::Password>),
    Converted(u64, Result<PathBuf, String>),
    /// PDF made here, whether it was cut short, and whether it is for printing.
    Pdf(u64, Result<(PathBuf, bool), String>, bool),
    /// The PDF files a drawing was split into.
    Parts(u64, impress::page_files::Parts),
    /// Answer from the save dialog.
    Save(u64, Option<PathBuf>),
    /// Answer from the save dialog of a request with its own purpose.
    SaveFor(u64, SavePurpose, Option<PathBuf>),
    Image(u64, PathBuf),
    Media(u64, PathBuf),
    /// A video read in another thread, to be inserted, with its first frame if there is one.
    Clip(u64, Box<Result<impress::media_insert::Clip, String>>),
    Files(u64, FilesFor, Vec<PathBuf>),
    /// Result of search number so-and-so.
    Found(u64, Vec<(usize, u32, u32)>),
    Dark(bool),
    Dragging(bool),
    Merge(mail_merge::Message),
    /// Other version of a document chosen, or already compared.
    Compare(compare::Message),
    /// The styles of another document.
    Styles(writer_layout::load_styles::Loaded),
    /// How search number so-and-so of the solver goes, or its result.
    Solver(u64, dialog::solving::Message),
    /// Change number so-and-so of a workbook has been made in another thread.
    Apart(u64),
    /// Other workbooks that the formulas of a sheet read.
    Books(dialog::books::Message),
    Brought(dialog::brought::Message),
    /// Printers, print preview and print jobs.
    Printer(print::Warning),
    /// Which newer version there is, or why it is not known.
    Versions(Box<crate::updates::Answer>),
    /// How far one that is being installed has got.
    Updating(crate::updates::install::Step),
    /// There is a newer version, or it is time to ask whether to look for them: a sign in the status bar.
    Sign(crate::updates::Sign),
    /// Which recent files are still in place, for the launcher.
    Exist(Vec<bool>),
    /// xdg-activation token of whoever asked to open something here.
    Activate(String),
    /// The installed fonts have been read, for the list of fonts.
    Fonts,
    /// The picture of an embedded object has been painted.
    Painted,
    /// A video of the show has a new frame, or something to say.
    Film,
    /// The voice that reads aloud has said something.
    Aloud,
    /// Dictionary loaded or suggestions ready.
    Spelling,
    /// A file written in another thread is ready.
    Saved,
    /// Time for the recovery copy (or autosave).
    Recover,
    /// The next step of recovering copies with a password.
    RecoverNext,
    /// Whole layout of a document made in another thread.
    WriterLayout(u64),
    /// Another X11 program wants the text selected here (PRIMARY); the window answers it.
    #[cfg(all(unix, not(target_os = "macos")))]
    PrimaryRequested,
    /// An entry of the menu bar of a Mac.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Menu(menubar::Order),
    /// The system asks to quit (the Dock of a Mac): with changes, the window asks first.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Quit,
    /// The program is told to end (the session closes, the computer goes off): nobody will answer anything.
    End,
    /// Text that no key says: from the emoji panel, dictation or another program (Windows, macOS).
    #[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
    Typed(String),
    /// A screen reader asks for the window or acts on it (`crate::a11y`).
    Access(crate::a11y::Request),
    /// Digital signatures checked, a certificate chosen or a document signed (`ui::signing`).
    Signatures(u64, signing::Message),
    /// The form of a PDF, read or filled in (`ui::impress::pdf_form`).
    PdfForm(u64, impress::pdf_form::Message),
    /// The show of a tab as a GIF or as pictures.
    Filmed(u64, impress::film_dialog::Message),
    /// Another presentation was compared with the one of a tab.
    Versus(Box<impress::versus::Message>),
    /// A file to take pages from has been read: its name and what it has.
    Pages(u64, String, Box<Result<(::presentation::edit::Editor, Vec<String>), String>>),
}
pub type EventSender = Arc<dyn Fn(Event) + Send + Sync>;

/// The size of a table, in words.
fn rows_and_columns(rows: usize, columns: usize) -> String {
    let rows = if rows == 1 { crate::lang::tr("1 fila").to_string() } else { trf!("{} filas", rows) };
    let columns = if columns == 1 { crate::lang::tr("1 columna").to_string() } else { trf!("{} columnas", columns) };
    format!("{rows} × {columns}")
}
/// What the window must do after an input.
/// Lower case and without accents, to look for names.
pub(crate) fn fold(s: &str) -> String {
    shared::palette::folded(s)
}
#[derive(Debug, PartialEq)]
pub enum WindowCommand {
    Dialog,
    Copy(String),
    Paste,
    OpenExternal(String),
    /// `purpose` comes back with the answer (`SavePurpose::answer`): several can be waiting.
    SaveAs { id: u64, name: String, folder: Option<PathBuf>, pdf: bool, purpose: SavePurpose },
    /// Choose an image for the tab.
    Image(u64),
    /// Choose a video or sound for the tab.
    Media(u64),
    /// Choose a presentation or pictures for the tab.
    Files(u64, FilesFor),
    /// Choose a WAV sound for the tab; it comes back as `Event::Media`.
    Sound(u64),
    /// Enter or leave full screen.
    Fullscreen(bool),
    /// The slide show is seen in the window.
    WindowShow,
    /// The same to edit: it has nothing to do with the slide show.
    WholeScreen(bool),
    /// Mail merge dialog.
    Merge(mail_merge::Request),
    /// Choose another version of a tab, to compare it or to combine its changes.
    Compare { id: u64, task: document::compare::Task, folder: Option<PathBuf> },
    /// The user wants to quit: all the windows are asked.
    Leave,
    /// Nothing in this window prevents quitting (any more).
    Quit,
    /// Nor closing it.
    CloseWindow,
    /// Ask for an activation token for the window that is about to open.
    ActivationToken,
    /// Choose a .p12 certificate to sign the tab; it comes back as `Event::Signatures`.
    Certificate { id: u64, folder: Option<PathBuf> },
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    Enter,
    Esc,
    Backspace,
    Delete,
    Tab,
    Insert,
    F1,
    F2,
    F3,
    F4,
    F5,
    F7,
    F8,
    /// Computes the sheet again, or updates the indexes and references of the text.
    F9,
    /// Moves between the bars and the document, as in LibreOffice.
    F6,
    /// The context menu key (Shift+F10 does the same).
    ContextMenu,
    /// Opens the menus from the keyboard.
    F10,
    F11,
    F12,
    Char(char),
}
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cursor {
    Arrow,
    Hand,
    Text,
    Cell,
    ColResize,
    RowResize,
    Crosshair,
}

pub enum View {
    Loading,
    Error(String),
    /// Format without a view of its own.
    Foreign(String),
    Sheet(Box<SheetView>),
    Word(Box<WordView>),
    Slides(Box<impress::SlidesView>),
}

// A tab let go (closed, or its window) stops what is still being read for it.
/// What has been said that a format does not keep. In another one it is all to be said again.
#[derive(Default)]
struct Told {
    format: String,
    lost: Vec<String>,
}
impl Told {
    fn format(path: &Path) -> String {
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        match ext.as_str() {
            "htm" => "html".into(),
            "tab" => "tsv".into(),
            _ => ext,
        }
    }
    fn has(&self, path: &Path, lost: &str) -> bool {
        self.lost.iter().any(|t| t == lost) && self.format == Self::format(path)
    }
    fn add(&mut self, path: &Path, lost: impl IntoIterator<Item = String>) {
        self.saved(path);
        self.lost.extend(lost);
    }
    /// The document is in the format of `path` now.
    fn saved(&mut self, path: &Path) {
        let format = Self::format(path);
        if format != self.format {
            *self = Told { format, lost: vec![] };
        }
    }
}

impl Drop for Tab {
    fn drop(&mut self) {
        self.closed.store(true, std::sync::atomic::Ordering::SeqCst);
        crate::kept::release(&self.path);
        crate::file_lock::let_go(&self.path);
        if let Some(c) = &self.conversion {
            c.store(true, Relaxed);
        }
        crate::embedded::closed(self.id);
    }
}

pub struct Tab {
    id: u64,
    pub path: PathBuf,
    title: String,
    pub view: View,
    pub warnings: Vec<String>,
    is_loading: bool,
    conversion: Option<Arc<AtomicBool>>,
    note: Option<String>,
    closed: Arc<AtomicBool>,
    /// Date and size of the file when it was read.
    stamp: Option<Stamp>,
    /// That of a later version that could not be read.
    unreadable: Option<Stamp>,
    /// If it could not be opened, what can be done.
    trouble: Option<Box<trouble::Trouble>>,
    /// It is being read again, and the previous version is still shown.
    reloading: bool,
    /// Stamp of that version.
    previous: Option<Stamp>,
    /// Changes to a spreadsheet. Created with the first edit.
    editor: Option<::spreadsheet::edit::Editor>,
    cell: Option<sheet::CellEdit>,
    /// The conversion in progress is our own, not LibreOffice's.
    pdf: bool,
    /// It is the show, as a GIF or as pictures: the slide it is at, of how many.
    filming: Option<(usize, usize)>,
    /// And it is a print job: ending now would cut it short.
    printing: bool,
    /// Its form (a PDF) is being saved, or could not be and has something typed.
    filling: impress::pdf_form::Filling,
    /// Document properties once edited (the engines do not keep them), and whether that
    /// edit is still unsaved.
    props: Option<Box<(ooxml::properties::Properties, bool)>>,
    /// The document has a password: it is never saved in the clear (see `crate::encrypted`).
    password: Option<crate::encrypted::Protection>,
    /// Password to modify and read-only recommendation, and whether it is locked for them.
    modify: modify::State,
    /// What the format of its file, a CSV, a text or an RTF, does not keep, already told.
    told: Told,
    /// How the CSV it comes from was read, until its band is closed.
    csv: Option<Box<csv_band::Band>>,
    /// The language its text seems to be in, where it says none and it is not the usual one.
    guess: Option<Arc<str>>,
    /// The file it has only a part of, or in another way: it is never written over it.
    part_of: Option<PathBuf>,
    /// Its file is being written in another thread.
    saving: Option<Box<save_behind::Saving>>,
}
type Stamp = (std::time::SystemTime, u64);
fn stamp(p: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    Tab(usize),
    Close(usize),
    Open,
    Find,
    Libreoffice,
    Cancel,
    Theme,
    Sheet(usize),
    ScrollSheetTabs(i32),
    Zoom(i32),
    Fit,
    Warnings,
    Next(i32),
    CloseSearch,
    Bar(bool),
    /// Text field on screen.
    TextField(FieldId),
    Complete(u8),
    // File.
    New,
    NewDocument,
    Save,
    SaveAs,
    SaveThen(After),
    DontSave(After),
    /// Close when the print job ends, or stop it first.
    PrintEnd(After, bool),
    Present,
    PresentHere,
    Notes,
    Overwrite,
    /// Save a workbook without its tracked changes, which could not be read again.
    WithoutLog,
    /// Save a CSV as one, knowing what it does not keep, or as a workbook with this extension.
    KeepCsv,
    SaveSheetAs(&'static str),
    Cancelled,
    ExportPdf,
    Print,
    CloseCurrent,
    // Menus.
    FileMenu,
    StylesMenu,
    FontsMenu,
    MenuSize,
    MenuColor(bool),
    /// The colour picked last, once more: of the letters, or behind them with `true`.
    LastColor(bool),
    BordersMenu,
    ChartMenu,
    Chart(u8),
    RemoveObject,
    FormatMenu,
    /// The ones of the format bar that do not fit.
    HiddenButtons,
    /// The list of the open documents, when their tabs do not fit.
    TabList,
    CloseMenu,
    /// An entry of a menu with nothing to do it on.
    MenuOff,
    // Editing.
    Undo,
    Redo,
    Copy,
    Cut,
    Paste,
    PasteValues,
    /// With that look, whatever is usual.
    PasteAs(paste_look::Look),
    /// The button beside what was pasted, and one of its choices.
    PastedMenu,
    PastedAs(paste_look::Look),
    All,
    /// Shows or hides the replace line.
    ReplaceField,
    /// One or all.
    Replace(bool),
    Bold,
    Italic,
    Underline,
    Strike,
    Size(i32),
    /// In tenths of a point.
    SetSize(u16),
    Font(&'static str),
    /// The list of fonts, sizes or colours.
    Picker(picker::Op),
    /// Format of the letters beyond bold and colour, their case, and the brush.
    Letters(letters::Op),
    Lists(lists::Op),
    ObjectsPane(objects_pane::Pane),
    Keys(keys::Do),
    Habit(habits::Habit),
    /// Font or fill.
    Color(bool, Option<u32>),
    HAlign(u8),
    VAlign(u8),
    ClearFormat,
    // Spreadsheets only.
    WrapText,
    Format(u8),
    Decimals(i32),
    Borders(u8),
    Merge,
    Backspace,
    /// Insert before (1), after (2) or remove (-1).
    Rows(i8),
    Columns(i8),
    Hide(bool, bool),
    Sort(bool),
    /// Already answered: the whole table or only the selection.
    SortNow(bool, bool),
    /// Already answered: merges with all the texts together, or only with the first.
    MergeNow(bool),
    /// Turns the filter on or off.
    Filter,
    FilterMenu(u32),
    FilterMark(Option<usize>),
    FilterDates(filter_tree::DateOp),
    FilterSort(bool),
    FilterAccept,
    /// Header, or footer, of the pages.
    OpenHeaderFooter(bool),
    FilterClose,
    Freeze,
    Sum,
    NewSheet,
    RemoveSheet(usize),
    RenameSheet(usize),
    // Word only.
    Style(u16),
    ListText(bool),
    Indent(i8),
    LineSpacingMenu,
    LineRule(u8),
    InsertMenu,
    TableMenu,
    PageMenu,
    Page(ooxml::paper::Page),
    /// In the print or export dialog.
    PrintDialog(print::Press),
    Table(u8, u8),
    /// Rows or columns; insert after or remove.
    TableCells(bool, bool),
    RemoveTable,
    Image,
    PageBreak,
    /// Equation panel: open it, close it (accepting or not), palette button.
    Equation,
    CloseEquation(bool),
    EquationPiece(u8),
    MailMerge(mail_merge::Oc),
    /// What RustyWriter adds: review, comments, notes, table of contents, links…
    Writer(writer::Extra),
    Impress(impress::Op),
    /// Dialog controls.
    Dialog(dialog::Act),
    // Components.
    NewCustom,
    /// From the button of the empty window, or from the menu.
    RecentMenu(bool),
    Spell(spelling::Oo),
    /// Preferences, recovery and templates.
    Common(common::Op),
    /// Passwords of protected files.
    Password(password::Op),
    Trouble(trouble::Op),
    Signing(signing::Op),
    /// Fill in the form of the PDF.
    PdfForm,
    /// Open the copy of it that was filled in.
    PdfCopy,
    WriterLayout(writer_layout::Am),
    Help(help::Ay),
    /// RustyCalc's Data menu and its panels.
    Data(data::DataAction),
    /// The menu bar.
    Menus(menus::Go),
    Ribbon(ribbon::Op),
    MyBars(my_bars::Op),
    Windows(windows::Win),
    /// Tools shared by every app (find options and results…).
    Herr(tools::Hr),
    Shared(shared::Cmd),
    /// The panel of properties beside a slide.
    Side(impress::side_panel::SideAct),
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum FieldId {
    /// Of a section of the panel of properties; also where the keyboard is in it, if it is no field.
    Side(impress::side_panel::Section, u8),
    Equation,
    Cell,
    Formula,
    Search,
    ReplaceField,
    SheetName,
    Filter,
    Common,
    Merge,
    /// Fields of the print dialog.
    Print(u8),
    Data(u8),
    /// Field of a RustyWriter dialog.
    Writer(u8),
    Notes,
    Dialog(u8),
    Picker,
    /// The Name Box, left of the formula bar.
    Rect,
}
#[derive(Clone, Copy, PartialEq)]
enum Drag {
    No,
    /// Choosing in what is being written in its place.
    InPlace,
    Selection,
    Bar { vertical: bool, grab_offset: f32 },
    /// Edge of a header.
    Border { rows: bool, i: u32 },
    Fill(::spreadsheet::Range),
    /// The selected cells, held by one of them.
    Cells { from: ::spreadsheet::Range, cell: (u32, u32) },
    /// What is chosen of the objects over the cells, held by one of them or by a handle.
    Object { grip: crate::sheet_view::picked::Grip, item: ::spreadsheet::objects_many::Item, then: objects::Then, copies: bool },
    /// A box drawn around some of them.
    Marquee { add: bool },
    /// Drawing a shape or a control over the cells.
    Draw,
    /// Drawing by hand, or rubbing out what was drawn.
    Pencil,
    /// Choosing in the text of a shape of a sheet.
    ShapeText,
    /// A range is being pointed at for a formula.
    ArrowHead,
    TextField(FieldId),
    /// Moving or resizing an object of a document.
    WriterLayout,
    /// The selected text of a document, held to take it elsewhere.
    Text,
    Impress,
    /// A bar of a split window.
    Split { rows: bool },
    /// A page break line of a sheet.
    Break,
    /// Steps of a timeline swept with the mouse, from one; the last one joins what was chosen.
    Time { object: usize, from: usize, extend: bool },
    /// An arrow of a number of the panel of properties: where it was pressed and the steps done.
    Spin { section: impress::side_panel::Section, id: u8, y: f32, done: i64 },
    /// Cells for a field of a dialog.
    Pointing,
    /// A dialog, by its title.
    Panel { by: (f32, f32) },
    /// Something over the picture of a dialog.
    Board,
    /// A cut of a text of a fixed width.
    Cut,
    /// The tab of a sheet.
    SheetTab(usize),
    /// The thumb of a bar over the cells, held this far from its beginning.
    Control { k: usize, grab: f32 },
}

pub struct App {
    /// What it opens is only to write another file, without a window.
    pub unseen: bool,
    pub tabs: Vec<Tab>,
    pub current: usize,
    fonts: Fonts,
    painter: Painter,
    sender: EventSender,
    /// What the windows of the program share, and the number of this one.
    pub program: std::rc::Rc<windows::Program>,
    pub window: u64,
    /// Tabs whose changes the user said not to save while leaving, and at which version.
    given_up: Vec<(u64, Option<u64>)>,
    /// The tab whose dialog may go with what is written in it.
    dropped: Option<u64>,
    pub dark: bool,
    areas: Vec<(Rect, Action)>,
    content: Rect,
    mouse: (f32, f32),
    dnd: Drag,
    pressed: (f32, f32),
    /// With Ctrl: in spreadsheets, this is the only way to open a link.
    ctrl_pressed: bool,
    /// Those pressed now, also in the middle of a drag.
    mods: Mods,
    /// A notice that does not fit in the bar (`note`).
    note_over: Option<String>,
    habits: habits::State,
    query: Option<TextField>,
    /// Replacement text, if replacing.
    replacement: Option<TextField>,
    /// Who receives what is typed while the find box is open.
    focus: Option<FieldId>,
    drawn_fields: Vec<(FieldId, bar::DrawnField)>,
    sheet_name: Option<(usize, TextField)>,
    /// The title of a chart, or the note, that is being written where it is seen.
    in_place: Option<in_place::InPlace>,
    /// The notes that are always in view, where they were painted.
    pinned: Vec<(Rect, (u32, u32))>,
    menu: Option<bar::Menu>,
    /// Where the areas of each open menu begin, and its box.
    menu_levels: Vec<(usize, Rect)>,
    /// Buttons of the format bar that do not fit in the window, and if they are pressed.
    hidden: Vec<(Action, bool)>,
    picker: picker::State,
    /// The list of objects is in view.
    object_pane: bool,
    /// That of a document or a sheet.
    listing: objects_pane::Listing,
    side: impress::side_panel::Side,
    brush: Option<brush::Brush>,
    /// The format copied with the keyboard, and in which document.
    copied_look: Option<(u64, std::rc::Rc<dyn brush::Paint>)>,
    filter: Option<filter::Panel>,
    equation: Option<equation::EquationPanel>,
    merge: Option<Box<mail_merge::Panel>>,
    /// Files of data that the person chose in this session, or accepted for a tab.
    merge_accepted: Vec<(Option<u64>, PathBuf)>,
    comparing: compare::Comparing,
    solving: dialog::solving::Solving,
    apart: apart::Apart,
    books: dialog::books::Books,
    /// What the dialog to connect an agent wants of the window.
    agents: Option<agents::Asked>,
    brought: dialog::brought::Bringing,
    /// The dialog that is open wants a picture from a file.
    dialog_picture: bool,
    dialog: Option<dialog::Dialog>,
    data: data::Data,
    prompt: Option<file::Prompt>,
    /// The button the keyboard went to in the question with this text.
    prompt_at: Option<(String, usize)>,
    /// The names there are, if a script asked for an order that is not one (`Screen::unknown_order`).
    pub(crate) no_such_order: Option<Vec<String>>,
    /// What has the keyboard in a panel without controls of its own, and whether it had it when painting began.
    pointer: pointing::Pointer,
    /// Pieces of the next field with a colour of their own.
    tints: Vec<formula_refs::Tint>,
    ring: Option<ring::Ring>,
    ring_shown: bool,
    /// It has been said that some change is not recorded: once is enough.
    told_unrecorded: bool,
    /// The tab where a field has stopped taking its value from the data of the document, and when.
    unlinked: Option<(u64, std::time::Instant)>,
    following: After,
    help: Option<(&'static str, f32, f32)>,
    /// Where the mouse was when something was pressed: until it moves, that help is not wanted.
    still: Option<(f32, f32)>,
    tab_bar: tabs::Tabs,
    /// Where the last one was painted.
    #[cfg(test)]
    help_box: Option<Rect>,
    /// Shortcut of what `help` explains.
    help_keys: &'static str,
    /// Spanish with LibreOffice's shortcuts; `None` until the settings are read.
    key_set: std::cell::Cell<Option<keys::Set>>,
    /// Where Enter goes in a sheet, once it has been read.
    enter_goes: std::cell::Cell<Option<crate::settings::EnterGoes>>,
    /// The user's own, and the dialog that waits for one.
    own_keys: keys::State,
    compose: compose::State,
    /// What was copied here: source tab, cells and sheet.
    internal: Option<(u64, ::spreadsheet::edit::Clipboard, usize)>,
    /// The last chart copied in a workbook.
    chart_copy: Option<chart_clip::Copied>,
    /// The part that is chosen of the chosen chart, and where one was pressed that may be the next.
    chart_part: Option<chart_parts::Picked>,
    chart_pressed: Option<(dialog::ChartPlace, f32, f32)>,
    /// The picture of a sheet that waits for another one.
    old_picture: Option<dialog::image::Old>,
    copy: Option<word::CopiedDoc>,
    writer_copy: Option<writer_clip::Copied>,
    /// What is being pasted is not whole: it did not fit in the clipboard.
    paste_lacks: bool,
    /// Formats of the last copy besides text, made when another program asks (`clip_io`).
    outgoing: Option<Arc<dyn crate::clip::Render>>,
    /// Where the last menu was opened.
    menu_pos: (f32, f32),
    /// The last thing done was with the keyboard, and not with a click.
    by_key: bool,
    values_only: bool,
    pasting: paste_look::Pasting,
    /// The last letters copied in a slide, with their format.
    copied_text: Option<Box<presentation::edit::TextClip>>,
    /// Number of the last search, and the one still running in another thread.
    search_seq: u64,
    searching: Option<Arc<AtomicBool>>,
    /// Address of the link under the mouse.
    target: Option<String>,
    /// Comment under the mouse, and where to show it.
    comment: Option<(String, f32, f32)>,
    show_warnings: bool,
    dropping: bool,
    show: Option<slides::SlideShow>,
    /// An effect being seen in its slide.
    glance: Option<slides::glance::Glance>,
    dropper: Option<Box<impress::dropper::Dropper>>,
    imp: print::State,
    show_notes: bool,
    /// The open save dialog is for a PDF.
    wants_pdf: bool,
    /// A PDF being written that counts as saving its tab (`pdf_save`).
    pdf_saves: Option<pdf_save::Saving>,
    first_sheet_tab: usize,
    wheel: wheel::Wheel,
    summary: Option<((u64, usize, (::spreadsheet::Range, u64)), Option<String>)>,
    /// How many rows the filter of a sheet shows, while nothing changes in it.
    rows_shown: Option<((u64, usize), Option<String>)>,
    /// Scale the interface is prepared for.
    e: f32,
    writer: writer::Writer,
    pub suite: suite::Suite,
    /// Donate banner of this session, and the donate link (`None`: no donate entries).
    warning: bool,
    /// Whether there is a newer version, while it is asked.
    asking: updating::Asking,
    /// Asking whether the ribbon is wanted; `true` once it is in view.
    offer: Option<bool>,
    /// Where the bars above the document end: the banner goes there, above the ruler.
    bars_end: f32,
    donate: Option<&'static str>,
    spell: spelling::Spelling,
    common: common::Common,
    writer_layout: writer_layout::WriterLayout,
    pencil: pencil::Pencil,
    shared: shared::State,
    signing: signing::State,
    herr: tools::Tools,
    password: password::State,
    /// Which of the buttons of a file that was not opened has the keyboard.
    trouble_button: usize,
    calc: calc_tools::CalcState,
    ribbon: ribbon::State,
    my_bars: my_bars::State,
    /// Screen readers and keyboard focus on the bars (`access`).
    access: access::State,
}

const TAB_HEIGHT: f32 = 34.;
const BAR_HEIGHT: f32 = 36.;
const FORMULA_HEIGHT: f32 = 26.;
const FOOTER_HEIGHT: f32 = 26.;
const SCROLLBAR_WIDTH: f32 = 12.;
const SIZE: f32 = 14.;

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Class {
    Sheet,
    Csv,
    Word,
    Presentations,
    Foreign,
    Unknown,
}
pub fn class(p: &Path) -> Class {
    crate::misnamed::look(p);
    class_when_opened(p)
}
/// The one of a document that is open: whatever somebody has put in its place since then does not change it.
pub fn class_when_opened(p: &Path) -> Class {
    let ext = crate::formats::extension(p);
    match ext.as_str() {
        "xlsx" | "xlsm" | "xltx" | "xltm" => return Class::Sheet,
        "docx" | "docm" | "dotx" | "dotm" => return Class::Word,
        "pptx" | "pptm" | "ppsx" | "ppsm" | "potx" | "potm" => return Class::Presentations,
        "csv" | "tsv" | "tab" => return Class::Csv,
        _ => {}
    }
    if let Some(t) = crate::formats::kind(p) {
        return match t {
            odf::Kind::Text => Class::Word,
            odf::Kind::Sheet => Class::Sheet,
            odf::Kind::Presentation | odf::Kind::Drawing => Class::Presentations,
        };
    }
    // With another extension the content decides: some .xls and .doc files are modern inside.
    if let Ok(q) = ooxml::Package::open(p) {
        if q.exists("xl/workbook.xml") {
            return Class::Sheet;
        }
        if q.exists("word/document.xml") {
            return Class::Word;
        }
        if q.exists("ppt/presentation.xml") {
            return Class::Presentations;
        }
    }
    match ext.as_str() {
        "doc" | "dot" | "xls" | "xlt" | "xlsb" | "odt" | "ott" | "ods" | "ots" | "odp" | "otp" | "odg" | "otg" | "fodg" | "ppt" | "pps"
        | "rtf" | "fodt" | "fods" | "fodp" | "odm" => Class::Foreign,
        _ => Class::Unknown,
    }
}

/// `whole`: it takes the place of what is in view, and a file that is cut is not good for that.
fn read(id: u64, path: &Path, (whole, unseen): (bool, bool), sender: &EventSender, closed: &AtomicBool) -> Result<Option<Vec<String>>, String> {
    // What is said of these is in `trouble`.
    let m = std::fs::metadata(path).map_err(|e| trf!("No se puede leer el archivo: {}", e))?;
    if !m.is_file() {
        return Err("No es un archivo.".into());
    }
    crate::kept::hold(path, closed);
    let class = class(path);
    if m.len() == 0 && matches!(class, Class::Foreign | Class::Unknown) {
        return Err("El archivo está vacío.".into());
    }
    let e = |e: ooxml::Error| e.to_string();
    use crate::word_view::spelling::guessed;
    let package = || match crate::formats::package_to_show(path, (id, closed))? {
        (_, w) if whole && w.iter().any(|w| w == crate::formats::CUT || w == crate::formats::DAMAGED) => Err("El archivo está cortado: le falta el final.".to_string()),
        (mut q, w) => {
            q.unseen = unseen;
            Ok((q, w))
        }
    };
    // The language is for the spelling.
    let guess = |texts: &mut dyn Iterator<Item = &str>| if !unseen {
        sender(Event::Guess(id, guessed(texts)));
    };
    let set_fonts = |warnings: &mut Vec<String>, f: &Fonts| {
        // LibreOffice names its own symbol fonts for every bullet: another one draws them the same.
        let bullets = |n: &str| ["starsymbol", "starbats", "opensymbol"].iter().any(|s| n.eq_ignore_ascii_case(s));
        warnings.extend(f.substituted.iter().filter(|(a, _)| !bullets(a)).map(|(a, b)| trf!("la fuente {} no está instalada: se usa {}", a, b)));
    };
    match class {
        Class::Sheet => {
            let (mut q, conv) = package()?;
            let mut l = Workbook::from_package(&mut q, &mut |l| {
                if !closed.load(Relaxed) {
                    sender(Event::Workbook(id, l.clone()))
                }
            })
            .map_err(e)?;
            if let Some(path) = crate::mcp::place(path) {
                l.set_folder(path);
            }
            l.measured = crate::formats::measures_columns(path);
            let mut warnings = conv;
            if l.books.list.iter().any(|b| b.is_file) {
                warnings.push("lee otros libros: se ven los valores guardados (Editar > Vínculos con otros libros)".into());
            }
            warnings.extend(l.warnings.iter().cloned());
            for h in &l.sheets {
                warnings.extend(h.warnings.iter().map(|a| format!("{}: {a}", h.name)));
            }
            let mut f = Fonts::default();
            for x in &l.styles.fonts {
                f.find(&x.name, x.bold, x.italic);
            }
            set_fonts(&mut warnings, &f);
            guess(&mut l.written());
            sender(Event::Workbook(id, l));
            Ok(Some(warnings))
        }
        Class::Csv => {
            let (l, r) = ::spreadsheet::csv::open_reading(path).map_err(e)?;
            let warnings = l.warnings.clone();
            sender(Event::Reading(id, Box::new(r)));
            guess(&mut l.written());
            sender(Event::Workbook(id, l));
            Ok(Some(warnings))
        }
        Class::Word => {
            use crate::word_view::opening;
            let (mut q, conv) = package()?;
            let mut d = document::Document::from_package(&mut q).map_err(e)?;
            d.field_data.path = Some(crate::mcp::shown(path).to_string_lossy().into());
            if !unseen {
                guess(&mut document::lang::undeclared(&d).into_iter());
            }
            let mut f = Fonts::default();
            let look = opening::mark(&mut d);
            let send = |mut p: Vec<Page>| {
                let mut at = opening::find(&mut p, &look);
                if let Some(o) = &mut at {
                    o.tracks = d.track_changes;
                }
                sender(Event::Word(id, p, at))
            };
            let p = layout::layout_with(&d, &mut f, &mut |p| send(p));
            let mut warnings = conv;
            warnings.extend(d.warnings.iter().cloned());
            // The font of a checkbox, which is drawn the same without it. It is said if there is Japanese.
            let japanese = |c: char| matches!(c as u32, 0x3000..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF);
            let has = |f: &dyn Fn(char) -> bool| p.iter().any(|p| p.text().contains(f));
            if !f.substituted.is_empty() && has(&|c| matches!(c, '☐' | '☑' | '☒')) && !has(&japanese) {
                f.substituted.retain(|(a, _)| !a.eq_ignore_ascii_case("MS Gothic"));
            }
            set_fonts(&mut warnings, &f);
            send(p);
            // Their faces are looked for here, and not while the window is drawn. The bold italic one has to be inflated.
            if ribbon::shows_looks() {
                d.opening.styles.iter().for_each(|(_, c)| drop(f.find(&c.font, c.bold, c.italic)));
            }
            sender(Event::Looks(id, d.opening.styles));
            if !crate::formats::translated(path) && document::edit::damaged(&mut q) {
                warnings.insert(0, document::edit::DAMAGED.into());
            }
            Ok(Some(warnings))
        }
        Class::Presentations => {
            let mut f = Fonts::default();
            // A PDF: its first page is on screen while the rest is converted.
            if let Some(p) = crate::pdf_open::first_page(path).and_then(|mut q| presentation::read(&mut q, &mut f, &mut |_| {}).ok()) {
                sender(Event::Slides(id, p));
            }
            let (mut q, conv) = package()?;
            let first_line = |p: Vec<Page>| presentation::Presentation { scale: Default::default(), margins: Default::default(), sections: vec![], hidden_items: vec![false; p.len()], notes: vec![Default::default(); p.len()], notes_page: Default::default(), comments: vec![], transitions: vec![Default::default(); p.len()], advances: vec![], unfilled: vec![], clips: vec![], pages: p, warnings: vec![], says: Default::default() };
            let mut p = presentation::read(&mut q, &mut f, &mut |p| sender(Event::Slides(id, first_line(p)))).map_err(e)?;
            if p.pages.is_empty() && conv.iter().any(|w| w == crate::formats::CUT) {
                return Err("El archivo está cortado: le falta el final.".into());
            }
            if p.pages.is_empty() {
                return Err("La presentación no tiene diapositivas.".into());
            }
            let mut warnings = conv;
            warnings.append(&mut p.warnings);
            set_fonts(&mut warnings, &f);
            let mut undeclared = p.pages.iter().flat_map(|g| &g.texts).filter(|t| t.source.lang == document::lang::UNSPECIFIED).map(|t| &*t.shape.text);
            guess(&mut undeclared);
            sender(Event::Slides(id, p));
            Ok(Some(warnings))
        }
        Class::Foreign => Ok(None),
        Class::Unknown => Err("Este tipo de archivo no se puede abrir.".into()),
    }
}

/// Too many cells to search them without freezing the window.
fn many_cells(v: &SheetView, sheets: &[usize]) -> bool {
    sheets.iter().filter_map(|i| v.workbook.sheets.get(*i)).map(|h| h.num_cells()).sum::<usize>() > 50_000
}

impl App {
    pub fn fresh(sender: EventSender, dark: bool) -> App {
        let spell = spelling::Spelling::fresh(sender.clone());
        App {
            unseen: false,
            tabs: vec![],
            current: 0,
            fonts: Fonts::default(),
            painter: Painter::default(),
            sender,
            program: Default::default(),
            window: 1,
            given_up: vec![],
            dropped: None,
            dark,
            areas: vec![],
            content: [0.; 4],
            mouse: (-1., -1.),
            dnd: Drag::No,
            pressed: (0., 0.),
            ctrl_pressed: false,
            mods: Mods::default(),
            note_over: None,
            habits: Default::default(),
            query: None,
            replacement: None,
            focus: None,
            drawn_fields: vec![],
            sheet_name: None,
            in_place: None,
            pinned: vec![],
            menu: None,
            hidden: vec![],
            picker: Default::default(),
            object_pane: false,
            listing: Default::default(),
            side: Default::default(),
            brush: None,
            copied_look: None,
            filter: None,
            equation: None,
            merge: None, merge_accepted: vec![],
            comparing: Default::default(),
            solving: Default::default(),
            apart: Default::default(),
            books: Default::default(),
            agents: None,
            brought: Default::default(),
            dialog_picture: false,
            dialog: None,
            data: Default::default(),
            calc: Default::default(),
            prompt: None,
            prompt_at: None,
            no_such_order: None,
            pointer: Default::default(),
            tints: vec![],
            ring: None,
            ring_shown: false,
            told_unrecorded: false,
            unlinked: None,
            following: After::Nothing,
            help: None,
            tab_bar: Default::default(),
            #[cfg(test)]
            help_box: None,
            help_keys: "",
            still: None,
            key_set: Default::default(),
            enter_goes: Default::default(),
            own_keys: Default::default(),
            compose: Default::default(),
            internal: None,
            chart_copy: None,
            chart_part: None,
            chart_pressed: None,
            old_picture: None,
            copy: None,
            writer_copy: None,
            paste_lacks: false,
            outgoing: None,
            menu_pos: (0., 0.),
            by_key: false,
            menu_levels: vec![],
            values_only: false,
            pasting: Default::default(),
            copied_text: None,
            search_seq: 0,
            searching: None,
            target: None,
            comment: None,
            show_warnings: false,
            dropping: false,
            show: None,
            glance: None,
            dropper: None,
            imp: Default::default(),
            show_notes: false,
            wants_pdf: false,
            pdf_saves: None,
            first_sheet_tab: 0,
            wheel: Default::default(),
            summary: None,
            rows_shown: None,
            e: 1.,
            writer: writer::Writer::default(),
            suite: Default::default(),
            offer: ribbon::offer::take().then_some(false),
            warning: crate::support::banner_at_start(),
            asking: Default::default(),
            bars_end: 0.,
            donate: crate::support::link(crate::support::DONATE_URL),
            spell,
            common: Default::default(),
            writer_layout: Default::default(),
            pencil: Default::default(),
            shared: Default::default(),
            signing: Default::default(),
            herr: Default::default(),
            password: Default::default(),
            trouble_button: 0,
            ribbon: Default::default(),
            my_bars: Default::default(),
            access: Default::default(),
        }
    }
    fn theme(&self) -> &'static Theme {
        tools::contrast::theme(self.dark)
    }
    pub fn title(&self) -> String {
        let n = self.suite.component.name();
        self.tabs.get(self.current).map_or(n.into(), |p| format!("{}{}{} — {n}", if p.is_modified() { "• " } else { "" }, p.title, if p.modify.locked { format!(" ({})", crate::lang::tr("solo lectura")) } else { String::new() }))
    }
    pub fn is_loading(&self) -> bool {
        self.searching.is_some() || self.combining() || self.comparing() || self.solving() || self.tabs.iter().any(|p| p.is_loading || p.conversion.is_some() || matches!(&p.view, View::Slides(v) if v.extra.bringing > 0))
    }
    /// Something is still left to draw: repaint as soon as possible.
    pub fn partial(&self) -> bool {
        matches!(self.view(), Some(View::Sheet(v)) if v.partial) || self.animating() || self.picker_pending()
    }

    pub fn open(&mut self, path: PathBuf) {
        // Before anybody asks for its extension.
        crate::misnamed::look(&path);
        if self.redirect(&path) || !crate::templates::is_template(&path) && self.shown_elsewhere(&path) || self.open_csv(&path) || self.open_picture(&path) {
            return;
        }
        if crate::templates::is_template(&path) {
            return self.from_template(&path);
        }
        self.open_itself(path);
    }
    /// Opens a file of this window: also a template, to change it.
    fn open_itself(&mut self, path: PathBuf) {
        let path = std::path::absolute(&path).unwrap_or(path);
        let real = |p: &Path| p.canonicalize().unwrap_or(p.to_path_buf());
        if let Some(i) = self.tabs.iter().position(|p| real(&p.path) == real(&path)) {
            if matches!(self.tabs[i].view, View::Error(_)) {
                self.close(i);
            } else {
                self.choose(i);
                crate::recent::record(&path);
                return self.check();
            }
        }
        let id = self.program.number();
        let closed = Arc::new(AtomicBool::new(false));
        self.tabs.push(Tab {
            id,
            title: path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned()),
            path: path.clone(),
            view: View::Loading,
            warnings: vec![],
            is_loading: true,
            conversion: None,
            note: None,
            closed: closed.clone(),
            stamp: stamp(&path),
            reloading: false,
            previous: None,
            unreadable: None,
            trouble: None,
            editor: None,
            cell: None,
            pdf: false,
            filming: None,
            printing: false,
            filling: Default::default(),
            props: None,
            password: None,
            modify: Default::default(),
            told: Told::default(),
            csv: None,
            guess: None,
            part_of: None,
            saving: None,
        });
        self.choose(self.tabs.len() - 1);
        self.launch(id, path, closed);
    }
    /// Reads the current tab again if the file has changed.
    pub fn check(&mut self) {
        // Read again, it would be another document, without what is being recorded.
        if self.records() {
            return;
        }
        let Some(p) = self.tabs.get_mut(self.current).filter(|p| !p.is_loading && p.saving.is_none()) else { return };
        let s = stamp(&p.path);
        if s.is_some() && s != p.stamp && s != p.unreadable && p.conversion.is_none() {
            if p.is_modified() || p.is_open() {
                p.note = Some("Otro programa ha cambiado el archivo: aquí siguen tus cambios".into());
                return;
            }
            self.reload();
        }
    }
    fn reload(&mut self) {
        self.keep_recorded();
        let Some(p) = self.tabs.get_mut(self.current).filter(|p| !p.is_loading && !p.path.as_os_str().is_empty()) else { return };
        if p.is_modified() {
            p.note = Some("Hay cambios sin guardar: guárdalos antes de volver a leer el archivo".into());
            return;
        }
        self.reread();
    }
    /// Reads the current tab again, whatever it holds.
    fn reread(&mut self) {
        let Some(p) = self.tabs.get_mut(self.current).filter(|p| !p.is_loading && !p.path.as_os_str().is_empty()) else { return };
        if p.printing {
            p.note = Some("Espera a que acabe de imprimirse".into());
            return;
        }
        if p.filling.is_busy() {
            p.note = Some("Espera a que acabe de guardarse el formulario".into());
            return;
        }
        let id = self.program.number();
        // Whatever is being converted belongs to the previous version.
        p.filming = None;
        let cancelled = p.conversion.take().map(|c| c.store(true, Relaxed)).is_some();
        (p.cell, self.internal) = (None, None);
        // Those of a protected file come with its decryption (`password_read`): kept until then.
        if p.password.is_none() {
            p.props = None;
        }
        p.closed.store(true, std::sync::atomic::Ordering::SeqCst);
        p.closed = Arc::new(AtomicBool::new(false));
        crate::file_lock::let_go(&p.path);
        ooxml::stand_in::renumbered(p.id, id);
        let before = p.id;
        p.previous = p.stamp;
        // What the file has now may be something else.
        p.told = Told::default();
        (p.id, p.is_loading, p.stamp, p.note) = (id, true, stamp(&p.path), cancelled.then(|| "Se ha cancelado la conversión para volver a leer el archivo".into()));
        p.reloading = matches!(p.view, View::Sheet(_) | View::Word(_) | View::Slides(_));
        let (id, path, closed) = (p.id, p.path.clone(), p.closed.clone());
        self.objects_renumbered(before, id);
        self.launch(id, path, closed);
    }
    fn launch(&mut self, id: u64, path: PathBuf, closed: Arc<AtomicBool>) {
        self.signing.expect(id);
        let whole = self.tabs.iter().any(|p| p.id == id && p.reloading && !p.is_cut());
        let (em, unseen) = (self.sender.clone(), self.unseen);
        let thread = move || {
            // A strange file must never bring the application down.
            let (r, m) = crate::modify::watch(|| catch_unwind(AssertUnwindSafe(|| crate::pdf_open::stopped_by(closed.clone(), || read(id, &path, (whole, unseen), &em, &closed)))));
            if matches!(r, Ok(Ok(Some(_)))) {
                em(Event::Modify(id, m));
            }
            let r = r.unwrap_or_else(|_| Err("El archivo tiene algo que RustyOffice no sabe leer.".into()));
            em(match r {
                Ok(Some(a)) => Event::Ready(id, a),
                r => {
                    let e = r.err().unwrap_or_default();
                    if crate::encrypted::prompt(&e).is_none() && !closed.load(Relaxed) {
                        em(Event::Trouble(id, Box::new(trouble::of(&path, &e))));
                    }
                    Event::RegexError(id, e)
                }
            });
            signing::probe(id, &path, &em, &closed);
            // Gives back to the system the memory used only while reading.
            crate::platform::release_memory();
        };
        let created = std::thread::Builder::new().stack_size(64 << 20).spawn(thread);
        if created.is_err() {
            (self.sender)(Event::RegexError(id, "No hay memoria para abrir el archivo.".into()));
        }
    }
    fn choose(&mut self, i: usize) {
        self.leave_in_place();
        if i != self.current {
            self.confirm_cell(0, 0);
            self.sheet_name = None;
            self.menu = None;
        }
        self.current = i.min(self.tabs.len().saturating_sub(1));
        self.show_warnings = false;
        self.trouble_button = 0;
        self.first_sheet_tab = 0;
        self.target = None;
        if self.query.is_some() {
            self.find_again();
        }
    }
    fn close(&mut self, i: usize) {
        self.leave_apart();
        self.finish_saving();
        if i >= self.tabs.len() {
            return;
        }
        let p = self.tabs.remove(i);
        // Its show ends with it, and removes the files it had taken out of it.
        self.show.take_if(|s| s.tab_id() == p.id);
        // First of all: whoever is still reading it looks at this before keeping anything.
        p.closed.store(true, std::sync::atomic::Ordering::SeqCst);
        self.password_closed(&p);
        self.objects_closed(&p);
        crate::pdf_open::forget(&p.path);
        crate::kept::forget(&p.path);
        crate::formats::salvage(&p.path, false);
        self.forget_copy(p.id);
        self.spell.auto.forget_tab(p.id);
        if let Some(c) = &p.conversion {
            c.store(true, Relaxed);
        }
        drop(p);
        self.fonts.forget_closed();
        self.painter.clear_images();
        self.summary = None;
        if self.tabs.is_empty() {
            self.fonts.forget_texts();
            self.painter.forget_all();
            render::let_go_of_installed();
        }
        crate::platform::release_memory();
        self.sheet_name = None;
        self.current = if i < self.current { self.current - 1 } else { self.current };
        self.choose(self.current);
    }

    pub fn handle_event(&mut self, e: Event) -> Option<WindowCommand> {
        let de = |v: &mut Vec<Tab>, id| v.iter_mut().position(|p| p.id == id);
        // These may change the file of a tab, its password, its permission or its properties, and what
        // is being written would bring those of before back.
        if matches!(e, Event::Save(..) | Event::SaveFor(..) | Event::Modify(..) | Event::ModifyChecked(..) | Event::Signatures(..) | Event::PdfForm(..) | Event::Merge(_) | Event::RecoverNext) || matches!(&e, Event::Shared(m) if !matches!(m, shared::Message::Preview(..))) {
            self.finish_saving();
        }
        match e {
            Event::Open(v) => {
                self.dropping = false;
                v.into_iter().for_each(|p| self.open(p))
            }
            Event::Dropped(v, at) => self.dropped(v, at),
            Event::Workbook(id, l) => {
                let Some(i) = de(&mut self.tabs, id) else { return None };
                if std::mem::take(&mut self.tabs[i].reloading) {
                    self.tabs[i].editor = None;
                    if let View::Sheet(v) = &mut self.tabs[i].view {
                        v.only.iter_mut().for_each(|o| o.moves = None);
                    }
                }
                match &mut self.tabs[i].view {
                    View::Sheet(v) => v.update(l),
                    v => *v = View::Sheet(Box::new(SheetView::fresh(l))),
                }
                self.summary = None;
            }
            Event::Reading(id, r) => self.csv_read(id, *r),
            Event::Guess(id, l) => {
                let i = de(&mut self.tabs, id)?;
                self.tabs[i].guess = l;
            }
            Event::Imported(id, r) => self.imported(id, r),
            Event::Word(id, p, at) => {
                let Some(i) = de(&mut self.tabs, id) else { return None };
                self.tabs[i].reloading = false;
                match &mut self.tabs[i].view {
                    View::Word(v) => v.update(p),
                    View::Slides(_) => {}
                    v => *v = View::Word(Box::new(WordView::fresh(p))),
                }
                if let View::Word(v) = &mut self.tabs[i].view {
                    v.opened(at);
                }
            }
            Event::Looks(id, l) => {
                let i = de(&mut self.tabs, id)?;
                if let View::Word(v) = &mut self.tabs[i].view {
                    v.first_looks = l;
                    self.forget_looks();
                }
            }
            Event::Slides(id, p) => {
                let i = de(&mut self.tabs, id)?;
                self.set_slides(i, p);
            }
            Event::Ready(id, a) => {
                self.shared.zoom.loaded(id);
                let Some(i) = de(&mut self.tabs, id) else { return None };
                let mut seen = std::collections::HashSet::new();
                self.tabs[i].warnings = a.into_iter().filter(|x| seen.insert(x.clone())).collect();
                self.tabs[i].is_loading = false;
                let p = &mut self.tabs[i];
                p.trouble = None;
                if p.warnings.iter().any(|a| a == crate::formats::DAMAGED) {
                    p.note = Some("El archivo está dañado y puede faltar algo. Se guarda con otro nombre: el original no se cambia".into());
                } else if p.is_cut() {
                    p.note = Some("El archivo está cortado y falta el final. Se guarda con otro nombre: el original no se cambia".into());
                } else if let Some(e) = crate::misnamed::really(&p.path) {
                    p.note = Some(trouble::other_kind(&p.path, e));
                }
                csv_band::name_sheet(&mut self.tabs[i]);
                self.password_read(i);
                let p = &mut self.tabs[i];
                if let (View::Sheet(v), None) = (&mut p.view, &p.editor) {
                    v.build_graph = true;
                }
                self.modify_ready(i);
                self.offer_form(i);
                self.say_shared(i);
                crate::recent::record(&self.tabs[i].path);
                if self.query.is_some() && i == self.current {
                    self.find_again();
                }
            }
            Event::Trouble(id, t) => {
                let i = de(&mut self.tabs, id)?;
                self.tabs[i].trouble = Some(t);
            }
            Event::Modify(id, m) => self.modify_read(id, m),
            Event::ModifyChecked(id, n, password) => self.modify_checked(id, n, password),
            Event::RegexError(id, e) => {
                let Some(i) = de(&mut self.tabs, id) else { return None };
                let p = &mut self.tabs[i];
                p.is_loading = false;
                if std::mem::take(&mut p.reloading) {
                    // It may be being saved right now: keep what was there, without taking the new one as read.
                    (p.unreadable, p.stamp) = (p.stamp, p.previous);
                    p.note = Some("El archivo ha cambiado y no se puede leer: ves la versión anterior".into());
                    return None;
                }
                if self.password_failed(i, &e) {
                    return None;
                }
                let p = &mut self.tabs[i];
                if e.is_empty() {
                    crate::recent::record(&p.path);
                }
                let foreign = e.is_empty() || crate::formats::foreign(&e).is_some();
                let said = p.trouble.as_ref().map(|t| t.text.clone()).unwrap_or(e);
                p.view = if foreign { View::Foreign(said) } else { View::Error(said) };
            }
            Event::Converted(id, r) => {
                let Some(i) = de(&mut self.tabs, id) else { return None };
                let p = &mut self.tabs[i];
                p.conversion = None;
                p.note = match r {
                    Ok(f) => match crate::outside::open(f.as_os_str()) {
                        Ok(()) => Some("Abierto en el visor de PDF".into()),
                        Err(e) => Some(e),
                    },
                    Err(e) => Some(trf!("Ver con LibreOffice: {}", e)),
                };
            }
            Event::Pdf(id, r, prints) => return self.pdf_done(id, r, prints),
            Event::Parts(id, r) => self.parts_written(id, r),
            Event::Save(id, r) => {
                if self.asks_over(id, SavePurpose::Plain, r.as_deref()) {
                    return None;
                }
                return match r {
                    Some(r) => self.save_to(id, r),
                    None => {
                        self.following = After::Nothing;
                        (self.wants_pdf, self.pdf_saves) = (false, None);
                        self.forget_export();
                        self.forget_pictures(id);
                        None
                    }
                }
            }
            Event::SaveFor(id, purpose, r) => return self.password_answer(id, purpose, r),
            Event::Image(id, r) if self.signing_picture(id, &r) => {}
            Event::Image(id, r) if self.tabs.iter().any(|p| p.id == id && matches!(p.view, View::Slides(_))) => self.slides_image(id, r),
            Event::Image(id, r) if self.tabs.iter().any(|p| p.id == id && matches!(p.view, View::Sheet(_))) => self.set_sheet_image(id, r),
            Event::Image(id, r) => self.set_image(id, r),
            Event::Media(id, r) => self.slides_media(id, r),
            Event::Clip(id, r) => self.clip_read(id, *r),
            Event::Files(id, w, r) => self.slides_files(id, w, r),
            Event::Signatures(id, m) => return self.signing_event(id, m),
            Event::PdfForm(id, m) => return self.pdf_form_event(id, m),
            Event::Pages(id, name, r) => self.pages_read(id, name, *r),
            Event::Found(n, r) => {
                if n == self.search_seq && self.searching.take().is_some() {
                    let master = self.master();
                    self.sheet_hits(r, master.as_ref());
                }
            }
            Event::Dark(o) => self.dark = o,
            Event::Dragging(b) => self.dropping = b,
            Event::Merge(m) => return self.merge_event(m),
            Event::Compare(m) => self.compare_event(m),
            Event::Styles(l) => self.styles_read(l),
            Event::Printer(a) => return self.print_notice(a),
            Event::Versions(a) => self.versions_event(*a),
            Event::Updating(s) => self.updating_event(s),
            Event::Sign(s) => self.updates_sign(s),
            Event::Solver(n, m) => self.solver_event(n, m),
            Event::Apart(n) => self.apart_event(n),
            Event::Books(m) => self.books_event(m),
            Event::Brought(m) => self.brought_event(m),
            Event::Shared(m) => self.shared_event(m),
            Event::Fonts | Event::Exist(_) | Event::Activate(_) | Event::Access(_) | Event::Menu(_) | Event::Quit | Event::End | Event::Typed(_) => {}
            #[cfg(all(unix, not(target_os = "macos")))]
            Event::PrimaryRequested => {}
            Event::Spelling => self.spelling_ready(),
            Event::Painted => self.tabs.iter_mut().for_each(|p| if let View::Slides(v) = &mut p.view { v.finish_thumbnails() }),
            // Painting looks at it.
            Event::Film | Event::Aloud => {}
            Event::Filmed(id, m) => self.filmed(id, m),
            Event::Versus(m) => self.versus_done(*m),
            Event::Saved => self.receive_saved(),
            Event::Recover => self.recovery_tick(),
            Event::RecoverNext => return self.recover_next(),
            Event::WriterLayout(id) => self.layout_ready(id),
        }
        None
    }

    // ---------- Drawing ----------

    pub fn paint(&mut self, px: &mut [u32], w: usize, h: usize, e: f32) {
        // A show waits for the objects of its slide; so does whatever is exported.
        self.painter.later = self.show.is_none() && crate::embedded::later();
        self.paint_window(px, w, h, e);
        self.painter.later = false;
    }
    fn paint_window(&mut self, px: &mut [u32], w: usize, h: usize, e: f32) {
        self.forget_caret();
        self.e = e;
        self.hook_spelling();
        let t = self.theme();
        let (aw, ah) = (w as f32 / e, h as f32 / e);
        self.areas.clear();
        self.access.panels.clear();
        self.mini_bar_new_frame();
        self.pointer.frame = None;
        access::begin(aw, ah, e);
        let mut l = Canvas::new(px, w, h);
        self.drawn_fields.clear();
        if self.show.is_some() {
            if self.paint_show(&mut l, w, h, e) {
                return;
            }
            let _ = self.end_show();
        }
        self.glance_goes_on();
        // The buttons behind a dialog cannot be pressed: they neither light up nor say what they do.
        let mouse = self.mouse;
        if self.covered() {
            self.mouse = (-9., -9.);
        }
        self.ribbon_begins(ah);
        let mut y = TAB_HEIGHT + BAR_HEIGHT + self.format_height();
        let is_sheet = matches!(self.view(), Some(View::Sheet(_)));
        let slides = matches!(self.view(), Some(View::Slides(_)));
        let full = self.is_full();
        let with_format = is_sheet || slides || matches!(self.view(), Some(View::Word(v)) if v.slides.is_none());
        y += self.formula_height();
        if full {
            y = 0.;
        }
        self.bars_end = y;
        y += self.notice_height(aw);
        let footer = if self.tabs.is_empty() { 0. } else { FOOTER_HEIGHT };
        let side = self.mail_merge_width(aw);
        self.content = [0., y, (aw - SCROLLBAR_WIDTH - side).max(1.), (ah - y - footer - SCROLLBAR_WIDTH).max(1.)];
        self.reserve_layout();
        self.share_out();
        self.first_zoom();
        self.aloud_goes_on();
        l.rect(0., y * e, w as f32, (ah - y) * e, t.workspace);
        let (area, other) = (self.content, self.other_pane());
        // A drawing failure only affects its own tab.
        self.tell_locked();
        self.straighten();
        let elsewhere = self.focus.is_some() || self.covered();
        let chosen = self.object_selected();
        let field = self.tabs.get(self.current).and_then(|p| p.cell.as_ref()).map(|c| (c.sheet, c.pos.0, c.pos.1));
        let title = self.tabs.get(self.current).filter(|p| matches!(&p.view, View::Sheet(v) if v.is_paged())).map(|p| p.title.clone()).unwrap_or_default();
        let r = catch_unwind(AssertUnwindSafe(|| match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Sheet(v)) => {
                v.under_field = field;
                if v.is_paged() {
                    v.overlay.file = title;
                }
                if let Some(w) = &mut v.writing {
                    w.elsewhere = elsewhere;
                }
                v.paint(&mut l, &mut self.painter, &mut self.fonts, area, e, t)
            }
            Some(View::Word(v)) => {
                v.marks = self.writer_layout.marks() && !v.is_reading();
                v.cell_edges = self.writer_layout.cell_edges() && !v.is_reading();
                (v.no_blank, v.held) = (self.writer_layout.no_blank(), self.dnd == Drag::Selection);
                v.no_cursor = chosen;
                v.paint(&mut l, &mut self.painter, area, e, t);
                if let Some(area) = other {
                    v.in_other(|v| v.paint(&mut l, &mut self.painter, area, e, t));
                }
            }
            Some(View::Slides(v)) => {
                v.extra.elsewhere = elsewhere;
                v.paint(&mut l, &mut self.painter, &mut self.fonts, area, e, t);
                if let Some(g) = &mut self.glance {
                    g.paint(v, &mut l, &mut self.painter, e);
                }
            }
            _ => {}
        }));
        if r.is_err() {
            self.glance = None;
            l = Canvas::new(px, w, h);
            l.rect(0., y * e, w as f32, (ah - y) * e, t.workspace);
            self.tabs[self.current].view = View::Error("No se puede mostrar este archivo.".into());
        }
        let mut o = vec![];
        self.filter_buttons();
        self.outline_buttons();
        self.paint_over_sheet(&mut o, t);
        self.paint_pivot_charts(&mut o);
        self.paint_chart_part(&mut o, t);
        self.slicer_areas();
        self.paint_over_slides(&mut o, t);
        self.center(&mut o, t);
        self.paint_notes(&mut o, t);
        let from = self.areas.len();
        self.paint_balloons(&mut o, t);
        self.clip_areas(from);
        self.paint_writer_header_footer(&mut o, t);
        self.bars(&mut o, t);
        self.paint_other_pane(&mut o, t);
        if full {
            self.paint_full(&mut o, aw, t);
        } else {
            self.top(&mut o, aw, t);
        }
        if full {
            // Only the document and the status bar.
        } else if self.has_ribbon() {
            self.paint_ribbon(&mut o, aw, t);
        } else if slides && self.is_current_drawing() {
            self.drawing_bar(&mut o, aw, t);
        } else if slides {
            self.slides_bar(&mut o, aw, t);
        } else if with_format {
            self.format(&mut o, aw, t);
        }
        if self.formula_height() > 0. && !full {
            self.formula(&mut o, aw, t);
        }
        self.paint_notice(&mut o, aw, t);
        if self.is_reading() {
            self.paint_reading_bar(&mut o, aw, ah, t);
        } else if footer > 0. {
            self.footer(&mut o, aw, ah, t);
        }
        self.paint_aloud(&mut o, aw, t);
        // Under every dialog and menu.
        self.paint_pencil(&mut o, t);
        self.paint_layout(&mut o, aw, ah, t);
        self.paint_merge(&mut o, aw, ah, t);
        if self.query.is_some() {
            self.find_box(&mut o, aw, self.whole()[1], t);
        }
        if self.show_warnings {
            self.warnings_list(&mut o, aw, ah, t);
        }
        if let Some(d) = self.target.clone() {
            // Shown before clicking: the text of a link may say something else.
            let w = (self.raw_width(&d, SIZE, false) + 20.).min(aw - 20.).max(20.);
            let c = [0., ah - footer - SCROLLBAR_WIDTH - 26., w, 26.];
            o.push(Command::Rect { x: c[0], y: c[1], w, h: c[3], color: t.bar });
            o.extend(render::frame(c[0], c[1], w, c[3], 1., t.line));
            self.raw_clipped(&mut o, &d, 10., c[1] + 13., w - 20., SIZE, t.text);
        }
        if self.dropping {
            o.push(Command::Overlay { x: 0., y, w: aw, h: ah - y, color: t.accent, alpha: 0.25 });
            o.extend(render::frame(0., y, aw, ah - y, 3., t.accent));
            self.label(&mut o, self.drop_hint(), aw / 2., y + (ah - y) / 2., 20., t.text, true);
        }
        self.paint_pasted(&mut o, t);
        self.paint_filled(&mut o, t);
        self.paint_pinned_comments(&mut o, t);
        self.paint_in_place(&mut o, t);
        self.paint_validation(&mut o, aw, ah, t);
        self.paint_text_number(&mut o, t);
        self.paint_comment(&mut o, aw, ah, t);
        self.paint_note_over(&mut o, t);
        self.paint_mini_bar(&mut o, aw, t);
        self.paint_fly(&mut o, aw, ah, t);
        self.help_of_signs(ah);
        self.paint_help(&mut o, aw, t);
        self.mouse = mouse;
        self.ring_shown = self.ring_is_on();
        self.paint_filter(&mut o, aw, ah, t);
        self.paint_equation(&mut o, aw, ah, t);
        self.paint_writer_dialog(&mut o, aw, ah, t);
        self.paint_spell(&mut o, t);
        self.paint_completion(&mut o, t);
        self.paint_layout_dialog(&mut o, aw, ah, t);
        if self.glance.is_none() {
            self.paint_dialog(&mut o, aw, ah, t);
        }
        self.paint_common(&mut o, aw, ah, t);
        self.paint_print(&mut o, aw, ah, t);
        self.paint_data(&mut o, aw, ah, t);
        self.paint_tools(&mut o, aw, ah, t);
        self.paint_shared(&mut o, aw, ah, t);
        // That of the buttons of those panels, over them.
        self.paint_help(&mut o, aw, t);
        self.paint_menu(&mut o, aw, ah, t);
        self.paint_picker(&mut o, aw, ah, t);
        self.paint_dropper(&mut o, aw, ah, t);
        self.paint_ring(&mut o, t);
        self.paint_prompt(&mut o, aw, ah, t);
        self.paint_access(&mut o, t);
        self.paint_composition(&mut o, aw, t);
        #[cfg(test)]
        sweep::painted(&o);
        self.paint_commands(&mut l, &o, e);
    }
    pub(crate) fn view(&self) -> Option<&View> {
        self.tabs.get(self.current).map(|p| &p.view)
    }
    /// Width of an interface string, translated like [`App::label`] draws it.
    fn width(&mut self, s: &str, size: f32, bold: bool) -> f32 {
        self.raw_width(crate::lang::tr(s), size, bold)
    }
    /// Width of document text or user input: never translated.
    fn raw_width(&mut self, s: &str, size: f32, bold: bool) -> f32 {
        let c = self.fonts.find("Carlito", bold, false);
        self.fonts.width(&c, s) * size
    }
    /// Interface string, in the interface language.
    #[allow(clippy::too_many_arguments)]
    fn label(&mut self, o: &mut Vec<Command>, s: &str, x: f32, y: f32, size: f32, color: u32, center: bool) -> f32 {
        self.raw_label(o, crate::lang::tr(s), x, y, size, color, center)
    }
    /// Document text, names and user input, drawn as they are.
    #[allow(clippy::too_many_arguments)]
    fn raw_label(&mut self, o: &mut Vec<Command>, s: &str, x: f32, y: f32, size: f32, color: u32, center: bool) -> f32 {
        #[cfg(test)]
        crate::lang::drawn(s);
        let c = self.fonts.find("Carlito", false, false);
        let shape = self.fonts.shape_text(&c, s);
        let w = shape.width * size;
        let x = if center { x - w / 2. } else { x };
        access::text(s, x, y, w, size, self.areas.len());
        #[cfg(test)]
        sweep::text(s, x, y, w, size, self.areas.len());
        o.push(Command::Text { x, y: y + c.x_height * size * 0.62, size, color, shape, rotation: 0. });
        w
    }
    /// Text cut short with an ellipsis. `y` is the centre.
    #[allow(clippy::too_many_arguments)]
    fn clipped(&mut self, o: &mut Vec<Command>, s: &str, x: f32, y: f32, w: f32, size: f32, color: u32) {
        #[cfg(test)]
        if self.width(s, size, false) > w {
            sweep::cut(s, self.areas.len());
        }
        self.raw_clipped(o, crate::lang::tr(s), x, y, w, size, color);
    }
    /// [`App::clipped`] for document text: never translated.
    #[allow(clippy::too_many_arguments)]
    fn raw_clipped(&mut self, o: &mut Vec<Command>, s: &str, x: f32, y: f32, w: f32, size: f32, color: u32) {
        let s: String = s.chars().take(600).map(|c| if c.is_control() { ' ' } else { c }).collect();
        if self.raw_width(&s, size, false) <= w {
            self.raw_label(o, &s, x, y, size, color, false);
            return;
        }
        let c = self.fonts.find("Carlito", false, false);
        let f = self.fonts.shape_text(&c, &s);
        let mut b = f.byte_at(((w - size * 0.8) / size).max(0.)).min(s.len());
        while !s.is_char_boundary(b) {
            b -= 1;
        }
        let s = format!("{}…", s[..b].trim_end());
        self.raw_label(o, &s, x, y, size, color, false);
    }
    /// [`App::raw_clipped`] without what does not fit of the middle: «Heading 1» and «Heading 2»
    /// are told apart by their end.
    #[allow(clippy::too_many_arguments)]
    fn middle_clipped(&mut self, o: &mut Vec<Command>, s: &str, x: f32, y: f32, w: f32, size: f32, color: u32) {
        let c = self.fonts.find("Carlito", false, false);
        let f = self.fonts.shape_text(&c, s);
        let room = w / size - 0.8;
        if f.width * size <= w || room < 3. || s.chars().count() > 300 || s.chars().any(char::is_control) {
            return self.raw_clipped(o, s, x, y, w, size, color);
        }
        let (mut a, mut b) = (f.byte_at(room * 0.7).min(s.len()), f.byte_at(f.width - room * 0.3).min(s.len()));
        while !s.is_char_boundary(a) {
            a -= 1;
        }
        while !s.is_char_boundary(b) {
            b += 1;
        }
        let s = format!("{}…{}", s[..a].trim_end(), s[b.max(a)..].trim_start());
        self.raw_label(o, &s, x, y, size, color, false);
    }
    #[allow(clippy::too_many_arguments)]
    fn button(&mut self, o: &mut Vec<Command>, s: &str, x: f32, y: f32, h: f32, a: Action, t: &Theme) -> f32 {
        let s = crate::lang::tr(s);
        let w = self.raw_width(s, SIZE, false) + 20.;
        let c = [x, y, w, h];
        if inside(c, self.mouse.0, self.mouse.1) {
            o.push(Command::Rect { x, y, w, h, color: t.over });
        }
        self.raw_label(o, s, x + 10., y + h / 2., SIZE, t.text, false);
        self.areas.push((c, a));
        w
    }
    /// The same with only a sign, and what it is called.
    #[allow(clippy::too_many_arguments)]
    fn sign_button(&mut self, o: &mut Vec<Command>, (s, name): (&str, &str), x: f32, y: f32, h: f32, a: Action, t: &Theme) -> f32 {
        let w = self.button(o, s, x, y, h, a, t);
        access::named([x, y, w, h], name);
        w
    }
    fn cross(o: &mut Vec<Command>, x: f32, y: f32, r: f32, color: u32) {
        for s in [1., -1.] {
            o.push(Command::Line { x0: x - r, y0: y - r * s, x1: x + r, y1: y + r * s, thickness: 1.3, color, dash: render::Dash::Solid });
        }
    }

    fn top(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        o.push(Command::Rect { x: 0., y: 0., w: aw, h: TAB_HEIGHT, color: t.background });
        o.push(Command::Rect { x: 0., y: TAB_HEIGHT, w: aw, h: BAR_HEIGHT, color: t.bar });
        self.paint_tabs(o, aw, t);
        let y = TAB_HEIGHT + 4.;
        let h = BAR_HEIGHT - 8.;
        self.paint_quick(o, aw, t);
        if self.has_ribbon() {
            self.paint_ribbon_tabs(o, aw, t);
        } else {
            self.paint_menu_bar(o, aw, y, h, t);
        }
        o.push(Command::Rect { x: 0., y: TAB_HEIGHT + BAR_HEIGHT - 1. / self.e, w: aw, h: 1. / self.e, color: t.line });
    }

    fn formula(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        use ::spreadsheet::r1c1;
        let y = TAB_HEIGHT + BAR_HEIGHT + self.format_height();
        o.push(Command::Rect { x: 0., y, w: aw, h: FORMULA_HEIGHT, color: t.field });
        let Some(View::Sheet(v)) = self.view() else { return };
        let (Some(h), Some((r, (f, c)))) = (v.sheet(), v.selection()) else { return };
        let one = r.f0 == r.f1 && r.c0 == r.c1 || h.merged_at(f, c) == Some(r);
        let (f, c) = h.merged_at(f, c).map_or((f, c), |m| (m.f0, m.c0));
        let name = if one {
            r1c1::name(::spreadsheet::Range::single(f, c))
        } else if r.f1 - r.f0 == ::spreadsheet::MAX_ROWS - 1 && r.c1 - r.c0 == ::spreadsheet::MAX_COLS - 1 {
            crate::lang::tr("Toda la hoja").into()
        } else {
            r1c1::name(r)
        };
        let (s, elsewhere) = arrays::shown(&v.workbook, &h, f, c);
        self.paint_box(o, &name, y, t);
        o.push(Command::Rect { x: 126., y: y + 4., w: 1. / self.e, h: FORMULA_HEIGHT - 8., color: t.line });
        let fx = self.paint_fx_button(o, y, t);
        let c = [fx, y + 1., (aw - fx - 10.).max(10.), FORMULA_HEIGHT - 3.];
        self.areas.push(([fx - 6., y, aw - fx + 6., FORMULA_HEIGHT], Action::TextField(FieldId::Formula)));
        match self.tabs[self.current].cell.as_ref().map(|c| c.field.clone()) {
            Some(_) if self.paint_rich_line(o, c, t) => {}
            Some(k) => {
                let face = self.fonts.find("Carlito", false, false);
                self.tints = self.tabs[self.current].cell.as_ref().map(|c| c.named.clone()).unwrap_or_default();
                let e = self.paint_field(o, &k, c, &face, SIZE, t.text, t);
                self.tints.clear();
                self.drawn_fields.push((FieldId::Formula, e));
            }
            None => self.raw_clipped(o, &s, c[0], y + FORMULA_HEIGHT / 2., c[2], SIZE, if elsewhere { t.muted } else { t.text }),
        }
        o.push(Command::Rect { x: 0., y: y + FORMULA_HEIGHT - 1. / self.e, w: aw, h: 1. / self.e, color: t.line });
    }

    /// Messages when there is no document to show.
    fn center(&mut self, o: &mut Vec<Command>, t: &Theme) {
        let [x, y, w, h] = self.content;
        let (cx, cy) = (x + w / 2., y + h / 2.);
        let mut v = vec![];
        let (title, detail) = match self.view() {
            None => {
                let (t, d, b) = self.welcome();
                v = b.into_iter().map(|(s, a)| (crate::lang::tr(s).to_string(), a)).collect();
                (t, d)
            }
            Some(View::Loading) => ("Abriendo…".into(), String::new()),
            Some(View::Error(e) | View::Foreign(e)) => {
                v = self.trouble_buttons();
                ("No se ha podido abrir".into(), crate::lang::message(e).into_owned())
            }
            _ => return,
        };
        let title = if self.password_button().is_some() { "Protegido con contraseña".into() } else { title };
        self.label(o, &title, cx, cy - 20., 22., t.text, true);
        // As wide as what is read without getting lost.
        let room = (self.content[2] - 24.).clamp(80., 640.);
        let detail: Vec<String> = crate::lang::tr(&detail).lines().take(5).flat_map(|l| self.lines(l, room, 15., 4)).collect();
        for (i, l) in detail.iter().enumerate() {
            self.raw_label(o, l, cx, cy + 10. + i as f32 * 20., 15., t.muted, true);
        }
        let below = cy + 34. + detail.len().saturating_sub(1) as f32 * 20.;
        self.center_buttons(o, &v, (cx, below), t);
    }

    fn bar(&self, vertical: bool) -> Option<(f64, f64, f64)> {
        match self.view()? {
            View::Sheet(v) => Some(v.bar(vertical)),
            View::Word(v) => Some(v.bar(vertical)),
            _ => None,
        }
    }
    /// Scrollbar thumb: track, start and length.
    fn handle(&self, vertical: bool) -> Option<(Rect, f32, f32)> {
        let (p, v, t) = self.bar(vertical)?;
        if t <= v + 0.5 {
            return None;
        }
        let [x, y, w, h] = self.content;
        let c = if vertical { [x + w, y, SCROLLBAR_WIDTH, h] } else { [x, y + h, w, SCROLLBAR_WIDTH] };
        let len = if vertical { h } else { w };
        let g = ((v / t) as f32 * len).max(28.).min(len);
        let p = (p / (t - v)) as f32 * (len - g);
        Some((c, if !vertical && self.sheet_rtl() { len - g - p } else { p }, g))
    }
    fn bars(&mut self, o: &mut Vec<Command>, t: &Theme) {
        let [x, y, w, h] = self.content;
        if self.bar(true).is_none() {
            return;
        }
        o.push(Command::Rect { x: x + w, y, w: SCROLLBAR_WIDTH, h: h + SCROLLBAR_WIDTH, color: t.bar });
        o.push(Command::Rect { x, y: y + h, w, h: SCROLLBAR_WIDTH, color: t.bar });
        for v in [true, false] {
            let Some((c, p, g)) = self.handle(v) else { continue };
            let active = inside(c, self.mouse.0, self.mouse.1) || matches!(self.dnd, Drag::Bar { vertical, .. } if vertical == v);
            let color = if active { t.muted } else { t.handle };
            o.push(if v {
                Command::Rect { x: c[0] + 3., y: c[1] + p, w: SCROLLBAR_WIDTH - 6., h: g, color }
            } else {
                Command::Rect { x: c[0] + p, y: c[1] + 3., w: g, h: SCROLLBAR_WIDTH - 6., color }
            });
            self.areas.push((c, Action::Bar(v)));
        }
    }

    fn footer(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let y = ah - FOOTER_HEIGHT;
        let m = y + FOOTER_HEIGHT / 2.;
        o.push(Command::Rect { x: 0., y, w: aw, h: FOOTER_HEIGHT, color: t.bar });
        o.push(Command::Rect { x: 0., y, w: aw, h: 1. / self.e, color: t.line });
        let mut right = aw - 6.;
        if let Some(z) = self.zoom_now() {
            for (s, a) in [("+".to_string(), Action::Zoom(1)), (crate::regional::percent((z * 100.).round()), Action::Shared(shared::Cmd::Zoom(shared::zoom::Op::Menu))), ("−".into(), Action::Zoom(-1))] {
                right -= self.width(&s, SIZE, false) + 20.;
                self.button(o, &s, right, y + 1., FOOTER_HEIGHT - 2., a, t);
            }
            if matches!(self.view(), Some(View::Word(_))) {
                right -= self.width("Ajustar", SIZE, false) + 20.;
                self.button(o, "Ajustar", right, y + 1., FOOTER_HEIGHT - 2., Action::Fit, t);
                if self.current_notes().is_some() {
                    right -= self.width("Notas", SIZE, false) + 20.;
                    self.button(o, "Notas", right, y + 1., FOOTER_HEIGHT - 2., Action::Notes, t);
                }
            }
        }
        if self.is_presentation() && !self.is_current_drawing() {
            right -= self.width("Notas", SIZE, false) + 20.;
            self.button(o, "Notas", right, y + 1., FOOTER_HEIGHT - 2., Action::Notes, t);
        }
        let Some(p) = self.tabs.get(self.current) else { return };
        if p.is_loading && !matches!(p.view, View::Loading) {
            let s = if self.is_apart(p.id) { "Cambiando…" } else { "Leyendo…" };
            let w = self.width(s, SIZE, false) + 14.;
            right -= w;
            self.label(o, s, right, m, SIZE, t.muted, false);
        }
        let n = self.tabs[self.current].warnings.len();
        if n > 0 {
            let s = if n == 1 { "Aviso: 1".to_string() } else { trf!("Avisos: {}", n) };
            right -= self.width(&s, SIZE, false) + 20.;
            let c = [right, y + 1., aw, FOOTER_HEIGHT - 2.];
            o.push(Command::Rect { x: c[0], y: c[1] + 3., w: self.width(&s, SIZE, false) + 20., h: c[3] - 6., color: t.warning });
            let w = self.button(o, &s, right, y + 1., FOOTER_HEIGHT - 2., Action::Warnings, t);
            debug_assert!(w > 0.);
        }
        right -= 10.;
        right -= self.paint_extend(o, right, y, t);
        right -= self.paint_updates_sign(o, right, y, t);
        let words = self.writer_count();
        let count = words.as_ref().map(|c| format!("     {c}")).unwrap_or_default();
        let word = match self.view() {
            Some(View::Word(v)) if v.is_web() => Some(crate::lang::tr("Vista web").to_string()),
            Some(View::Word(v)) => Some(if v.slides.is_some() { trf!("Diapositiva {} de {}", v.current_page() + 1, v.pages.len()) } else { trf!("Página {} de {}", v.shown_page() + 1, v.pages.len()) }),
            Some(View::Slides(v)) if v.in_master() => v.master_status(),
            Some(View::Slides(v)) => Some(if v.is_drawing() { trf!("Página {} de {}", v.current + 1, v.num()) } else { trf!("Diapositiva {} de {}", v.current + 1, v.num()) } + &v.layer_status() + &v.place_status()),
            _ => None,
        };
        if let Some(s) = word {
            if !self.tabs[self.current].is_loading && self.paint_places(o, &s, words.as_deref(), right, y, t) {
                return;
            }
            let s = if self.tabs[self.current].is_loading { "Preparando páginas…".into() } else { s + &count };
            self.clipped(o, &s, 12., m, right - 12., SIZE, t.text);
            return;
        }
        let sums = self.sums();
        let Some(View::Sheet(v)) = self.view() else { return };
        if v.selection().is_some() {
            let k = (self.tabs[self.current].id, v.idx, v.selection_key());
            if self.summary.as_ref().is_none_or(|x| x.0 != k) {
                let s = v.summary(sums);
                // Moving around does not change it, but from one table to another.
                let same = self.summary.is_some() && self.rows_shown.as_ref().is_some_and(|x| x.0 == (k.0, k.1));
                let shown = if same && v.workbook.sheets.get(v.idx).is_some_and(|h| h.tables.len() < 2) { None } else { Some(((k.0, k.1), v.rows_shown())) };
                self.summary = Some((k, s));
                if shown.is_some() {
                    self.rows_shown = shown;
                }
            }
        }
        let rows = self.rows_shown.as_ref().filter(|x| self.summary.as_ref().is_some_and(|y| x.0 == (y.0.0, y.0.1))).and_then(|x| x.1.clone());
        let both = [rows, self.summary.as_ref().and_then(|r| r.1.clone())].into_iter().flatten().collect::<Vec<_>>().join("    ");
        if let Some(s) = Some(both).filter(|s| !s.is_empty()) {
            let w = self.width(&s, SIZE, false);
            if w < right * 0.7 {
                right -= w + 10.;
                self.label(o, &s, right, m, SIZE, t.text, false);
            }
        }
        // Sheet tabs.
        right -= self.paint_group(o, right, y, t);
        self.habits.footer = (y, right, right);
        let Some(View::Sheet(v)) = self.view() else { return };
        let idx = v.idx;
        let group: Vec<usize> = if v.grouped() > 0 { v.chosen_sheets() } else { vec![] };
        let sheets: Vec<(usize, String, Option<u32>)> =
            v.workbook.sheets.iter().enumerate().filter(|h| !h.1.hidden).map(|(i, h)| (i, h.name.clone(), h.tab_color)).collect();
        let widths: Vec<f32> = sheets.iter().map(|h| (self.raw_width(&h.1, SIZE, false) + 20.).min(260.)).collect();
        let fits = |from: usize, x: f32| {
            let mut x = x;
            (from..widths.len()).take_while(|i| {
                x += widths[*i];
                x <= right
            }).count()
        };
        let mut x = 4.;
        let every = fits(0, x) == sheets.len();
        if every {
            self.first_sheet_tab = 0;
        } else {
            for (s, d) in [("‹", -1), ("›", 1)] {
                x += self.button(o, s, x, y + 1., FOOTER_HEIGHT - 2., Action::ScrollSheetTabs(d), t);
            }
            // No further than the last ones, in sight.
            let mut room = right - x;
            let last = widths.iter().rev().take_while(|w| {
                room -= **w;
                room >= 0.
            }).count().max(1);
            self.first_sheet_tab = self.first_sheet_tab.min(sheets.len().saturating_sub(last));
        }
        for (k, (i, n, c)) in sheets.iter().enumerate().skip(self.first_sheet_tab) {
            let w = widths[k];
            if x + w > right && k > self.first_sheet_tab {
                break;
            }
            let bbox = [x, y + 1., w.min((right - x).max(20.)), FOOTER_HEIGHT - 2.];
            let over = inside(bbox, self.mouse.0, self.mouse.1);
            let chosen = *i == idx || group.contains(i);
            // In a group, the one in view stands out from the others.
            let (color, ink) = if *i == idx && !group.is_empty() { (Some(t.accent), 0xFFFFFF) } else { (None, t.text) };
            if let Some(color) = color {
                o.push(Command::Rect { x, y: bbox[1], w: bbox[2], h: bbox[3], color });
            } else if chosen || over {
                o.push(Command::Rect { x, y: bbox[1], w: bbox[2], h: bbox[3], color: if chosen { t.field } else { t.over } });
            }
            if let Some(c) = c.filter(|_| group.is_empty() || !chosen).or(chosen.then_some(t.accent)) {
                o.push(Command::Rect { x, y: y + FOOTER_HEIGHT - 3., w: bbox[2], h: 3., color: c });
            }
            match self.sheet_name.as_ref().filter(|n| n.0 == *i).map(|n| n.1.clone()) {
                Some(k) => {
                    let width = (self.raw_width(&k.text, SIZE, false) + 20.).max(90.);
                    o.push(Command::Rect { x, y: bbox[1], w: width, h: bbox[3], color: t.field });
                    o.extend(render::frame(x, bbox[1], width, bbox[3] - 1., 1.5, t.accent));
                    let face = self.fonts.find("Carlito", false, false);
                    let c = [x + 8., bbox[1], width - 16., bbox[3]];
                    let e = self.paint_field(o, &k, c, &face, SIZE, t.text, t);
                    self.drawn_fields.push((FieldId::SheetName, e));
                    self.areas.push(([x, bbox[1], width, bbox[3]], Action::TextField(FieldId::SheetName)));
                    x += width;
                }
                None => {
                    self.raw_clipped(o, n, x + 10., m, bbox[2] - 18., SIZE, ink);
                    self.areas.push((bbox, Action::Sheet(*i)));
                    x += w;
                }
            }
        }
        self.paint_sheet_gap(o, y, t);
        if x + 28. < right {
            x += 2. + self.button(o, "+", x + 2., y + 1., FOOTER_HEIGHT - 2., Action::NewSheet, t);
        }
        self.habits.footer.1 = x;
    }

    fn find_box(&mut self, o: &mut Vec<Command>, aw: f32, y: f32, t: &Theme) {
        let Some(query) = self.query.clone() else { return };
        let changes = self.replacement.clone();
        // Beside the side panels, if there is room.
        let c = self.content;
        let (left, right) = if c[2] > 480. { (c[0], c[0] + c[2] + SCROLLBAR_WIDTH) } else { (0., aw) };
        let w = 640f32.min(right - left - 32.);
        let (x, y, h) = (right - w - 24., y + 8., if changes.is_some() { 72. } else { 38. });
        o.push(Command::Rect { x, y, w, h, color: t.bar });
        o.extend(render::frame(x, y, w, h, 1., t.line));
        // The box covers what is underneath.
        self.panel([x, y, w, h], Action::TextField(FieldId::Search));
        // Right of the fields: options, the count and five buttons.
        let right_side = if w < 480. { 142. } else { 258. };
        let options = self.option_buttons(o, x + w - right_side - 4., y + 6., t);
        let face = self.fonts.find("Carlito", false, false);
        let any = !query.text.is_empty() || !self.shared.format.empty();
        // The buttons that replace may need more than what is right of the first field.
        let replacing = self.width("Reemplazar", SIZE, false) + self.width("Todo", SIZE, false) + self.raw_width("A¶", 13., false) + 76.;
        let bx_replace = x + w - right_side.max(replacing);
        for (i, (k, track, which)) in [(Some(query), "Buscar", FieldId::Search), (changes.clone(), "Reemplazar por", FieldId::ReplaceField)].into_iter().enumerate() {
            let Some(k) = k else { continue };
            let whole = w - right_side - 12.;
            // In a narrow window the second one also takes the room under the options.
            let wide = if i == 1 && whole - options < 130. { whole } else { whole - options };
            let wide = if i == 1 { wide.min(bx_replace - x - 12.) } else { wide };
            let c = [x + 6., y + 6. + i as f32 * 34., wide.max(20.), 26.];
            let focus = self.focus == Some(which);
            o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
            o.extend(render::frame(c[0], c[1], c[2], c[3], if focus { 2. } else { 1. }, if focus { t.accent } else { t.handle }));
            if k.text.is_empty() {
                self.label(o, track, c[0] + 8., c[1] + 13., SIZE, t.muted, false);
            }
            let inside = [c[0] + 6., c[1] + 1., c[2] - 12., c[3] - 2.];
            if focus || !k.text.is_empty() {
                let mut v = vec![];
                let e = self.paint_field(&mut v, &k, inside, &face, SIZE, t.text, t);
                if !focus {
                    // Without the cursor bar, which is the last thing before the clip is closed.
                    v.remove(v.len() - 2);
                }
                o.extend(v);
                self.drawn_fields.push((which, e));
            }
            self.areas.push((c, Action::TextField(which)));
        }
        let (n, c) = self.match_count();
        let r = match self.herr.failure.filter(|_| any) {
            Some(f) => crate::lang::tr(tools::failure_text(f)).to_string(),
            None if !any => String::new(),
            None if self.searching.is_some() => crate::lang::tr("Buscando…").to_string(),
            None if n == 0 => crate::lang::tr("Sin resultados").to_string(),
            None => trf!("{} de {}", c + 1, n),
        };
        let bx = x + w - right_side;
        if right_side > 200. {
            self.raw_clipped(o, &r, bx + 4., y + 19., 112., 13., if self.herr.failure.is_some() && any { t.accent } else { t.muted });
        }
        let mut bx2 = x + w - 139.;
        let list = self.herr.list.is_some();
        for (s, a) in [("☰", Action::Herr(tools::Hr::FindAll)), ("⇄", Action::ReplaceField), ("‹", Action::Next(-1)), ("›", Action::Next(1)), ("×", Action::CloseSearch)] {
            match s {
                "☰" => access::named([bx2, y + 5., 26., 28.], "Todos los resultados"),
                "⇄" => access::named([bx2, y + 5., 26., 28.], "Buscar y reemplazar"),
                _ => {}
            }
            if list && s == "☰" {
                o.push(Command::Rect { x: bx2, y: y + 5., w: 26., h: 28., color: t.over });
            }
            let c = [bx2, y + 5., 26., 28.];
            if inside(c, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.over });
            }
            self.label(o, s, bx2 + 13., y + 19., SIZE, t.text, true);
            self.areas.push((c, a));
            bx2 += 27.;
        }
        if changes.is_some() {
            let a = self.button(o, "Reemplazar", bx_replace + 4., y + 39., 28., Action::Replace(false), t);
            let b = self.button(o, "Todo", bx_replace + 8. + a, y + 39., 28., Action::Replace(true), t);
            access::named([bx_replace + 8. + a, y + 39., b, 28.], "Reemplazar todo");
            self.new_format_button(o, bx_replace + 12. + a + b, y + 39., t);
        }
        self.paint_results(o, x, y + h + 4., w, t);
    }

    /// Where to cut a word that is wider than `w`: after a bar if there is one near the end.
    fn cut(&mut self, q: &str, size: f32, w: f32) -> Option<usize> {
        // Beyond these it is cut without measuring the rest.
        let mut n = q.char_indices().nth(400).map_or(q.len(), |c| c.0);
        let mut wide = self.raw_width(&q[..n], size, false);
        if wide <= w {
            return (n < q.len()).then_some(n);
        }
        while wide > w {
            let to = ((n as f32 * w / wide) as usize).min(n - 1);
            n = (0..=to).rev().find(|i| q.is_char_boundary(*i)).unwrap_or(0);
            if n == 0 {
                return q.char_indices().nth(1).map(|c| c.0);
            }
            wide = self.raw_width(&q[..n], size, false);
        }
        let bar = q[..n].rfind(['/', '\\']).map(|i| i + 1).filter(|i| *i > n / 2);
        Some(bar.unwrap_or(n))
    }
    /// Text in lines no wider than a given width.
    fn lines(&mut self, s: &str, w: f32, size: f32, max: usize) -> Vec<String> {
        let mut v = vec![];
        for p in s.split('\n') {
            let mut l = String::new();
            for mut q in p.split(' ') {
                // A word wider than the line, as a path can be, is cut.
                while let Some(n) = self.cut(q, size, w) {
                    if !l.is_empty() {
                        v.push(std::mem::take(&mut l));
                    }
                    v.push(q[..n].to_string());
                    q = &q[n..];
                    if v.len() >= max {
                        v.push("…".into());
                        return v;
                    }
                }
                let con = if l.is_empty() { q.to_string() } else { format!("{l} {q}") };
                if !l.is_empty() && self.raw_width(&con, size, false) > w {
                    v.push(std::mem::replace(&mut l, q.to_string()));
                } else {
                    l = con;
                }
                if v.len() >= max {
                    v.push("…".into());
                    return v;
                }
            }
            v.push(l);
        }
        v
    }
    fn paint_comment(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some((s, x, y)) = self.comment.clone().filter(|_| self.menu.is_none() && self.filter.is_none() && self.prompt.is_none() && self.dnd == Drag::No) else { return };
        let v = self.lines(&s, 300f32.min(aw - 40.), SIZE, 18);
        let w = v.iter().map(|l| self.raw_width(l, SIZE, false)).fold(0f32, f32::max).min(aw - 30.) + 20.;
        let h = v.len() as f32 * 18. + 14.;
        let x = (x + 14.).min(aw - w - 4.).max(2.);
        let y = if y + 18. + h < ah { y + 18. } else { (y - h - 8.).max(2.) };
        o.push(Command::Overlay { x: x + 2., y: y + 3., w, h, color: 0, alpha: 0.18 });
        o.push(Command::Rect { x, y, w, h, color: if self.dark { t.bar } else { 0xFFF8DC } });
        o.extend(render::frame(x, y, w, h, 1., if self.dark { t.line } else { 0xD8C77A }));
        for (i, l) in v.iter().enumerate() {
            self.raw_clipped(o, l, x + 10., y + 16. + i as f32 * 18., w - 14., SIZE, t.text);
        }
    }
    fn warnings_list(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(p) = self.tabs.get(self.current) else { return };
        let mut v: Vec<String> = p.warnings.iter().take(14).map(|a| crate::lang::message(a).into_owned()).collect();
        if p.warnings.len() > 14 {
            v.push(trf!("y {} más", p.warnings.len() - 14));
        }
        let w = 560f32.min(aw - 20.);
        let h = v.len() as f32 * 22. + 16.;
        let (x, y) = (aw - w - 10., ah - FOOTER_HEIGHT - h - 6.);
        o.push(Command::Rect { x, y, w, h, color: t.bar });
        o.extend(render::frame(x, y, w, h, 1., t.line));
        for (i, s) in v.iter().enumerate() {
            let mut c = s.chars();
            let s: String = c.next().map(|p| p.to_uppercase().chain(c).collect()).unwrap_or_default();
            self.clipped(o, &s, x + 12., y + 19. + i as f32 * 22., w - 24., SIZE, t.text);
        }
        self.areas.push(([x, y, w, h], Action::Warnings));
    }

    // ---------- Input ----------

    /// The results of a search in another thread that has not ended are not waited for.
    fn stop_searching(&mut self) {
        self.search_seq += 1;
        if let Some(b) = self.searching.take() {
            b.store(true, Relaxed);
        }
    }
    /// If the cells that were selected to search in them may be others now, the search is closed:
    /// in the rest of the sheet it would change what nobody chose.
    fn selection_moved(&mut self) -> bool {
        let Some(p) = self.tabs.get_mut(self.current) else { return false };
        let moves = p.editor.as_ref().map_or(0, ::spreadsheet::edit::Editor::moves);
        let View::Sheet(v) = &mut p.view else { return false };
        let moved = v.only.as_ref().is_some_and(|o| o.moves != Some(moves));
        if moved {
            v.only = None;
            self.close_search();
        }
        moved
    }
    fn find_again(&mut self) {
        self.habits.offered = false;
        self.stop_searching();
        if self.selection_moved() {
            return;
        }
        let Some(s) = self.query.as_ref().map(|b| b.text.clone()) else { return };
        self.habits.first_hit = true;
        // What is being written is looked at as it is now.
        if !self.leave_shape_text() {
            return;
        }
        self.cycle_options();
        let master = self.master_of(&s);
        // In a huge sheet, searching on every key would freeze the window.
        if let Some(View::Sheet(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            let Some(master) = master.clone() else {
                v.forget_hits();
                return;
            };
            let scope = v.scope();
            if !master.empty() && many_cells(v, &scope.sheets) {
                v.forget_hits();
                let stop = Arc::new(AtomicBool::new(false));
                let (l, em, n, p) = (v.workbook.clone(), self.sender.clone(), self.search_seq, stop.clone());
                let thread = move || {
                    let r = crate::sheet_view::found(&l, &scope, &master, &p);
                    if !p.load(Relaxed) {
                        em(Event::Found(n, r));
                    }
                };
                if std::thread::Builder::new().spawn(thread).is_ok() {
                    self.searching = Some(stop);
                }
                return;
            }
        }
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Sheet(v)) => {
                let p = master.unwrap_or_else(search::Pattern::nothing);
                let cells = crate::sheet_view::found(&v.workbook, &v.scope(), &p, &Default::default());
                self.sheet_hits(cells, Some(&p));
            }
            Some(View::Word(v)) => v.find(&s),
            Some(View::Slides(_)) => self.find_slides(&s),
            _ => {}
        }
    }
    /// After a change, the results are brought up to date without moving the view.
    fn find_again_here(&mut self) {
        self.stop_searching();
        if self.selection_moved() {
            return;
        }
        let Some(s) = self.query.as_ref().map(|b| b.text.clone()) else { return };
        self.cycle_options();
        let master = self.master_of(&s);
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Sheet(v)) => {
                let scope = v.scope();
                if many_cells(v, &scope.sheets) {
                    self.close_search();
                } else {
                    let p = master.unwrap_or_else(search::Pattern::nothing);
                    v.matches = crate::sheet_view::found(&v.workbook, &scope, &p, &Default::default());
                    v.in_shapes = v.found_in_shapes(&p, &mut self.fonts);
                    v.which = v.which.min(v.hit_count().saturating_sub(1));
                }
            }
            Some(View::Word(v)) => v.find_again(&s),
            Some(View::Slides(_)) => self.find_again_slides(&s),
            _ => {}
        }
    }
    fn close_search(&mut self) {
        if let Some(q) = self.query.as_ref().filter(|q| !q.text.is_empty()) {
            self.habits.last_query = q.text.clone();
        }
        (self.query, self.replacement, self.focus) = (None, None, None);
        self.shared.format = Default::default();
        self.shared.new_format = Default::default();
        self.herr.list = None;
        self.find_again();
        self.habits.first_hit = false;
        for p in &mut self.tabs {
            match &mut p.view {
                View::Sheet(v) => {
                    v.forget_hits();
                    v.end_seeking();
                    v.only = None;
                }
                View::Word(v) => {
                    v.matches.clear();
                    v.search_selection(false);
                }
                View::Slides(v) => (v.extra.matches, v.extra.sought) = (vec![], None),
                _ => {}
            }
        }
    }
    fn next(&mut self, d: i32) {
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Sheet(_)) => self.next_sheet_hit(d),
            Some(View::Word(v)) => v.next(d),
            Some(View::Slides(_)) => self.next_slides_match(d),
            _ => {}
        }
    }
    fn zoom(&mut self, d: i32) {
        const ZOOM_STEPS: [f32; 14] = [0.25, 0.5, 0.67, 0.75, 0.9, 1., 1.1, 1.25, 1.5, 1.75, 2., 2.5, 3., 4.];
        let new = |z: f32| match d {
            0 => 1.,
            d if d > 0 => ZOOM_STEPS.iter().copied().find(|p| *p > z + 0.01).unwrap_or(4.),
            _ => ZOOM_STEPS.iter().rev().copied().find(|p| *p < z - 0.01).unwrap_or(0.25),
        };
        if self.sorter_zoom(d) {
            return;
        }
        if let (0, Some(View::Slides(v))) = (d, self.tabs.get_mut(self.current).map(|p| &mut p.view)) {
            v.fit_window();
            return self.zoom_used();
        }
        self.zoom_with(new);
    }
    fn zoom_with(&mut self, new: impl Fn(f32) -> f32) {
        let mouse = self.mouse;
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Sheet(v)) => v.set_zoom_at(new(v.zoom()), mouse),
            Some(View::Word(v)) => v.set_zoom_at(new(v.zoom), mouse),
            Some(View::Slides(v)) => v.set_zoom_at(new(v.zoom()), mouse),
            _ => {}
        }
        self.zoom_used();
    }
    fn convert(&mut self) {
        self.confirm_cell(0, 0);
        if self.password_blocks_conversion() {
            return;
        }
        let Some(p) = self.tabs.get_mut(self.current).filter(|p| p.conversion.is_none()) else { return };
        p.note = None;
        if libreoffice::program().is_none() {
            p.note = Some("LibreOffice no está instalado".into());
            return;
        }
        let Some(base) = libreoffice::cache() else { return };
        // With unsaved changes, a copy of what is shown is converted.
        let path = if p.is_modified() || p.path.as_os_str().is_empty() {
            match p.temp_copy() {
                Ok(r) => r,
                Err(e) => {
                    p.note = Some(trf!("Ver con LibreOffice: {}", e));
                    return;
                }
            }
        } else {
            p.path.clone()
        };
        let c = Arc::new(AtomicBool::new(false));
        (p.conversion, p.pdf) = (Some(c.clone()), false);
        let (id, em) = (p.id, self.sender.clone());
        std::thread::spawn(move || em(Event::Converted(id, libreoffice::convert(&path, &base, &c))));
    }

    fn make(&mut self, a: Action) -> Option<WindowCommand> {
        let a = self.with_last_color(a);
        if matches!(a, Action::Undo | Action::Redo) && self.undo_in_place(a == Action::Redo) {
            self.menu = None;
            return None;
        }
        if self.side_before(a) {
            return None;
        }
        self.leave_in_place();
        // What is only of the text does not wait for the file being written.
        if !matches!(a, Action::Undo | Action::Redo | Action::Bold | Action::Italic | Action::Underline | Action::Tab(_) | Action::Sheet(_)) {
            self.finish_saving();
        }
        self.note_order(a);
        self.ribbon_noted(a);
        self.drawing_order(a);
        if let Some(r) = self.shape_text_order(a) {
            self.menu = None;
            return r;
        }
        if !matches!(a, Action::FilterMark(_) | Action::FilterDates(_) | Action::FilterSort(_) | Action::FilterAccept) {
            self.filter = None;
        }
        match a {
            Action::Ribbon(o) => return self.ribbon_op(o),
            Action::MyBars(o) => return self.my_bars_op(o),
            Action::Writer(m) => return self.writer_op(m),
            Action::Side(o) => return self.side_cmd(o),
            Action::Dialog(d) => {
                if let Some(o) = self.sheets_file(d).or_else(|| self.replace_sheet_image(d)) {
                    return Some(o);
                }
                self.dialog_action(d);
                return self.books_file().or_else(|| self.run_chosen());
            }
            Action::Filter => self.toggle_filter(),
            Action::MailMerge(o) => return self.merge_cmd(o),
            Action::OpenHeaderFooter(footer) => self.open_header_footer(footer),
            Action::PrintDialog(p) => return self.click_print(p),
            Action::Equation => {
                self.open_equation(false);
            }
            Action::CloseEquation(on) => self.close_equation(on),
            Action::EquationPiece(i) => self.equation_piece(i),
            Action::FilterMenu(c) => {
                if self.confirm_cell(0, 0) {
                    self.open_filter(c)
                }
            }
            Action::FilterMark(i) => self.mark_filter(i),
            Action::FilterDates(o) => self.filter_date_op(o),
            Action::FilterSort(d) => self.sort_filter(d),
            Action::FilterAccept => self.accept_filter(),
            Action::FilterClose => {}
            Action::Data(d) => return self.data_op(d),
            Action::Herr(h) => return self.tools_op(h),
            Action::Shared(c) => return self.shared_cmd(c),
            Action::Menus(g) => return self.menus_cmd(g),
            Action::Windows(w) => return self.windows_cmd(w),
            Action::Picker(o) => return self.picker_op(o),
            Action::Letters(o) => self.letters_op(o),
            Action::Lists(o) => self.lists_op(o),
            Action::ObjectsPane(p) => self.objects_pane_cmd(p),
            Action::Keys(o) => return self.keys_op(o),
            Action::Habit(h) => return self.habit(h),
            Action::Tab(i) => self.choose(i),
            Action::TabList => self.list_tabs(),
            Action::Close(i) => self.request_close(i),
            Action::CloseCurrent => self.request_close(self.current),
            Action::Open => return Some(WindowCommand::Dialog),
            Action::Find => {
                if matches!(self.view(), Some(View::Sheet(_) | View::Word(_) | View::Slides(_))) && self.confirm_cell(0, 0) {
                    if self.query.is_none() {
                        self.search_what_is_selected();
                        self.offer_search();
                    }
                    self.query.get_or_insert_default().all();
                    self.focus = Some(FieldId::Search);
                }
            }
            Action::Libreoffice => self.convert(),
            Action::Cancel => {
                if let Some(c) = self.tabs.get(self.current).and_then(|p| p.conversion.as_ref()) {
                    c.store(true, Relaxed);
                }
            }
            Action::Theme => {
                self.dark = !self.dark;
                crate::save_theme(self.dark);
                self.program.ask(windows::Ask::Dark(self.dark));
            }
            Action::Sheet(i) => {
                if !self.señalando() && !self.confirm_cell(0, 0) {
                    return None;
                }
                if let Some(View::Sheet(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
                    v.go_to_sheet(i);
                }
                self.mark();
                self.find_again();
            }
            Action::ScrollSheetTabs(d) => self.first_sheet_tab = (self.first_sheet_tab as i32 + d).max(0) as usize,
            Action::Zoom(d) => self.zoom(d),
            Action::Fit => return self.shared_cmd(shared::Cmd::Zoom(shared::zoom::Op::Set(shared::zoom::Choice::Width))),
            Action::Warnings => self.show_warnings = !self.show_warnings,
            Action::Next(d) => self.go_to_hit(d),
            Action::CloseSearch => {
                self.close_search();
                self.write_where_found();
            }
            Action::Bar(_) | Action::TextField(_) => {}
            Action::Spell(o) => return self.spell_cmd(o),
            Action::Common(o) => return self.common_op(o),
            Action::Password(o) => return self.password_action(o),
            Action::Trouble(o) => self.trouble_action(o),
            Action::Signing(o) => return self.signing_action(o),
            Action::PdfForm => self.open_pdf_form(),
            Action::PdfCopy => self.open_form_copy(),
            Action::WriterLayout(m) => return self.writer_layout_cmd(m),
            Action::Help(a) => return self.help_cmd(a),
            Action::Complete(i) => {
                self.complete(i as usize);
            }
            Action::New => self.new_workbook(),
            Action::NewDocument => self.new_document(),
            Action::NewCustom | Action::RecentMenu(_) => return self.suite_cmd(a),
            Action::Save => return self.save(After::Nothing),
            Action::SaveAs => {
                self.following = After::Nothing;
                return self.save_as();
            }
            Action::SaveThen(t) => return self.save(t),
            Action::PrintEnd(t, stop) => return self.print_end(t, stop),
            Action::DontSave(t) => return self.dont_save(t),
            Action::Overwrite => return self.overwrite(),
            Action::WithoutLog => return self.save_without_log(),
            Action::KeepCsv => return self.keep_csv(),
            Action::SaveSheetAs(ext) => return self.save_sheet_as(ext),
            Action::Cancelled => {
                self.following = After::Nothing;
                self.shared.files.version = None;
                self.forget_export();
            }
            Action::ExportPdf => return self.request_pdf(),
            Action::Print => self.print(),
            Action::Present => return self.present(false),
            Action::PresentHere => return self.present(true),
            Action::Notes => match self.slides() {
                Some(v) => v.without_notes = !v.without_notes,
                None => self.show_notes = !self.show_notes,
            },
            Action::FileMenu
            | Action::StylesMenu
            | Action::FontsMenu
            | Action::MenuSize
            | Action::MenuColor(_)
            | Action::BordersMenu
            | Action::ChartMenu
            | Action::FormatMenu
            | Action::HiddenButtons
            | Action::LineSpacingMenu
            | Action::InsertMenu
            | Action::PageMenu
            | Action::TableMenu => self.drop_down(a),
            Action::CloseMenu | Action::MenuOff => self.menu = None,
            Action::ReplaceField => {
                if self.replacement.take().is_none() {
                    self.replacement = Some(TextField::default());
                    self.focus = Some(FieldId::ReplaceField);
                } else {
                    self.focus = Some(FieldId::Search);
                }
                // In a sheet one looks at the results and the other at the formulas.
                if self.herr.formulas.is_none() && matches!(self.view(), Some(View::Sheet(_))) {
                    self.find_again();
                }
            }
            Action::Replace(all) => {
                self.habits.first_hit = false;
                self.replace(all);
            }
            Action::Paste | Action::PasteValues => {
                self.values_only = a == Action::PasteValues;
                self.habits.values_now = false;
                self.shared.special = None;
                return Some(WindowCommand::Paste);
            }
            Action::PasteAs(l) => {
                (self.pasting.how, self.values_only) = (Some(l), false);
                return Some(WindowCommand::Paste);
            }
            Action::PastedAs(l) => {
                self.menu = None;
                return self.paste_again(l);
            }
            Action::PastedMenu => self.pasted_menu(),
            Action::Undo | Action::Redo if matches!(self.view(), Some(View::Sheet(_))) => {
                if self.is_editing() {
                    let redo = a == Action::Redo;
                    if !self.undo_typed(redo) && !redo && !self.typed_can().1 {
                        self.cancel_cell();
                    }
                } else {
                    self.sheet_undo(a == Action::Redo);
                }
            }
            Action::Copy | Action::Cut if matches!(self.view(), Some(View::Sheet(_))) => return self.copy_sheet(a == Action::Cut),
            Action::Impress(o) => return self.impress_op(o),
            Action::All if self.is_presentation() => return self.slides_cmd(a),
            Action::All if self.all_picks() => {}
            Action::All => {
                if matches!(self.view(), Some(View::Word(_))) {
                    // Just opened, it is not known what is a header.
                    let _ = self.load_word();
                }
                match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
                    Some(View::Sheet(v)) => v.all(),
                    Some(View::Word(v)) => v.all(),
                    _ => {}
                }
            }
            _ => match self.view() {
                Some(View::Sheet(_)) => return self.sheet_cmd(a),
                Some(View::Word(_)) => return self.word_cmd(a),
                Some(View::Slides(_)) => return self.slides_cmd(a),
                _ => {}
            },
        }
        None
    }
    /// Field being typed in.
    fn field(&mut self, c: FieldId) -> Option<&mut TextField> {
        match c {
            FieldId::Cell | FieldId::Formula => self.tabs.get_mut(self.current)?.cell.as_mut().map(|c| &mut c.field),
            FieldId::Search => self.query.as_mut(),
            FieldId::ReplaceField => self.replacement.as_mut(),
            FieldId::Filter => self.filter.as_mut().map(|p| &mut p.field),
            FieldId::Merge => self.merge.as_mut().map(|p| &mut p.filter),
            FieldId::Print(k) => self.print_field(k),
            FieldId::Equation => self.equation.as_mut().map(|p| &mut p.field),
            FieldId::Data(i) => self.data_field(i),
            FieldId::SheetName => self.sheet_name.as_mut().map(|n| &mut n.1),
            FieldId::Common => self.common_field(),
            FieldId::Writer(i) => self.writer_field(i),
            FieldId::Notes => self.slides()?.notes_field.as_mut(),
            FieldId::Dialog(i) if self.dialog.is_some() => self.dialog.as_mut().map(|d| d.fields.entry(i).or_default()),
            FieldId::Dialog(i) => self.form_field(i),
            FieldId::Picker => self.picker.open.as_mut().map(|p| &mut p.field),
            FieldId::Rect => self.data.bbox.as_mut(),
            FieldId::Side(s, i) => self.side_field(s, i),
        }
    }
    /// Puts a field's cursor where the mouse is.
    fn record(&mut self, which: FieldId, x: f32, y: f32, extend: bool) {
        let Some(e) = self.drawn_fields.iter().find(|e| e.0 == which).map(|e| e.1.clone()) else { return };
        let Some(c) = self.field(which).map(|c| c.clone()) else { return };
        let i = self.rich_byte_at(which, x, y).unwrap_or_else(|| self.byte_at(&c, &e, x, y));
        if let Some(c) = self.field(which) {
            c.set(i, extend);
        }
    }
    fn area(&self, x: f32, y: f32) -> Option<Action> {
        self.areas.iter().rev().find(|z| inside(z.0, x, y)).map(|z| z.1)
    }

    /// Returns whether a redraw is needed and which cursor applies.
    pub fn move_to(&mut self, x: f32, y: f32) -> (bool, Cursor) {
        if self.show.is_some() {
            return self.show_window_move(x, y);
        }
        if self.dnd == Drag::Text {
            // What is held can be let go in the other pane.
            self.enter_pane(x, y);
        }
        let changed = self.mini_bar_move(x, y) | self.table_gap_move(x, y);
        let (again, cursor) = match self.over_pane((x, y), |a| a.move_in_pane(x, y)) {
            Some(r) => r,
            None => self.move_in_pane(x, y),
        };
        (again || changed, cursor)
    }
    fn move_in_pane(&mut self, x: f32, y: f32) -> (bool, Cursor) {
        let before = self.area(self.mouse.0, self.mouse.1);
        let was = std::mem::replace(&mut self.mouse, (x, y));
        if self.is_dropping() {
            return (true, Cursor::Crosshair);
        }
        if self.menu_hover(was) {
            return (true, Cursor::Arrow);
        }
        let now = self.area(x, y);
        let x = if now.is_none() || self.dnd != Drag::No { self.sheet_x(x, y) } else { x };
        match self.dnd {
            Drag::WriterLayout => {
                self.layout_drag(x, y);
                return (true, self.cursor_layout());
            }
            Drag::Text => {
                self.drag_text(x, y);
                return (true, Cursor::Arrow);
            }
            Drag::Selection => {
                match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
                    Some(View::Sheet(v)) => v.drag(x, y),
                    Some(View::Word(v)) => v.drag(x, y),
                    _ => {}
                }
                return (true, if matches!(self.view(), Some(View::Word(_))) { Cursor::Text } else { Cursor::Cell });
            }
            Drag::Bar { vertical, grab_offset } => {
                self.drag_scrollbar(vertical, grab_offset);
                return (true, Cursor::Arrow);
            }
            Drag::InPlace => {
                self.in_place_drag(x, y);
                return (true, Cursor::Text);
            }
            Drag::TextField(c) => {
                self.record(c, x, y, true);
                return (true, Cursor::Text);
            }
            Drag::Spin { .. } => {
                self.side_drag(y);
                return (true, Cursor::Arrow);
            }
            Drag::ArrowHead => {
                self.drag_endpoint(x, y);
                return (true, Cursor::Cell);
            }
            Drag::Fill(de) => {
                if let Some(v) = self.sheet_view() {
                    v.pull(x, y);
                }
                let r = self.fill_target(de, x, y);
                if let Some(v) = self.sheet_view() {
                    v.fill = r;
                }
                return (true, Cursor::Crosshair);
            }
            Drag::Cells { from, cell } => {
                self.drag_cells(from, cell, x, y);
                return (true, Cursor::Hand);
            }
            Drag::Object { grip, .. } => return self.objects_drag(grip, x, y),
            Drag::Marquee { .. } => return self.marquee_drag(x, y),
            Drag::Draw => return self.draw_over_drag(x, y),
            Drag::Pencil => {
                self.pencil_drag(self.mouse.0, y);
                return (true, Cursor::Crosshair);
            }
            Drag::ShapeText => {
                self.shape_text_drag(x, y);
                return (true, Cursor::Text);
            }
            Drag::Border { rows, .. } => return (true, if rows { Cursor::RowResize } else { Cursor::ColResize }),
            Drag::Split { rows } => {
                if !self.drag_divider(y, false) {
                    if let Some(v) = self.sheet_view() {
                        v.split_drag(rows, x, y);
                    }
                }
                return (true, if rows { Cursor::RowResize } else { Cursor::ColResize });
            }
            Drag::Break => return self.break_drag(x, y),
            Drag::SheetTab(_) => return (true, Cursor::Arrow),
            Drag::Time { object, from, .. } => return self.time_drag(object, from, x, y),
            Drag::Control { k, grab } => return self.control_drag(k, grab, x, y),
            Drag::Impress => return self.slides_drag(x, y),
            Drag::Pointing => {
                self.pointer_drag(x, y);
                return (true, Cursor::Cell);
            }
            Drag::Panel { by } => {
                self.panel_drag(by, x, y);
                return (true, Cursor::Arrow);
            }
            Drag::Board => {
                self.board_drag(x, y);
                return (true, Cursor::Cell);
            }
            Drag::Cut => {
                self.cuts_drag(x);
                return (true, Cursor::ColResize);
            }
            Drag::No => {}
        }
        let object = if now.is_none() && inside(self.content, x, y) { self.over_object(x, y) } else { None };
        let c = if matches!(now, Some(Action::TextField(_))) {
            Cursor::Text
        } else if self.over_pointed(x, y) {
            Cursor::Cell
        } else if let Some(Action::WriterLayout(writer_layout::Am::Ruler(v))) = now {
            self.ruler_cursor(v, x, y)
        } else if Self::is_divider(now) {
            Cursor::RowResize
        } else if now.is_some() || !inside(self.content, x, y) {
            Cursor::Arrow
        } else {
            match self.view() {
                Some(View::Sheet(v)) if (self.draws_over() || self.draws_by_hand()) && v.over_cells(x, y) => Cursor::Crosshair,
                Some(View::Sheet(v)) => {
                    if let Some(rows) = v.split_at(x, y) {
                        if rows { Cursor::RowResize } else { Cursor::ColResize }
                    } else if let Some((rows, _)) = v.border_at(x, y) {
                        if rows { Cursor::RowResize } else { Cursor::ColResize }
                    } else if let Some((rows, _)) = v.break_at(x, y) {
                        if rows { Cursor::RowResize } else { Cursor::ColResize }
                    } else if v.margin_at(x, y).is_some() {
                        Cursor::Arrow
                    } else if v.grip_at(x, y).is_none() && (v.shape_link_at(x, y).is_some() || v.object_link_at(x, y).is_some()) {
                        Cursor::Hand
                    } else if let Some(c) = Self::objects_cursor(v, x, y) {
                        c
                    } else if v.on_handle(x, y) {
                        Cursor::Crosshair
                    } else if v.link_at(x, y).is_some() || v.on_edge(x, y) || v.checkbox_at(x, y).is_some() {
                        Cursor::Hand
                    } else {
                        Cursor::Cell
                    }
                }
                Some(View::Word(v)) if v.is_reading() => if v.link_at(x, y).is_some() { Cursor::Hand } else if v.over_text(x, y) { Cursor::Text } else { Cursor::Arrow },
                Some(View::Word(_)) if self.draws_shape() || self.links_box() || self.draws_by_hand() => Cursor::Crosshair,
                Some(View::Word(v)) if v.on_blank(x, y) => Cursor::RowResize,
                Some(View::Word(_)) if self.over_table_gap() => Cursor::Hand,
                Some(View::Word(v)) if v.column_border(x, y).is_some() => Cursor::ColResize,
                Some(View::Word(v)) if object.is_none_or(|c| c == Cursor::Arrow) && v.table_side(x, y).is_some() => Cursor::Arrow,
                Some(View::Word(v)) if object.is_none_or(|c| c == Cursor::Arrow) && v.link_at(x, y).is_some() => Cursor::Hand,
                Some(View::Word(_)) if object.is_some() => object.unwrap_or(Cursor::Arrow),
                Some(View::Word(v)) if v.over_text(x, y) => Cursor::Text,
                Some(View::Slides(v)) => v.cursor(x, y),
                _ => Cursor::Arrow,
            }
        };
        let target = (c == Cursor::Hand).then(|| self.link_at(x, y)).flatten().map(|d| {
            let d = self.place_name(&d).unwrap_or(d);
            // Without control characters or direction marks, which can disguise it.
            d.chars().filter(|c| !c.is_control() && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}')).take(500).collect::<String>()
        });
        let note = match self.view() {
            _ if now.is_some() || !inside(self.content, x, y) => None,
            Some(View::Sheet(v)) => match v.shape_link_at(x, y) {
                Some(l) => Some(l.tip.clone()).filter(|t| !t.trim().is_empty()),
                None => match v.object_link_at(x, y) {
                    Some(l) => Some(l.tip.clone()).filter(|t| !t.trim().is_empty()),
                    None => v.comment_at(x, y).or_else(|| v.link_tip_at(x, y)),
                },
            },
            Some(View::Word(v)) => v.comment_at(x, y),
            _ => None,
        };
        let changes = target != self.target || note != self.comment.as_ref().map(|c| c.0.clone());
        self.target = target;
        // It stays where it appeared as long as it is the same one.
        if note != self.comment.as_ref().map(|c| c.0.clone()) {
            self.comment = note.map(|n| (n, self.mouse.0, y));
        }
        let pen = self.pen_moves(x, y) | self.hover_sites(x, y);
        (before != now || changes || pen, c)
    }
    fn link_at(&self, x: f32, y: f32) -> Option<String> {
        match self.view()? {
            View::Sheet(v) => v.shape_link_at(x, y).map(|l| l.target.to_string()).or_else(|| Some(v.object_link_at(x, y)?.target.to_string())).or_else(|| v.link_at(x, y)),
            View::Word(v) => v.link_at(x, y),
            _ => None,
        }
    }
    fn drag_scrollbar(&mut self, vertical: bool, grab_offset: f32) {
        let (Some((c, _, g)), Some((_, v, t))) = (self.handle(vertical), self.bar(vertical)) else { return };
        let (p, begin, len) = if vertical { (self.mouse.1, c[1], c[3]) } else { (self.mouse.0, c[0], c[2]) };
        let k = ((p - grab_offset - begin) / (len - g).max(1.)).clamp(0., 1.) as f64;
        let k = if !vertical && self.sheet_rtl() { 1. - k } else { k };
        self.scroll_to(vertical, k * (t - v));
    }
    fn scroll_to(&mut self, vertical: bool, p: f64) {
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Sheet(v)) => v.scroll_to(vertical, p),
            Some(View::Word(v)) => v.scroll_to(vertical, p),
            _ => {}
        }
    }
    pub fn press(&mut self, x: f32, y: f32, m: Mods, times: u32) -> Option<WindowCommand> {
        let r = self.pressed_at(x, y, m, times);
        self.number_left(false);
        r
    }
    fn pressed_at(&mut self, x: f32, y: f32, m: Mods, times: u32) -> Option<WindowCommand> {
        self.calc.press_ctrl = m.ctrl;
        self.ring = None;
        self.alt_forgotten();
        if self.show.is_some() {
            return self.show_window_click(x, y, m.ctrl);
        }
        if self.glance_ends() {
            return None;
        }
        if self.is_dropping() {
            return self.dropper_press(x, y);
        }
        self.layout_before(false);
        self.enter_pane(x, y);
        let m = self.extended_click(x, y, m);
        self.mouse = (x, y);
        self.mini_bar_press((x, y), m);
        self.still = Some((x, y));
        self.by_key = false;
        self.pressed = (x, y);
        self.ctrl_pressed = m.ctrl;
        self.mods = m;
        let a = self.area(x, y);
        let a = self.under_list(a, x, y);
        if self.side_press(a, y) {
            return None;
        }
        self.picker_press(a);
        if a.is_none() && self.prompt.is_some() {
            return None;
        }
        if self.show_warnings && a != Some(Action::Warnings) {
            self.show_warnings = false;
        }
        if self.in_place_press(a, m, x, y, times) {
            return None;
        }
        self.chart_part_press(a, x, y, m, times);
        if self.ribbon_press(a, times) || self.press_divider(a, times) {
            return None;
        }
        if let Some(Action::Bar(vertical)) = a {
            if let Some((c, p, g)) = self.handle(vertical) {
                let q = if vertical { y - c[1] } else { x - c[0] };
                let grab_offset = if q >= p && q <= p + g { q - p } else { g / 2. };
                self.dnd = Drag::Bar { vertical, grab_offset };
                self.drag_scrollbar(vertical, grab_offset);
            }
            return None;
        }
        if let Some(Action::TextField(c)) = a {
            if c == FieldId::Formula && (!self.leave_shape_text() || !self.is_editing() && !self.start_cell(None)) {
                return None;
            }
            if matches!(c, FieldId::Cell | FieldId::Formula) {
                self.type_in_bar(c == FieldId::Formula);
            }
            if matches!(c, FieldId::Search | FieldId::ReplaceField | FieldId::Merge) {
                self.confirm_cell(0, 0);
                self.focus = Some(c);
            }
            if let FieldId::Print(k) = c {
                self.print_focus(k);
            }
            if let FieldId::Dialog(i) = c {
                match &mut self.dialog {
                    Some(d) => {
                        if times < 2 && !m.shift && d.keeps_cell(i) {
                            return None;
                        }
                        d.focus = i;
                    }
                    None => self.focus_form(i),
                }
            }
            self.record(c, x, y, m.shift);
            // As in a sheet: it is for writing in the middle of the cell.
            if times == 2 && matches!(c, FieldId::Dialog(i) if self.dialog.as_ref().is_some_and(|d| d.has_cells(i))) {
                self.dnd = Drag::TextField(c);
                return None;
            }
            // The second click chooses the word in a text that is written; an address or a number, whole.
            let words = matches!(c, FieldId::Cell | FieldId::Formula | FieldId::Notes) || matches!(c, FieldId::Dialog(i) if self.dialog.as_ref().is_some_and(|d| d.has_lines(i)));
            if times >= 2 {
                if let Some(c) = self.field(c) {
                    if times > 2 || !words || !c.word() {
                        c.all();
                    }
                }
                return None;
            }
            self.dnd = Drag::TextField(c);
            return None;
        }
        if let Some(Action::Sheet(i)) = a {
            if self.press_tab(i, m) {
                if m.ctrl {
                    self.hold_sheet_tab(i, x, y);
                }
                return None;
            }
        }
        if let Some((i, _)) = self.sheet_name {
            if a != Some(Action::RenameSheet(i)) {
                self.confirm_name();
            }
        }
        if a == Some(Action::MenuOff) {
            return None;
        }
        if self.pointer_press(a, x, y, m) {
            return None;
        }
        if self.prompt.is_none() && self.cuts_press(a, x, times) {
            self.dnd = Drag::Cut;
            return None;
        }
        if self.prompt.is_none() && self.board_press(a, x, y, times) {
            self.dnd = Drag::Board;
            return None;
        }
        self.press_sheet_pane(a, x, y);
        if self.prompt.is_none() && (self.draw_over_press(a, x, y) || self.pencil_press(a, x, y)) {
            return None;
        }
        if let Some(r) = self.shape_link_press(a, m, x, y, times) {
            return r;
        }
        if self.prompt.is_none() && self.shape_text_press(a, m, x, y, times) {
            return None;
        }
        if self.prompt.is_none() && (self.objects_press(a, m, x, y, times) || self.time_press(a, m.shift) || self.control_press(a, x, y)) {
            return None;
        }
        if let Some(a) = a {
            let from = self.menu.take();
            // The title of the open menu closes it.
            if matches!(a, Action::Menus(menus::Go::Top(_) | menus::Go::More)) && from.as_ref().is_some_and(|m| m.root().top.map(Action::Menus) == Some(a)) {
                return None;
            }
            if self.prompt.is_some() {
                return self.reply(a);
            }
            if times == 2 {
                if let Action::Sheet(i) = a {
                    return self.make(Action::RenameSheet(i));
                }
                if let Some(a) = self.pivot_double(a) {
                    return self.make(a);
                }
                if a == Action::Letters(letters::Op::Brush) {
                    self.lock_brush();
                    return None;
                }
                if self.lock_tool(a) || self.pane_double(a) {
                    return None;
                }
            }
            let c = self.menu_choice(from, a);
            if let (2, Action::Dialog(dialog::Act::Choose(id, _))) = (times, a) {
                if !self.dialog_mark(id) {
                    self.dialog_enter();
                }
            }
            if let Action::Sheet(i) = a {
                self.hold_sheet_tab(i, x, y);
            }
            return c;
        }
        if times == 2 && self.double_click_bar(x, y) {
            return None;
        }
        let x = self.sheet_x(x, y);
        self.pressed.0 = x;
        if inside(self.content, x, y) {
            if self.reading_press(x, y, m, times) {
                return None;
            }
            self.focus = None;
            if times == 2 && (self.double_click_chart(x, y) || self.double_click_object(x, y)) {
                return None;
            }
            if self.is_presentation() {
                return self.slides_click(x, y, m, times);
            }
            if matches!(self.view(), Some(View::Sheet(_))) {
                if self.click_while_editing(x, y) {
                    self.dnd = Drag::ArrowHead;
                    return None;
                }
                if !self.confirm_cell(0, 0) {
                    return None;
                }
                self.press_sheet_pane(None, self.mouse.0, y);
                if self.press_margin(x, y, times) {
                    return None;
                }
                // The cell that was being typed is in: now an object can be chosen.
                if self.objects_press(None, m, self.mouse.0, y, times) {
                    return None;
                }
                if let Some(a) = self.grab(x, y, times) {
                    self.dnd = a;
                    return None;
                }
                if m == Mods::default() && self.press_checkbox(x, y) {
                    return None;
                }
                if let Some(a) = self.grab_cells(x, y, m, times) {
                    self.dnd = a;
                    return None;
                }
                let cell = self.sheet_view().and_then(|v| v.place(x, y)).is_some_and(|d| d.0.is_some() && d.1.is_some());
                if times == 2 && cell && !m.shift && self.pivot_details(false) {
                    return None;
                }
                if times == 2 && cell && !m.shift {
                    self.start_cell(None);
                    return None;
                }
            }
            if times == 2 && self.double_click_blank(x, y) {
                return None;
            }
            if self.press_layout(x, y, times, m) {
                return None;
            }
            if !m.ctrl && !m.alt && self.is_word_layout() && self.press_text_margin(x, y, m, times) {
                return None;
            }
            if times == 1 && !m.shift && !m.alt && self.hold_text(x, y) {
                self.writer.ctrl = m.ctrl;
                self.dnd = Drag::Text;
                return None;
            }
            if !m.shift {
                self.leave_form();
            }
            match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
                Some(View::Sheet(v)) => v.press(x, y, m.shift),
                Some(View::Word(v)) if m.alt && !m.shift && v.slides.is_none() => v.press_block(x, y),
                Some(View::Word(v)) if m.ctrl && !m.shift && v.slides.is_none() => v.press_more(x, y, times),
                Some(View::Word(v)) => v.press(x, y, m.shift, times),
                _ => return None,
            }
            if matches!(self.view(), Some(View::Word(_))) {
                let _ = self.prepare_word();
                self.writer.ctrl = m.ctrl;
                if times == 2 {
                    if self.open_equation(true) {
                        return None;
                    }
                    if self.double_click_note(x, y) {
                        return None;
                    }
                    self.writer_double_click(x, y);
                }
            }
            self.dnd = Drag::Selection;
        }
        None
    }
    pub fn release(&mut self, x: f32, y: f32) -> Option<WindowCommand> {
        // Not a table taken by its handle, nor a picture.
        let selecting = !matches!(self.view(), Some(View::Word(_))) || self.dnd == Drag::Selection;
        let r = self.released_at(x, y);
        self.mini_bar_release((x, y), selecting);
        r
    }
    fn released_at(&mut self, x: f32, y: f32) -> Option<WindowCommand> {
        if self.film_release() || self.ink_release() || self.release_held() {
            return None;
        }
        self.chart_part_release(x, y);
        if self.data_release(x, y) {
            return None;
        }
        let x = self.sheet_x(x, y);
        let mut a = std::mem::replace(&mut self.dnd, Drag::No);
        match a {
            Drag::Impress => {
                let r = self.slides_release(x, y);
                self.brush_slides();
                return r;
            }
            Drag::Border { rows, i } => self.release_border(rows, i, x, y),
            Drag::Split { rows } => {
                if !self.drag_divider(y, true) {
                    self.release_split(rows, x, y)
                }
            }
            Drag::Break => self.release_break(x, y),
            // The brush is for cells.
            Drag::SheetTab(i) => {
                self.release_sheet_tab(i, x, y);
                return None;
            }
            Drag::Time { object, from, extend } => self.time_release(object, from, extend),
            Drag::Control { .. } => self.control_release(),
            Drag::Board => self.board_release(),
            Drag::Cut => self.cuts_release(),
            Drag::WriterLayout => self.layout_release(x, y),
            Drag::Text => {
                if self.let_go_text(x, y) {
                    return None;
                }
                a = Drag::Selection;
            }
            Drag::Cells { from, cell } => {
                if self.drop_cells(from, cell, x, y) {
                    return None;
                }
                a = Drag::Selection;
            }
            Drag::Object { then: objects::Then::Follow { had }, item, copies, .. } => {
                if let Some(to) = self.follow_release((item, had), copies, x, y) {
                    return self.follow_from_shape(&to);
                }
            }
            Drag::Object { grip, item, then, copies } => self.objects_release(grip, (item, then), copies, x, y),
            Drag::Marquee { add } => self.marquee_release(add, x, y),
            Drag::Draw => self.draw_over_release(x, y),
            Drag::Pencil => self.pencil_release(),
            Drag::Fill(de) => {
                let r = self.fill_target(de, x, y);
                if let Some(v) = self.sheet_view() {
                    v.fill = None;
                }
                if let Some(r) = r {
                    if self.calc.press_ctrl { self.fill_copy(de, r) } else { self.fill_in(de, r) }
                }
            }
            _ => {}
        }
        if let (Drag::Selection, Some(View::Word(v))) = (&a, self.tabs.get_mut(self.current).map(|p| &mut p.view)) {
            v.settle_ranges();
        }
        // What is dragged on the way there is not what it is for.
        if a == Drag::Selection && self.use_brush() {
            return None;
        }
        let still = (x - self.pressed.0).abs() < 4. && (y - self.pressed.1).abs() < 4.;
        if a != Drag::Selection || !still {
            return None;
        }
        if matches!(self.view(), Some(View::Sheet(_))) {
            self.click_cells(x, y);
        }
        let d = match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Sheet(v)) if self.ctrl_pressed => {
                let d = v.link_pressed_at(x, y)?;
                if d.starts_with('#') {
                    v.go_to_reference(&d);
                    return None;
                }
                d
            }
            Some(View::Word(v)) if !v.has_selection() || v.editor().is_some() => match v.link_at(x, y) {
                Some(d) => d,
                None => {
                    // In Word a click with Ctrl takes the sentence.
                    if self.writer.ctrl && v.choose_sentence() {
                        self.writer.ctrl = false;
                        return None;
                    }
                    if !self.is_reading() {
                        self.form_click(x, y);
                    }
                    return None;
                }
            },
            _ => return None,
        };
        // In a document being edited, a click places the cursor: links open with Ctrl.
        if matches!(self.view(), Some(View::Word(v)) if v.editor().is_some()) && !std::mem::take(&mut self.writer.ctrl) {
            return None;
        }
        self.follow_link(d)
    }
    pub fn press_middle(&mut self, x: f32, y: f32) {
        if let Some(Action::Tab(i) | Action::Close(i)) = self.area(x, y) {
            self.request_close(i);
        }
    }
    pub fn right_click(&mut self, x: f32, y: f32) {
        if self.show.is_some() {
            self.show_window_right_click(x, y);
            return;
        }
        self.hide_mini_bar();
        if self.glance_ends() {
            return;
        }
        self.enter_pane(x, y);
        self.mouse = (x, y);
        self.leave_in_place();
        self.drop_drawing();
        if !self.covered() && inside(self.content, x, y) && self.reading_menu(x, y) {
            return;
        }
        if self.prompt.is_none() && self.dialog.is_none() && self.field_word_menu(x, y) {
            return;
        }
        if self.prompt.is_none() && self.dialog.is_none() && self.letters_context(x, y) {
            return;
        }
        if self.prompt.is_none() && self.dialog.is_none() && self.shape_text_menu(x, y) {
            return;
        }
        if self.field_context(x, y) || self.prompt.is_some() || self.dialog.is_some() || !self.confirm_cell(0, 0) {
            return;
        }
        if self.bars_context(x, y) {
            return;
        }
        self.menu = None;
        self.press_sheet_pane(self.area(x, y), x, y);
        self.sheet_name = None;
        if self.over_bar(y) {
            self.buttons_menu_at(x, y);
            return;
        }
        match self.area(x, y) {
            Some(Action::Common(common::Op::Own(i))) => self.own_template_menu(i, x, y),
            Some(Action::Tab(i) | Action::Close(i)) => {
                self.choose(i);
                let v = self.tab_options();
                self.open_menu(x, y, v);
            }
            Some(Action::WriterLayout(writer_layout::Am::Apply(i))) => {
                let v = self.panel_style_options(i);
                self.open_menu(x, y, v);
            }
            Some(Action::Sheet(i)) => {
                self.make(Action::Sheet(i));
                let mut v = vec![op("Cambiar nombre…", "", Action::RenameSheet(i)), op("Insertar hoja", "Mayús+F11", Action::NewSheet), op("Duplicar hoja", "", habits::habit(habits::Habit::DuplicateSheet))];
                self.sheet_options(i, &mut v);
                v.extend([rule(), op("Eliminar hoja", "", Action::RemoveSheet(i))]);
                self.open_menu(x, y, v);
            }
            Some(Action::Data(data::DataAction::DField(i))) => self.pivot_field_menu(i, x, y),
            // A comment in the margin has the same menu with either button.
            Some(a @ Action::Writer(writer::Extra::Balloon(_))) => {
                self.make(a);
            }
            a if self.bar_context(a, x, y) => {}
            None if inside(self.content, x, y) => {
                if !(self.over_wrong_word(x, y) && self.word_menu(x, y)) && !self.object_menu(x, y) && !self.word_menu(x, y) {
                    self.content_menu(x, y)
                }
                self.chart_part_menu(x, y);
            }
            _ => {}
        }
    }
    pub fn wheel(&mut self, dx: f64, dy: f64, m: Mods) {
        if self.show.is_some() {
            self.show_window_wheel(dy);
            return;
        }
        self.hide_mini_bar();
        if self.glance.is_some() {
            return;
        }
        if self.imp.dialog.is_some() {
            return self.print_wheel(dy);
        }
        if self.picker_wheel(dy) || self.prompt.is_some() || self.menu.is_some() || self.equation.is_some() || self.writer_wheel(dy) || self.common_wheel(dy) {
            return;
        }
        if self.shared_wheel(dy) {
            return;
        }
        if self.over_pointed(self.mouse.0, self.mouse.1) {
            let (dx, dy) = if m.shift && dx == 0. { (dy, 0.) } else { (dx, dy) };
            let mouse = self.mouse;
            if let Some(v) = self.sheet_view() {
                v.scroll_at(mouse, dx, dy);
            }
            return;
        }
        if self.data.opened() {
            return self.data_wheel(dy);
        }
        if self.layout_wheel(dy) {
            return;
        }
        if let Some(p) = &mut self.filter {
            p.scroll(self.wheel.rows(("filter", 0), dy, 3));
            return;
        }
        if self.dialog.is_some() {
            return self.dialog_wheel(dy);
        }
        if self.merge_wheel(dy) || self.tools_wheel(dy) {
            return;
        }
        if self.over_pane(self.mouse, |a| a.wheel_in_pane(dx, dy, m)).is_none() {
            self.wheel_in_pane(dx, dy, m);
        }
    }
    fn wheel_in_pane(&mut self, dx: f64, dy: f64, m: Mods) {
        if m.ctrl {
            return self.wheel_zooms(dy);
        }
        if self.slicer_wheel(dy) || self.reading_wheel(dy) {
            return;
        }
        let (dx, dy) = if m.shift && dx == 0. { (dy, 0.) } else { (if self.sheet_rtl() { -dx } else { dx }, dy) };
        let along = if dy.abs() < dx.abs() { dx } else { dy };
        if self.tabs_wheel(along) || self.sheet_tabs_wheel(along) {
            return;
        }
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Sheet(v)) => v.scroll_at(self.mouse, dx, dy),
            Some(View::Word(v)) => v.shift(dx, dy),
            Some(View::Slides(_)) => self.slides_wheel(dx, dy),
            _ => {}
        }
        let (x, y) = self.mouse;
        self.move_to(x, y);
    }
    pub fn paste(&mut self, s: &str) {
        if self.paste_picker(s) || self.paste_special_chars(s) {
            return;
        }
        let values = std::mem::take(&mut self.values_only);
        let line = || s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(500).collect::<String>();
        if self.menu.is_none() && self.prompt.is_none() && self.paste_in_place(s) {
            return;
        }
        if self.menu.is_some() || self.prompt.is_some() || self.paste_print(s) || self.paste_writer_dialog(s) || self.paste_merge(s) || self.paste_layout(s) || self.paste_box(s) {
            return;
        }
        if let Some(c) = self.common_field() {
            c.put(&line());
        } else if let Some(p) = &mut self.equation {
            p.field.put(&line());
        } else if self.dialog.is_some() {
            self.paste_dialog(s);
        } else if self.data.opened() {
            self.paste_data(&line());
        } else if let Some(p) = &mut self.filter {
            p.field.put(&line());
            p.from = 0;
        } else if self.paste_side(s) {
        } else if let Some((_, c)) = &mut self.sheet_name {
            c.put(&line());
        } else if self.writes_in_shape() {
            self.paste_in_shape(s, values);
        } else if self.is_editing() {
            self.type_in_cell(&s.replace('\r', ""));
        } else if let Some(c) = self.focus.filter(|_| self.query.is_some()) {
            if let Some(c) = self.field(c) {
                c.put(&line());
            }
            if c == FieldId::Search {
                self.find_again();
            }
        } else {
            match self.view() {
                Some(View::Sheet(_)) => self.paste_sheet(s, values),
                Some(View::Word(_)) => self.paste_word(s, values),
                Some(View::Slides(_)) => self.paste_slides(s, values),
                _ => {}
            }
        }
    }
    /// In a spreadsheet, the numeric keypad's comma is the decimal separator.
    pub fn decimal_comma(&self) -> bool {
        self.focus.is_none() && matches!(self.view(), Some(View::Sheet(v)) if !v.is_writing())
    }

    pub fn key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<WindowCommand> {
        let held = self.held_of();
        let r = self.key_down(k, m, text);
        if held.is_some() && held != self.held_of() {
            self.drop_held();
        }
        self.number_left(false);
        r
    }
    fn key_down(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<WindowCommand> {
        if self.show.is_some() {
            return self.show_key(k, m);
        }
        if self.glance_ends() {
            return None;
        }
        if self.is_dropping() {
            return self.dropper_key(k);
        }
        if k == Key::Esc && self.drop_held() {
            return None;
        }
        self.ribbon_alt_used();
        self.mini_bar_key();
        self.still = Some(self.mouse);
        self.by_key = true;
        self.layout_before(self.is_typing(k, m));
        let (k, m, text) = match self.own_key(k, m) {
            keys::Own::Not => (k, m, text),
            keys::Own::Key(k, m) => (k, m, None),
            keys::Own::Done(r) => return r,
        };
        let (k, m, text) = habits::same_key(k, m).map_or((k, m, text), |(k, m)| (k, m, None));
        let Ok(m) = self.extended_key(k, m) else { return None };
        if let Some(r) = self.shared_panel_key(k, m, text) {
            return r;
        }
        if let Some(r) = self.ribbon_key(k, m) {
            return r;
        }
        if let Some(r) = self.access_key(k, m) {
            return r;
        }
        if let Some(p) = &self.prompt {
            let (at, n) = (self.prompt_button().unwrap_or(0), p.buttons.len().max(1));
            let to = match k {
                Key::Enter | Key::Char(' ') => {
                    let a = p.buttons.get(at)?.1;
                    return self.reply(a);
                }
                Key::Esc => return self.reply(Action::Cancelled),
                Key::Tab if m.shift => (at + n - 1) % n,
                Key::Tab => (at + 1) % n,
                Key::Right | Key::Down => (at + 1).min(n - 1),
                Key::Left | Key::Up => at.saturating_sub(1),
                _ => return None,
            };
            self.prompt_at = Some((p.text.clone(), to));
            return None;
        }
        if let Some(r) = self.in_place_key(k, m, text) {
            return r;
        }
        if let Some(r) = self.ring_key(k, m) {
            return r;
        }
        if let Some(r) = self.picker_key(k, m, text) {
            return r;
        }
        if let Some(r) = self.tools_panel_key(k, m, text) {
            return r;
        }
        // A shortcut goes on without the menu, as it does after Esc.
        if self.menu.is_some() && m.ctrl && !m.alt && matches!(k, Key::Char(_)) {
            self.menu = None;
        }
        if self.menu.is_some() {
            let a = self.menu_key(k)?;
            let from = self.menu.take();
            let r = self.menu_choice(from, a);
            if self.menu.as_ref().is_some_and(|m| m.up.is_some()) {
                self.first_entry();
            }
            return r;
        }
        if self.imp.dialog.is_some() {
            return self.print_key(k, m, text);
        }
        if let Some(r) = self.common_key(k, m, text) {
            return r;
        }
        if self.dialog.is_some() {
            return self.dialog_key(k, m, text).or_else(|| self.run_chosen());
        }
        if let Some(r) = self.side_key(k, m, text) {
            return r;
        }
        if self.equation.is_some() {
            return self.equation_key(k, m, text);
        }
        if k == Key::Esc && self.aloud_ends() {
            return None;
        }
        if let Some(r) = self.reading_key(k, m) {
            return r;
        }
        if self.asks_for_equation(k, m) {
            self.open_equation(false);
            return None;
        }
        if self.writer.dialog.is_some() {
            return self.writer_dialog_key(k, m, text);
        }
        if self.data.opened() {
            return self.data_key(k, m, text);
        }
        if self.draw_over_key(k) || self.pencil_key(k) {
            return None;
        }
        if self.chart_part_key(k, m) {
            return None;
        }
        if self.sheet_name.is_none() && self.filter.is_none() {
            if let Some(r) = self.shape_text_key(k, m, text) {
                return r;
            }
        }
        if self.data_shortcut(k, m) {
            return None;
        }
        if self.filter.is_some() {
            return self.filter_key(k, m, text);
        }
        if let Some(r) = self.box_key(k, m, text) {
            return r;
        }
        if self.calc_keys(k, m) {
            return None;
        }
        if let Some((_, c)) = &mut self.sheet_name {
            match k {
                Key::Enter | Key::Tab => self.confirm_name(),
                Key::Esc => self.sheet_name = None,
                Key::Char('v') if m.ctrl => return Some(WindowCommand::Paste),
                _ => {
                    c.key(k, m, text);
                }
            }
            return None;
        }
        if let Some(r) = self.layout_key(k, m, text) {
            return r;
        }
        if let Some(r) = self.trouble_key(k, m) {
            return r;
        }
        // With nothing to make bold, Ctrl+N is a new document as in every other program.
        if k == Key::Char('n') && m.ctrl && !m.alt && self.tabs.is_empty() {
            return self.make(Action::NewCustom);
        }
        if let Some(r) = self.habit_key(k, m) {
            return r;
        }
        // What always applies.
        let bound = self.key_always(k, m);
        if let Ok(Some(a)) = bound {
            return self.make(a);
        }
        if m.ctrl && bound.is_ok() {
            let a = match k {
                Key::Char('o') => Action::Open,
                // Ctrl+N is bold: the new document goes with Shift.
                Key::Char('n') if m.shift => Action::NewCustom,
                Key::Char('s' | 'g') if m.shift => Action::SaveAs,
                Key::Char('s' | 'g') => Action::Save,
                Key::Char('p') => Action::Print,
                Key::Char('q') => return Some(WindowCommand::Leave),
                Key::Char('w') if self.tabs.is_empty() => return Some(WindowCommand::CloseWindow),
                Key::Char('w') => Action::CloseCurrent,
                Key::Char('l') if m.shift && matches!(self.view(), Some(View::Sheet(_))) => Action::Filter,
                Key::Char('f') => Action::Find,
                Key::Char('h' | 'l') => Action::Keys(keys::Do::Replace),
                Key::Char('+' | '=') => Action::Zoom(1),
                Key::Char('-') => Action::Zoom(-1),
                Key::Char('0') => Action::Zoom(0),
                Key::Tab if !self.tabs.is_empty() => {
                    let n = self.tabs.len();
                    Action::Tab((self.current + if m.shift { n - 1 } else { 1 }) % n)
                }
                _ => Action::Bar(false),
            };
            if a != Action::Bar(false) {
                return self.make(a);
            }
        }
        if self.focus == Some(FieldId::Merge) {
            return self.merge_key(k, m, text);
        }
        if self.is_editing() {
            self.follow_letters();
            let r = self.cell_key(k, m, text);
            self.follow_letters();
            return r;
        }
        // As in LibreOffice; the file is read again from the menu.
        if k == Key::F5 && self.is_word_layout() {
            self.toggle_nav();
            return None;
        }
        if k == Key::F5 && self.is_presentation() {
            return self.present(m.shift);
        }
        if k == Key::F5 {
            return self.shared_cmd(shared::Cmd::File(shared::files::Op::Reload));
        }
        if k == Key::F7 && m.ctrl && !m.alt && !m.shift && self.is_presentation() {
            self.slide_synonyms();
            return None;
        }
        if k == Key::F7 && self.spell_panel_closed() {
            return self.make(Action::Spell(spelling::Oo::Check));
        }
        if self.spell_key(k) {
            return None;
        }
        if let Some(r) = self.tools_key(k, m) {
            return r;
        }
        if self.query.is_some() {
            match k {
                Key::Esc => {
                    // What was found while it was typed is in sight: the cursor stays there.
                    if self.focus == Some(FieldId::Search) && !self.habits.offered {
                        if let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
                            v.select_match();
                        }
                    }
                    self.close_search();
                    self.write_where_found();
                    return None;
                }
                Key::F3 => {
                    self.go_to_hit(if m.shift { -1 } else { 1 });
                    return None;
                }
                _ => {}
            }
        }
        if let Some(f) = self.focus.filter(|f| self.query.is_some() && !matches!(f, FieldId::Side(..))) {
            match k {
                Key::Enter if f == FieldId::ReplaceField => {
                    self.habits.first_hit = false;
                    self.replace(false);
                }
                Key::Enter => self.go_to_hit(if m.shift { -1 } else { 1 }),
                Key::Tab if self.replacement.is_some() => self.focus = Some(if f == FieldId::Search { FieldId::ReplaceField } else { FieldId::Search }),
                Key::Char('v') if m.ctrl => return Some(WindowCommand::Paste),
                Key::Char('c' | 'x') if m.ctrl => {
                    let c = self.field(f)?;
                    let s = c.selected().to_string();
                    if s.is_empty() {
                        // With nothing selected, what was found is copied.
                        return if k == Key::Char('c') { self.make(Action::Copy) } else { None };
                    }
                    if k == Key::Char('x') {
                        c.put("");
                        self.find_again();
                    }
                    return Some(WindowCommand::Copy(s));
                }
                Key::Up | Key::Down | Key::PageUp | Key::PageDown => self.view_key(k, m),
                _ => {
                    let c = self.field(f)?;
                    let before = c.text.clone();
                    c.key(k, m, text);
                    if c.text != before && f == FieldId::Search {
                        self.find_again();
                    }
                }
            }
            return None;
        }
        if k == Key::Esc {
            self.show_warnings = false;
            if self.brush.take().is_some() {
                return None;
            }
            if self.internal.take().is_some() {
                self.mark();
            }
        }
        if let Some(a) = self.key_document(k, m).filter(|_| !self.control_held(k, m)) {
            return self.make(a);
        }
        if let Some(a) = self.writer_key(k, m) {
            return self.writer_op(a);
        }
        if self.changes_key(k, m) {
            return None;
        }
        if m.ctrl {
            let a = match k {
                Key::Char('z') if m.shift => Some(Action::Redo),
                Key::Char('z') => Some(Action::Undo),
                Key::Char('y') => Some(Action::Redo),
                Key::Char('c') => Some(Action::Copy),
                Key::Char('x') => Some(Action::Cut),
                Key::Char('v') if m.shift => Some(Action::PasteValues),
                Key::Char('v') => Some(Action::Paste),
                Key::Char('a') => Some(Action::All),
                Key::Char('n' | 'b') => Some(Action::Bold),
                Key::Char('k' | 'i') => Some(Action::Italic),
                Key::Char('u') => Some(Action::Underline),
                Key::Char('5') => Some(Action::Strike),
                _ => None,
            };
            if let Some(a) = a {
                return self.make(a);
            }
        }
        let k = self.sheet_arrow(k);
        let custom = match self.view() {
            Some(View::Sheet(_)) => self.sheet_key(k, m, text),
            Some(View::Word(_)) => self.word_key(k, m, text),
            Some(View::Slides(_)) => self.drawing_key(k) || self.slides_key(k, m, text),
            _ => false,
        };
        if !custom {
            self.view_key(k, m);
        }
        None
    }
    fn view_key(&mut self, k: Key, m: Mods) {
        let mut other_sheet = false;
        let enter = if k == Key::Enter { self.enter_step(m.shift) } else { None };
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Sheet(v)) if !v.workbook.sheets.is_empty() => match k {
                Key::Left => v.move_to(0, -1, m.shift, m.ctrl),
                Key::Right => v.move_to(0, 1, m.shift, m.ctrl),
                Key::Up => v.move_to(-1, 0, m.shift, m.ctrl),
                Key::Down => v.move_to(1, 0, m.shift, m.ctrl),
                Key::Enter => {
                    if let Some((down, back)) = enter {
                        v.advance(down, back);
                    }
                }
                Key::Tab => v.advance(false, m.shift),
                Key::PageUp | Key::PageDown if m.ctrl => {
                    let d = if k == Key::PageDown { 1 } else { -1 };
                    if m.shift { v.more_sheets(d) } else { v.adjacent_sheet(d) }
                    v.marks.clear();
                    other_sheet = true;
                }
                Key::PageUp => v.page(-1, m.shift),
                Key::PageDown => v.page(1, m.shift),
                Key::Home => v.start(m.ctrl, m.shift),
                Key::End if m.ctrl => v.end(m.shift),
                _ => {}
            },
            Some(View::Word(v)) => match k {
                Key::PageUp | Key::PageDown if v.slides.is_some() => {
                    let i = v.current_page();
                    v.go_to_page(if k == Key::PageDown { i + 1 } else { i.saturating_sub(1) });
                }
                Key::Up => v.shift(0., -50.),
                Key::Down => v.shift(0., 50.),
                Key::Left => v.shift(-50., 0.),
                Key::Right => v.shift(50., 0.),
                Key::PageUp => v.screen(-1.),
                Key::PageDown => v.screen(1.),
                Key::Char(' ') => v.screen(if m.shift { -1. } else { 1. }),
                Key::Home => v.go_to_page(0),
                Key::End => v.scroll_to(true, f64::MAX),
                _ => {}
            },
            _ => {}
        }
        if other_sheet {
            self.find_again();
        }
    }
    /// Only for screenshots and tests.
    pub fn prepare(&mut self, sheet: Option<usize>, zoom: Option<f32>, down: f64, find: Option<&str>) {
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Sheet(v)) => {
                if let Some(h) = sheet {
                    v.go_to_sheet(h);
                }
                if let Some(z) = zoom {
                    v.set_zoom(z);
                }
                v.shift(0., down);
            }
            Some(View::Word(v)) => {
                if let Some(z) = zoom {
                    v.set_zoom(z);
                }
                if let Some(h) = sheet {
                    v.go_to_page(h);
                }
                v.shift(0., down);
            }
            _ => {}
        }
        if let Some(b) = find {
            self.query = Some(TextField::new(b));
            self.find_again();
        }
    }
}

#[cfg(test)]
#[path = "ui/sweep_tests.rs"]
pub(crate) mod sweep;
#[cfg(test)]
#[path = "ui/habits_tests.rs"]
mod habits_tests;
#[cfg(test)]
mod long_session_tests;
#[cfg(test)]
mod sheet_tests;
#[cfg(test)]
mod data_tests;
#[cfg(test)]
mod data_tools_tests;
#[cfg(test)]
mod page_view_tests;
#[cfg(test)]
mod split_tests;
#[cfg(test)]
mod books_tests;
#[cfg(test)]
mod brought_tests;
#[cfg(test)]
mod controls_tests;
#[cfg(test)]
mod draw_over_tests;
#[cfg(test)]
mod calc_tests;
#[cfg(test)]
mod cells_tests;
#[cfg(test)]
mod in_cell_tests;
#[cfg(test)]
mod links_and_ranges_tests;
#[cfg(test)]
mod calc_more_tests;
#[cfg(test)]
mod calc_quick_tests;
#[cfg(test)]
mod closing_tests;
#[cfg(test)]
mod cut_paste_tests;
#[cfg(test)]
mod other_suites_tests;
#[cfg(test)]
mod file_tests;
#[cfg(test)]
mod word_tests;
#[cfg(test)]
mod same_edits_tests;
#[cfg(test)]
mod equation_tests;
#[cfg(test)]
mod find_lines_tests;
#[cfg(test)]
mod letter_steps_tests;
#[cfg(test)]
mod find_from_cursor_tests;
#[cfg(test)]
mod hands_tests;
#[cfg(test)]
mod writer_tests;
#[cfg(test)]
mod writer_words_tests;
#[cfg(test)]
mod odf_tests;
#[cfg(test)]
mod plain_tests;
#[cfg(test)]
mod by_hand_tests;
#[cfg(test)]
mod over_objects_tests;
#[cfg(test)]
mod first_gesture_tests;
#[cfg(test)]
mod legacy_tests;
#[cfg(test)]
mod language_tests;
#[cfg(test)]
mod regional_tests;
#[cfg(test)]
mod theme_colors_tests;
#[cfg(test)]
mod docs_tests;
#[cfg(test)]
mod trouble_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, Receiver};
    use std::sync::Mutex;

    pub(super) struct Bench {
        pub app: App,
        pub rx: Receiver<Event>,
        px: Vec<u32>,
        /// Where the files it opens are.
        dirs: Vec<testdir::TempDir>,
    }
    impl Bench {
        pub fn new() -> Bench {
            let (tx, rx) = channel();
            let tx = Mutex::new(tx);
            Bench { app: App::fresh(Arc::new(move |e| drop(tx.lock().unwrap().send(e))), false), rx, px: vec![0; 900 * 600], dirs: vec![] }
        }
        /// Another window of the same program: they share the tab numbers and the recovery copies.
        pub fn beside(&self) -> Bench {
            let mut b = Bench::new();
            let n = self.app.program.number() + 1000;
            let (tx, rx) = channel();
            let tx = Mutex::new(tx);
            b.app = self.app.another(n, Arc::new(move |e| drop(tx.lock().unwrap().send(e))));
            b.rx = rx;
            self.app.publish();
            b.app.publish();
            b
        }
        /// The file is there until the end: on Windows one that is gone cannot be edited.
        pub fn open(&mut self, name: &str, data: &[u8]) {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let d = testdir::TempDir::new("ui");
            let p = d.join(format!("ui-{}-{name}", N.fetch_add(1, Relaxed)));
            std::fs::write(&p, data).unwrap();
            self.app.open(p);
            self.wait();
            self.dirs.push(d);
        }
        pub fn wait(&mut self) {
            while self.app.is_loading() {
                let e = self.rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap();
                self.app.handle_event(e);
            }
            self.paint();
        }
        pub fn wait_event(&mut self) {
            let e = self.rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap();
            self.app.handle_event(e);
        }
        /// Handles events until one that `f` picks has been handled: other threads (layout,
        /// spelling) may send theirs first. What it asks of the window.
        pub fn wait_for(&mut self, f: impl Fn(&Event) -> bool) -> Option<WindowCommand> {
            loop {
                let e = self.rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap();
                let done = f(&e);
                let c = self.app.handle_event(e);
                if done {
                    return c;
                }
            }
        }
        pub fn paint(&mut self) {
            self.app.paint(&mut self.px, 900, 600, 1.);
        }
        /// How many points of the window have that colour.
        pub fn pixels_of(&self, color: u32) -> usize {
            self.px.iter().filter(|p| **p & 0xFF_FFFF == color).count()
        }
        pub fn pixel(&self, x: usize, y: usize) -> u32 {
            self.px[y * 900 + x]
        }
        pub fn click(&mut self, x: f32, y: f32) -> Option<WindowCommand> {
            self.paint();
            self.app.move_to(x, y);
            let a = self.app.press(x, y, Mods::default(), 1);
            let b = self.app.release(x, y);
            self.paint();
            a.or(b)
        }
        pub fn action(&mut self, a: Action) -> Option<WindowCommand> {
            self.paint();
            // In the "»" menu, if it does not fit in the bar.
            if self.app.hidden.iter().any(|h| h.0 == a) && !self.app.areas.iter().any(|z| z.1 == a) {
                self.action(Action::HiddenButtons);
            }
            if !self.app.areas.iter().any(|z| z.1 == a) {
                // In the menu bar; the menus that feed it open where they are asked for.
                let Some(g) = self.app.menu_with(a) else {
                    assert!(menus::opens_menu(a), "{a:?} no está en pantalla");
                    let r = self.app.open_without_button(a);
                    self.paint();
                    return r;
                };
                self.action(Action::Menus(g));
            }
            let c = self.app.areas.iter().find(|z| z.1 == a).unwrap_or_else(|| panic!("{a:?} no está en pantalla")).0;
            self.click(c[0] + c[2] / 2., c[1] + c[3] / 2.)
        }
        pub fn key(&mut self, k: Key, ctrl: bool) -> Option<WindowCommand> {
            let t = if let Key::Char(c) = k { c.to_string() } else { String::new() };
            let r = self.app.key(k, Mods { ctrl, ..Default::default() }, Some(&t));
            self.paint();
            r
        }
    }
    const CTRL_C: (Key, bool) = (Key::Char('c'), true);

    /// Nothing covers what a button of the bars says under the mouse: the ruler of RustyWriter did.
    #[test]
    fn help_of_the_buttons_is_seen_whole() {
        use bar::FORMAT_BAR_HEIGHT;
        let new: [(&str, fn(&mut App)); 4] = [("docx", App::new_document), ("xlsx", App::new_workbook), ("pptx", App::new_presentation), ("odg", App::new_drawing)];
        for (kind, make) in new {
            let mut b = Bench::new();
            make(&mut b.app);
            b.wait();
            let text = b.app.theme().text;
            let buttons: Vec<Rect> = b.app.areas.iter().map(|z| z.0).filter(|c| c[1] >= TAB_HEIGHT && c[1] + c[3] <= TAB_HEIGHT + BAR_HEIGHT + FORMAT_BAR_HEIGHT && c[2] < 200.).collect();
            let mut seen = 0;
            for c in buttons {
                b.app.move_to(c[0] + c[2] / 2., c[1] + c[3] / 2.);
                b.paint();
                let Some([x, y, w, h]) = b.app.help_box.take() else { continue };
                // Its left margin, without letters, from top to bottom.
                for v in 1..h as usize - 1 {
                    assert_eq!(b.pixel(x as usize + 3, y as usize + v) & 0xFFFFFF, text, "{kind:?}: {c:?} {:?}", [x, y, w, h]);
                }
                seen += 1;
            }
            assert!(seen > 10, "{kind:?}: {seen}");
        }
    }

    #[test]
    fn sheet_keyboard_search_and_copy() {
        let mut b = Bench::new();
        b.open("a.csv", "nombre;total\nuno;1,5\ndos;2\n\"con \"\"tab\"\"\";3\n".as_bytes());
        b.key(Key::Char('a'), true);
        assert_eq!(b.key(CTRL_C.0, true), Some(WindowCommand::Copy("nombre\ttotal\nuno\t1,5\ndos\t2\n\"con \"\"tab\"\"\"\t3\n".into())));
        b.key(Key::Home, true);
        b.key(Key::Down, true);
        assert_eq!(b.key(CTRL_C.0, true), Some(WindowCommand::Copy("con \"tab\"".into())));
        b.key(Key::Char('f'), true);
        for c in "DOS".chars() {
            b.key(Key::Char(c), false);
        }
        assert_eq!(b.key(CTRL_C.0, true), Some(WindowCommand::Copy("dos".into())));
        b.key(Key::Esc, false);
        // Whole column from its header.
        let Some(View::Sheet(v)) = b.app.view() else { panic!() };
        let x = v.selection().map(|_| 34.5 + 64. + 20.).unwrap();
        b.click(x, b.app.content[1] + 8.);
        assert_eq!(b.key(CTRL_C.0, true), Some(WindowCommand::Copy("total\n1,5\n2\n3\n".into())));
    }
    #[test]
    fn tabs_and_errors() {
        let mut b = Bench::new();
        assert_eq!(b.action(Action::Open), Some(WindowCommand::Dialog));
        b.open("a.docx", b"PK\x03\x04roto");
        assert!(matches!(b.app.view(), Some(View::Error(_))));
        b.open("b.csv", b"a;b\n");
        b.open("c.odp", b"\x01\x02");
        assert!(matches!(b.app.view(), Some(View::Foreign(_))));
        b.open("d.zzz", b"\x01\x02");
        b.app.open("/no/existe.xlsx".into());
        b.wait();
        let Some(View::Error(e)) = b.app.view() else { panic!() };
        assert!(e.contains("ya no está"));
        assert_eq!(b.app.tabs.len(), 5);
        b.action(Action::Tab(1));
        assert!(matches!(b.app.view(), Some(View::Sheet(_))));
        b.action(Action::Close(0));
        assert!(matches!(b.app.view(), Some(View::Sheet(_))), "sigue en la misma pestaña");
        for _ in 0..4 {
            assert_eq!(b.key(Key::Char('w'), true), None);
        }
        assert_eq!(b.key(Key::Char('w'), true), Some(WindowCommand::CloseWindow));
    }
    #[test]
    fn links_only_web_and_mail() {
        let mut f = Fonts::default();
        let face = f.find("Carlito", false, false);
        for (d, allowed) in [("https://example.com/a", true), ("mailto:a@b.c", true), ("file:///etc/passwd", false), ("javascript:alert(1)", false), ("../otro.docx", false), ("HTTP://x", true)] {
            let mut b = Bench::new();
            b.open("a.csv", b"x");
            let text = layout::PageText { turn: 0, angle: layout::Angle::NONE, x: 0., y: 0., w: 300., h: 300., size: 10., shape: f.shape_text(&face, "x"), following: layout::After::Paragraph, source: Default::default() };
            let p = Page { width: 300., height: 300., texts: vec![text], links: vec![layout::PageLink { turn: 0., bbox: [0., 0., 300., 300.], target: d.into() }], ..Default::default() };
            b.app.tabs[0].view = View::Word(Box::new(WordView::fresh(vec![p])));
            b.paint();
            b.app.move_to(440., 200.);
            assert_eq!(b.app.target.as_deref(), Some(d));
            let r = b.click(440., 200.);
            assert_eq!(r, allowed.then(|| WindowCommand::OpenExternal(d.into())), "{d}");
            assert_eq!(b.app.tabs[0].note.is_some(), !allowed);
        }
    }
    #[test]
    fn reload_and_search_in_another_thread() {
        let mut b = Bench::new();
        let tmp = testdir::TempDir::new("ui-reload");
        let p = tmp.join("reload.csv");
        std::fs::write(&p, "viejo\n").unwrap();
        b.app.open(p.clone());
        b.wait();
        b.app.check();
        assert!(!b.app.is_loading(), "sin cambios no se relee");
        std::fs::write(&p, format!("nuevo\n{}aguja\n", "x\n".repeat(60_000))).unwrap();
        b.app.open(p.clone());
        assert!(b.app.is_loading() && b.app.tabs.len() == 1);
        b.wait();
        assert_eq!(b.key(CTRL_C.0, true), Some(WindowCommand::Copy("nuevo".into())));
        b.key(Key::Char('f'), true);
        for c in "aguja".chars() {
            b.key(Key::Char(c), false);
        }
        assert!(b.app.searching.is_some());
        b.wait();
        assert_eq!(b.key(CTRL_C.0, true), Some(WindowCommand::Copy("aguja".into())));
        // If it can no longer be read, what was there is kept.
        std::fs::remove_file(&p).unwrap();
        b.key(Key::F5, false);
        b.wait();
        assert!(matches!(b.app.view(), Some(View::Sheet(_))) && b.app.tabs[0].note.is_some());
    }
    #[test]
    fn bar_and_minimum_sizes() {
        let mut b = Bench::new();
        b.open("a.csv", "x\n".repeat(5000).as_bytes());
        let c = b.app.areas.iter().find(|z| z.1 == Action::Bar(true)).unwrap().0;
        b.app.press(c[0] + 5., c[1] + 2., Mods::default(), 1);
        b.app.move_to(c[0] + 5., 9999.);
        let (p, v, t) = b.app.bar(true).unwrap();
        assert!((p + v - t).abs() < 1.);
        b.app.release(0., 0.);
        for (w, h) in [(1, 1), (40, 900), (900, 40), (200, 200)] {
            let mut px = vec![0; w * h];
            b.app.show_warnings = true;
            b.app.query = Some(TextField::new("x"));
            b.app.paint(&mut px, w, h, 2.);
        }
    }
}
