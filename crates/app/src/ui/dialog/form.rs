//! Dialogs that are just a list of labelled fields: each tool says which ones it has and what
//! to do with them.
use super::*;
use ::spreadsheet::Range;

pub(in super::super) enum Item {
    /// A line of text: label, width and hint.
    Text(u8, &'static str, f32, &'static str),
    /// Several lines.
    Lines(u8, &'static str, usize),
    Check(u8, &'static str, bool),
    Choice(u8, &'static str, Vec<String>, usize),
    /// A list to choose one from, over the whole width.
    List(u8, usize, Vec<String>, usize),
    Color(u8, &'static str, Option<u32>),
    Note(&'static str),
    /// The same, with what changes in it.
    Said(String),
    /// Buttons in a row; what they do is up to `on_button`.
    Buttons(Vec<(u8, &'static str)>),
}

/// What was chosen, for the tool.
pub(in super::super) struct Values<'a> {
    form: &'a [Item],
    d: &'a Dialog,
}
impl Values<'_> {
    pub fn text(&self, id: u8) -> &str {
        self.d.text(id).trim()
    }
    /// As typed, with its spaces.
    pub fn raw(&self, id: u8) -> &str {
        self.d.text(id)
    }
    pub fn on(&self, id: u8) -> bool {
        self.form.iter().any(|i| matches!(i, Item::Check(k, _, true) if *k == id))
    }
    pub fn choice(&self, id: u8) -> usize {
        self.form.iter().find_map(|i| match i {
            Item::Choice(k, _, _, s) | Item::List(k, _, _, s) if *k == id => Some(*s),
            _ => None,
        }).unwrap_or(0)
    }
    pub fn color(&self, id: u8) -> Option<u32> {
        self.form.iter().find_map(|i| if let Item::Color(k, _, c) = i { (*k == id).then_some(*c) } else { None }).flatten()
    }
    /// A number typed as in a cell.
    pub fn number(&self, id: u8) -> Result<f64, String> {
        ::spreadsheet::input::number(self.text(id), 0., false).map(|x| x.0).ok_or_else(|| "Escribe un número".to_string())
    }
    /// A range, with its sheet if it is another one, or a defined name.
    pub fn range(&self, app: &mut App, id: u8) -> Result<(usize, Range), String> {
        range(app, self.text(id))
    }
    pub fn maybe_range(&self, app: &mut App, id: u8) -> Result<Option<(usize, Range)>, String> {
        if self.text(id).is_empty() { Ok(None) } else { self.range(app, id).map(Some) }
    }
}
pub(in super::super) fn range(app: &mut App, t: &str) -> Result<(usize, Range), String> {
    let a1 = typed(app, t);
    let v = app.sheet_view().ok_or("No hay ninguna hoja")?;
    ::spreadsheet::names::range_of(&v.workbook, &a1, v.idx).ok_or_else(|| trf!("«{}» no es una celda ni un rango", if t.is_empty() { "…" } else { t }))
}
/// What was typed, with its cells as `A1`: from the cursor, if they are relative.
pub(in super::super) fn typed(app: &mut App, t: &str) -> String {
    ::spreadsheet::r1c1::reference(t, app.active().map_or((0, 0), |a| a.2))
}
/// A range as text, with its sheet when it is not the one on screen.
pub(in super::super) fn range_text(l: &::spreadsheet::Workbook, here: usize, (i, r): (usize, Range)) -> String {
    if i == here { ::spreadsheet::r1c1::cells(r) } else { format!("{}!{}", ::spreadsheet::functions::quote_sheet(&l.sheets[i].name), ::spreadsheet::r1c1::cells(r)) }
}

type Apply = Box<dyn FnMut(&mut App, &Values) -> Result<(), String>>;
type Press = Box<dyn FnMut(&mut App, &mut Dialog, &mut Vec<Item>, u8) -> Result<(), String>>;

pub(in super::super) struct Form {
    pub title: &'static str,
    pub width: f32,
    /// Width of the column of labels.
    pub labels: f32,
    pub button: Option<&'static str>,
    pub items: Vec<Item>,
    /// The fields for cells.
    pub cells: &'static [(u8, Points)],
    /// What to show, if it depends on what is chosen.
    pub visible: fn(&Values, u8) -> bool,
    pub apply: Apply,
    pub press: Press,
    /// `Content::enter`.
    pub enter: fn(&Dialog) -> Option<u8>,
    /// The buttons with nothing to do now.
    pub idle: fn(&[Item], u8) -> bool,
}
impl Form {
    pub fn new(title: &'static str, items: Vec<Item>, apply: Apply) -> Form {
        Form { title, width: 480., labels: 160., button: Some("Aceptar"), items, cells: &[], visible: |_, _| true, apply, press: Box::new(|_, _, _, _| Ok(())), enter: |_| None, idle: |_, _| false }
    }
}
impl Content for Form {
    fn title(&self) -> String {
        self.title.to_string()
    }
    fn width(&self) -> f32 {
        self.width
    }
    fn button(&self) -> Option<&'static str> {
        self.button
    }
    fn enter(&self, d: &Dialog) -> Option<u8> {
        (self.enter)(d).filter(|id| !(self.idle)(&self.items, *id))
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let values = Values { form: &self.items, d };
        let label = |s: &str| Control::Column(self.labels, vec![vec![Control::Label(s.to_string())]]);
        let mut v = vec![];
        for i in &self.items {
            let id = match i {
                Item::Text(id, ..) | Item::Lines(id, ..) | Item::Check(id, ..) | Item::Choice(id, ..) | Item::List(id, ..) | Item::Color(id, ..) => *id,
                _ => 0,
            };
            if !(self.visible)(&values, id) {
                continue;
            }
            let row = match i {
                Item::Text(id, s, width, hint) => {
                    let mut r = vec![label(s), Control::TextField { id: *id, width: *width }];
                    if !hint.is_empty() {
                        r.push(Control::Muted(hint.to_string()));
                    }
                    r
                }
                Item::Lines(id, s, rows) => {
                    v.push(vec![Control::Label(s.to_string())]);
                    vec![Control::Lines { id: *id, width: self.width - 32., rows: *rows }]
                }
                Item::Check(id, s, on) => vec![Control::Checkbox { id: *id, text: s.to_string(), on: *on }],
                Item::Choice(id, s, options, selected) => vec![label(s), Control::Dropdown { id: *id, width: (self.width - self.labels - 40.).min(230.), options: options.clone(), selected: *selected }],
                Item::List(id, rows, options, selected) => vec![Control::List { id: *id, width: self.width - 32., rows: *rows, options: options.clone(), selected: *selected }],
                Item::Color(id, s, color) => vec![label(s), Control::Color { id: *id, color: *color }],
                Item::Note(s) => vec![Control::Muted(s.to_string())],
                Item::Said(s) => vec![Control::Muted(s.clone())],
                Item::Buttons(b) => b.iter().map(|(id, s)| if (self.idle)(&self.items, *id) { Control::Idle(s.to_string()) } else { Control::Button { id: *id, text: s.to_string() } }).collect(),
            };
            v.push(row);
        }
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        for i in &mut self.items {
            match (i, a) {
                (Item::Check(k, _, on), Act::Toggle(id)) if *k == id => *on = !*on,
                (Item::Choice(k, _, o, s) | Item::List(k, _, o, s), Act::Choose(id, n)) if *k == id => *s = (n as usize).min(o.len().saturating_sub(1)),
                (Item::Color(k, _, c), Act::Color(id, x)) if *k == id => *c = x,
                _ => {}
            }
        }
        // Lists tell their choice as a button would.
        let id = match a {
            Act::Button(id) => id,
            Act::Choose(id, _) if self.items.iter().any(|i| matches!(i, Item::List(k, ..) if *k == id)) => id,
            _ => return,
        };
        if let Err(e) = (self.press)(app, d, &mut self.items, id) {
            d.note = Some(e);
        }
    }
    fn points(&self, id: u8) -> Points {
        self.cells.iter().find(|c| c.0 == id).map_or(Points::No, |c| c.1)
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        (self.apply)(app, &Values { form: &self.items, d })
    }
}

/// Whether the list of a form has nothing in it.
pub(in super::super) fn nothing_in(items: &[Item], id: u8) -> bool {
    items.iter().any(|i| matches!(i, Item::List(k, _, o, _) if *k == id && o.is_empty()))
}

impl App {
    /// Opens a form; `texts` are the contents of its fields. The first one gets the focus.
    pub(in super::super) fn open_form(&mut self, f: Form, texts: Vec<(u8, String)>) {
        let first = f.items.iter().find_map(|i| match i {
            Item::Text(id, ..) | Item::Lines(id, ..) | Item::Check(id, ..) | Item::Choice(id, ..) | Item::List(id, ..) | Item::Color(id, ..) => Some(*id),
            _ => None,
        });
        let focus = texts.first().map(|t| t.0).or(first).unwrap_or(0);
        self.open_dialog(Box::new(f), texts, focus);
    }
    /// Changes the workbook from a dialog; if it fails, the reason.
    pub(in super::super) fn dialog_edit<T>(&mut self, f: impl FnOnce(&mut ::spreadsheet::edit::Editor, &mut SheetView) -> Result<T, String>) -> Result<T, String> {
        self.edit(f).ok_or_else(|| conditional::note(self))
    }
}
