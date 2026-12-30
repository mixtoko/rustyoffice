//! A small form: text and number fields, boxes to tick and lists to go through.
use super::super::dialog::{self as shared, Control};
use super::*;

pub(in crate::ui) enum Value {
    Text(TextField),
    /// A length: how it was shown and the exact one, in points (none if it was empty).
    Length(TextField, String, Option<f32>),
    /// Text that may have several lines (Shift+Enter).
    Lines(TextField),
    Check(bool),
    Choose(usize, Vec<String>),
    Color(Option<u32>),
    /// Something to choose from a long list, with a box to look for it.
    List(Listing),
}
/// A field with a length in points, shown in the unit in use.
pub(super) fn length(points: impl Into<Option<f32>>) -> Value {
    let was = points.into();
    let s = was.map(measures::show).unwrap_or_default();
    Value::Length(TextField::new(&s), s, was)
}
/// A long list: each line with its number, and what is typed to find one.
pub(in crate::ui) struct Listing {
    pub filter: TextField,
    pub items: Vec<(u32, String)>,
    /// Among those shown.
    pub sel: usize,
    from: usize,
}
impl Listing {
    pub fn new(items: Vec<(u32, String)>) -> Listing {
        Listing { filter: TextField::default(), items, sel: 0, from: 0 }
    }
    /// The ones that match what was typed.
    fn found(&self) -> Vec<&(u32, String)> {
        let f = self.filter.text.trim().to_lowercase();
        self.items.iter().filter(|x| f.is_empty() || x.1.to_lowercase().contains(&f)).collect()
    }
    fn go_to(&mut self, i: i64) {
        self.sel = i.clamp(0, self.found().len().max(1) as i64 - 1) as usize;
        self.from = self.from.clamp((self.sel + 1).saturating_sub(LIST_ROWS), self.sel);
    }
    fn scroll(&mut self, n: i64) {
        self.from = (self.from as i64 + n).clamp(0, self.found().len().saturating_sub(LIST_ROWS) as i64) as usize;
    }
}
const LIST_ROWS: usize = 9;
/// What the dialog is for.
pub(in crate::ui) enum Target {
    NewStyle,
    /// A text to mark in the whole document.
    Redact,
    /// What a problem of accessibility needs to be told.
    Answer(super::check_ui::Answer),
    AltText(u32),
    ObjectLink(u32),
    /// The proportion it has, and how big the picture is by itself.
    Size(u32, f32, Option<(f32, f32)>),
    /// With what it had.
    Clip(u32, [f32; 4]),
    Border(u32),
    Fill(u32),
    ShapeText(u32),
    Page(Box<document::edit::PageSetup>),
    PageNumbers(Box<document::edit::PageSetup>),
    /// The tab stops the paragraph had.
    StartList,
    /// A caption, or (true) the table of figures.
    Legend(bool),
    /// The ones there were.
    PageBorders(Box<document::Borders>),
    Watermark,
    DropCap,
    /// Whether there was one.
    Ruby(bool),
    LineNumbering,
    /// Where the word is, and the synonyms offered.
    Thesaurus(document::edit::Selection, Vec<String>),
    /// The same for a word of a slide or its notes.
    SlideThesaurus(crate::ui::spelling::Place, String, Vec<String>),
    PictureWatermark,
    /// What was selected, to mark it everywhere.
    IndexEntry(String),
    AlphabeticalIndex,
    HyphenOptions,
    TableFormula,
    TableProps,
    /// Text to table (true) or table to text.
    Convert(bool),
    /// The width and the height as they were written.
    TableSize(String, String),
    TableBorders,
    CellMargins,
    /// The language of the text, and the picture of each line.
    Date(String, Vec<String>),
    /// What there is with a name, and the line whose values are shown.
    Named(Vec<super::named_ui::Kept>, usize),
    /// Where the condition being changed is, and what each field that can be looked at is.
    FieldCode(document::edit::FieldCode),
    Condition(Option<document::edit::Selection>, Vec<Vec<ooxml::condition::Part>>, Vec<(String, ooxml::condition::Part)>),
    /// The widths there were, and how they were written.
    Columns(Vec<f32>, String),
    /// Footnotes and endnotes as they were.
    /// How they are numbered, and the signs of the notes there are.
    Notes(Box<[document::edit::NoteNumbering; 2]>, Box<[Option<[String; 2]>; 2]>),
    NoteLine(Option<document::NoteLine>),
    AnyShape,
    NamedSections,
    /// The one being changed; none if it is new.
    NamedSection(Option<document::NamedSection>),
    /// The HTML to keep under a name, and the list of those kept.
    NewAutoText(String),
    AutoText,
    FramePosition(u32),
    InsertMany,
    SplitCell,
    GoToPage,
    /// What can be pointed at, and the kind listed.
    Reference(Vec<document::edit::RefTarget>, usize),
    Contents(Box<super::contents_ui::Contents>),
    /// The languages offered.
    DocumentLanguage(Vec<String>),
    /// Where the link is.
    LinkText(document::edit::Selection),
    /// The sources there are, and whether one is going to be cited.
    Sources(Vec<document::edit::Source>, bool),
    /// The source being changed (none if it is new), the others, and whether to cite it.
    Source(Box<Option<document::edit::Source>>, Vec<document::edit::Source>, bool),
}
pub(in crate::ui) struct Dialog {
    pub title: String,
    pub fields: Vec<(String, Value)>,
    pub focus: usize,
    pub para: Target,
    pub error: Option<String>,
    pub tab: u64,
    /// How the fields go: one below another if it says nothing. Those side by side come together.
    pub lines: Vec<Line>,
    /// With a drawing of the page at its side.
    pub sketch: bool,
    /// The paper and the orientation there were, for a page.
    pub chosen: (usize, usize),
    /// What it shows is not in the document yet.
    pub new: bool,
    /// The fields for a number or a length: narrow.
    short: Vec<bool>,
    /// How it was painted: a dialog like the others.
    shown: Option<Box<shared::Dialog>>,
    /// What the fields said at first.
    was: Vec<String>,
    /// How every field was at first, those that are not typed too.
    first: Vec<String>,
    typed: shared::Spelled,
}
/// A line of the form: the name of a group or some fields.
#[derive(Clone, Copy)]
pub(in crate::ui) enum Line {
    Group(&'static str),
    Of(&'static [usize]),
}
/// Title, width and the label of the button that accepts.
pub(in crate::ui) struct Frame(pub String, pub f32, pub &'static str);
impl shared::Content for Frame {
    fn title(&self) -> String {
        self.0.clone()
    }
    fn width(&self) -> f32 {
        self.1
    }
    fn button(&self) -> Option<&'static str> {
        Some(self.2)
    }
    fn rows(&self, _: &shared::Dialog) -> Vec<Vec<Control>> {
        vec![]
    }
    fn accept(&mut self, _: &mut App, _: &mut shared::Dialog) -> Result<(), String> {
        Ok(())
    }
}

/// The list of field `i` is the control `LIST_ID + i`: the field is the box to look in it.
const LIST_ID: u8 = 128;
const LABELS: f32 = 170.;
const WIDE: f32 = 250.;
const SHORT: f32 = 90.;
/// Side by side.
const NARROW: f32 = 110.;
/// Colours to choose from, with their names.
pub(super) const COLORS: [(&str, Option<u32>); 10] = [
    ("Sin color", None),
    ("Negro", Some(0x000000)),
    ("Gris", Some(0x808080)),
    ("Blanco", Some(0xFFFFFF)),
    ("Azul", Some(0x4472C4)),
    ("Azul claro", Some(0xDEEAF6)),
    ("Rojo", Some(0xC00000)),
    ("Verde", Some(0x70AD47)),
    ("Amarillo", Some(0xFFE699)),
    ("Naranja", Some(0xED7D31)),
];
pub(super) fn pick_color(c: Option<u32>) -> Value {
    Value::Color(c)
}
/// The colour chosen in a field made by `pick_color`; `before` if there is none.
pub(super) fn chosen_color(v: &Value, before: Option<u32>) -> Option<u32> {
    match v {
        Value::Color(c) => *c,
        _ => before,
    }
}

impl Dialog {
    pub fn new(title: &str, para: Target, fields: Vec<(&str, Value)>, tab: u64) -> Dialog {
        let short = fields.iter().map(|(s, v)| match v {
            Value::Length(..) => true,
            Value::Text(c) => s.contains("(pt)") || s.contains("%)") || !c.text.is_empty() && number(&c.text).is_some(),
            _ => false,
        });
        let short = short.collect();
        let mut d = Dialog { title: title.into(), fields: fields.into_iter().map(|(a, b)| (a.to_string(), b)).collect(), focus: 0, para, error: None, tab, lines: vec![], sketch: false, chosen: (0, 0), new: false, short, shown: None, was: vec![], first: vec![], typed: Default::default() };
        d.was = (0..d.fields.len()).map(|i| d.text(i)).collect();
        d.first = (0..d.fields.len()).map(|i| d.state(i)).collect();
        if let Some((_, Value::Text(c) | Value::Lines(c) | Value::Length(c, ..))) = d.fields.first_mut() {
            c.all();
        }
        d
    }
    fn state(&self, i: usize) -> String {
        match self.fields.get(i).map(|c| &c.1) {
            Some(Value::Choose(k, _)) => k.to_string(),
            Some(Value::Check(on)) => on.to_string(),
            Some(Value::Color(c)) => format!("{c:?}"),
            _ => self.text(i),
        }
    }
    /// Whether a field still says what it did at first.
    pub fn is_same(&self, i: usize) -> bool {
        self.first.get(i).is_some_and(|f| *f == self.state(i))
    }
    /// Whether it shows something of the document and nothing of it was changed: then accepting it
    /// writes nothing, since what it shows may be less than what there is.
    fn is_untouched(&self) -> bool {
        use Target::*;
        let shows = matches!(self.para, Page(_) | PageBorders(_) | FramePosition(_) | TableProps | Size(..) | Clip(..) | Border(..) | Fill(_) | AltText(_) | ObjectLink(_) | Columns(..) | CellMargins);
        shows && !self.new && (0..self.fields.len()).all(|i| self.is_same(i))
    }
    /// What is typed in it, for the recovery copy of a tab.
    pub fn unaccepted<'a>(&'a self, tab: u64, v: &mut Vec<&'a str>) {
        if self.tab == tab {
            v.extend(self.fields.iter().zip(&self.was).filter_map(|(c, was)| match &c.1 {
                Value::Text(c) => (c.text != *was && unaccepted::counts(&c.text, false)).then_some(c.text.as_str()),
                Value::Lines(c) => (c.text != *was && unaccepted::counts(&c.text, true)).then_some(c.text.as_str()),
                _ => None,
            }));
        }
    }
    pub fn text(&self, i: usize) -> String {
        match self.fields.get(i).map(|c| &c.1) {
            Some(Value::Text(c) | Value::Lines(c) | Value::Length(c, ..)) => c.text.clone(),
            _ => String::new(),
        }
    }
    /// The length typed in a field, in points: the exact one if it was not touched.
    pub fn length(&self, i: usize, range: std::ops::RangeInclusive<f32>) -> Result<f32, String> {
        match self.fields.get(i).map(|c| &c.1) {
            Some(Value::Length(c, shown, Some(was))) if c.text.trim() == shown => Ok(*was),
            _ => measures::between(&self.text(i), range),
        }
    }
    pub fn is_checked(&self, i: usize) -> bool {
        matches!(self.fields.get(i).map(|c| &c.1), Some(Value::Check(true)))
    }
    pub fn selected(&self, i: usize) -> usize {
        match self.fields.get(i).map(|c| &c.1) {
            Some(Value::Choose(k, _)) => *k,
            _ => 0,
        }
    }
    /// The number of the line chosen in a list.
    pub fn listed(&self, i: usize) -> Option<u32> {
        match self.fields.get(i).map(|c| &c.1) {
            Some(Value::List(l)) => l.found().get(l.sel).map(|x| x.0),
            _ => None,
        }
    }
    /// The wheel moves the list, if there is one, or else the fields.
    pub fn scroll(&mut self, n: i64) {
        if !self.fields.iter().any(|c| matches!(c.1, Value::List(_))) {
            if let Some(s) = &mut self.shown {
                s.scroll_by(n as f32 * 20.);
            }
        }
        for (_, v) in &mut self.fields {
            if let Value::List(l) = v {
                l.scroll(n);
            }
        }
    }
    pub fn paste(&mut self, s: &str) {
        match self.fields.get_mut(self.focus).map(|c| &mut c.1) {
            Some(Value::Text(c) | Value::Length(c, ..)) => c.insert(&s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(500).collect::<String>()),
            Some(Value::List(l)) => {
                l.filter.insert(&s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(200).collect::<String>());
                l.go_to(0);
            }
            Some(Value::Lines(c)) => c.insert(&s.replace('\r', "").chars().filter(|c| *c == '\n' || !c.is_control()).take(5000).collect::<String>()),
            _ => {}
        }
    }
    /// The controls, for a window that wide.
    fn rows(&self, aw: f32) -> Vec<Vec<Control>> {
        let label = |i: usize, w: f32| Control::Column(w, vec![vec![Control::Label(self.fields[i].0.clone())]]);
        // What it takes, side by side and with the drawing.
        let wide = aw >= 640.;
        let mut v = vec![];
        let one = |v: &mut Vec<Vec<Control>>, some: &[usize]| {
            let mut row = vec![];
            for (k, &i) in some.iter().enumerate() {
                let id = i as u8;
                let Some((tag, value)) = self.fields.get(i) else { continue };
                let width = if some.len() > 1 { NARROW } else if self.short.get(i) == Some(&true) { SHORT } else { WIDE };
                if !matches!(value, Value::Check(_)) {
                    if k > 0 {
                        row.push(Control::Column(14., vec![]));
                    }
                    // Each column of labels takes the width of its longest one.
                    row.push(label(i, if k == 0 { LABELS } else { 140. }));
                }
                match value {
                    Value::Text(_) | Value::Length(..) => row.push(Control::TextField { id, width }),
                    Value::Lines(_) => row.push(Control::Lines { id, width: WIDE, rows: 4 }),
                    Value::Check(on) => row.push(Control::Checkbox { id, text: tag.clone(), on: *on }),
                    Value::Choose(k, options) => row.push(Control::Dropdown { id, width, options: options.clone(), selected: *k }),
                    Value::Color(color) => row.push(Control::Color { id, color: *color }),
                    Value::List(l) => {
                        row.push(Control::TextField { id, width: WIDE });
                        v.push(std::mem::take(&mut row));
                        row.push(Control::List { id: LIST_ID + id, width: 428., rows: LIST_ROWS, options: l.found().into_iter().map(|x| x.1.clone()).collect(), selected: l.sel });
                    }
                }
            }
            v.push(row);
        };
        if self.lines.is_empty() {
            (0..self.fields.len()).for_each(|i| one(&mut v, &[i]));
        }
        for l in &self.lines {
            match l {
                Line::Group(s) => v.push(vec![Control::Heading(s)]),
                Line::Of(some) if wide => one(&mut v, some),
                Line::Of(some) => some.iter().for_each(|i| one(&mut v, &[*i])),
            }
        }
        match self.page_sketch().filter(|_| aw >= 760.) {
            Some(s) => vec![vec![Control::Column(556., v), Control::Paper(Box::new(s))]],
            None => v,
        }
    }
    /// The field that Tab goes to: in the order they are painted.
    fn next(&self, back: bool) -> usize {
        if let Some(i) = self.shown.as_ref().and_then(|s| s.next_control(self.focus, back, LIST_ID)) {
            return i as usize;
        }
        let n = self.fields.len().max(1);
        let order: Vec<usize> = self.lines.iter().flat_map(|l| if let Line::Of(v) = l { *v } else { &[] }).copied().collect();
        let to = |at: usize, n: usize| (at + if back { n - 1 } else { 1 }) % n;
        match order.iter().position(|i| *i == self.focus) {
            Some(at) => order[to(at, order.len())],
            None => to(self.focus, n),
        }
    }
    /// The option of a list to choose from that begins with what is typed.
    fn option_typed(&mut self, s: &str) {
        if let Some((_, Value::Choose(k, v))) = self.fields.get_mut(self.focus) {
            *k = self.typed.find(self.focus, s, v, *k).unwrap_or(*k);
        }
    }
    fn change(&mut self, i: usize, d: i8) {
        match self.fields.get_mut(i).map(|c| &mut c.1) {
            Some(Value::Check(b)) => *b = !*b,
            // Through the usual ones; any other from the palette.
            Some(Value::Color(c)) => {
                let i = COLORS.iter().position(|x| x.1 == *c).map_or(if d > 0 { -1 } else { 0 }, |i| i as i64);
                *c = COLORS[(i + d as i64).rem_euclid(COLORS.len() as i64) as usize].1;
            }
            Some(Value::Choose(k, v)) if !v.is_empty() => *k = (*k as i64 + d as i64).rem_euclid(v.len() as i64) as usize,
            _ => {}
        }
    }
}

impl App {
    pub(super) fn open_layout_dialog(&mut self, d: Dialog) {
        self.menu = None;
        self.writer_layout.dialog = Some(d);
    }
    pub(in crate::ui) fn dialog_cmd(&mut self, a: Am) {
        let Some(d) = &mut self.writer_layout.dialog else { return };
        match a {
            Am::Focus(i) => {
                d.focus = i as usize;
                if let Some((_, Value::Choose(..) | Value::Check(_))) = d.fields.get(i as usize) {
                    d.change(i as usize, 1);
                }
            }
            Am::Change(i, k) => {
                d.focus = i as usize;
                d.change(i as usize, k);
            }
            Am::Row(i, row) => {
                d.focus = i as usize;
                if let Some((_, Value::List(l))) = d.fields.get_mut(i as usize) {
                    l.go_to(row as i64);
                }
            }
            Am::Pick(i) => self.pick_in_form(i),
            Am::Color(i, c) => {
                if let Some((_, Value::Color(x))) = d.fields.get_mut(i as usize) {
                    *x = c;
                }
            }
            Am::Cancel => self.writer_layout.dialog = None,
            Am::Accept => self.accept_layout_dialog(),
            _ => {}
        }
        self.form_changed();
    }
    pub(in crate::ui) fn layout_dialog_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<WindowCommand> {
        let d = self.writer_layout.dialog.as_mut()?;
        if let Some(a) = d.shown.as_ref().and_then(|s| s.button_key(d.focus, k)) {
            self.form_act(a);
            return None;
        }
        match k {
            Key::Esc => self.writer_layout.dialog = None,
            Key::Enter if m.shift && matches!(d.fields.get(d.focus), Some((_, Value::Lines(_)))) => {
                if let Some((_, Value::Lines(c))) = d.fields.get_mut(d.focus) {
                    c.insert("\n");
                }
            }
            Key::Enter => self.accept_layout_dialog(),
            Key::Tab => {
                d.focus = d.next(m.shift);
                if let Some((_, Value::Text(c) | Value::Lines(c) | Value::Length(c, ..))) = d.fields.get_mut(d.focus) {
                    c.all();
                }
            }
            Key::Char('v') if m.ctrl => return Some(WindowCommand::Paste),
            _ => {
                let i = d.focus;
                // Up and down in the rows that are seen.
                let shown = if matches!(d.fields.get(i), Some((_, Value::Lines(_)))) { d.shown.take() } else { None };
                if let (Some((_, Value::Lines(c))), Some(s)) = (d.fields.get(i), shown) {
                    let c = c.clone();
                    let (s, moved) = self.lines_key_in(s, i as u8, &c, k, m);
                    let d = self.writer_layout.dialog.as_mut()?;
                    d.shown = s;
                    if let (Some((_, Value::Lines(c))), Some(f)) = (d.fields.get_mut(i), moved) {
                        *c = f;
                        return None;
                    }
                }
                if shared::numbers::way(k, m).is_some_and(|n| self.step_form(n)) {
                    return None;
                }
                let d = self.writer_layout.dialog.as_mut()?;
                match d.fields.get_mut(i).map(|c| &mut c.1) {
                    Some(Value::Color(_)) if matches!(k, Key::Down | Key::Char(' ')) => self.pick_in_form(i as u8),
                    Some(Value::Color(_)) if matches!(k, Key::Left | Key::Right) => d.change(i, if k == Key::Left { -1 } else { 1 }),
                    Some(Value::Text(c) | Value::Lines(c) | Value::Length(c, ..)) => {
                        c.key(k, m, text);
                    }
                    Some(Value::List(l)) => match k {
                        Key::Up => l.go_to(l.sel as i64 - 1),
                        Key::Down => l.go_to(l.sel as i64 + 1),
                        Key::PageUp => l.go_to(l.sel as i64 - LIST_ROWS as i64),
                        Key::PageDown => l.go_to(l.sel as i64 + LIST_ROWS as i64),
                        _ => {
                            let before = l.filter.text.clone();
                            l.filter.key(k, m, text);
                            if l.filter.text != before {
                                l.go_to(0);
                            }
                        }
                    },
                    Some(Value::Choose(..)) if matches!(k, Key::Left | Key::Right | Key::Up | Key::Down) => self.dialog_cmd(Am::Change(i as u8, if matches!(k, Key::Left | Key::Up) { -1 } else { 1 })),
                    Some(Value::Choose(..)) if k == Key::Char(' ') => drop(self.form_act(shared::Act::DropDown(i as u8))),
                    Some(Value::Choose(..)) if !m.ctrl && !m.alt => {
                        if let Some(t) = text {
                            d.option_typed(t);
                        }
                    }
                    Some(Value::Check(_)) if k == Key::Char(' ') => d.change(i, 1),
                    _ => {}
                }
            }
        }
        self.form_changed();
        None
    }
    /// The number in the field with the keyboard, `n` steps further. Whether there was one.
    fn step_form(&mut self, n: i64) -> bool {
        let Some(d) = &mut self.writer_layout.dialog else { return false };
        let (Some((_, Value::Text(c) | Value::Length(c, ..))), Some(s)) = (d.fields.get_mut(d.focus), &d.shown) else { return false };
        // From what it says now, also between two frames.
        let Some(s) = s.number_after(d.focus as u8, &c.text, n) else { return false };
        *c = TextField::new(&s);
        c.all();
        self.form_changed();
        true
    }
    /// The wheel over the field with the keyboard. Whether it was there and is a number.
    pub(super) fn form_wheel(&mut self, dy: f64) -> bool {
        let mouse = self.mouse;
        let Some(d) = &self.writer_layout.dialog else { return false };
        let Some(id) = d.shown.as_ref().filter(|_| self.wheel.moved_at != Some(mouse)).and_then(|s| s.number_under(mouse)).filter(|id| *id as usize == d.focus) else { return false };
        let n = self.wheel.rows(("number", id as usize), dy, 1);
        if n != 0 {
            self.step_form(-n);
        }
        true
    }
    pub(in crate::ui) fn paint_layout_dialog(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(mut d) = self.writer_layout.dialog.take() else { return };
        let mut shown = d.shown.take().unwrap_or_else(|| Box::new(shared::Dialog::new(d.tab, Box::new(Frame(String::new(), 0., "")), vec![], 0)));
        let rows = d.rows(aw);
        shown.show(Box::new(Frame(d.title.clone(), if d.sketch { 700. } else if d.lines.iter().any(|l| matches!(l, Line::Of(v) if v.len() > 1)) { 580. } else { 460. }, "Aceptar")), d.focus as u8, d.error.clone());
        for (i, (_, v)) in d.fields.iter().enumerate() {
            match v {
                Value::Text(c) | Value::Lines(c) | Value::Length(c, ..) => drop(shown.fields.insert(i as u8, c.clone())),
                Value::List(l) => {
                    shown.fields.insert(i as u8, l.filter.clone());
                    shown.list_from(LIST_ID + i as u8, l.from);
                }
                _ => {}
            }
        }
        self.dialog_box(o, &mut shown, rows, aw, ah, t);
        d.shown = Some(shown);
        self.writer_layout.dialog = Some(d);
    }
    /// The form, as a screen reader is told about it.
    pub(in crate::ui) fn shown_form(&self) -> Option<&shared::Dialog> {
        self.writer_layout.dialog.as_ref().map_or_else(|| self.shown_writer_dialog(), |d| d.shown.as_deref())
    }
    /// What is typed in the form, for the recovery copy of a tab.
    pub(in crate::ui) fn layout_unaccepted<'a>(&'a self, tab: u64, v: &mut Vec<&'a str>) {
        if let Some(d) = &self.writer_layout.dialog {
            d.unaccepted(tab, v);
        }
    }
    /// What is typed in field `i` of the form.
    pub(in crate::ui) fn form_field(&mut self, i: u8) -> Option<&mut TextField> {
        if self.writer_layout.dialog.is_none() {
            return self.writer_field(i);
        }
        match &mut self.writer_layout.dialog.as_mut()?.fields.get_mut(i as usize)?.1 {
            Value::Text(c) | Value::Lines(c) | Value::Length(c, ..) => Some(c),
            Value::List(l) => Some(&mut l.filter),
            _ => None,
        }
    }
    pub(in crate::ui) fn focus_form(&mut self, i: u8) {
        if let Some(d) = &mut self.writer_layout.dialog {
            d.focus = i as usize;
        }
        self.writer_focus(i);
    }
    /// What the controls of the form do. Says whether there is one.
    pub(in crate::ui) fn form_act(&mut self, a: shared::Act) -> bool {
        use shared::Act;
        let Some(d) = &mut self.writer_layout.dialog else { return false };
        match a {
            Act::Accept => self.dialog_cmd(Am::Accept),
            Act::Cancel => self.dialog_cmd(Am::Cancel),
            Act::Toggle(i) => self.dialog_cmd(Am::Focus(i)),
            Act::Palette(i) => self.dialog_cmd(Am::Pick(i)),
            Act::DropDown(i) => {
                d.focus = i as usize;
                let at = d.shown.as_ref().and_then(|s| s.place_of(i));
                if let (Some((_, Value::Choose(k, v))), Some(c)) = (d.fields.get(i as usize), at) {
                    let (k, v) = (*k, v.iter().enumerate().map(|(k, s)| op(s.clone(), "", Action::Dialog(Act::Choose(i, k as u16)))).collect());
                    self.open_menu(c[0], c[1] + c[3] + 1., v);
                    if let Some(m) = &mut self.menu {
                        m.which = Some(k);
                    }
                }
            }
            Act::Choose(i, k) if i >= LIST_ID => self.dialog_cmd(Am::Row(i - LIST_ID, k as u32)),
            Act::Choose(i, k) => {
                d.focus = i as usize;
                if let Some((_, Value::Choose(now, v))) = d.fields.get_mut(i as usize) {
                    *now = (k as usize).min(v.len().saturating_sub(1));
                }
                self.form_changed();
            }
            _ => {}
        }
        true
    }
    /// What depends on something else in the form follows it.
    pub(super) fn form_changed(&mut self) {
        self.refresh_reference_dialog();
        self.refresh_page_dialog();
        self.refresh_object_dialog();
        self.refresh_contents_dialog();
    }
    fn pick_in_form(&mut self, i: u8) {
        let Some(d) = &mut self.writer_layout.dialog else { return };
        d.focus = i as usize;
        let (kind, text) = match d.fields.get(i as usize) {
            Some((_, Value::Color(c))) => (picker::Kind::Color(true), c.map(picker::color_text).unwrap_or_default()),
            _ => return,
        };
        let Some(at) = d.shown.as_ref().and_then(|s| s.place_of(i)) else { return };
        self.open_picker(kind, picker::Target::Form(i), at, &text);
    }
    /// Does what the dialog is for; if something is wrong it stays open with the reason.
    fn accept_layout_dialog(&mut self) {
        let Some(mut d) = self.writer_layout.dialog.take() else { return };
        if d.tab != self.layout_tab() {
            return;
        }
        if d.is_untouched() {
            return;
        }
        let r = match &d.para {
            Target::NewStyle => self.accept_style(&d),
            Target::Page(_) | Target::PageNumbers(_) | Target::PageBorders(_) | Target::Watermark => self.accept_page(&d),
            Target::StartList => self.accept_start_list(&d),
            Target::Legend(index) => self.accept_caption(&d, *index),
            Target::HyphenOptions => self.accept_hyphen_options(&d),
            Target::TableFormula => self.accept_formula(&d),
            Target::TableProps => self.accept_table_props(&d),
            Target::Convert(to_table) => self.accept_convert(&d, *to_table),
            Target::TableSize(..) => self.accept_table_size(&d),
            Target::Columns(..) | Target::Notes(..) | Target::NoteLine(_) | Target::AnyShape | Target::NamedSections | Target::NamedSection(_) => self.accept_sections(&d),
            Target::NewAutoText(_) | Target::AutoText => self.accept_autotext(&d),
            Target::TableBorders => self.accept_table_borders(&d),
            Target::CellMargins => self.accept_cell_margins(&d),
            Target::Date(..) => self.accept_date(&d),
            Target::Named(..) => self.accept_named(&d),
            Target::Condition(..) => self.accept_condition(&d),
            Target::FieldCode(..) => self.accept_field_code(&d),
            Target::FramePosition(id) => self.accept_frame_position(&d, *id),
            Target::InsertMany | Target::SplitCell | Target::GoToPage => self.accept_tool(&d),
            Target::IndexEntry(_) | Target::AlphabeticalIndex => self.accept_index(&d, matches!(d.para, Target::AlphabeticalIndex)),
            Target::Reference(..) => self.accept_reference(&d),
            Target::DocumentLanguage(_) | Target::LinkText(_) | Target::Answer(_) => self.accept_check(&d),
            Target::Redact => self.accept_redact(&d),
            Target::Contents(..) => self.accept_contents(&mut d),
            Target::Sources(..) => self.accept_sources(&d),
            Target::Source(..) => self.accept_source(&d),
            Target::DropCap | Target::Ruby(_) | Target::LineNumbering | Target::Thesaurus(..) | Target::SlideThesaurus(..) | Target::PictureWatermark => self.accept_typography(&d),
            _ => self.accept_object(&d),
        };
        if let Err(e) = r {
            self.writer_layout.dialog = Some(Dialog { error: Some(e), ..d });
        }
    }
}
