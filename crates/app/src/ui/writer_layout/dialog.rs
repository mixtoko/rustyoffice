//! A small form: text and number fields, boxes to tick and lists to go through.
use super::*;
use document::edit::ShapeKind;

pub(super) enum Value {
    Text(TextField),
    /// A length: how it was shown and the exact one, in points (none if it was empty).
    Length(TextField, String, Option<f32>),
    /// Text that may have several lines (Shift+Enter).
    Lines(TextField),
    Check(bool),
    Choose(usize, Vec<String>),
    /// Text with a list of fonts or sizes.
    Combo(TextField, picker::Kind),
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
pub(super) struct Listing {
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
const LIST_ROW_H: f32 = 22.;
const LIST_H: f32 = DIALOG_ROW_H + LIST_ROWS as f32 * LIST_ROW_H + 8.;
fn height_of(v: &Value) -> f32 {
    match v {
        Value::Lines(_) => DIALOG_ROW_H * 3.,
        Value::List(_) => LIST_H,
        _ => DIALOG_ROW_H,
    }
}
/// What the dialog is for.
pub(super) enum Target {
    NewStyle,
    /// A text to mark in the whole document.
    Redact,
    ModifyStyle(String, bool),
    AltText(u32),
    Size(u32, f32),
    Clip(u32),
    Border(u32),
    Fill(u32),
    ShapeText(u32),
    Shape(ShapeKind),
    Sort,
    Page(Box<document::edit::PageSetup>),
    /// The tab stops the paragraph had.
    StartList,
    /// A caption, or (true) the table of figures.
    Legend(bool),
    PageBorders,
    Watermark,
    DropCap,
    LineNumbering,
    /// Where the word is, and the synonyms offered.
    Thesaurus(document::edit::Selection, Vec<String>),
    PictureWatermark,
    IndexEntry,
    AlphabeticalIndex,
    HyphenOptions,
    TableFormula,
    TableProps,
    /// The width and the height as they were written.
    TableSize(String, String),
    TableBorders,
    CellMargins,
    /// The language of the text, and the picture of each line.
    Date(String, Vec<String>),
    /// What there is with a name, and the line whose values are shown.
    Named(Vec<super::named_ui::Kept>, usize),
    /// Where the condition being changed is, and what each field that can be looked at is.
    Condition(Option<document::edit::Selection>, Vec<Vec<ooxml::condition::Part>>),
    /// The widths there were, and how they were written.
    Columns(Vec<f32>, String),
    /// Footnotes and endnotes as they were.
    Notes(Box<[document::edit::NoteNumbering; 2]>),
    AnyShape,
    NamedSections,
    /// The one being changed; none if it is new.
    NamedSection(Option<document::NamedSection>),
    /// The HTML to keep under a name, and the list of those kept.
    NewAutoText(String),
    AutoText,
    FramePosition(u32),
    InsertMany,
    SortText,
    GoToPage,
    /// What can be pointed at, and the kind listed.
    Reference(Vec<document::edit::RefTarget>, usize),
    Contents(Box<document::edit::TocOptions>),
    /// The languages offered.
    DocumentLanguage(Vec<String>),
    /// Where the link is.
    LinkText(document::edit::Selection),
    /// The sources there are, and whether one is going to be cited.
    Sources(Vec<document::edit::Source>, bool),
    /// The source being changed (none if it is new), the others, and whether to cite it.
    Source(Box<Option<document::edit::Source>>, Vec<document::edit::Source>, bool),
}
pub(super) struct Dialog {
    pub title: String,
    pub fields: Vec<(String, Value)>,
    pub focus: usize,
    pub para: Target,
    pub error: Option<String>,
    pub tab: u64,
    /// How far down the fields are, in a window too low for them, and the one last brought into view.
    pub from: f32,
    pub seen: usize,
}

const WIDTH: f32 = 460.;
const DIALOG_ROW_H: f32 = 30.;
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
        let mut d = Dialog { title: title.into(), fields: fields.into_iter().map(|(a, b)| (a.to_string(), b)).collect(), focus: 0, para, error: None, tab, from: 0., seen: usize::MAX };
        if let Some((_, Value::Text(c) | Value::Lines(c) | Value::Length(c, ..))) = d.fields.first_mut() {
            c.all();
        }
        d
    }
    pub fn text(&self, i: usize) -> String {
        match self.fields.get(i).map(|c| &c.1) {
            Some(Value::Text(c) | Value::Lines(c) | Value::Combo(c, _) | Value::Length(c, ..)) => c.text.clone(),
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
            // Drawing it keeps it within bounds.
            self.from += n as f32 * 20.;
        }
        for (_, v) in &mut self.fields {
            if let Value::List(l) = v {
                l.scroll(n);
            }
        }
    }
    pub fn paste(&mut self, s: &str) {
        match self.fields.get_mut(self.focus).map(|c| &mut c.1) {
            Some(Value::Text(c) | Value::Combo(c, _) | Value::Length(c, ..)) => c.insert(&s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(500).collect::<String>()),
            Some(Value::List(l)) => {
                l.filter.insert(&s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(200).collect::<String>());
                l.go_to(0);
            }
            Some(Value::Lines(c)) => c.insert(&s.replace('\r', "").chars().filter(|c| *c == '\n' || !c.is_control()).take(5000).collect::<String>()),
            _ => {}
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
        self.refresh_reference_dialog();
    }
    pub(in crate::ui) fn layout_dialog_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<WindowCommand> {
        let d = self.writer_layout.dialog.as_mut()?;
        let n = d.fields.len().max(1);
        match k {
            Key::Esc => self.writer_layout.dialog = None,
            Key::Enter if m.shift && matches!(d.fields.get(d.focus), Some((_, Value::Lines(_)))) => {
                if let Some((_, Value::Lines(c))) = d.fields.get_mut(d.focus) {
                    c.insert("\n");
                }
            }
            Key::Enter => self.accept_layout_dialog(),
            Key::Tab => {
                d.focus = (d.focus + if m.shift { n - 1 } else { 1 }) % n;
                if let Some((_, Value::Text(c) | Value::Lines(c) | Value::Combo(c, _) | Value::Length(c, ..))) = d.fields.get_mut(d.focus) {
                    c.all();
                }
            }
            Key::Char('v') if m.ctrl => return Some(WindowCommand::Paste),
            _ => {
                let i = d.focus;
                match d.fields.get_mut(i).map(|c| &mut c.1) {
                    Some(Value::Combo(..)) if k == Key::Down => self.pick_in_form(i as u8),
                    Some(Value::Color(_)) if matches!(k, Key::Down | Key::Char(' ')) => self.pick_in_form(i as u8),
                    Some(Value::Color(_)) if matches!(k, Key::Left | Key::Right) => d.change(i, if k == Key::Left { -1 } else { 1 }),
                    Some(Value::Text(c) | Value::Lines(c) | Value::Combo(c, _) | Value::Length(c, ..)) => {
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
                    Some(Value::Choose(..)) if matches!(k, Key::Left | Key::Right | Key::Up | Key::Down) => d.change(i, if matches!(k, Key::Left | Key::Up) { -1 } else { 1 }),
                    Some(Value::Check(_)) if k == Key::Char(' ') => d.change(i, 1),
                    _ => {}
                }
            }
        }
        self.refresh_reference_dialog();
        None
    }
    pub(in crate::ui) fn paint_layout_dialog(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(mut d) = self.writer_layout.dialog.take() else { return };
        let fields_height: f32 = d.fields.iter().map(|c| height_of(&c.1)).sum();
        let others = 52. + if d.error.is_some() { 24. } else { 0. } + 46.;
        // In a low window the fields move and the buttons stay.
        let room = fields_height.min((ah - others - 4.).max(DIALOG_ROW_H));
        let height = others + room;
        if d.seen != d.focus {
            let top: f32 = d.fields.iter().take(d.focus).map(|c| height_of(&c.1)).sum();
            let h = d.fields.get(d.focus).map_or(0., |c| height_of(&c.1));
            d.from = d.from.max(top + h - room).min(top);
            d.seen = d.focus;
        }
        d.from = d.from.clamp(0., fields_height - room);
        // The labels take what the longest one needs in this language.
        let tag_width = d.fields.iter().map(|c| self.width(&measures::label(&c.0), SIZE, false)).fold(170., f32::max).min((aw - WIDTH + 160.).max(170.));
        let width = WIDTH + tag_width - 170.;
        let (x, y) = (((aw - width) / 2.).max(2.), ((ah - height) / 3.).max(2.));
        // Nothing else can be touched while it is open.
        self.areas.push(([0., 0., aw, ah], Action::WriterLayout(Am::Nothing)));
        o.push(Command::Overlay { x: x + 2., y: y + 3., w: width, h: height, color: 0, alpha: 0.18 });
        o.push(Command::Rect { x, y, w: width, h: height, color: t.bar });
        o.extend(render::frame(x, y, width, height, 1., t.line));
        self.label(o, &d.title, x + 14., y + 20., SIZE + 1., t.text, false);
        let part = [x, y + 44., width, room];
        let first = self.areas.len();
        o.push(Command::Clip { x: part[0], y: part[1], w: part[2], h: part[3] });
        let mut yy = y + 44. - d.from;
        let cx = x + tag_width + 20.;
        let cw = WIDTH - 190. - 14.;
        let face = self.fonts.find("Carlito", false, false);
        for (i, (tag, v)) in d.fields.iter().enumerate() {
            let h = height_of(v);
            self.clipped(o, &measures::label(tag), x + 14., yy + 14., tag_width + 1., SIZE, t.text);
            let focus = i == d.focus;
            let c = [cx, yy + 2., cw, h - 6.];
            match v {
                Value::List(l) => {
                    let c = [cx, yy + 2., cw, DIALOG_ROW_H - 6.];
                    o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
                    o.extend(render::frame(c[0], c[1], c[2], c[3], 1., if focus { t.accent } else { t.line }));
                    if focus {
                        let _ = self.paint_field(o, &l.filter, [c[0] + 6., c[1] + 1., c[2] - 12., c[3] - 2.], &face, SIZE, t.text, t);
                    } else {
                        self.raw_clipped(o, &l.filter.text, c[0] + 6., c[1] + 14., c[2] - 12., SIZE, t.text);
                    }
                    self.areas.push((c, Action::WriterLayout(Am::Focus(i as u8))));
                    let q = [x + 14., yy + DIALOG_ROW_H, width - 28., LIST_ROWS as f32 * LIST_ROW_H];
                    o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.field });
                    let found = l.found();
                    for (r, (k, (_, s))) in found.iter().enumerate().skip(l.from).take(LIST_ROWS).enumerate() {
                        let b = [q[0], q[1] + r as f32 * LIST_ROW_H, q[2], LIST_ROW_H];
                        if k == l.sel {
                            o.push(Command::Rect { x: b[0], y: b[1], w: b[2], h: b[3], color: t.accent });
                        } else if inside(b, self.mouse.0, self.mouse.1) {
                            o.push(Command::Rect { x: b[0], y: b[1], w: b[2], h: b[3], color: t.over });
                        }
                        self.raw_clipped(o, s, b[0] + 8., b[1] + LIST_ROW_H / 2., b[2] - 22., SIZE, if k == l.sel { 0xFFFFFF } else { t.text });
                        self.areas.push((b, Action::WriterLayout(Am::Row(i as u8, k as u32))));
                    }
                    if found.len() > LIST_ROWS {
                        let part = q[3] * LIST_ROWS as f32 / found.len() as f32;
                        let h = part.max(16.);
                        let y = q[1] + (q[3] - h) * l.from as f32 / (found.len() - LIST_ROWS) as f32;
                        o.push(Command::Rect { x: q[0] + q[2] - 7., y, w: 5., h, color: t.muted });
                    }
                    o.extend(render::frame(q[0], q[1], q[2], q[3], 1., t.line));
                }
                Value::Text(k) | Value::Lines(k) | Value::Combo(k, _) | Value::Length(k, ..) => {
                    o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
                    o.extend(render::frame(c[0], c[1], c[2], c[3], 1., if focus { t.accent } else { t.line }));
                    if focus {
                        let _ = self.paint_field(o, k, [c[0] + 6., c[1] + 1., c[2] - 12., c[3] - 2.], &face, SIZE, t.text, t);
                    } else {
                        // Without the cursor: only the focused one has it.
                        for (j, l) in k.text.split('\n').take((c[3] / 20.).max(1.) as usize).enumerate() {
                            self.clipped(o, l, c[0] + 6., c[1] + 14. + j as f32 * 20., c[2] - 12., SIZE, t.text);
                        }
                    }
                    self.areas.push((c, Action::WriterLayout(Am::Focus(i as u8))));
                    if matches!(v, Value::Combo(..)) {
                        self.form_arrow(o, i, c, t);
                    }
                }
                Value::Color(k) => {
                    o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
                    o.extend(render::frame(c[0], c[1], c[2], c[3], 1., if focus { t.accent } else { t.line }));
                    let q = [c[0] + 5., c[1] + 5., 30., c[3] - 10.];
                    if let Some(k) = k {
                        o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: *k });
                    }
                    o.extend(render::frame(q[0], q[1], q[2], q[3], 1., t.line));
                    let s = COLORS.iter().find(|x| x.1 == *k).map_or_else(|| picker::color_text(k.unwrap_or(0)), |x| crate::lang::tr(x.0).to_string());
                    self.raw_clipped(o, &s, c[0] + 44., c[1] + c[3] / 2., c[2] - 70., SIZE, t.text);
                    self.areas.push((c, Action::WriterLayout(Am::Pick(i as u8))));
                    self.form_arrow(o, i, c, t);
                }
                Value::Check(b) => {
                    let q = [c[0], c[1] + (c[3] - 16.) / 2., 16., 16.];
                    self.paint_check(o, q, *b, t);
                    if focus {
                        o.extend(render::frame(q[0] - 2., q[1] - 2., 20., 20., 1., t.accent));
                    }
                    self.areas.push(([c[0], c[1], 40., c[3]], Action::WriterLayout(Am::Focus(i as u8))));
                }
                Value::Choose(k, list) => {
                    o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
                    o.extend(render::frame(c[0], c[1], c[2], c[3], 1., if focus { t.accent } else { t.line }));
                    let s = list.get(*k).cloned().unwrap_or_default();
                    // The first is «none»; the rest, styles of the document.
                    let s = if matches!(d.fields[i].0.as_str(), "Basado en" | "Estilo siguiente") && *k > 0 { s } else { crate::lang::tr(&s).to_string() };
                    self.raw_clipped(o, &s, c[0] + 24., c[1] + c[3] / 2., c[2] - 48., SIZE, t.text);
                    for (side, dx, next) in [(0, 0., -1i8), (1, c[2] - 22., 1)] {
                        let b = [c[0] + dx, c[1], 22., c[3]];
                        if inside(b, self.mouse.0, self.mouse.1) {
                            o.push(Command::Rect { x: b[0], y: b[1], w: b[2], h: b[3], color: t.over });
                        }
                        self.label(o, if side == 0 { "‹" } else { "›" }, b[0] + 11., b[1] + b[3] / 2., SIZE + 2., t.muted, true);
                        self.areas.push((b, Action::WriterLayout(Am::Change(i as u8, next))));
                    }
                    self.areas.push(([c[0] + 22., c[1], c[2] - 44., c[3]], Action::WriterLayout(Am::Focus(i as u8))));
                }
            }
            yy += h;
        }
        o.push(Command::EndClip);
        // What is out of sight cannot be pressed.
        for z in &mut self.areas[first..] {
            let end = (z.0[1] + z.0[3]).min(part[1] + part[3]);
            z.0[1] = z.0[1].max(part[1]);
            z.0[3] = end - z.0[1];
        }
        let shown = self.areas.split_off(first);
        self.areas.extend(shown.into_iter().filter(|z| z.0[3] > 2.));
        if fields_height > room {
            let h = (room * room / fields_height).max(16.);
            o.push(Command::Rect { x: x + width - 7., y: part[1] + (room - h) * d.from / (fields_height - room), w: 5., h, color: t.muted });
        }
        yy = part[1] + room;
        if let Some(e) = &d.error {
            self.clipped(o, &crate::lang::message(e), x + 14., yy + 12., width - 28., SIZE, 0xC42B1C);
            yy += 24.;
        }
        let w = self.width("Cancelar", SIZE, false) + 20.;
        self.button(o, "Cancelar", x + width - w - 14., yy + 10., 28., Action::WriterLayout(Am::Cancel), t);
        let w2 = self.width("Aceptar", SIZE, false) + 20.;
        self.button(o, "Aceptar", x + width - w - w2 - 20., yy + 10., 28., Action::WriterLayout(Am::Accept), t);
        self.writer_layout.dialog = Some(d);
    }
    /// The arrow that opens the list of a field.
    fn form_arrow(&mut self, o: &mut Vec<Command>, i: usize, c: Rect, t: &Theme) {
        let b = [c[0] + c[2] - 23., c[1] + 1., 22., c[3] - 2.];
        o.push(Command::Rect { x: b[0], y: b[1], w: b[2], h: b[3], color: if inside(b, self.mouse.0, self.mouse.1) { t.over } else { t.field } });
        let (x, y) = (b[0] + 11., b[1] + b[3] / 2.);
        o.push(Command::Polygon { points: vec![(x - 4., y - 2.), (x + 4., y - 2.), (x, y + 3.)], color: t.muted });
        self.areas.push((b, Action::WriterLayout(Am::Pick(i as u8))));
    }
    fn pick_in_form(&mut self, i: u8) {
        let Some(d) = &mut self.writer_layout.dialog else { return };
        d.focus = i as usize;
        let (kind, text) = match d.fields.get(i as usize) {
            Some((_, Value::Combo(c, k))) => (*k, c.text.clone()),
            Some((_, Value::Color(c))) => (picker::Kind::Color(true), c.map(picker::color_text).unwrap_or_default()),
            _ => return,
        };
        let Some(at) = self.areas.iter().find(|z| matches!(z.1, Action::WriterLayout(Am::Focus(k) | Am::Pick(k)) if k == i)).map(|z| z.0) else { return };
        self.open_picker(kind, picker::Target::Form(i), at, &text);
    }
    /// What was chosen in the list of a field.
    pub(in crate::ui) fn form_picked(&mut self, i: u8, s: &str) {
        if let Some((_, Value::Combo(c, _))) = self.writer_layout.dialog.as_mut().and_then(|d| d.fields.get_mut(i as usize)) {
            *c = TextField::new(s);
        }
    }
    /// Does what the dialog is for; if something is wrong it stays open with the reason.
    fn accept_layout_dialog(&mut self) {
        let Some(d) = self.writer_layout.dialog.take() else { return };
        if d.tab != self.layout_tab() {
            return;
        }
        let r = match &d.para {
            Target::NewStyle | Target::ModifyStyle(..) => self.accept_style(&d),
            Target::Sort => self.accept_table(&d),
            Target::Page(_) | Target::PageBorders | Target::Watermark => self.accept_page(&d),
            Target::StartList => self.accept_start_list(&d),
            Target::Legend(index) => self.accept_caption(&d, *index),
            Target::HyphenOptions => self.accept_hyphen_options(&d),
            Target::TableFormula => self.accept_formula(&d),
            Target::TableProps => self.accept_table_props(&d),
            Target::TableSize(..) => self.accept_table_size(&d),
            Target::Columns(..) | Target::Notes(_) | Target::AnyShape | Target::NamedSections | Target::NamedSection(_) => self.accept_sections(&d),
            Target::NewAutoText(_) | Target::AutoText => self.accept_autotext(&d),
            Target::TableBorders => self.accept_table_borders(&d),
            Target::CellMargins => self.accept_cell_margins(&d),
            Target::Date(..) => self.accept_date(&d),
            Target::Named(..) => self.accept_named(&d),
            Target::Condition(..) => self.accept_condition(&d),
            Target::FramePosition(id) => self.accept_frame_position(&d, *id),
            Target::InsertMany | Target::SortText | Target::GoToPage => self.accept_tool(&d),
            Target::IndexEntry | Target::AlphabeticalIndex => self.accept_index(&d, matches!(d.para, Target::AlphabeticalIndex)),
            Target::Reference(..) => self.accept_reference(&d),
            Target::DocumentLanguage(_) | Target::LinkText(_) => self.accept_check(&d),
            Target::Redact => self.accept_redact(&d),
            Target::Contents(_) => self.accept_contents(&d),
            Target::Sources(..) => self.accept_sources(&d),
            Target::Source(..) => self.accept_source(&d),
            Target::DropCap | Target::LineNumbering | Target::Thesaurus(..) | Target::PictureWatermark => self.accept_typography(&d),
            _ => self.accept_object(&d),
        };
        if let Err(e) = r {
            self.writer_layout.dialog = Some(Dialog { error: Some(e), ..d });
        }
    }
}
