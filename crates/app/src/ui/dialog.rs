//! Keyboard dialogs (Tab, Enter, Esc): fields, check boxes, lists, colours and buttons.
//! Each dialog, in its submodule, says which controls it shows and what it does when they are touched and on accepting.
use super::pointing::Points;
use super::*;
use ::spreadsheet::styles::Stroke;
use std::collections::HashMap;

mod access;
pub(super) mod docked;
pub(super) use access::{Ctl, Info};
pub(super) use numbers::way as number_way;
#[cfg(test)]
pub(super) use access::{Is, Told, Value};
mod cell;
mod cells;
mod conditional;
mod cuts;
mod sources;
pub(super) use cuts::CutOp;
pub(super) use conditional::note;
pub(super) mod data;
mod data_form;
pub(super) use data::block_of;
mod format;
mod function_wizard;
mod cell_styles;
pub(in crate::ui) use cell_styles::style_label;
mod chart;
#[cfg(test)]
pub(in crate::ui) use chart::quick::Extra;
pub(in crate::ui) use chart::quick::OfChart;
pub(super) use chart::{edit_chart, has_trends, new_chart, Place as ChartPlace};
mod grid;
pub(super) use grid::GridOp;
mod filter_values;
pub(super) mod image;
pub(super) mod letters;
mod lists;
#[cfg(test)]
pub(super) use lists::{BEFORE as LIST_BEFORE, BOLD as LIST_BOLD, COLOR as LIST_COLOR, FONT as LIST_FONT, FOLLOW as LIST_FOLLOW, ON as LIST_ON, START as LIST_START};
#[cfg(test)]
pub(super) use letters::{BORDER as LETTERS_BORDER, BORDER_COLOR as LETTERS_BORDER_COLOR, BORDER_WIDTH as LETTERS_BORDER_WIDTH, FIGURES as LETTERS_FIGURES, LIGATURES as LETTERS_LIGATURES, OWN_CAPS as LETTERS_OWN_CAPS, SEEN_THROUGH as LETTERS_SEEN_THROUGH, SETS as LETTERS_SETS, TURN as LETTERS_TURN, SIZE as LETTERS_SIZE, LANGUAGE as LETTERS_LANGUAGE, OUTLINE as LETTERS_OUTLINE, OVERLINE as LETTERS_OVERLINE, RELIEF as LETTERS_RELIEF, EMPHASIS as LETTERS_EMPHASIS, SHADOW as LETTERS_SHADOW, STRETCH as LETTERS_STRETCH, SPACING as LETTERS_SPACING, UNDERLINE as LETTERS_UNDERLINE};
pub(super) mod mailings;
pub(super) mod names;
mod new_table;
pub(super) mod books;
pub(super) mod brought;
mod pages;
mod header_footer;
mod sort_text;
mod story;
pub(super) mod style;
pub(super) mod form;
mod lines;
pub(super) mod numbers;
mod analysis;
mod compute;
mod views;
pub(super) mod solving;
pub(super) mod drawings;
pub(super) mod paragraph;
#[cfg(test)]
pub(super) use names::Cmd as NameOp;
mod paste;
pub(super) use paste::LINKED_PICTURE;
mod protect;
mod validation;
#[cfg(test)]
mod untouched_tests;
#[cfg(test)]
mod focus_tests;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Act {
    /// A click that does nothing: the dialog covers what is behind it.
    Nothing,
    Toggle(u8),
    Choose(u8, u16),
    DropDown(u8),
    Palette(u8),
    Color(u8, Option<u32>),
    /// The arrow of a field with a list of fonts or sizes.
    Combo(u8, picker::Kind),
    Button(u8),
    /// Something done to a grid of cells.
    Grid(u8, GridOp),
    /// Over the picture of the dialog (`shared::image_map`).
    Board,
    /// Where a text of a fixed width is cut.
    Cuts(u8, CutOp),
    Accept,
    Cancel,
    /// Opens a dialog from a menu.
    Open(Open),
    /// The «Datos» menu of sheets.
    DataMenu,
    /// The arrow of the validation list, and the value chosen from it.
    List,
    Value(u16),
    /// A menu command that does not open a dialog.
    Do(cell::Cmd),
    DoSheet(data::SheetOp),
    /// The Name Box.
    Name(names::Cmd),
    /// RustyCalc tools of `calc_tools`.
    Calc(super::calc_tools::CalcAct),
}
/// From one square of `Control::Swatches` to the next: narrower if there are many.
fn swatch(n: usize) -> f32 {
    if n > 13 { 14. } else { 25. }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Open {
    Format,
    /// The same, at its borders.
    Borders,
    Conditional,
    NewConditional,
    Validation,
    Chart,
    /// A new chart in a document or a slide.
    NewChart,
    /// A table of the size that is typed.
    NewTable,
    Note,
    /// The comment of the cell with its answers, or a new one; or only an answer to it.
    Thread,
    Reply,
    Link,
    Series,
    Sort,
    Duplicates,
    /// A list, one record at a time.
    DataForm,
    Columns,
    MoveSheet(u16),
    SheetColor(u16),
    ShowSheets,
    /// Protect or unprotect a sheet; `None` is the workbook structure.
    Protect(Option<u16>),
    Unprotect(Option<u16>),
    /// The ranges of the sheet that can be written while it is protected.
    AllowedRanges,
    /// Manage Names.
    Names,
    /// Links to other workbooks.
    Books,
    /// Where the data brought from other files came from.
    Sources,
    /// Standard filter on a column; `u32::MAX` is the cursor's.
    Standard(u32),
    /// Scale, fit to pages and print titles of the sheet.
    SheetPrint,
    /// The paper of the sheet and its margins.
    SheetPaper,
    FunctionWizard,
    NewCellStyle,
    /// How the chosen picture is seen, and another one in its place.
    Picture,
    ReplacePicture,
    /// A live picture of some cells, and one of those that were copied.
    Camera,
    PasteCamera,
    /// RustyWriter: an envelope, and sheets of labels or business cards.
    Envelope,
    Labels,
    Cards,
    /// Character: everything about the letters.
    Letters,
    /// A list made to measure or, with `true`, the numbering of the headings.
    List(bool),
}

/// How far that key goes in a list.
fn list_step(k: Key) -> Option<i64> {
    Some(match k {
        Key::Up => -1,
        Key::Down => 1,
        Key::PageUp => -8,
        Key::PageDown => 8,
        Key::Home => i64::from(i32::MIN),
        Key::End => i64::from(i32::MAX),
        _ => return None,
    })
}

/// What a dialog draws, row by row.
pub(super) enum Control {
    Label(String),
    /// Slides or pages in small, to choose among them.
    Slides(super::impress::previews::Grid),
    /// The name of a group of controls, with a line to the right end.
    Heading(&'static str),
    /// Grey text that takes the rest of the row.
    Muted(String),
    /// Text to read, in as many lines as it needs, already in the language of the interface.
    Text(String),
    TextField { id: u8, width: f32 },
    /// A field to type in with a list of fonts or sizes.
    Combo { id: u8, width: f32, kind: picker::Kind },
    /// Several lines: Enter starts another, Ctrl+Enter accepts the dialog.
    Lines { id: u8, width: f32, rows: usize },
    /// Drawing of a sheet of paper.
    Paper(Box<mailings::Sketch>),
    /// A field that shows dots instead of what is typed.
    Key { id: u8, width: f32 },
    Checkbox { id: u8, text: String, on: bool },
    Dropdown { id: u8, width: f32, options: Vec<String>, selected: usize },
    List { id: u8, width: f32, rows: usize, options: Vec<String>, selected: usize },
    Color { id: u8, color: Option<u32> },
    /// One of several colours, or none: a square for each.
    Swatches { id: u8, colors: Vec<Option<u32>>, selected: usize },
    Button { id: u8, text: String },
    /// A button with nothing to do now: grey, and out of the keyboard's way.
    Idle(String),
    Tabs { id: u8, options: Vec<&'static str>, selected: usize },
    /// The tabs that take several rows, for lack of room: the first of each.
    Folded { id: u8, options: Vec<&'static str>, selected: usize, starts: Vec<usize> },
    Preview(Box<Preview>),
    /// A shape of the library, in a square of that side.
    Figure { prst: &'static str, side: f32 },
    /// A style of the Fontwork gallery, with a text.
    Fontwork(u8, String),
    /// Two slides of a design of RustyImpress.
    Design(u8),
    /// A box filled that way, and its size.
    Area(Box<presentation::FillLook>, (f32, f32)),
    /// A table style, and what the table shows of it (`calc_tables`).
    TableStyle(u8, u8),
    /// How the cells of a table look, row by row.
    TableSample(Vec<Vec<CellLook>>),
    /// The first cells of a table, in that size.
    Cells(Vec<Vec<String>>, (f32, f32)),
    /// A slicer style, by its name, and its columns of buttons; of a timeline if there are none.
    SlicerStyle(Option<String>, u32),
    /// Sample of some letters with all their format.
    Sample(Box<super::letters::Letters>),
    /// Marks of the levels of a list: where each starts and its text does, and if it is the one chosen.
    Marks(Vec<(f32, f32, String, bool)>),
    /// How a chart looks, in that size; the last one is its width in the document, in points.
    Chart(Box<ooxml::chart::Chart>, f32, f32, f32),
    /// Cells to type in.
    Grid(Box<grid::Grid>),
    /// A picture in a frame, no larger than that, or what is said in its place.
    Picture { png: Option<std::sync::Arc<Vec<u8>>>, size: (f32, f32), none: &'static str },
    /// A picture to draw over.
    Board(std::rc::Rc<std::cell::RefCell<super::shared::image_map::Board>>),
    /// Where the first lines of a text are cut.
    Cuts(Box<cuts::Cuts>),
    /// Rows inside a column of that width, next to the rest.
    Column(f32, Vec<Vec<Control>>),
}
impl Control {
    /// The control, or the ones inside a column.
    fn inner(&self) -> Vec<&Control> {
        match self {
            Control::Column(_, v) => v.iter().flatten().flat_map(Control::inner).collect(),
            c => vec![c],
        }
    }
}
/// A cell of the sample of a table: its fill, its lines (top, right, bottom and left, with their
/// thickness in points) and its letters.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) struct CellLook {
    pub fill: Option<u32>,
    pub borders: [Option<(f32, u32)>; 4],
    pub color: Option<u32>,
    pub bold: bool,
}
/// Preview of a cell with its format.
#[derive(Clone, Default)]
pub(super) struct Preview {
    pub width: f32,
    pub height: f32,
    pub text: String,
    pub font: String,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub double: bool,
    pub strike: bool,
    pub color: Option<u32>,
    pub fill: Option<u32>,
    pub gradient: Option<std::sync::Arc<ooxml::shade::Gradient>>,
    /// The pattern or the gradient of a cell.
    pub fancy: Option<::spreadsheet::styles::Fancy>,
    /// 0 left, 1 centre, 2 right.
    pub align: u8,
    /// Degrees the text is turned, and its indent in pixels.
    pub rotation: f32,
    pub indent: f32,
    /// Left, right, top, bottom and the two diagonals.
    pub borders: [Option<(Stroke, u32)>; 6],
    /// Inner horizontal and vertical, when a range is shown.
    pub interior: [Option<(Stroke, u32)>; 2],
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    TextField,
    Lines,
    Checkbox,
    Options,
    List,
    Color,
    Button,
    Tabs,
    Grid,
    Cuts,
}

/// What is specific to each dialog.
pub(super) trait Content {
    /// What a list without a text next to it is called, for a screen reader.
    fn list_name(&self, _id: u8) -> &'static str {
        ""
    }
    /// The list whose chosen row changes with what is typed, and is told while typing.
    fn follows(&self, _d: &Dialog) -> Option<u8> {
        None
    }
    fn title(&self) -> String;
    /// Whether what it colours can follow the theme of the document. If not, it takes the colours of
    /// the theme as any other.
    fn follows_theme(&self) -> bool {
        true
    }
    fn width(&self) -> f32 {
        480.
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>>;
    /// The most used of them, for the side panel, where they are applied as they are touched.
    fn brief(&self, d: &Dialog) -> Vec<Vec<Control>> {
        docked::narrow_rows(self.rows(d))
    }
    /// The unit of its lengths, if their names there do not say it.
    fn brief_unit(&self) -> Option<String> {
        None
    }
    /// Whether the field `id` holds a length, when its name does not say so.
    fn length(&self, _id: u8) -> bool {
        false
    }
    /// Label of the accept button; without it, there is only «Cerrar».
    fn button(&self) -> Option<&'static str> {
        Some("Aceptar")
    }
    /// Label of the other one, when there is an accept button.
    fn cancel_button(&self) -> &'static str {
        "Cancelar"
    }
    /// Another way to accept, next to the button for it: its label and the number `touch` gets.
    fn second_button(&self) -> Option<(&'static str, u8)> {
        None
    }
    /// Label of the only button, when there is no accept button.
    fn close_button(&self) -> &'static str {
        "Cerrar"
    }
    /// The button that Enter presses with the keyboard where it is, instead of accepting; also a
    /// double click on a list. After it the keyboard stays where it was.
    fn enter(&self, _d: &Dialog) -> Option<u8> {
        None
    }
    /// What marks the line of the list `id` that is chosen: the space key, or a double click.
    fn mark(&self, _id: u8) -> Option<Act> {
        None
    }
    /// What can be typed in the field `id`, shown in grey while it is empty.
    fn example(&self, _id: u8) -> Option<String> {
        None
    }
    /// The least and the most the number in the field `id` can be, for the arrows. Without them, from zero on.
    fn limits(&self, _id: u8) -> Option<(f64, f64)> {
        None
    }
    /// Before its rows are asked for to be seen: what depends on where the keyboard is.
    fn before(&mut self, _d: &mut Dialog) {}
    fn touch(&mut self, _app: &mut App, _d: &mut Dialog, _a: Act) {}
    /// Something was typed or pasted in the field `id`.
    fn on_typed(&mut self, _app: &mut App, _d: &mut Dialog, _id: u8) {}
    /// Whether the lines of a field have levels, which Tab changes; Ctrl+Tab goes to the next control.
    fn levels(&self, _id: u8) -> bool {
        false
    }
    /// What a field takes from the cells behind the dialog.
    fn points(&self, _id: u8) -> Points {
        Points::No
    }
    /// Applies the choice; on error the dialog stays open and says so.
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String>;
    /// It only says that something is being done.
    fn working(&self) -> bool {
        false
    }
    /// When it is cancelled, before closing.
    fn cancel(&mut self, _app: &mut App, _d: &mut Dialog) {}
    /// What a dialog opened on top of this one returns when it is accepted.
    fn receive(&mut self, _app: &mut App, _d: &mut Dialog, _x: Box<dyn std::any::Any>) {}
}
/// Takes the place of the content while the dialog is lent to it.
struct Empty;
impl Content for Empty {
    fn title(&self) -> String {
        String::new()
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![]
    }
    fn accept(&mut self, _: &mut App, _: &mut Dialog) -> Result<(), String> {
        Ok(())
    }
}
/// The letters typed in a row on a list, and on which one: those of another do not count.
#[derive(Default)]
pub(in crate::ui) struct Spelled(Option<(usize, String, std::time::Instant)>);
impl Spelled {
    const PAUSE: std::time::Duration = std::time::Duration::from_millis(1200);
    /// Whether what comes now goes on with the letters just typed on this list.
    pub(in crate::ui) fn going_on(&self, list: usize) -> bool {
        self.0.as_ref().is_some_and(|t| t.0 == list && t.2.elapsed() < Self::PAUSE)
    }
    /// The option they spell, from the one it is `now` on. The same letter again goes to the next one.
    pub(in crate::ui) fn find(&mut self, list: usize, c: &str, options: &[impl AsRef<str>], now: usize) -> Option<usize> {
        let mut s = self.0.take().filter(|t| t.0 == list && t.2.elapsed() < Self::PAUSE).map(|t| t.1).unwrap_or_default();
        s += &c.to_lowercase();
        let n = options.len();
        let find = |s: &str, from: usize| (0..n).map(|k| (from + k) % n).find(|k| crate::lang::tr(options[*k].as_ref()).trim_start_matches(['✓', ' ']).to_lowercase().starts_with(s));
        let first: String = s.chars().take(1).collect();
        // With none chosen (`usize::MAX`), from the first one.
        let next = now.wrapping_add(1);
        let k = find(&s, if s.chars().count() == 1 || now == usize::MAX { next } else { now }).or_else(|| s.chars().all(|c| first.starts_with(c)).then(|| find(&first, next)).flatten());
        self.0 = Some((list, s, std::time::Instant::now()));
        k
    }
}


pub(super) struct Dialog {
    tab: u64,
    what: Box<dyn Content>,
    pub fields: HashMap<u8, TextField>,
    pub focus: u8,
    /// What is being done came from a key pressed on a control, which has to stay in it.
    pub by_key: bool,
    from: HashMap<u8, usize>,
    /// The list whose options go in several columns, and how many.
    across: Option<(u8, usize)>,
    /// What each list had chosen when it was painted, and whether it had the keyboard.
    followed: HashMap<u8, (usize, bool)>,
    sights: HashMap<u8, lines::Sight>,
    /// How far down the rows are, when they do not all fit in the window, and the control that was in view.
    scroll: f32,
    shown: Option<u8>,
    pub note: Option<String>,
    /// The note, if it says that something went well: it is not in the color of the errors.
    good: Option<String>,
    /// Controls that take focus, in order, with the current choice and how many options they have.
    order: Vec<(u8, Kind, usize, usize)>,
    bboxes: HashMap<u8, Rect>,
    /// The fields with a number, and what helps to tell them while they are drawn.
    numbers: HashMap<u8, numbers::Measure>,
    named: Option<numbers::Measure>,
    last_field: Option<u8>,
    /// Dialog that was left to open this one; it comes back when this one closes.
    previous: Option<Box<Dialog>>,
    /// Requested by a control: open another one on top.
    pub next: Option<Box<Dialog>>,
    pub close: bool,
    /// For the dialog underneath, on accepting.
    pub returns: Option<Box<dyn std::any::Any>>,
    /// Only there for the one on top: if this one is cancelled, that one closes too.
    pub only_on_top: bool,
    /// What is being typed to find an option of a list, and since when.
    typed: Spelled,
    /// The fields that were typed in, but for passwords.
    written: Vec<u8>,
    /// Its controls, as they were painted.
    #[cfg(test)]
    pub told: Vec<access::Told>,
}

/// The buttons at the bottom, among the controls that take the keyboard.
pub(super) const ACCEPT: u8 = u8::MAX;
pub(in crate::ui) const CANCEL: u8 = u8::MAX - 1;
/// What pressing a button does.
pub(super) fn button_act(id: u8) -> Act {
    match id {
        ACCEPT => Act::Accept,
        CANCEL => Act::Cancel,
        id => Act::Button(id),
    }
}
const HEIGHT: f32 = 28.;
/// Between the lines of a long note.
const MUTED_LINE: f32 = 17.;
/// A line of a field with several.
const LINE: f32 = 20.;

impl Kind {
    fn is_text(self) -> bool {
        matches!(self, Kind::TextField | Kind::Lines | Kind::Grid)
    }
}
/// The dialog of a window without tabs.
const NO_TAB: u64 = u64::MAX;

impl Dialog {
    /// The page of its tabs that is seen.
    #[cfg(test)]
    pub fn page(&self) -> Option<usize> {
        self.what.rows(self).iter().flatten().find_map(|c| if let Control::Tabs { selected, .. } = c { Some(*selected) } else { None })
    }
    /// The list of a dialog with one, and only one text to type.
    fn only_list(&self) -> Option<(u8, Kind, usize, usize)> {
        let mut v = self.order.iter().filter(|x| matches!(x.1, Kind::List | Kind::TextField | Kind::Lines | Kind::Grid));
        let two = [v.next()?, v.next()?];
        let list = two.iter().find(|x| x.1 == Kind::List)?;
        (v.next().is_none() && two.iter().any(|x| x.1 == Kind::TextField)).then_some(**list)
    }
    #[cfg(test)]
    pub fn in_grid(&self) -> bool {
        self.order.iter().any(|x| x.0 == self.focus && x.1 == Kind::Grid)
    }
    #[cfg(test)]
    pub fn content(&self) -> &dyn Content {
        &*self.what
    }
    /// Whether that field is one of several rows.
    pub fn has_lines(&self, id: u8) -> bool {
        self.order.iter().any(|x| x.0 == id && x.1 == Kind::Lines)
    }
    pub fn new(tab: u64, what: Box<dyn Content>, fields: Vec<(u8, String)>, focus: u8) -> Dialog {
        let fields = fields.into_iter().map(|(i, s)| (i, TextField::new(&s))).collect();
        let mut d = Dialog { tab, what, fields, focus, from: HashMap::new(), followed: HashMap::new(), across: None, sights: HashMap::new(), scroll: 0., shown: None, note: None, good: None, order: vec![], bboxes: HashMap::new(), numbers: HashMap::new(), named: None, last_field: None, previous: None, next: None, close: false, returns: None, only_on_top: false, typed: Spelled::default(), by_key: false, written: vec![], #[cfg(test)] told: vec![] };
        if let Some(c) = d.fields.get_mut(&focus) {
            c.all();
        }
        d
    }
    #[cfg(test)]
    pub fn title_text(&self) -> String {
        self.what.title()
    }
    /// The keyboard goes to that control; in a field, what is typed replaces what it says.
    pub fn focus_on(&mut self, id: u8) {
        self.focus = id;
        if let Some(c) = self.fields.get_mut(&id) {
            c.all();
        }
    }
    /// Another dialog on top of this one, from the same tab.
    pub fn over(&mut self, what: Box<dyn Content>, fields: Vec<(u8, String)>, focus: u8) {
        self.next = Some(Box::new(Dialog::new(self.tab, what, fields, focus)));
    }
    pub fn is_working(&self) -> bool {
        self.what.working()
    }
    /// The one it was opened on top of.
    pub fn under_it(self) -> Option<Box<Dialog>> {
        self.previous
    }
    /// The same, when it is not a control that asks for it.
    pub fn follows_theme(&self) -> bool {
        self.what.follows_theme()
    }
    pub fn under(self, what: Box<dyn Content>, fields: Vec<(u8, String)>, focus: u8) -> Dialog {
        let tab = self.tab;
        Dialog { previous: Some(Box::new(self)), ..Dialog::new(tab, what, fields, focus) }
    }
    /// The tab it was opened over, for what is asked outside and comes back to it.
    pub fn of_tab(&self) -> u64 {
        self.tab
    }
    #[cfg(test)]
    pub fn rows_now(&self) -> Vec<Vec<Control>> {
        self.what.rows(self)
    }
    /// The keyboard goes to the next control, or the previous one, of those numbered from `from`.
    pub fn step(&mut self, d: i64, from: u8) {
        let v: Vec<u8> = self.order.iter().map(|x| x.0).filter(|i| (from..CANCEL).contains(i)).collect();
        let at = v.iter().position(|i| *i == self.focus).map_or(0, |i| i as i64);
        if let Some(i) = v.get((at + d).max(0) as usize) {
            self.focus = *i;
        }
    }
    /// The control that Tab goes to from `at`, in the order they are painted. Not those that share the
    /// keyboard with their field: from `shared` on.
    pub(super) fn next_control(&self, at: usize, back: bool, shared: u8) -> Option<u8> {
        let v: Vec<u8> = self.order.iter().map(|x| x.0).filter(|i| !(shared..CANCEL).contains(i)).collect();
        let n = v.len();
        match (v.iter().position(|i| *i as usize == at), back) {
            (Some(i), _) => v.get((i + if back { n - 1 } else { 1 }) % n),
            (None, false) => v.first(),
            (None, true) => v.last(),
        }
        .copied()
    }
    /// What a key does in `at`, if it is a button: all of them are its own but Tab and Esc.
    pub(super) fn button_key(&self, at: usize, k: Key) -> Option<Act> {
        let id = self.order.iter().find(|x| x.0 as usize == at && x.1 == Kind::Button)?.0;
        match k {
            Key::Enter | Key::Char(' ') => Some(button_act(id)),
            Key::Tab | Key::Esc => None,
            _ => Some(Act::Nothing),
        }
    }
    /// Lends the dialog to its content.
    pub(super) fn with_content<T>(&mut self, f: impl FnOnce(&mut dyn Content, &mut Dialog) -> T) -> T {
        let mut q = std::mem::replace(&mut self.what, Box::new(Empty));
        let r = f(&mut *q, self);
        self.what = q;
        r
    }
    /// What the field with the keyboard takes from the cells behind, if it does.
    pub fn points(&self) -> Option<Points> {
        Some(self.what.points(self.dialog_text_focus()?)).filter(|p| *p != Points::No)
    }
    /// What was chosen in a list when it was painted last.
    pub fn choice(&self, id: u8) -> usize {
        self.order.iter().find(|x| x.0 == id).map_or(0, |x| x.2)
    }
    pub fn text(&self, id: u8) -> &str {
        self.fields.get(&id).map_or("", |c| c.text.as_str())
    }
    /// Those of the list with the keyboard, and which one is chosen.
    fn options(&self) -> Option<(Vec<String>, usize)> {
        self.what.rows(self).into_iter().flatten().find_map(|f| f.inner().into_iter().find_map(|x| match x {
            Control::Dropdown { id, options, selected, .. } | Control::List { id, options, selected, .. } if *id == self.focus => Some((options.clone(), *selected)),
            Control::Slides(g) if g.id == self.focus => Some((g.names.clone(), g.selected)),
            _ => None,
        }))
    }
    /// The option of the list with the keyboard that begins with what is typed: letters in a row
    /// spell it, and the same one again goes to the next option that has it.
    fn option_typed(&mut self, c: &str) -> Option<Act> {
        let (options, now) = self.options()?;
        self.typed.find(self.focus as usize, c, &options, now).map(|k| Act::Choose(self.focus, k as u16))
    }
    /// Typing on the tabs of a page that has cells goes to the cells.
    fn to_grid(&mut self) -> bool {
        let Some(id) = self.order.iter().find(|x| x.1 == Kind::Grid).map(|x| x.0) else { return false };
        self.focus = id;
        if let Some(c) = self.fields.get_mut(&id) {
            c.all();
        }
        true
    }
    /// The first of the lines in view of a list, with the chosen one among them.
    pub fn follow(&mut self, id: u8, selected: usize, rows: usize, n: usize) -> usize {
        let mut from = self.from.get(&id).copied().unwrap_or(0).min(n.saturating_sub(rows));
        // Once: after that the wheel goes where it wants.
        let now = (selected, self.focus == id);
        if self.followed.insert(id, now) != Some(now) && now.1 || !self.from.contains_key(&id) {
            if selected < from {
                from = selected;
            } else if selected < n && selected >= from + rows {
                from = selected + 1 - rows;
            }
        }
        self.from.insert(id, from);
        from
    }
    /// The slides of a grid were painted there.
    pub fn slides_at(&mut self, g: &super::impress::previews::Grid, c: Rect) {
        self.across = Some((g.id, super::impress::previews::COLUMNS));
        self.order.push((g.id, Kind::List, g.selected, g.names.len()));
        self.bboxes.insert(g.id, c);
    }
    pub fn set(&mut self, id: u8, s: &str) {
        self.fields.insert(id, TextField::new(s));
    }
    /// Text that was typed in this field: it goes with the recovery copy (`unaccepted`).
    pub fn is_typed(&mut self, id: u8) {
        if !self.written.contains(&id) && self.access_controls().0.iter().all(|c| c.id != id || c.kind == Ctl::Text) {
            self.written.push(id);
        }
    }
    /// Whether something was typed in one of these fields and is not kept yet.
    pub fn typed_in(&self, ids: &[u8]) -> bool {
        self.written.iter().any(|i| ids.contains(i))
    }
    /// What was typed is where it goes, or gave way to something else.
    pub fn kept(&mut self) {
        self.written.clear();
    }
    /// What is typed in this one and in those it was opened over, for a tab.
    pub fn unaccepted<'a>(&'a self, tab: u64, v: &mut Vec<&'a str>) {
        if let Some(d) = &self.previous {
            d.unaccepted(tab, v);
        }
        if self.tab == tab {
            let lines = |id| self.order.iter().any(|x| x.0 == id && x.1 == Kind::Lines);
            v.extend(self.written.iter().filter_map(|id| Some(self.fields.get(id)?.text.as_str()).filter(|s| super::unaccepted::counts(s, lines(*id)))));
        }
    }
    /// The text of the field in focus, to see whether a key changes it.
    fn focused_text(&self) -> Option<(u8, String)> {
        self.dialog_text_focus().map(|i| (i, self.fields.get(&i).map_or(String::new(), |c| c.text.clone())))
    }
    fn dialog_text_focus(&self) -> Option<u8> {
        self.order.iter().any(|x| x.0 == self.focus && x.1.is_text()).then_some(self.focus)
    }
    // For the forms that keep their own fields (`writer_layout::dialog`).
    /// Says that something went well, or how it goes.
    pub fn say(&mut self, note: impl Into<String>) {
        self.tell(note.into(), true);
    }
    /// The same, or what went wrong.
    pub fn tell(&mut self, note: String, good: bool) {
        self.good = good.then(|| note.clone());
        self.note = Some(note);
    }
    fn went_well(&self) -> bool {
        self.note.is_some() && self.note == self.good
    }
    pub fn show(&mut self, what: Box<dyn Content>, focus: u8, note: Option<String>) {
        (self.what, self.focus, self.note) = (what, focus, note);
    }
    pub fn place_of(&self, id: u8) -> Option<Rect> {
        self.bboxes.get(&id).copied()
    }
    pub fn list_from(&mut self, id: u8, from: usize) {
        self.from.insert(id, from);
    }
    /// Painting keeps it within what there is.
    pub fn scroll_by(&mut self, dy: f32) {
        self.scroll += dy;
    }
}

/// The sample of a table, on paper.
pub(super) fn paint_looks(o: &mut Vec<Command>, v: &[Vec<CellLook>], c: Rect, t: &Theme) {
    o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: 0xFFFFFF });
    o.extend(render::frame(c[0], c[1], c[2], c[3], 1., t.line));
    // In the ribbon they are much smaller.
    let small = c[3] < 100.;
    let pad = if small { 4. } else { 14. };
    let (x0, y0, h) = (c[0] + pad, c[1] + pad, (c[3] - 2. * pad) / v.len().max(1) as f32);
    let place = |f: usize, k: usize, n: usize| {
        let w = (c[2] - 2. * pad) / n as f32;
        [x0 + k as f32 * w, y0 + f as f32 * h, w, h]
    };
    let each = || v.iter().enumerate().flat_map(|(f, r)| r.iter().enumerate().map(move |(k, x)| (place(f, k, r.len()), x)));
    // The lines go over the fills of the cells beside them.
    for ([x, y, w, h], q) in each() {
        if let Some(color) = q.fill {
            o.push(Command::Rect { x, y, w, h, color });
        }
        // The text, as a short bar.
        let thick = if small { 1.2 } else if q.bold { 3. } else { 2. };
        o.push(Command::Rect { x: x + w * 0.2, y: y + (h - thick) / 2., w: w * 0.6, h: thick, color: q.color.unwrap_or(0x404040) });
    }
    for ([x, y, w, h], q) in each() {
        for (s, a, z) in q.borders.iter().zip([((x, y), (x + w, y)), ((x + w, y), (x + w, y + h)), ((x, y + h), (x + w, y + h)), ((x, y), (x, y + h))]).map(|(s, l)| (s, l.0, l.1)) {
            if let Some((wide, color)) = *s {
                o.push(Command::Line { x0: a.0, y0: a.1, x1: z.0, y1: z.1, thickness: if small { 1. } else { (wide * 1.33).clamp(1., 3.) }, color, dash: render::Dash::Solid });
            }
        }
    }
}

/// Number typed in a field, with a comma or a dot.
pub(super) fn number(s: &str) -> Option<f64> {
    s.trim().replace(',', ".").parse::<f64>().ok().filter(|x| x.is_finite())
}
/// For what there is no half of: a number with decimals is refused, not rounded without saying it.
pub(super) fn whole(x: f64) -> Result<f64, String> {
    if x.fract() == 0. { Ok(x) } else { Err("Escribe un número entero".into()) }
}
/// An amount typed in a field, as in a cell: with the separators of the thousands of the locale, a
/// percentage or a currency. Dates, only where they are asked for with the calendar of the workbook.
pub(super) fn quantity(s: &str, dates: Option<bool>) -> Option<f64> {
    use ::spreadsheet::input::Class;
    let day = dates.map_or(0., ::spreadsheet::eval::today);
    let read = ::spreadsheet::input::number(s, day, dates == Some(true));
    let date = matches!(read, Some((_, Class::Date | Class::Hour(_))));
    let read = read.map(|x| x.0).filter(|x| x.is_finite());
    // «1.5» may be a day where the comma is the decimal one: here it is a number.
    if date { number(s).or(read.filter(|_| dates.is_some())) } else { read.or_else(|| number(s)) }
}

impl App {
    /// Own entries of the cell menu.
    pub(super) fn cell_options(&mut self, v: &mut Vec<bar::Choice>) {
        // The rest is in the «Datos» menu: this one must not run off the screen.
        v.push(rule());
        self.note_options(v);
        v.push(rule());
    }
    /// «Datos» menu of the bar: what works on ranges and whole sheets.
    fn data_menu(&mut self) {
        let Some(c) = self.areas.iter().find(|z| z.1 == Action::Dialog(Act::DataMenu)).map(|z| z.0) else { return };
        let opener = |a: Open| Action::Dialog(Act::Open(a));
        let mut v = vec![op("Formato de celdas…", "Ctrl+1", opener(Open::Format)), op("Formato condicional…", "", opener(Open::Conditional)), op("Nueva regla condicional…", "", opener(Open::NewConditional)), op("Validación de datos…", "", opener(Open::Validation))];
        self.data_options(&mut v);
        v.extend(self.data_entries());
        self.open_menu(c[0], c[1] + c[3] + 1., v);
    }
    pub(super) fn open_dialog(&mut self, what: Box<dyn Content>, fields: Vec<(u8, String)>, focus: u8) {
        let Some(p) = self.tabs.get(self.current) else { return };
        self.menu = None;
        self.dialog = Some(Dialog::new(p.id, what, fields, focus));
    }
    /// A dialog that does not need an open file.
    pub(super) fn open_free_dialog(&mut self, what: Box<dyn Content>, fields: Vec<(u8, String)>, focus: u8) {
        self.menu = None;
        self.dialog = Some(Dialog::new(self.tabs.get(self.current).map_or(NO_TAB, |p| p.id), what, fields, focus));
    }
    /// Closes the one on top; if it came from another, goes back to it with whatever it returns.
    pub(super) fn close_dialog(&mut self) {
        self.stop_pointing();
        let Some(mut d) = self.dialog.take() else { return };
        if let Some(mut a) = d.previous.take() {
            let x = d.returns.take();
            let had = x.is_some();
            if let Some(x) = x {
                a.with_content(|q, a| q.receive(self, a, x));
            }
            let close = a.close || a.only_on_top && !had;
            self.dialog = Some(*a);
            if close {
                self.close_dialog();
            }
        }
    }
    /// Hands the open dialog of tab `tab` something it asked for, such as a file that was chosen.
    pub(super) fn give_dialog(&mut self, tab: u64, x: Box<dyn std::any::Any>) {
        let Some(mut d) = self.dialog.take() else { return };
        if d.tab == tab {
            d.with_content(|q, d| q.receive(self, d, x));
        }
        let close = std::mem::take(&mut d.close);
        self.dialog = Some(d);
        if close {
            self.close_dialog();
        }
    }
    /// What it asked for is being done, and the dialog that says so is already there.
    fn wait_below(&mut self, d: Dialog) {
        if let Some(n) = &mut self.dialog {
            n.previous = Some(Box::new(d));
        }
    }
    /// Applies the choice. If it fails, the dialog stays open with the reason.
    fn accept_dialog(&mut self) {
        self.stop_pointing();
        let Some(mut d) = self.dialog.take() else { return };
        let here = self.tabs.get(self.current).map_or(NO_TAB, |p| p.id);
        if here != d.tab {
            return;
        }
        d.note = None;
        let editor = |app: &Self| app.tabs.get(app.current).filter(|p| p.id == here).and_then(|p| p.editor.as_ref()).map(|e| e.version());
        let before = editor(self);
        let r = d.with_content(|q, d| q.accept(self, d));
        if let (Some(before), Some(_)) = (before, editor(self)) {
            // All that a dialog does is undone at once.
            if let Some(e) = self.tabs[self.current].editor.as_mut() {
                e.join_since(before);
            }
        }
        match r {
            // It is working: the dialog that says so goes on top.
            Ok(()) if self.solving.running() => {
                self.dialog = self.solving.opening().map(|mut n| {
                    n.previous = Some(Box::new(d));
                    *n
                });
            }
            Ok(()) if self.dialog.as_ref().is_some_and(|n| n.is_working()) => self.wait_below(d),
            // One dialog that leads to another takes its place.
            Ok(()) if d.next.is_some() => self.dialog = d.next.take().map(|n| *n),
            Ok(()) => {
                self.dialog = Some(d);
                self.close_dialog();
                self.open_linked();
                self.put_qr();
            }
            Err(e) => {
                // Without a reason, it is asking something.
                d.note = Some(e).filter(|e| !e.is_empty());
                self.dialog = Some(d);
            }
        }
    }
    pub(super) fn dialog_action(&mut self, a: Act) {
        if self.dialog.is_none() && (self.form_act(a) || self.writer_act(a)) {
            return;
        }
        match a {
            Act::DataMenu => return self.data_menu(),
            Act::List => return self.drop_down_list(),
            Act::Value(k) => return self.choose_from_list(k),
            Act::Do(h) => return self.cell_op(h),
            Act::DoSheet(h) => return self.sheet_op(h),
            Act::Name(h) => return self.name_op(h),
            Act::Calc(a) => return self.calc_act(a),
            _ => {}
        }
        if let Act::Open(x) = a {
            match x {
                Open::Format => self.open_format(0),
                Open::Borders => self.open_format(3),
                Open::Conditional => self.open_conditional(false),
                Open::NewConditional => self.open_conditional(true),
                Open::Validation => self.open_validation(),
                Open::Chart => self.open_chart(),
                Open::NewChart => self.open_new_chart(),
                Open::NewTable => self.open_table_size(),
                Open::Note => self.open_note(),
                Open::Thread => self.open_thread(false),
                Open::Reply => self.open_thread(true),
                Open::Link => self.open_link(),
                Open::Protect(i) => self.open_protect(i, true),
                Open::AllowedRanges => self.open_allowed_ranges(),
                Open::Unprotect(i) => self.open_protect(i, false),
                Open::Names => self.open_names(),
                Open::Books => self.open_books(),
                Open::Sources => self.open_sources(),
                Open::Standard(c) => self.open_standard_filter(c),
                Open::SheetPrint => self.open_sheet_print(false),
                Open::SheetPaper => self.open_sheet_print(true),
                Open::FunctionWizard => self.open_function_wizard(),
                Open::NewCellStyle => self.open_new_cell_style(),
                Open::Picture => self.open_picture_form(),
                // It asks for a file: `replace_sheet_image`.
                Open::ReplacePicture => {}
                Open::Camera => self.open_camera(),
                Open::PasteCamera => self.paste_copied_camera(),
                Open::Envelope => self.open_envelope(),
                Open::Labels => self.open_labels(false),
                Open::Cards => self.open_labels(true),
                Open::Letters => self.open_letters(),
                Open::List(chapters) => self.open_list_form(chapters),
                x => self.open_data(x),
            }
            return;
        }
        if !matches!(a, Act::Nothing | Act::Board) {
            self.stop_pointing();
        }
        let Some(mut d) = self.dialog.take() else { return };
        match a {
            Act::Nothing | Act::Board | Act::Open(_) | Act::DataMenu | Act::List | Act::Value(_) | Act::Do(_) | Act::DoSheet(_) | Act::Name(_) | Act::Calc(_) => {}
            Act::Accept => {
                self.dialog = Some(d);
                return self.accept_dialog();
            }
            Act::Cancel => {
                d.with_content(|q, d| q.cancel(self, d));
                self.dialog = Some(d);
                return self.close_dialog();
            }
            Act::Palette(i) => {
                d.focus = i;
                let now = d.what.rows(&d).iter().flat_map(|r| r.iter().flat_map(Control::inner)).find_map(|c| match c {
                    Control::Color { id, color } if *id == i => *color,
                    _ => None,
                });
                let at = d.bboxes.get(&i).copied();
                self.dialog = Some(d);
                if let Some(at) = at {
                    self.open_picker(picker::Kind::Color(true), picker::Target::Dialog(i), at, &now.map(picker::color_text).unwrap_or_default());
                }
                return;
            }
            Act::Combo(i, kind) => {
                d.focus = i;
                let (at, text) = (d.bboxes.get(&i).copied(), d.text(i).to_string());
                self.dialog = Some(d);
                if let Some(at) = at {
                    self.open_picker(kind, picker::Target::Dialog(i), at, &text);
                }
                return;
            }
            Act::DropDown(i) => {
                d.focus = i;
                let rows = d.what.rows(&d);
                let ops = rows.iter().flatten().flat_map(Control::inner).find_map(|c| match c {
                    Control::Dropdown { id, options, selected, .. } if *id == i => Some((options.clone(), *selected)),
                    _ => None,
                });
                if let (Some((v, now)), Some(c)) = (ops, d.bboxes.get(&i).copied()) {
                    let v = v.into_iter().enumerate().map(|(k, s)| op(s, "", Action::Dialog(Act::Choose(i, k as u16)))).collect();
                    self.dialog = Some(d);
                    let (x, y) = (c[0], c[1] + c[3] + 1.);
                    self.open_menu(x, y, v);
                    // The keyboard starts on what is chosen now.
                    if let Some(m) = &mut self.menu {
                        m.which = Some(now);
                    }
                    return;
                }
            }
            Act::Toggle(i) | Act::Choose(i, _) | Act::Color(i, _) | Act::Button(i) | Act::Grid(i, _) | Act::Cuts(i, _) => {
                d.focus = i;
                d.note = None;
                d.with_content(|q, d| q.touch(self, d, a));
                if self.dialog.as_ref().is_some_and(|n| n.is_working()) {
                    return self.wait_below(d);
                }
            }
        }
        if d.close {
            self.dialog = Some(d);
            return self.close_dialog();
        }
        match d.next.take() {
            Some(mut s) => {
                s.previous = Some(Box::new(d));
                self.dialog = Some(*s);
            }
            None => self.dialog = Some(d),
        }
    }
    /// What was chosen in the list of a field.
    pub(super) fn dialog_picked(&mut self, id: u8, s: &str) {
        let Some(mut d) = self.dialog.take() else { return };
        d.set(id, s);
        d.with_content(|q, d| q.touch(self, d, Act::Button(id)));
        self.dialog = Some(d);
    }
    pub(super) fn dialog_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<WindowCommand> {
        if list_step(k).is_some() && self.dialog.as_ref().is_some_and(|d| d.dialog_text_focus().is_some() && d.only_list().is_some()) {
            return self.dialog_key_in(k, m, text);
        }
        self.noting_typed(|a| a.dialog_key_in(k, m, text))
    }
    /// Presses the button that Enter stands for here, if there is one.
    pub(super) fn dialog_enter(&mut self) -> bool {
        let Some((id, at)) = self.dialog.as_ref().and_then(|d| Some((d.what.enter(d)?, d.focus))) else { return false };
        self.dialog_action(Act::Button(id));
        if let Some(d) = self.dialog.as_mut().filter(|d| d.focus == id) {
            d.focus = at;
        }
        true
    }
    /// Marks the chosen line of a list whose lines are marked. The keyboard stays in it.
    pub(super) fn dialog_mark(&mut self, id: u8) -> bool {
        let Some(a) = self.dialog.as_ref().and_then(|d| d.what.mark(id)) else { return false };
        self.dialog_action(a);
        if let Some(d) = &mut self.dialog {
            d.focus = id;
        }
        true
    }
    pub(super) fn paste_dialog(&mut self, s: &str) {
        self.noting_typed(|a| a.paste_dialog_in(s));
    }
    /// Notes that the field in focus was typed in, if it was.
    /// Not for the keys that go along the list from the text: what they put in it was not typed.
    fn noting_typed<T>(&mut self, f: impl FnOnce(&mut App) -> T) -> T {
        let was = self.dialog.as_ref().and_then(Dialog::focused_text);
        let r = f(self);
        let Some((id, was)) = was else { return r };
        if self.dialog.as_ref().is_some_and(|d| d.focus == id && d.fields.get(&id).is_some_and(|c| c.text != was)) {
            if let Some(mut d) = self.dialog.take() {
                d.is_typed(id);
                d.with_content(|q, d| q.on_typed(self, d, id));
                self.dialog = Some(d);
            }
        }
        r
    }
    fn dialog_key_in(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<WindowCommand> {
        if self.dialog.as_ref().is_some_and(|d| d.order.iter().any(|x| x.0 == d.focus && x.1 == Kind::Lines)) && self.lines_key(k, m) {
            return None;
        }
        if k == Key::Enter && !m.ctrl && self.dialog_enter() {
            return None;
        }
        let d = self.dialog.as_mut()?;
        if d.level_key(k, m) {
            return None;
        }
        let focus = d.order.iter().find(|x| x.0 == d.focus).copied();
        let kind = focus.map(|x| x.1);
        // The list of a field that has one.
        let combo = self.areas.iter().find_map(|z| match z.1 {
            Action::Dialog(a @ Act::Combo(i, _)) if i == d.focus => Some(a),
            _ => None,
        });
        // At an end there is nothing to choose.
        let choose = |d: i64| focus.map(|(id, _, e, n)| (id, e, (e as i64 + d).clamp(0, n.max(1) as i64 - 1) as usize)).filter(|x| x.1 != x.2).map(|x| Act::Choose(x.0, x.2 as u16));
        let in_grid = (kind == Some(Kind::Grid)).then(|| grid::key(d, k, m)).flatten();
        let in_cuts = (kind == Some(Kind::Cuts)).then(|| cuts::key(k, m)).flatten();
        let across = d.across.filter(|x| x.0 == d.focus).map(|x| x.1 as i64);
        // Down is a row, not the next one.
        let step = |k: Key| match (k, across) {
            (Key::Left, Some(_)) => Some(-1),
            (Key::Right, Some(_)) => Some(1),
            (Key::Up | Key::Down, Some(n)) => list_step(k).map(|x| x * n),
            (Key::PageUp | Key::PageDown, Some(n)) => list_step(k).map(|x| x.signum() * 2 * n),
            _ => list_step(k),
        };
        let a = match k {
            _ if in_grid.is_some() => in_grid.map(|x| Act::Grid(d.focus, x)),
            _ if in_cuts.is_some() => in_cuts.map(|x| Act::Cuts(d.focus, x)),
            Key::Esc => Some(Act::Cancel),
            Key::Tab if !d.order.is_empty() => {
                d.focus = d.next_control(d.focus as usize, m.shift, CANCEL).unwrap_or(d.focus);
                if let Some(id) = d.dialog_text_focus() {
                    if let Some(c) = d.fields.get_mut(&id) {
                        c.all();
                    }
                }
                None
            }
            Key::Enter if kind == Some(Kind::Button) => focus.map(|f| button_act(f.0)),
            Key::Enter if kind == Some(Kind::Lines) && !m.ctrl => {
                d.fields.entry(d.focus).or_default().insert("\n");
                None
            }
            Key::Enter => Some(Act::Accept),
            // In the middle of a name, the space is one of its letters.
            Key::Char(' ') if !m.ctrl && !m.alt && matches!(kind, Some(Kind::Options | Kind::List)) && d.typed.going_on(d.focus as usize) => d.option_typed(" "),
            Key::Char(' ') if !m.ctrl => match focus {
                Some((id, Kind::Checkbox, ..)) => Some(Act::Toggle(id)),
                Some((id, Kind::Button, ..)) => Some(button_act(id)),
                Some((id, Kind::Color, ..)) => Some(Act::Palette(id)),
                Some((id, Kind::Options, ..)) => Some(Act::DropDown(id)),
                Some((id, Kind::List, ..)) => {
                    self.dialog_mark(id);
                    return None;
                }
                Some((id, Kind::TextField | Kind::Lines | Kind::Grid, ..)) => {
                    d.fields.entry(id).or_default().key(k, m, text);
                    None
                }
                _ => None,
            },
            Key::Down if combo.is_some() => combo,
            // From the only text, the only list: what is typed goes on where it was.
            Key::Up | Key::Down | Key::PageUp | Key::PageDown if kind == Some(Kind::TextField) && d.only_list().is_some() => {
                let ((id, _, e, n), text) = (d.only_list()?, d.focus);
                let by = list_step(k).unwrap_or(0) * d.across.filter(|x| x.0 == id && matches!(k, Key::Up | Key::Down)).map_or(1, |x| x.1 as i64);
                let to = (e as i64 + by).clamp(0, n.max(1) as i64 - 1) as u16;
                // It only goes along the list: where several can be marked, none is.
                d.by_key = true;
                self.dialog_action(Act::Choose(id, to));
                if let Some(d) = &mut self.dialog {
                    d.by_key = false;
                    d.focus = text;
                }
                return None;
            }
            Key::Up | Key::Down if kind == Some(Kind::TextField) && numbers::way(k, m).is_some_and(|n| d.step_number(n)) => return None,
            _ if matches!(kind, Some(Kind::Options | Kind::List)) && step(k).is_some() => choose(step(k).unwrap_or(0)),
            // The options may be one beside another, as the colours of a row.
            Key::Left | Key::Right if matches!(kind, Some(Kind::Tabs | Kind::Options)) => choose(if k == Key::Left { -1 } else { 1 }),
            Key::Char('v') if m.ctrl => return Some(WindowCommand::Paste),
            Key::Char(_) if matches!(kind, Some(Kind::Options | Kind::List)) && !m.ctrl && !m.alt => text.and_then(|t| d.option_typed(t)),
            Key::Char(_) if kind == Some(Kind::Tabs) && d.to_grid() => {
                d.fields.entry(d.focus).or_default().key(k, m, text);
                None
            }
            _ => {
                if let Some((id, Kind::TextField | Kind::Lines | Kind::Grid, ..)) = focus {
                    d.fields.entry(id).or_default().key(k, m, text);
                }
                None
            }
        };
        if let Some(a) = a {
            d.by_key = true;
            self.dialog_action(a);
            // The keys do not stop at one that cannot be chosen here.
            if let (Act::Choose(id, to), Some(Kind::List), Some(_)) = (a, kind, list_step(k)) {
                let mut to = to as usize;
                while let Some((v, now)) = self.dialog.as_ref().filter(|d| d.note.is_some() && d.focus == id).and_then(|d| d.options()) {
                    let next = if matches!(k, Key::Up | Key::PageUp | Key::End) { to.checked_sub(1) } else { Some(to + 1).filter(|n| *n < v.len()) };
                    let Some(next) = next.filter(|_| now != to) else { break };
                    to = next;
                    self.dialog_action(Act::Choose(id, to as u16));
                }
            }
            if let Some(d) = &mut self.dialog {
                d.by_key = false;
                // The arrows go on through the pages, whatever field the new one would start at.
                if let (Some((id, Kind::Tabs, ..)), Act::Choose(i, _)) = (focus, a) {
                    if id == i {
                        d.focus = id;
                    }
                }
            }
        }
        None
    }
    /// Pastes into the field that has focus.
    /// The dialog's text field being typed in, if any (for PRIMARY).
    pub(super) fn dialog_text_focus(&self) -> Option<u8> {
        self.dialog.as_ref()?.dialog_text_focus()
    }
    fn paste_dialog_in(&mut self, s: &str) {
        let Some(d) = self.dialog.as_mut() else { return };
        if d.order.iter().any(|x| x.0 == d.focus && x.1 == Kind::Tabs) {
            d.to_grid();
        }
        let in_grid = d.order.iter().any(|x| x.0 == d.focus && x.1 == Kind::Grid);
        if in_grid && s.trim_end().contains(['\t', '\n']) {
            let (tab, s) = (d.tab, grid::Pasted(s.to_string()));
            return self.give_dialog(tab, Box::new(s));
        }
        if d.order.iter().any(|x| x.0 == d.focus && x.1 == Kind::Lines) {
            let s = if d.what.levels(d.focus) { s.replace('\t', ooxml::diagram::STEP) } else { s.to_string() };
            let s: String = s.replace("\r\n", "\n").chars().filter(|c| *c == '\n' || !c.is_control()).take(30_000).collect();
            d.fields.entry(d.focus).or_default().put(&s);
        } else if in_grid || d.order.iter().any(|x| x.0 == d.focus && x.1 == Kind::TextField) {
            let s: String = s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(2000).collect();
            d.fields.entry(d.focus).or_default().put(&s);
        }
    }
    pub(super) fn dialog_wheel(&mut self, dy: f64) {
        let mouse = self.mouse;
        let Some(d) = self.dialog.as_mut() else { return };
        if self.wheel.moved_at != Some(mouse) {
            if let Some(id) = d.number_under(mouse) {
                let n = self.wheel.rows(("number", id as usize), dy, 1);
                if n != 0 {
                    self.noting_typed(|a| a.dialog.as_mut().is_some_and(|d| d.step_number(-n)));
                }
                return;
            }
        }
        let lists: Vec<u8> = d.order.iter().filter(|x| x.1 == Kind::List).map(|x| x.0).collect();
        let w = &mut self.wheel;
        let mut taken = Self::lines_wheel(d, w, mouse, dy);
        for id in lists {
            if d.bboxes.get(&id).is_some_and(|c| inside(*c, mouse.0, mouse.1)) {
                let by = w.rows(("dialog", id as usize), dy, if d.across.is_some_and(|x| x.0 == id) { 1 } else { 3 });
                let v = d.from.entry(id).or_default();
                *v = (*v as i64 + by).max(0) as usize;
                taken = true;
            }
        }
        let over = d.order.iter().find(|x| x.1 == Kind::Grid && d.bboxes.get(&x.0).is_some_and(|c| inside(*c, mouse.0, mouse.1))).map(|x| x.0);
        let cut = d.order.iter().find(|x| x.1 == Kind::Cuts && d.bboxes.get(&x.0).is_some_and(|c| inside(*c, mouse.0, mouse.1))).map(|x| x.0);
        if let Some(id) = cut {
            let n = w.rows(("cuts", id as usize), dy, 1).clamp(-100, 100) as i8;
            if n != 0 {
                self.dialog_action(Act::Cuts(id, CutOp::Scroll(n)));
            }
        } else if let Some(id) = over {
            let n = w.rows(("grid", id as usize), dy, 3).clamp(-100, 100) as i8;
            if n != 0 {
                self.dialog_action(Act::Grid(id, GridOp::Scroll(n)));
            }
        } else if !taken {
            // Painting keeps it within what there is.
            d.scroll += w.pixels(dy);
            w.moved_at = Some(mouse);
        }
    }

    // ---------- Drawing ----------

    fn control_height(c: &Control) -> f32 {
        match c {
            Control::List { rows, .. } => *rows as f32 * 22. + 4.,
            Control::Slides(g) => g.size.1,
            Control::Preview(m) => m.height,
            Control::Figure { side, .. } => *side,
            Control::Design(_) => super::impress::designs::SAMPLE.1,
            Control::Area(_, s) => s.1,
            Control::Fontwork(..) | Control::TableStyle(..) | Control::TableSample(_) | Control::SlicerStyle(..) => 9. * 22. + 4.,
            Control::Sample(_) => 64.,
            Control::Marks(v) => v.len() as f32 * 16. + 8.,
            Control::Lines { rows, .. } => *rows as f32 * LINE + 8.,
            Control::Paper(s) => s.height,
            Control::Heading(_) => 20.,
            Control::Checkbox { text, .. } => HEIGHT + text.matches('\n').count() as f32 * LINE,
            Control::Muted(s) => 20. + s.matches('\n').count() as f32 * MUTED_LINE,
            Control::Text(s) => 4. + (1 + s.matches('\n').count()) as f32 * LINE,
            Control::Tabs { .. } => 30.,
            Control::Folded { starts, .. } => starts.len() as f32 * 28. + 2.,
            Control::Chart(_, _, h, _) => *h,
            Control::Grid(g) => g.height(),
            Control::Picture { size, .. } => size.1,
            Control::Cells(_, size) => size.1,
            Control::Board(b) => b.borrow().size.1,
            Control::Cuts(_) => cuts::HEIGHT,
            Control::Column(_, v) => v.iter().map(Self::row_height).sum::<f32>() - 8.,
            _ => HEIGHT,
        }
    }
    fn row_height(f: &Vec<Control>) -> f32 {
        f.iter().map(Self::control_height).fold(0f32, f32::max) + 8.
    }
    pub(super) fn paint_dialog(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(mut d) = self.dialog.take() else { return };
        d.with_content(|q, d| q.before(d));
        let rows = d.what.rows(&d);
        self.dialog_box(o, &mut d, rows, aw, ah, t);
        self.dialog = Some(d);
    }
    /// The dialog with those rows, in the middle of the window.
    pub(super) fn dialog_box(&mut self, o: &mut Vec<Command>, d: &mut Dialog, mut rows: Vec<Vec<Control>>, aw: f32, ah: f32, t: &Theme) {
        #[cfg(test)]
        d.was_painted(&rows);
        let w = self.fit_rows(&mut rows, d.what.width(), aw - 8.);
        let body: f32 = rows.iter().map(Self::row_height).sum();
        let note = d.note.as_ref().map(|n| crate::lang::sentence(n)).map_or(vec![], |n| self.lines(&n, w - 32., SIZE, 3));
        let around = 46. + if note.is_empty() { 0. } else { 6. + 18. * note.len() as f32 } + 50.;
        let h = (around + body).min((ah - 8.).max(around + 60.));
        // Fixed top: it does not jump when the page changes.
        let at = [((aw - w) / 2.).max(4.), (ah * 0.14).min(ah - h).max(4.), w, h];
        let (x, y) = self.placed(&d.what.title(), at, [aw, ah]);
        self.areas.push(([0., 0., aw, ah], Action::Dialog(Act::Nothing)));
        self.dialog_panel(o, [x, y, w, h], [aw, ah], 16., &d.what.title(), t);
        let at = d.bboxes.get(&d.focus).copied();
        d.order.clear();
        d.bboxes.clear();
        d.numbers.clear();
        (d.named, d.last_field) = (None, None);
        let room = h - around;
        if room < body - 0.5 {
            self.dialog_part(o, d, rows, [x, y + 46., w, room], body, at, t);
        } else {
            d.scroll = 0.;
            self.dialog_rows(o, d, rows, x + 16., y + 46., [x, w], t);
        }
        let color = if d.went_well() { t.text } else { self.wrong_color() };
        for (i, l) in note.iter().enumerate() {
            self.raw_label(o, l, x + 16., y + 46. + room + 10. + i as f32 * 18., SIZE, color, false);
        }
        // Buttons at the bottom right: the first one is the accept button.
        let yb = y + h - 42.;
        let mut bx = x + w - 16.;
        let buttons: Vec<(&str, Act)> = match d.what.button() {
            Some(s) => {
                let second = d.what.second_button().map(|(s, id)| (s, Act::Button(id)));
                [(s, Act::Accept)].into_iter().chain(second).chain([(d.what.cancel_button(), Act::Cancel)]).collect()
            }
            None => vec![(d.what.close_button(), Act::Cancel)],
        };
        let from = d.order.len();
        for (i, (s, a)) in buttons.iter().enumerate().rev() {
            let bw = self.width(s, SIZE, false) + 32.;
            bx -= bw;
            let c = [bx, yb, bw, 30.];
            let over = inside(c, self.mouse.0, self.mouse.1);
            let edge = if over { t.text } else { t.line };
            let id = match a {
                Act::Button(id) => *id,
                Act::Accept => ACCEPT,
                _ => CANCEL,
            };
            // From left to right, though they are painted from the right.
            d.order.insert(from, (id, Kind::Button, 0, 0));
            d.bboxes.insert(id, c);
            let color = if i == 0 { t.button } else if over { t.over } else { t.field };
            o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color });
            o.extend(render::frame(c[0], c[1], c[2], c[3], 1., edge));
            self.label(o, s, bx + bw / 2., yb + 15., SIZE, if i == 0 { 0xFFFFFF } else { t.text }, true);
            if d.focus == id {
                // Outside it: the main one is of the same colour.
                o.extend(render::frame(c[0] - 3., c[1] - 3., c[2] + 6., c[3] + 6., 1.5, t.accent));
            }
            self.areas.push((c, Action::Dialog(*a)));
            bx -= 8.;
        }
    }
    /// The box of a dialog with its title, over a window that is dimmed.
    pub(super) fn dialog_panel(&mut self, o: &mut Vec<Command>, [x, y, w, h]: Rect, [aw, ah]: [f32; 2], pad: f32, title: &str, t: &Theme) {
        o.push(Command::Overlay { x: 0., y: 0., w: aw, h: ah, color: 0, alpha: 0.12 });
        o.push(Command::Overlay { x: x + 2., y: y + 3., w, h, color: 0, alpha: 0.18 });
        o.push(Command::Rect { x, y, w, h, color: t.bar });
        o.extend(render::frame(x, y, w, h, 1., t.line));
        self.clipped(o, title, x + pad, y + 22., w - 2. * pad, 16., t.text);
    }
    /// The buttons at the bottom right of a box, the main one first. Returns where they start.
    pub(super) fn foot_buttons(&mut self, o: &mut Vec<Command>, right: f32, y: f32, v: &[(&str, Action)], t: &Theme) -> f32 {
        let mut x = right;
        for (i, (s, a)) in v.iter().enumerate().rev() {
            x -= self.width(s, SIZE, false) + 28.;
            self.dialog_button(o, s, x, y, i == 0, *a, t);
            x -= 8.;
        }
        x
    }
    /// The options of a drop-down that `a` opens, below it.
    pub(super) fn open_below(&mut self, a: Action, v: Vec<bar::Choice>, now: usize) {
        let Some(c) = self.areas.iter().find(|z| z.1 == a).map(|z| z.0) else { return };
        self.open_menu(c[0], c[1] + c[3] + 1., v);
        if let Some(m) = &mut self.menu {
            m.which = Some(now);
        }
    }
    /// A button with its edge drawn, inside a box. Returns its width.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn framed_button(&mut self, o: &mut Vec<Command>, s: &str, x: f32, y: f32, h: f32, a: Action, t: &Theme) -> f32 {
        let w = self.width(s, SIZE, false) + 20.;
        let over = inside([x, y, w, h], self.mouse.0, self.mouse.1);
        o.push(Command::Rect { x, y, w, h, color: if over { t.over } else { t.field } });
        let w = self.button(o, s, x, y, h, a, t);
        o.extend(render::frame(x, y, w, h, 1., t.line));
        w
    }
    /// Of the areas added since `from`, what is out of `c` cannot be pressed.
    pub(super) fn keep_in_sight(&mut self, from: usize, c: Rect) {
        let mut i = 0;
        self.areas.retain_mut(|z| {
            i += 1;
            if i <= from {
                return true;
            }
            let end = (z.0[1] + z.0[3]).min(c[1] + c[3]);
            z.0[1] = z.0[1].max(c[1]);
            z.0[3] = end - z.0[1];
            z.0[3] > 0.
        });
    }
    /// Colour of what says that something is wrong, over a dialog.
    pub(super) fn wrong_color(&self) -> u32 {
        if self.dark { 0xF28B82 } else { 0xC0392B }
    }
    /// The rows of a dialog taller than the window: the part that fits in `c`, moved so that the control
    /// that has just got the keyboard is in it.
    fn dialog_part(&mut self, o: &mut Vec<Command>, d: &mut Dialog, rows: Vec<Vec<Control>>, c: Rect, body: f32, at: Option<Rect>, t: &Theme) {
        let most = body - c[3];
        // Where it was painted last, with the scroll of then.
        if let Some(q) = at.filter(|_| d.shown != Some(d.focus)) {
            d.shown = Some(d.focus);
            if q[1] < c[1] {
                d.scroll += q[1] - c[1] - 4.;
            } else if q[1] + q[3] > c[1] + c[3] {
                d.scroll += (q[1] + q[3] + 4. - c[1] - c[3]).min(q[1] - c[1]);
            }
        }
        d.scroll = d.scroll.clamp(0., most);
        let from = self.areas.len();
        o.push(Command::Clip { x: c[0], y: c[1], w: c[2], h: c[3] });
        self.dialog_rows(o, d, rows, c[0] + 16., c[1] - d.scroll, [c[0], c[2]], t);
        o.push(Command::EndClip);
        self.keep_in_sight(from, c);
        let g = (c[3] * c[3] / body).max(16.);
        o.push(Command::Rect { x: c[0] + c[2] - 7., y: c[1] + (c[3] - g) * d.scroll / most, w: 4., h: g, color: t.muted });
    }
    // ---------- Room for the text of every language ----------

    /// How far a control moves the next one to the right.
    fn advance(&mut self, c: &Control) -> f32 {
        match c {
            Control::Label(s) => self.width(s, SIZE, false) + 8.,
            Control::Heading(s) => self.width(s, 13., false) + 8.,
            Control::Muted(_) | Control::Text(_) | Control::Sample(_) | Control::Marks(_) => 0.,
            Control::TextField { width, .. } | Control::Combo { width, .. } | Control::Lines { width, .. } | Control::Key { width, .. } | Control::Dropdown { width, .. } | Control::List { width, .. } => width + 8.,
            Control::Paper(s) => s.width + 8.,
            Control::Checkbox { text, .. } => text.split('\n').map(|l| self.width(l, SIZE, false)).fold(0., f32::max) + 36.,
            Control::Color { .. } => 72.,
            Control::Swatches { colors, .. } => colors.len() as f32 * swatch(colors.len()) + 4.,
            Control::Button { text, .. } | Control::Idle(text) => self.width(text, SIZE, false) + 28.,
            Control::Tabs { options, .. } | Control::Folded { options, .. } => options.iter().map(|s| self.width(s, SIZE, false) + 22.).sum(),
            Control::Preview(m) => m.width + 8.,
            Control::Figure { side, .. } => side + 8.,
            Control::Design(_) => super::impress::designs::SAMPLE.0 + 8.,
            Control::Area(_, s) => s.0 + 8.,
            Control::Fontwork(..) => 308.,
            Control::TableStyle(..) | Control::TableSample(_) => 268.,
            Control::SlicerStyle(..) => 198.,
            Control::Chart(_, w, ..) => w + 8.,
            Control::Grid(g) => g.width() + 8.,
            Control::Picture { size, .. } => size.0 + 8.,
            Control::Cells(_, size) => size.0 + 8.,
            Control::Slides(g) => g.size.0 + 8.,
            Control::Board(b) => b.borrow().size.0 + 8.,
            Control::Cuts(_) => cuts::WIDTH + 8.,
            Control::Column(a, _) => *a,
        }
    }
    /// Width a row needs, without the gap after its last control.
    fn row_width(&mut self, row: &[Control]) -> f32 {
        let all: f32 = row.iter().map(|c| self.advance(c)).sum();
        all - if matches!(row.last(), None | Some(Control::Column(..) | Control::Tabs { .. } | Control::Folded { .. } | Control::Muted(_) | Control::Text(_) | Control::Sample(_) | Control::Marks(_))) { 0. } else { 8. }
    }
    /// Makes room for the longest texts, which depend on the language, in dialogs measured in one:
    /// columns of labels, drop-downs and the dialog itself get wider, and long notes take several
    /// lines. Returns the width of the dialog.
    fn fit_rows(&mut self, rows: &mut Vec<Vec<Control>>, w: f32, most: f32) -> f32 {
        self.line_up(rows, most - 32.);
        let mut wider = HashMap::new();
        self.long_labels(rows, &mut wider);
        self.widen_columns(rows, &wider);
        let need = rows.iter().map(|r| self.row_width(r)).fold(0., f32::max) + 32.;
        let w = w.max(need).min(most).max(200.);
        // Tabs take the rows they need.
        for row in rows.iter_mut() {
            let [Control::Tabs { id, options, selected }] = &mut row[..] else { continue };
            let (mut starts, mut px) = (vec![0], 0.);
            for (k, s) in options.iter().enumerate() {
                let tw = self.width(s, SIZE, false) + 22.;
                if k > 0 && px + tw > w - 28. {
                    starts.push(k);
                    px = 0.;
                }
                px += tw;
            }
            if starts.len() > 1 {
                row[0] = Control::Folded { id: *id, options: std::mem::take(options), selected: *selected, starts };
            }
        }
        // A sample gives way in a narrow window, and so does a list beside something.
        for row in rows.iter_mut() {
            let over = self.row_width(row) - (w - 32.);
            if let Some(Control::Chart(_, cw, ..)) = row.iter_mut().find(|c| matches!(c, Control::Chart(..))).filter(|_| over > 0.) {
                *cw = (*cw - over).max(120.);
            } else if let [Control::List { width, options, .. }, _, ..] = &mut row[..] {
                *width -= over.clamp(0., (*width - self.list_least(options)).max(0.));
            }
            self.narrow(row, w - 32.);
        }
        self.flow(rows, w - 32.);
        self.wrap_notes(rows, w - 32.);
        w
    }
    /// The fields of the rows that begin with a name, one under another.
    fn line_up(&mut self, rows: &mut [Vec<Control>], most: f32) {
        // One very long name does not push all the others.
        const LONGEST: f32 = 190.;
        let mut names = vec![];
        for (i, row) in rows.iter_mut().enumerate() {
            match &mut row[..] {
                [Control::Label(s), Control::TextField { .. } | Control::Combo { .. } | Control::Dropdown { .. } | Control::Color { .. } | Control::Swatches { .. } | Control::Lines { .. }, ..] => {
                    let w = self.width(&measures::label(s), SIZE, false) + 8.;
                    if w <= LONGEST {
                        names.push((i, w));
                    }
                }
                [Control::Column(a, v)] => {
                    let a = *a;
                    self.line_up(v, a.max(most));
                }
                _ => {}
            }
        }
        let widest = names.iter().map(|n| n.1).fold(0., f32::max);
        // In a narrow window it is left as it is if it would not fit.
        if names.len() < 2 || names.iter().any(|(i, w)| self.row_width(&rows[*i]) - w + widest > most) {
            return;
        }
        for (i, _) in names {
            let name = std::mem::replace(&mut rows[i][0], Control::Heading(""));
            rows[i][0] = Control::Column(widest, vec![vec![name]]);
        }
    }
    /// The width a list may be left with: that of its texts, unless they are very long.
    fn list_least(&mut self, options: &[String]) -> f32 {
        options.iter().take(200).map(|s| self.width(s, SIZE, false) + 28.).fold(140., f32::max).min(280.)
    }
    /// That of a row with the room that its note needs.
    fn whole_width(&mut self, row: &[Control]) -> f32 {
        let note = match row.last() {
            Some(Control::Muted(s)) => self.width(s, 13., false).min(140.),
            _ => 0.,
        };
        self.row_width(row) + note
    }
    /// A column of names beside one of fields that do not fit: each name with its field, in a row.
    fn paired(&mut self, rows: Vec<Vec<Control>>, most: f32) -> Vec<Vec<Control>> {
        let mut out = vec![];
        for mut row in rows {
            let apart = match &row[..] {
                [Control::Column(a, names), Control::Column(_, fields)] => names.len() == fields.len() && names.iter().all(|r| matches!(&r[..], [Control::Label(_)])) && fields.iter().any(|r| a + self.whole_width(r) > most + 0.5),
                _ => false,
            };
            if apart {
                if let (Some(Control::Column(_, fields)), Some(Control::Column(a, names))) = (row.pop(), row.pop()) {
                    out.extend(names.into_iter().zip(fields).map(|(n, f)| std::iter::once(Control::Column(a, vec![n])).chain(f).collect::<Vec<_>>()));
                }
            } else {
                out.push(row);
            }
        }
        out
    }
    /// A row that is still too wide goes on in others, under its first field if there is room.
    fn flow(&mut self, rows: &mut Vec<Vec<Control>>, most: f32) {
        for mut row in self.paired(std::mem::take(rows), most) {
            if let [Control::Column(a, v)] = &mut row[..] {
                *a = a.min(most);
                self.flow(v, most);
            }
            if row.len() < 2 || self.whole_width(&row) <= most + 0.5 {
                rows.push(row);
                continue;
            }
            // What names a field goes with it, and a unit with the field before it.
            let mut groups: Vec<Vec<Control>> = vec![];
            let mut named = false;
            for c in row {
                let unit = matches!(&c, Control::Label(s) if s.chars().count() < 4);
                let names = match &c {
                    Control::Label(_) => !unit,
                    Control::Column(_, v) => v.iter().all(|r| matches!(&r[..], [Control::Label(_)])),
                    _ => false,
                };
                match groups.last_mut().filter(|_| named || unit) {
                    Some(g) => g.push(c),
                    None => groups.push(vec![c]),
                }
                named = names;
            }
            let indent = match groups.first().and_then(|g| g.first()) {
                Some(Control::Column(a, _)) if groups[0].len() > 1 => *a,
                _ => 0.,
            };
            let mut line: Vec<Control> = vec![];
            for mut g in groups {
                // A note moves nothing, but it needs its room.
                let wide = self.whole_width(&g);
                if !line.is_empty() && line.iter().map(|c| self.advance(c)).sum::<f32>() + wide > most + 0.5 {
                    rows.push(std::mem::take(&mut line));
                    if indent > 0. && indent + wide <= most {
                        line.push(Control::Column(indent, vec![]));
                    }
                }
                self.narrow(&mut g, most);
                if let [Control::Column(a, v)] = &mut g[..] {
                    *a = a.min(most);
                    self.flow(v, most);
                }
                line.append(&mut g);
            }
            rows.push(line);
        }
    }
    /// Lists and boxes to type in give way, from the last one, when their row is wider than the window.
    fn narrow(&mut self, row: &mut [Control], most: f32) {
        let last = row.len().saturating_sub(1);
        for i in (0..row.len()).rev() {
            let over = self.row_width(row) - most;
            if over <= 0.5 {
                return;
            }
            match &mut row[i] {
                Control::Dropdown { width, options, selected, .. } => {
                    let least = options.get(*selected).map_or(0., |s| self.width(s, SIZE, false) + 30.).clamp(100., 300.);
                    *width -= over.min((*width - least).max(0.));
                }
                Control::TextField { width, .. } | Control::Combo { width, .. } | Control::Lines { width, .. } => *width -= over.min((*width - 100.).max(0.)),
                Control::List { width, options, .. } => *width -= over.min((*width - self.list_least(options)).max(0.)),
                Control::Slides(g) => g.size.0 -= over.min((g.size.0 - 240.).max(0.)),
                Control::Column(a, v) => {
                    let to = *a - over;
                    v.iter_mut().for_each(|r| self.narrow(r, to));
                    let need = v.iter().map(|r| self.row_width(r)).fold(0., f32::max);
                    // And what is between it and the next one.
                    *a = (need + if i < last { 8. } else { 0. }).max(to).min(*a);
                }
                _ => {}
            }
        }
    }
    /// Columns with only labels that do not fit in their width: what they need.
    fn long_labels(&mut self, rows: &[Vec<Control>], wider: &mut HashMap<u32, f32>) {
        for c in rows.iter().flatten() {
            let Control::Column(a, v) = c else { continue };
            if v.iter().all(|r| matches!(&r[..], [Control::Label(_)])) {
                let need = v.iter().map(|r| self.row_width(r)).fold(0., f32::max) + 8.;
                if need > *a {
                    let k = wider.entry(a.to_bits()).or_insert(need);
                    *k = k.max(need);
                }
            } else {
                self.long_labels(v, wider);
            }
        }
    }
    fn widen_columns(&mut self, rows: &mut [Vec<Control>], wider: &HashMap<u32, f32>) {
        for c in rows.iter_mut().flatten() {
            match c {
                Control::Column(a, v) => {
                    if let Some(k) = wider.get(&a.to_bits()).filter(|_| v.iter().all(|r| matches!(&r[..], [Control::Label(_)]))) {
                        *a = *k;
                    } else {
                        self.widen_columns(v, wider);
                        *a = v.iter().map(|r| self.row_width(r)).fold(*a, f32::max);
                    }
                }
                Control::Dropdown { width, options, selected, .. } => {
                    if let Some(s) = options.get(*selected) {
                        *width = width.max((self.width(s, SIZE, false) + 30.).min(400.));
                    }
                }
                _ => {}
            }
        }
    }
    /// Notes longer than their room, in several lines.
    fn wrap_notes(&mut self, rows: &mut [Vec<Control>], w: f32) {
        for row in rows {
            let mut left = w;
            let n = row.len();
            for (i, c) in row.iter_mut().enumerate() {
                let next = self.advance(c);
                match c {
                    Control::Muted(s) => {
                        let text = crate::lang::tr(s).to_string();
                        if left > 80. && self.raw_width(&text, 13., false) > left {
                            *s = self.lines(&text, left, 13., 4).join("\n");
                        }
                    }
                    Control::Text(s) => *s = self.lines(s, left, SIZE, 12).join("\n"),
                    Control::Checkbox { text, .. } if n == 1 && next > left + 8. => {
                        let s = crate::lang::tr(text).to_string();
                        // Those that depend on another one begin further in.
                        let inner = s.trim_start();
                        let indent = &s[..s.len() - inner.len()];
                        let room = left - 28. - self.raw_width(indent, SIZE, false);
                        *text = self.lines(inner, room, SIZE, 4).iter().map(|l| format!("{indent}{l}")).collect::<Vec<_>>().join("\n");
                    }
                    Control::Column(a, v) => self.wrap_notes(v, if i + 1 < n { *a - 8. } else { left }),
                    _ => {}
                }
                left -= next;
            }
            // A name longer than the window.
            if let [Control::Label(s)] = &row[..] {
                if self.width(&measures::label(s), SIZE, false) > w + 0.5 {
                    let s = self.lines(crate::lang::tr(&measures::label(s)), w, SIZE, 4).join("\n");
                    row[0] = Control::Text(s);
                }
            }
        }
    }
    /// Draws rows of controls from (x, y). Returns where they end.
    fn dialog_rows(&mut self, o: &mut Vec<Command>, d: &mut Dialog, rows: Vec<Vec<Control>>, x0: f32, mut yy: f32, frame: [f32; 2], t: &Theme) -> f32 {
        for row in rows {
            let hf = Self::row_height(&row);
            // A note beside a field goes at the height of its text.
            let down = if row.iter().any(|c| Self::control_height(c) == HEIGHT) { HEIGHT / 2. - 10. } else { 0. };
            let mut xx = x0;
            let n = row.len();
            for (i, c) in row.into_iter().enumerate() {
                // What is in a column does not run into the next one.
                let frame = match &c {
                    Control::Column(a, _) if i + 1 < n => [frame[0], (xx + a + 8. - frame[0]).min(frame[1])],
                    _ => frame,
                };
                let y = if matches!(c, Control::Muted(_)) { yy + down } else { yy };
                xx += self.control(o, d, c, xx, y, frame, t);
            }
            yy += hf;
        }
        yy
    }
    /// Tabs, with the first of each of their rows.
    fn paint_pages(&mut self, o: &mut Vec<Command>, d: &mut Dialog, (id, options, selected, starts): (u8, Vec<&'static str>, usize, Vec<usize>), [xx, yy]: [f32; 2], [x, w]: [f32; 2], t: &Theme) -> f32 {
        let n = options.len();
        let (mut px, mut y, mut end) = (xx, yy, xx);
        for (k, s) in options.iter().enumerate() {
            if k > 0 && starts.contains(&k) {
                (px, y) = (xx, y + 28.);
            }
            let tw = self.width(s, SIZE, false) + 22.;
            let c = [px, y, tw, 28.];
            if k == selected {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
                o.push(Command::Rect { x: c[0], y: c[1] + c[3] - 2., w: c[2], h: 2., color: t.accent });
            } else if inside(c, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.over });
            }
            self.label(o, s, px + 11., y + 14., SIZE, t.text, false);
            self.areas.push((c, Action::Dialog(Act::Choose(id, k as u16))));
            px += tw;
            end = end.max(px);
        }
        let h = y + 28. - yy;
        o.push(Command::Rect { x: x + 12., y: yy + h + 1., w: w - 24., h: 1. / self.e, color: t.line });
        if d.focus == id {
            o.extend(render::frame(xx - 2., yy, end - xx + 4., h, 1., t.accent));
        }
        d.order.push((id, Kind::Tabs, selected, n));
        end - xx
    }
    /// Draws one control and returns how far it advances to the right.
    fn control(&mut self, o: &mut Vec<Command>, d: &mut Dialog, c: Control, xx: f32, yy: f32, [x, w]: [f32; 2], t: &Theme) -> f32 {
        let ch = Self::control_height(&c);
        match c {
            Control::Label(s) => {
                d.name_drawn(&s);
                self.label(o, &measures::label(&s), xx, yy + ch / 2., SIZE, t.text, false) + 8.
            }
            Control::Heading(s) => {
                let tw = self.label(o, s, xx, yy + 10., 13., t.muted, false);
                o.push(Command::Rect { x: xx + tw + 8., y: yy + 10., w: (x + w - 16. - xx - tw - 8.).max(0.), h: 1. / self.e, color: t.line });
                tw + 8.
            }
            Control::Muted(s) => {
                for (i, l) in s.split('\n').enumerate() {
                    self.clipped(o, l, xx, yy + 10. + i as f32 * MUTED_LINE, (x + w - xx - 15.).max(10.), 13., t.muted);
                }
                0.
            }
            Control::Text(s) => {
                for (i, l) in s.split('\n').enumerate() {
                    self.raw_label(o, l, xx, yy + 12. + i as f32 * LINE, SIZE, t.text, false);
                }
                0.
            }
            Control::Column(a, v) => {
                self.dialog_rows(o, d, v, xx, yy, [x, w], t);
                a
            }
            Control::TextField { id, width } => {
                let c = [xx, yy, width, ch];
                let focus = d.focus == id;
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
                o.extend(render::frame(c[0], c[1], c[2], c[3], 1., if focus { t.accent } else { t.handle }));
                let field = d.fields.get(&id).cloned().unwrap_or_default();
                let bbox = [c[0] + 6., c[1] + 1., c[2] - 12., c[3] - 2.];
                if let Some(s) = d.what.example(id).filter(|_| field.text.is_empty()) {
                    self.raw_clipped(o, &s, bbox[0], c[1] + ch / 2., bbox[2], SIZE, t.muted);
                }
                if focus {
                    let face = self.fonts.find("Carlito", false, false);
                    let e = self.paint_field(o, &field, bbox, &face, SIZE, t.text, t);
                    self.drawn_fields.push((FieldId::Dialog(id), e));
                } else {
                    self.raw_clipped(o, &field.text, bbox[0], c[1] + ch / 2., bbox[2], SIZE, t.text);
                }
                self.areas.push((c, Action::TextField(FieldId::Dialog(id))));
                d.order.push((id, Kind::TextField, 0, 0));
                d.bboxes.insert(id, c);
                d.number_drawn(id, width);
                width + 8.
            }
            Control::Combo { id, width, kind } => {
                self.control(o, d, Control::TextField { id, width }, xx, yy, [x, w], t);
                // The arrows are for its list.
                d.numbers.remove(&id);
                let c = [xx + width - 22., yy + 1., 21., ch - 2.];
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if inside(c, self.mouse.0, self.mouse.1) { t.over } else { t.field } });
                arrow(o, xx + width - 12., yy + ch / 2., t.muted);
                self.areas.push((c, Action::Dialog(Act::Combo(id, kind))));
                width + 8.
            }
            Control::Lines { id, width, .. } => {
                let c = [xx, yy, width, ch];
                self.dialog_lines(o, d, id, c, t);
                d.order.push((id, Kind::Lines, 0, 0));
                d.bboxes.insert(id, c);
                width + 8.
            }
            Control::Paper(s) => {
                s.paint(o, xx, yy, t);
                s.width + 8.
            }
            Control::Key { id, width } => {
                let c = [xx, yy, width, ch];
                let focus = d.focus == id;
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
                o.extend(render::frame(c[0], c[1], c[2], c[3], 1., if focus { t.accent } else { t.handle }));
                // Dots, one per character; the cursor keeps its place among them. The text is
                // not copied: it is a password.
                let hidden = d.fields.get(&id).map_or_else(TextField::default, |field| {
                    let points = |i: usize| field.text.get(..i).map_or(0, |s| s.chars().count()) * '•'.len_utf8();
                    TextField::at("•".repeat(field.text.chars().count()), points(field.cur), points(field.anchor))
                });
                let bbox = [c[0] + 6., c[1] + 1., c[2] - 12., c[3] - 2.];
                if focus {
                    self.compose.secret = true;
                    let face = self.fonts.find("Carlito", false, false);
                    // Not in `drawn_fields`: a click places no cursor in the hidden text.
                    self.paint_field(o, &hidden, bbox, &face, SIZE, t.text, t);
                } else {
                    self.raw_clipped(o, &hidden.text, bbox[0], c[1] + ch / 2., bbox[2], SIZE, t.text);
                }
                self.areas.push((c, Action::TextField(FieldId::Dialog(id))));
                d.order.push((id, Kind::TextField, 0, 0));
                d.bboxes.insert(id, c);
                width + 8.
            }
            Control::Checkbox { id, text, on } => {
                let q = [xx, yy + (HEIGHT - 14.) / 2., 14., 14.];
                self.paint_check(o, q, on, t);
                let tw = match text.split_once('\n') {
                    None => self.label(o, &text, xx + 22., yy + ch / 2., SIZE, t.text, false),
                    Some(_) => text.split('\n').enumerate().map(|(i, l)| self.raw_label(o, l, xx + 22., yy + HEIGHT / 2. + i as f32 * LINE, SIZE, t.text, false)).fold(0., f32::max),
                };
                let c = [xx - 3., yy + 2., tw + 28., ch - 4.];
                if d.focus == id {
                    o.extend(render::frame(c[0], c[1], c[2], c[3], 1., t.accent));
                }
                self.areas.push((c, Action::Dialog(Act::Toggle(id))));
                d.order.push((id, Kind::Checkbox, on as usize, 2));
                d.bboxes.insert(id, c);
                tw + 36.
            }
            Control::Dropdown { id, width, options, selected } => {
                let c = [xx, yy, width, ch];
                let over = inside(c, self.mouse.0, self.mouse.1);
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if over { t.over } else { t.field } });
                o.extend(render::frame(c[0], c[1], c[2], c[3], 1., if d.focus == id { t.accent } else { t.handle }));
                let s = options.get(selected).cloned().unwrap_or_default();
                self.clipped(o, &s, xx + 8., yy + ch / 2., width - 28., SIZE, t.text);
                arrow(o, xx + width - 12., yy + ch / 2., t.muted);
                self.areas.push((c, Action::Dialog(Act::DropDown(id))));
                d.order.push((id, Kind::Options, selected, options.len()));
                d.bboxes.insert(id, c);
                width + 8.
            }
            Control::List { id, width, rows, options, selected } => {
                let c = [xx, yy, width, ch];
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
                o.extend(render::frame(c[0], c[1], c[2], c[3], 1., if d.focus == id { t.accent } else { t.handle }));
                let n = options.len();
                let max = n.saturating_sub(rows);
                let from = d.follow(id, selected, rows, n);
                for (k, s) in options.iter().enumerate().skip(from).take(rows) {
                    let q = [xx + 2., yy + 2. + (k - from) as f32 * 22., width - 4., 22.];
                    if k == selected {
                        o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.active_header });
                    } else if inside(q, self.mouse.0, self.mouse.1) {
                        o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.over });
                    }
                    // What goes after a tab, at the right.
                    let (s, right) = s.split_once('\t').unwrap_or((s, ""));
                    let mut room = q[2] - 14.;
                    if !right.is_empty() {
                        let rw = self.raw_width(right, SIZE, false);
                        self.raw_label(o, right, q[0] + q[2] - rw - 12., q[1] + 11., SIZE, t.muted, false);
                        room -= rw + 14.;
                    }
                    self.clipped(o, s, q[0] + 6., q[1] + 11., room, SIZE, t.text);
                    self.areas.push((q, Action::Dialog(Act::Choose(id, k as u16))));
                }
                if n > rows {
                    let g = (c[3] * rows as f32 / n as f32).max(12.);
                    let p = (c[3] - g) * from as f32 / max.max(1) as f32;
                    o.push(Command::Rect { x: c[0] + c[2] - 5., y: c[1] + p, w: 3., h: g, color: t.muted });
                }
                d.order.push((id, Kind::List, selected, n));
                d.bboxes.insert(id, c);
                width + 8.
            }
            Control::Slides(g) => {
                self.paint_slides(o, d, &g, (xx, yy), t);
                g.size.0 + 8.
            }
            Control::Color { id, color } => {
                let c = [xx, yy, 64., ch];
                let over = inside(c, self.mouse.0, self.mouse.1);
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if over { t.over } else { t.field } });
                o.extend(render::frame(c[0], c[1], c[2], c[3], 1., if d.focus == id { t.accent } else { t.handle }));
                let q = [xx + 6., yy + 6., 32., ch - 12.];
                match color {
                    Some(k) => o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: k & 0xFF_FFFF }),
                    None => o.push(Command::Line { x0: q[0], y0: q[1] + q[3], x1: q[0] + q[2], y1: q[1], thickness: 1.2, color: 0xD03030, dash: render::Dash::Solid }),
                }
                o.extend(render::frame(q[0], q[1], q[2], q[3], 1., t.line));
                arrow(o, xx + 52., yy + ch / 2., t.muted);
                self.areas.push((c, Action::Dialog(Act::Palette(id))));
                d.order.push((id, Kind::Color, 0, 0));
                d.bboxes.insert(id, c);
                72.
            }
            Control::Swatches { id, colors, selected } => {
                let n = colors.len();
                let step = swatch(n);
                for (i, k) in colors.into_iter().enumerate() {
                    let c = [xx + i as f32 * step, yy + 3., if step < 20. { step - 2. } else { 20. }, 20.];
                    o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: k.unwrap_or(t.field) });
                    if k.is_none() {
                        o.push(Command::Line { x0: c[0] + 3., y0: c[1] + 17., x1: c[0] + c[2] - 3., y1: c[1] + 3., thickness: 1.2, color: 0xD03030, dash: render::Dash::Solid });
                    }
                    let (now, over) = (i == selected, inside(c, self.mouse.0, self.mouse.1));
                    o.extend(render::frame(c[0], c[1], c[2], c[3], if now { 2.5 } else { 1. }, if now || over { t.accent } else { t.muted }));
                    self.areas.push((c, Action::Dialog(Act::Choose(id, i as u16))));
                }
                let w = n as f32 * step;
                if d.focus == id {
                    o.extend(render::frame(xx - 3., yy, w, 26., 1., t.accent));
                }
                d.order.push((id, Kind::Options, selected, n));
                d.bboxes.insert(id, [xx, yy + 3., w, 20.]);
                w + 4.
            }
            Control::Button { id, text } => {
                let bw = self.width(&text, SIZE, false) + 20.;
                let c = [xx, yy, bw, ch];
                self.button(o, &text, xx, yy, ch, Action::Dialog(Act::Button(id)), t);
                // After what the mouse paints over it, or two of its sides are lost.
                o.extend(render::frame(c[0], c[1], c[2], c[3], 1., if d.focus == id { t.accent } else { t.handle }));
                d.order.push((id, Kind::Button, 0, 0));
                d.bboxes.insert(id, c);
                bw + 8.
            }
            Control::Idle(text) => {
                let bw = self.width(&text, SIZE, false) + 20.;
                o.extend(render::frame(xx, yy, bw, ch, 1., t.line));
                self.label(o, &text, xx + 10., yy + ch / 2., SIZE, t.muted, false);
                bw + 8.
            }
            Control::Tabs { id, options, selected } => self.paint_pages(o, d, (id, options, selected, vec![0]), [xx, yy], [x, w], t),
            Control::Folded { id, options, selected, starts } => self.paint_pages(o, d, (id, options, selected, starts), [xx, yy], [x, w], t),
            Control::Sample(l) => {
                self.paint_letters(o, [xx, yy, w - 32., ch], &l, t);
                w - 24.
            }
            Control::Marks(v) => {
                lists::paint_marks(self, o, [xx, yy, x + w - 16. - xx, ch], &v, t);
                x + w - 16. - xx
            }
            Control::Chart(g, cw, ch, real) => {
                self.paint_chart_sample(o, &g, [xx, yy, cw, ch], real, t);
                cw + 8.
            }
            Control::Grid(g) => {
                let w = g.width();
                self.paint_grid(o, d, *g, xx, yy, t);
                w + 8.
            }
            Control::Cuts(g) => {
                self.paint_cuts(o, d, &g, xx, yy, t);
                cuts::WIDTH + 8.
            }
            Control::Board(b) => {
                let w = b.borrow().size.0;
                self.paint_board(o, &b, (xx, yy), t);
                w + 8.
            }
            Control::Picture { png, size: (w, h), none } => {
                let own = png.as_ref().and_then(|b| b.get(16..24)).map(|b| [0, 4].map(|k| u32::from_be_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]]) as f32));
                if let (Some(data), Some([a, b])) = (png, own.filter(|s| s[0] > 0. && s[1] > 0.)) {
                    let k = (w / a).min(h / b);
                    let (pw, ph) = (a * k, b * k);
                    let (px, py) = (xx + (w - pw) / 2., yy + (h - ph) / 2.);
                    o.push(Command::Image { x: px, y: py, w: pw, h: ph, data, clip: [0.; 4] });
                    o.extend(render::frame(px, py, pw, ph, 1., t.line));
                } else {
                    // Not an empty page: only the place of one, crossed out.
                    o.push(Command::Rect { x: xx, y: yy, w, h, color: t.over });
                    let line = render::Stroke { thickness: 1., color: t.handle, alpha: 1., dash: render::Dash::Solid, cap: Default::default(), join: Default::default() };
                    let cross = [((0., 0.), (w, h)), ((0., h), (w, 0.))].map(|(a, b)| (vec![(xx + a.0, yy + a.1), (xx + b.0, yy + b.1)], false));
                    o.push(Command::Figure(render::Figure { contours: cross.to_vec(), fill: None, stroke: Some(line) }.into()));
                    let long = self.width(none, SIZE, false);
                    if !none.is_empty() {
                        o.push(Command::Rect { x: xx + (w - long) / 2. - 10., y: yy + h / 2. - 13., w: long + 20., h: 26., color: t.over });
                    }
                    self.label(o, none, xx + (w - long) / 2., yy + h / 2., SIZE, t.muted, false);
                }
                w + 8.
            }
            Control::Figure { prst, side } => {
                super::impress::preview_shape(o, prst, [xx + 20., yy + side * 0.2, side - 40., side * 0.6], 0xBFD5EE, t.text);
                side + 8.
            }
            Control::Design(k) => {
                let (w, h) = super::impress::designs::SAMPLE;
                self.paint_design(o, k as usize, [xx, yy, w, h], t);
                w + 8.
            }
            Control::Area(look, (w, h)) => {
                let c = [xx, yy, w, h];
                o.push(Command::Rect { x: xx, y: yy, w, h, color: 0xFFFFFF });
                o.extend(presentation::sample(&look, 0., c));
                o.extend(render::frame(xx, yy, w, h, 1., t.line));
                w + 8.
            }
            Control::Fontwork(k, s) => {
                self.paint_fontwork_sample(o, k, &s, [xx, yy, 300., 9. * 22. + 4.], t);
                308.
            }
            Control::TableStyle(k, b) => {
                self.paint_table_style(o, k, b, [xx, yy, 260., 9. * 22. + 4.], t);
                268.
            }
            Control::TableSample(v) => {
                paint_looks(o, &v, [xx, yy, 260., 9. * 22. + 4.], t);
                268.
            }
            Control::Cells(v, (w, h)) => {
                self.paint_cells(o, &v, [xx, yy, w, h], t);
                w + 8.
            }
            Control::SlicerStyle(style, columns) => {
                if let Some(s) = self.sheet_view().map(|v| v.workbook.styles.clone()) {
                    let c = [xx, yy, 190., 9. * 22. + 4.];
                    o.extend(if columns == 0 { crate::sheet_view::timelines::sample(style.as_deref(), &s, [c[0], c[1], c[2], 126.]) } else { crate::sheet_view::slicers::sample(style.as_deref(), &s, columns as usize, c) });
                }
                198.
            }
            Control::Preview(m) => {
                self.paint_preview(o, [xx, yy, m.width, m.height], &m, t);
                m.width + 8.
            }
        }
    }
    pub(super) fn paint_preview(&mut self, o: &mut Vec<Command>, c: Rect, m: &Preview, t: &Theme) {
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: m.fill.unwrap_or(0xFFFFFF) });
        if let Some(f) = &m.fancy {
            crate::sheet_view::paint_fancy(o, f, c, 1., (c[0], c[1]));
        }
        o.extend(m.gradient.as_ref().map(|g| layout::shade(g, c, 0., c[3])));
        o.extend(render::frame(c[0], c[1], c[2], c[3], 1., t.line));
        let (x0, y0, x1, y1) = (c[0] + 10., c[1] + 8., c[0] + c[2] - 10., c[1] + c[3] - 8.);
        let (xm, ym) = ((x0 + x1) / 2., (y0 + y1) / 2.);
        let sides = [((x0, y0), (x0, y1)), ((x1, y0), (x1, y1)), ((x0, y0), (x1, y0)), ((x0, y1), (x1, y1)), ((x0, y0), (x1, y1)), ((x0, y1), (x1, y0)), ((x0, ym), (x1, ym)), ((xm, y0), (xm, y1))];
        for (b, (a, z)) in m.borders.iter().chain(&m.interior).zip(sides) {
            let Some((k, color)) = b else { continue };
            let (thickness, dash) = crate::sheet_view::line_look(*k);
            o.push(Command::Line { x0: a.0, y0: a.1, x1: z.0, y1: z.1, thickness, color: *color, dash });
            if *k == Stroke::Double {
                let (dx, dy) = if a.0 == z.0 { (3., 0.) } else { (0., 3.) };
                o.push(Command::Line { x0: a.0 + dx, y0: a.1 + dy, x1: z.0 + dx, y1: z.1 + dy, thickness: 1., color: *color, dash });
            }
        }
        if m.text.is_empty() {
            return;
        }
        let face = self.fonts.find(if m.font.is_empty() { "Carlito" } else { &m.font }, m.bold, m.italic);
        let size = (m.size * 96. / 72.).clamp(6., (c[3] - 8.).max(6.));
        let shape = self.fonts.shape_text(&face, &m.text);
        let tw = shape.width * size;
        let (left, right) = if m.align == 2 { (0., m.indent) } else { (m.indent, 0.) };
        let tx = match m.align {
            1 => c[0] + (c[2] - tw) / 2.,
            2 => c[0] + c[2] - tw - 16. - right,
            _ => c[0] + 16. + left,
        };
        let base = c[1] + c[3] / 2. + face.x_height * size * 0.6;
        let color = m.color.unwrap_or(0);
        o.push(Command::Clip { x: c[0] + 2., y: c[1] + 2., w: c[2] - 4., h: c[3] - 4. });
        if m.rotation != 0. {
            // Turned around the middle of where it would be.
            let (sn, cs) = m.rotation.to_radians().sin_cos();
            let half = tw / 2. * cs.abs() + size / 2. * sn.abs();
            let cx = match m.align {
                1 => c[0] + c[2] / 2.,
                2 => c[0] + c[2] - 16. - right - half,
                _ => c[0] + 16. + left + half,
            };
            let (px, py) = (-tw / 2., face.x_height * size * 0.6);
            o.push(Command::Text { x: cx + px * cs + py * sn, y: c[1] + c[3] / 2. - px * sn + py * cs, size, color, shape, rotation: m.rotation });
            o.push(Command::EndClip);
            return;
        }
        o.push(Command::Text { x: tx, y: base, size, color, shape, rotation: 0. });
        if m.underline {
            o.push(Command::Rect { x: tx, y: base + size * 0.12, w: tw, h: (size / 16.).max(1.), color });
            if m.double {
                o.push(Command::Rect { x: tx, y: base + size * 0.12 + 2. * (size / 16.).max(1.), w: tw, h: (size / 16.).max(1.), color });
            }
        }
        if m.strike {
            o.push(Command::Rect { x: tx, y: base - face.x_height * size * 0.5, w: tw, h: (size / 16.).max(1.), color });
        }
        o.push(Command::EndClip);
    }
}

/// Tip of a drop-down.
pub(super) fn arrow(o: &mut Vec<Command>, x: f32, y: f32, color: u32) {
    o.push(Command::Polygon { points: vec![(x - 4., y - 2.), (x + 4., y - 2.), (x, y + 3.)], color });
}
