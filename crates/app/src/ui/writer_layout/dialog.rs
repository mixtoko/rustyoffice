//! A small form: text and number fields, boxes to tick and lists to go through.
use super::*;
use document::edit::ShapeKind;

pub(super) enum Value {
    Text(TextField),
    /// Text that may have several lines (Shift+Enter).
    Lines(TextField),
    Check(bool),
    Choose(usize, Vec<String>),
    /// Text with a list of fonts or sizes.
    Combo(TextField, picker::Kind),
    Color(Option<u32>),
}
/// What the dialog is for.
pub(super) enum Target {
    NewStyle,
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
    TabStops(Vec<document::TabStop>),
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
    TableAutoFormat,
    FramePosition(u32),
}
pub(super) struct Dialog {
    pub title: String,
    pub fields: Vec<(String, Value)>,
    pub focus: usize,
    pub para: Target,
    pub error: Option<String>,
    pub tab: u64,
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
        let mut d = Dialog { title: title.into(), fields: fields.into_iter().map(|(a, b)| (a.to_string(), b)).collect(), focus: 0, para, error: None, tab };
        if let Some((_, Value::Text(c) | Value::Lines(c))) = d.fields.first_mut() {
            c.all();
        }
        d
    }
    pub fn text(&self, i: usize) -> String {
        match self.fields.get(i).map(|c| &c.1) {
            Some(Value::Text(c) | Value::Lines(c) | Value::Combo(c, _)) => c.text.clone(),
            _ => String::new(),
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
    pub fn paste(&mut self, s: &str) {
        match self.fields.get_mut(self.focus).map(|c| &mut c.1) {
            Some(Value::Text(c) | Value::Combo(c, _)) => c.insert(&s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(500).collect::<String>()),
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
                if let Some((_, Value::Text(c) | Value::Lines(c) | Value::Combo(c, _))) = d.fields.get_mut(d.focus) {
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
                    Some(Value::Text(c) | Value::Lines(c) | Value::Combo(c, _)) => {
                        c.key(k, m, text);
                    }
                    Some(Value::Choose(..)) if matches!(k, Key::Left | Key::Right | Key::Up | Key::Down) => d.change(i, if matches!(k, Key::Left | Key::Up) { -1 } else { 1 }),
                    Some(Value::Check(_)) if k == Key::Char(' ') => d.change(i, 1),
                    _ => {}
                }
            }
        }
        None
    }
    pub(in crate::ui) fn paint_layout_dialog(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(d) = self.writer_layout.dialog.take() else { return };
        let fields_height: f32 = d.fields.iter().map(|c| if matches!(c.1, Value::Lines(_)) { DIALOG_ROW_H * 3. } else { DIALOG_ROW_H }).sum();
        let height = 52. + fields_height + if d.error.is_some() { 24. } else { 0. } + 46.;
        let (x, y) = (((aw - WIDTH) / 2.).max(2.), ((ah - height) / 3.).max(2.));
        // Nothing else can be touched while it is open.
        self.areas.push(([0., 0., aw, ah], Action::WriterLayout(Am::Nothing)));
        o.push(Command::Overlay { x: x + 2., y: y + 3., w: WIDTH, h: height, color: 0, alpha: 0.18 });
        o.push(Command::Rect { x, y, w: WIDTH, h: height, color: t.bar });
        o.extend(render::frame(x, y, WIDTH, height, 1., t.line));
        self.label(o, &d.title, x + 14., y + 20., SIZE + 1., t.text, false);
        let mut yy = y + 44.;
        let cx = x + 190.;
        let cw = WIDTH - 190. - 14.;
        let face = self.fonts.find("Carlito", false, false);
        for (i, (tag, v)) in d.fields.iter().enumerate() {
            let h = if matches!(v, Value::Lines(_)) { DIALOG_ROW_H * 3. } else { DIALOG_ROW_H };
            self.clipped(o, tag, x + 14., yy + 14., 170., SIZE, t.text);
            let focus = i == d.focus;
            let c = [cx, yy + 2., cw, h - 6.];
            match v {
                Value::Text(k) | Value::Lines(k) | Value::Combo(k, _) => {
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
                    self.clipped(o, &s, c[0] + 24., c[1] + c[3] / 2., c[2] - 48., SIZE, t.text);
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
        if let Some(e) = &d.error {
            self.clipped(o, &crate::lang::message(e), x + 14., yy + 12., WIDTH - 28., SIZE, 0xC42B1C);
            yy += 24.;
        }
        let w = self.width("Cancelar", SIZE, false) + 20.;
        self.button(o, "Cancelar", x + WIDTH - w - 14., yy + 10., 28., Action::WriterLayout(Am::Cancel), t);
        let w2 = self.width("Aceptar", SIZE, false) + 20.;
        self.button(o, "Aceptar", x + WIDTH - w - w2 - 20., yy + 10., 28., Action::WriterLayout(Am::Accept), t);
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
            Target::TabStops(_) => self.accept_tab_stops(&d),
            Target::StartList => self.accept_start_list(&d),
            Target::Legend(index) => self.accept_caption(&d, *index),
            Target::HyphenOptions => self.accept_hyphen_options(&d),
            Target::TableFormula => self.accept_formula(&d),
            Target::TableProps => self.accept_table_props(&d),
            Target::TableAutoFormat => self.accept_autoformat(&d),
            Target::FramePosition(id) => self.accept_frame_position(&d, *id),
            Target::IndexEntry | Target::AlphabeticalIndex => self.accept_index(&d, matches!(d.para, Target::AlphabeticalIndex)),
            Target::DropCap | Target::LineNumbering | Target::Thesaurus(..) | Target::PictureWatermark => self.accept_typography(&d),
            _ => self.accept_object(&d),
        };
        if let Err(e) = r {
            self.writer_layout.dialog = Some(Dialog { error: Some(e), ..d });
        }
    }
}
