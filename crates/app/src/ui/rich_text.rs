//! Format of a part of the text of a cell while it is edited, in the cell and in the input line.
//! A cell with a single format has nothing of this until a part of it is given another.
use super::sheet::{other_size, CellEdit};
use super::*;
use crate::clip::{self, Source};
use ::spreadsheet::clip_table::read_fragment;
use ::spreadsheet::edit::Editor;
use ::spreadsheet::rich::{Piece as Looks, Rich, Typed};
use ::spreadsheet::styles::Font;
use ::spreadsheet::Restyle;
use ooxml::text_edit::TextFormat;
use render::Shape;

/// The letters of the cell being edited.
pub(in crate::ui) struct Editing {
    text: Rich,
    /// Something of its format has been changed.
    changed: bool,
    /// How it was drawn, in the cell and in the line, to know where a click lands.
    drawn: Vec<(FieldId, Vec<Row>)>,
}
struct Row {
    y: f32,
    h: f32,
    ascent: f32,
    begin: usize,
    pieces: Vec<Piece>,
}
struct Piece {
    x: f32,
    /// Bytes from the start of the text.
    range: (usize, usize),
    shape: Arc<Shape>,
    size: f32,
    rise: f32,
    font: Font,
}

/// What an edited cell is left with, if there is something to write besides its text.
pub(super) fn typed(c: &CellEdit) -> Option<Typed> {
    let e = c.rich.as_ref()?;
    if c.field.text.starts_with('=') {
        return None;
    }
    let mut r = e.text.clone();
    r.follow(&c.field.text, c.field.cur);
    (e.changed || r.text() != e.text.text()).then_some(Typed::Rich(r))
}

/// Writes the texts of a replacement; those with several formats change only in their pieces.
#[allow(clippy::type_complexity)]
/// A cell that is replaced: its new text, if it changes, and the pieces of one with several formats.
pub(super) type Replaced = (u32, u32, Option<(String, Option<(Vec<(usize, usize, String)>, String)>)>);
pub(super) fn replaced(e: &mut Editor, l: &mut ::spreadsheet::Workbook, sheet: usize, items: Vec<Replaced>, look: &search::Format) -> Result<(), String> {
    let items = items
        .into_iter()
        .map(|(f, c, t)| {
            let Some((new, pieces)) = t else { return (f, c, None) };
            let rich = pieces.and_then(|(p, shown)| e.rich_replaced(l, sheet, f, c, &shown, &p));
            (f, c, Some(rich.filter(|r| r.text() == new).map_or(Typed::Plain(new), Typed::Rich)))
        })
        .collect();
    e.replace_cells(l, sheet, items, look)
}

fn restyle(c: &letters::Change) -> Option<Restyle> {
    use letters::Change::*;
    Some(match c.clone() {
        Font(f) => Restyle::Font(f),
        Size(t) => Restyle::Size(t),
        Bold(b) => Restyle::Bold(b),
        Italic(b) => Restyle::Italic(b),
        Underline(u, _) => Restyle::Underline(u.is_some()),
        Strike(n) => Restyle::Strike(n > 0),
        Color(c) => Restyle::Color(c),
        Position(p) => Restyle::Position(p),
        Fill(_) | Caps(_) | Spacing(_) | Raise(_) | Hidden(_) | Overline(_) | Language(_) | Stretch(_) | Outline(_) | Shadow(_) | Relief(_) => return None,
    })
}

fn row_at(rows: &[Row], i: usize) -> usize {
    rows.iter().rposition(|r| r.begin <= i).unwrap_or(0)
}
impl Row {
    fn x_of(&self, i: usize) -> f32 {
        let Some(p) = self.pieces.iter().find(|p| i < p.range.1).or(self.pieces.last()) else { return 0. };
        p.x + p.shape.x_of(i.clamp(p.range.0, p.range.1) - p.range.0) * p.size
    }
    fn width(&self) -> f32 {
        self.pieces.last().map_or(0., |p| p.x + p.shape.width * p.size)
    }
}

/// The text in rows, from (0, 0). `zoom`: with its fonts and sizes, as in the cell; without it,
/// as in the input line.
fn rows(fonts: &mut Fonts, r: &Rich, zoom: Option<f32>) -> Vec<Row> {
    let text = r.text();
    let mut v = vec![];
    let (mut begin, mut y) = (0, 0.);
    let place = |fonts: &mut Fonts, f: &Font| match zoom {
        Some(z) => (fonts.find(&f.name, f.bold, f.italic), (f.size * 96. / 72. * z).clamp(6., 200.)),
        None => (fonts.find("Carlito", f.bold, f.italic), SIZE),
    };
    for line in text.split('\n') {
        let end = begin + line.len();
        let (mut pieces, mut x) = (vec![], 0.);
        let (face, size) = place(fonts, &r.font_at(begin, begin));
        let (mut h, mut ascent) = (face.height() * size, (face.ascent + face.line_gap) * size);
        for (a, b, f) in r.parts() {
            let (a, b) = (a.max(begin), b.min(end));
            if a >= b {
                continue;
            }
            let (face, full) = place(fonts, f);
            let shape = fonts.shape_text(&face, &text[a..b]);
            let (size, rise) = match f.position {
                0 => (full, 0.),
                p => (full * 0.65, full * if p > 0 { 0.33 } else { -0.13 }),
            };
            // The first ones count for the empty line and not here.
            if pieces.is_empty() {
                (h, ascent) = (0., 0.);
            }
            h = h.max(face.height() * full);
            ascent = ascent.max((face.ascent + face.line_gap) * full);
            let w = shape.width * size;
            pieces.push(Piece { x, range: (a, b), shape, size, rise, font: f.clone() });
            x += w;
        }
        v.push(Row { y, h, ascent, begin, pieces });
        y += h;
        begin = end + 1;
    }
    v
}

/// The text of the clipboard with what its HTML says of its letters: only when it is the same text, and
/// it says something of them.
fn pieces_of(text: Option<&str>, c: &mut dyn Source) -> Option<(String, Vec<(usize, Looks)>)> {
    let (t, v) = c.html().and_then(|h| clip::guarded(|| read_fragment(&h)))?;
    let bare = |s: &str| s.chars().filter(|c| !c.is_whitespace() && *c != '\u{a0}').collect::<String>();
    (!t.is_empty() && v.iter().any(|x| x.1 != Default::default()) && bare(text?) == bare(&t)).then_some((t, v))
}
/// What a piece says of its letters, for the text of a shape.
fn looks_of_piece(p: Looks) -> Vec<TextFormat> {
    let mut v = vec![];
    for (m, f) in p.marks.into_iter().zip([TextFormat::Bold, TextFormat::Italic, TextFormat::Underline, TextFormat::Strike]) {
        v.extend(m.map(f));
    }
    // Black is that of any page: it stays as the text of the shape is.
    v.extend(p.color.filter(|c| *c != 0).map(|c| TextFormat::Color(Some(c))));
    v.extend(p.font.map(TextFormat::Font));
    v.extend(p.size.filter(|s| (1. ..=409.).contains(s)).map(TextFormat::Size));
    v.extend(p.position.map(|k| TextFormat::Baseline([-25, 0, 30][(k.signum() + 1) as usize])));
    v
}

impl App {
    fn cell_edit(&mut self) -> Option<&mut CellEdit> {
        self.tabs.get_mut(self.current)?.cell.as_mut()
    }
    /// A text that can have parts is being edited.
    pub(super) fn editing_letters(&self) -> bool {
        self.tabs.get(self.current).is_some_and(|p| p.cell.as_ref().is_some_and(|c| !c.field.text.starts_with('=')) && matches!(&p.view, View::Sheet(v) if !v.workbook.csv))
    }
    /// Takes the formats of the cell whose edit starts.
    pub(super) fn start_letters(&mut self) {
        let Some(p) = self.tabs.get_mut(self.current) else { return };
        let (View::Sheet(v), Some(e), Some(c)) = (&p.view, &mut p.editor, &mut p.cell) else { return };
        if let Some(text) = e.rich(&v.workbook, c.sheet, c.pos.0, c.pos.1, &c.field.text) {
            c.rich = Some(Box::new(Editing { text, changed: false, drawn: vec![] }));
        }
    }
    /// The letters go after the text that has just been typed.
    pub(super) fn follow_letters(&mut self) {
        let Some(c) = self.cell_edit() else { return };
        if c.field.text.starts_with('=') {
            c.rich = None;
        }
        if let Some(r) = &mut c.rich {
            r.changed |= r.text.text() != c.field.text;
            r.text.follow(&c.field.text, c.field.cur);
        }
    }
    /// The letters of the cell being edited, up to date, to change them.
    fn letters_mut(&mut self) -> Option<(&mut Editing, (usize, usize))> {
        if !self.editing_letters() {
            return None;
        }
        self.follow_letters();
        let p = self.tabs.get_mut(self.current)?;
        let (View::Sheet(v), Some(e), Some(c)) = (&p.view, &mut p.editor, &mut p.cell) else { return None };
        if c.rich.is_none() {
            let base = e.cell_letters(&v.workbook, c.sheet, c.pos.0, c.pos.1).ok()?;
            c.rich = Some(Box::new(Editing { text: Rich::new(&c.field.text, base), changed: false, drawn: vec![] }));
        }
        Some((c.rich.as_mut()?, c.field.range()))
    }
    fn format_part(&mut self, v: &[Restyle]) -> bool {
        let Some((e, (a, b))) = self.letters_mut() else { return false };
        e.text.format(a, b, v);
        e.changed = true;
        self.tabs[self.current].note = None;
        true
    }
    /// The font at the cursor of the cell being edited, or that of the active cell.
    fn cell_font(&self) -> Option<Font> {
        let p = self.tabs.get(self.current)?;
        let View::Sheet(v) = &p.view else { return None };
        if let Some(c) = &p.cell {
            if let Some(e) = &c.rich {
                let (a, b) = c.field.range();
                return Some(e.text.font_at(a, b));
            }
        }
        let (f, c) = p.cell.as_ref().map(|c| c.pos).or_else(|| v.selection().map(|s| s.1))?;
        let h = v.workbook.sheets.get(p.cell.as_ref().map_or(v.idx, |c| c.sheet))?;
        Some(v.workbook.styles.font(v.workbook.styles.style(h.style(f, c))).clone())
    }
    /// What the bar shows of the letters at the cursor.
    pub(super) fn show_letters(&self, a: &mut bar::Appearance) {
        if self.tabs.get(self.current).and_then(|p| p.cell.as_ref()).is_none_or(|c| c.rich.is_none()) {
            return;
        }
        let Some(f) = self.cell_font() else { return };
        (a.font, a.size, a.bold, a.italic, a.underline, a.strike, a.position, a.color) = (f.name, f.size, f.bold, f.italic, f.underline, f.strike, f.position, f.color);
    }
    /// An order about letters while a cell is edited: for what is selected, or what is typed next.
    /// Returns whether it was.
    pub(super) fn letters_cmd(&mut self, a: Action) -> bool {
        if !self.editing_letters() {
            return false;
        }
        let Some(f) = self.cell_font() else { return false };
        let what = match a {
            Action::Bold => Restyle::Bold(!f.bold),
            Action::Italic => Restyle::Italic(!f.italic),
            Action::Underline => Restyle::Underline(!f.underline),
            Action::Strike => Restyle::Strike(!f.strike),
            Action::Size(d) => Restyle::Size(other_size(f.size, d)),
            Action::SetSize(i) => Restyle::Size(i as f32 / 10.),
            Action::Font(n) => Restyle::Font(n.into()),
            Action::Color(false, c) => Restyle::Color(c),
            Action::Letters(letters::Op::Position(p)) => Restyle::Position(if f.position == p { 0 } else { p }),
            Action::ClearFormat => Restyle::Clear,
            _ => return false,
        };
        self.format_part(&[what])
    }
    /// The keys of those orders, and what copying takes besides the text.
    pub(super) fn letters_key(&mut self, k: Key, m: Mods) -> bool {
        if !m.ctrl {
            return false;
        }
        if matches!(k, Key::Char('c' | 'x')) && !m.shift && !m.alt {
            self.offer_letters();
            return false;
        }
        const FORMAT: Action = Action::Dialog(dialog::Act::Open(dialog::Open::Format));
        match self.key_document(k, m) {
            Some(FORMAT) if self.editing_letters() => {
                self.letters_op(letters::Op::Dialog);
                true
            }
            Some(a) => self.letters_cmd(a),
            None => false,
        }
    }
    fn offer_letters(&mut self) {
        let Some(c) = self.cell_edit() else { return };
        let ((a, b), Some(e)) = (c.field.range(), &c.rich) else { return };
        let part = e.text.slice(a, b);
        if a < b && !part.is_plain() {
            let html = format!("<meta charset=\"utf-8\">{}", part.html());
            self.offer(clip::Ready(clip::HTML, Arc::new(html.into_bytes())));
        }
    }
    /// The same into the text of a shape that is being written, in a slide or over the cells.
    pub(super) fn paste_pieces(&mut self, text: Option<&str>, c: &mut dyn Source) -> bool {
        let in_sheet = self.writes_in_shape();
        let in_slide = !in_sheet && self.slides().is_some_and(|v| v.text.is_some() && v.notes_field.is_none());
        if self.values_only || !(in_sheet || in_slide) || !self.nothing_over() || self.focus.is_some() || !c.has(clip::HTML) {
            return false;
        }
        // What was copied here has more than its letters.
        let Some(said) = text else { return false };
        if if in_sheet { self.own_text_copy(said).is_some() } else { self.own_slide_text(said) } {
            return false;
        }
        let Some((t, v)) = pieces_of(text, c) else { return false };
        let v: Vec<(usize, Vec<TextFormat>)> = v.into_iter().map(|(i, p)| (i, looks_of_piece(p))).collect();
        if in_sheet {
            self.on_writing(|w| w.write_pieces(&t, &v));
        } else {
            self.in_text(|e, i, x| {
                let (a, b) = x.range();
                e.text(i, x.shape, x.body, false, |tree, tx, pre| ooxml::text_edit::write_pieces(tree, tx, a, b, &t, &v, pre))
            });
        }
        true
    }
    /// Text with formats from this or another program, into the cell being edited.
    pub(super) fn paste_letters(&mut self, text: Option<&str>, c: &mut dyn Source) -> bool {
        if text.is_none() || self.values_only || !self.editing_letters() || !self.nothing_over() || self.focus.is_some() || !c.has(clip::HTML) {
            return false;
        }
        let Some((t, v)) = pieces_of(text, c).filter(|x| x.0.len() <= 32_767) else { return false };
        let p = &mut self.tabs[self.current];
        let (View::Sheet(w), Some(e), Some(cell)) = (&p.view, &mut p.editor, &p.cell) else { return false };
        let Ok(base) = e.cell_letters(&w.workbook, cell.sheet, cell.pos.0, cell.pos.1) else { return false };
        let new = Rich::with_pieces(&t, &v, base);
        let Some((e, (a, b))) = self.letters_mut() else { return false };
        e.text.splice_rich(a, b, &new);
        e.changed = true;
        if let Some(c) = self.cell_edit() {
            c.field.insert(&t);
            c.arrowhead = None;
        }
        self.follow_letters();
        self.mark();
        true
    }
    /// For the Character dialog and the menu of the bar.
    pub(super) fn cell_letters(&self) -> Option<letters::Letters> {
        if let Some(l) = self.chosen_shape_letters() {
            return Some(l);
        }
        let f = self.cell_font()?;
        Some(letters::Letters {
            font: f.name,
            size: f.size,
            bold: f.bold,
            italic: f.italic,
            underline: f.underline.then_some(document::Underline::Simple),
            underline_color: None,
            overline: None,
            strike: f.strike as u8,
            color: f.color,
            fill: None,
            position: f.position,
            caps: 0,
            spacing: 0.,
            raise: None,
            hidden: None,
            fx: None,
        lang: None,
        })
    }
    pub(super) fn change_cell_letters(&mut self, v: &[letters::Change]) {
        if self.change_shape_letters(v) {
            return;
        }
        let v: Vec<Restyle> = v.iter().filter_map(restyle).collect();
        if !v.is_empty() && !self.format_part(&v) && self.confirm_cell(0, 0) {
            self.stylize(&|_, _, _| v.clone());
        }
    }
    /// What the rest of the applications do in another way.
    pub(super) fn sheet_letters_op(&mut self, a: letters::Op) -> bool {
        use letters::Op;
        if !matches!(self.view(), Some(View::Sheet(_))) {
            return false;
        }
        match a {
            Op::Position(_) if self.letters_cmd(Action::Letters(a)) => {}
            Op::Position(_) => return false,
            Op::Dialog if self.editing_letters() || self.chosen_shape_letters().is_some() => return false,
            Op::Dialog => self.dialog_action(dialog::Act::Open(dialog::Open::Format)),
            Op::Menu => {
                let (Some(now), Some(c)) = (self.cell_letters(), self.areas.iter().find(|z| z.1 == Action::Letters(Op::Menu)).map(|z| z.0)) else { return true };
                let v = letters_options(&now, true);
                self.open_menu(c[0], c[1] + c[3] + 1., v);
            }
            _ => {}
        }
        true
    }
    /// Right click on the text being edited.
    pub(super) fn letters_context(&mut self, x: f32, y: f32) -> bool {
        if !self.editing_letters() || !matches!(self.area(x, y), Some(Action::TextField(FieldId::Cell | FieldId::Formula))) {
            return false;
        }
        let Some(now) = self.cell_letters() else { return false };
        let selected = self.cell_edit().is_some_and(|c| !c.field.selected().is_empty());
        let mut v = super::habits::of_a_field(selected);
        v.push(rule());
        v.extend(letters_options(&now, false));
        self.open_menu(x, y, v);
        true
    }

    pub(super) fn rich_byte_at(&self, which: FieldId, x: f32, y: f32) -> Option<usize> {
        let c = self.tabs.get(self.current)?.cell.as_ref()?;
        let rows = &c.rich.as_ref()?.drawn.iter().find(|d| d.0 == which)?.1;
        let r = rows.iter().rfind(|r| r.y <= y).or(rows.first())?;
        let Some(p) = r.pieces.iter().find(|p| x < p.x + p.shape.width * p.size).or(r.pieces.last()) else { return Some(r.begin) };
        Some((p.range.0 + p.shape.byte_at((x - p.x) / p.size)).min(p.range.1))
    }
    /// Draws the rows in their box, with the selection and the cursor.
    fn paint_letter_rows(&mut self, o: &mut Vec<Command>, which: FieldId, bbox: Rect, mut rows: Vec<Row>, t: &Theme) {
        let [x, y, w, h] = bbox;
        let Some(field) = self.cell_edit().map(|c| c.field.clone()) else { return };
        let lc = row_at(&rows, field.cur);
        let (xc, total) = (rows[lc].x_of(field.cur), rows.last().map_or(0., |r| r.y + r.h));
        let dx = (xc - w + 4.).max(0.);
        let y0 = if rows.len() == 1 { y + (h - total) / 2. } else { y + 1. - (rows[lc].y + rows[lc].h - h + 2.).max(0.) };
        for r in &mut rows {
            r.y += y0;
            r.pieces.iter_mut().for_each(|p| p.x += x - dx);
        }
        o.push(Command::Clip { x: x - 1., y, w: w + 2., h });
        let (a, b) = field.range();
        if a != b {
            let (la, lb) = (row_at(&rows, a), row_at(&rows, b));
            for (l, r) in rows.iter().enumerate().take(lb + 1).skip(la) {
                let left = x - dx;
                let p = if l == la && !r.pieces.is_empty() { r.x_of(a) } else { left };
                let q = if l == lb && !r.pieces.is_empty() { r.x_of(b) } else if l == lb { left } else { r.width().max(left) + r.h * 0.25 };
                o.push(Command::Overlay { x: p, y: r.y, w: (q - p).max(0.), h: r.h, color: t.accent, alpha: 0.3 });
            }
        }
        for r in rows.iter().filter(|r| r.y < y + h && r.y + r.h > y) {
            for p in &r.pieces {
                let color = p.font.color.filter(|c| *c != 0).unwrap_or(t.text);
                let base = r.y + r.ascent - p.rise;
                o.push(Command::Text { x: p.x, y: base, size: p.size, color, shape: p.shape.clone(), rotation: 0. });
                let g = (p.size / 16.).max(1.);
                for (on, y) in [(p.font.underline, base + p.size * 0.12), (p.font.strike, base - p.size * 0.26)] {
                    if on {
                        o.push(Command::Rect { x: p.x, y, w: p.shape.width * p.size, h: g, color });
                    }
                }
            }
        }
        let r = &rows[lc];
        let xc = if r.pieces.is_empty() { x } else { r.x_of(field.cur) };
        o.push(Command::Rect { x: xc, y: r.y, w: 1.3, h: r.h, color: t.text });
        o.push(Command::EndClip);
        self.compose.field = Some([xc.clamp(x, x + w), r.y, 1.3, r.h]);
        super::access::field(bbox, &field.text);
        let face = self.fonts.find("Carlito", false, false);
        self.drawn_fields.push((which, bar::DrawnField { bbox, dx, y0, step: r.h, size: SIZE, face, wrap: vec![], rich: None }));
        if let Some(e) = self.cell_edit().and_then(|c| c.rich.as_mut()) {
            e.drawn.retain(|d| d.0 != which);
            e.drawn.push((which, rows));
        }
    }
    /// The cell being edited, over the sheet. `b`: its place; `z`: that of the cells.
    pub(super) fn paint_rich_cell(&mut self, o: &mut Vec<Command>, b: Rect, z: Rect, zoom: f32, t: &Theme) {
        self.follow_letters();
        let Some(e) = self.tabs.get(self.current).and_then(|p| p.cell.as_ref()).and_then(|c| c.rich.as_ref()) else { return };
        let rows = rows(&mut self.fonts, &e.text, Some(zoom));
        let width = rows.iter().map(Row::width).fold(0f32, f32::max) + 12.;
        let height = rows.last().map_or(0., |r| r.y + r.h) + 4.;
        let w = b[2].max(width).min(z[0] + z[2] - b[0]).max(30.);
        let h = b[3].max(height).min((z[1] + z[3] - b[1]).max(16.));
        o.push(Command::Clip { x: z[0] - 2., y: z[1] - 2., w: z[2] + 2., h: z[3] + 2. });
        o.push(Command::Rect { x: b[0], y: b[1], w, h, color: t.field });
        self.paint_letter_rows(o, FieldId::Cell, [b[0] + 4., b[1], w - 8., h], rows, t);
        o.extend(render::frame(b[0] - 1., b[1] - 1., w + 1., h + 1., 2., t.accent));
        o.push(Command::EndClip);
        self.areas.push(([b[0], b[1], w, h], Action::TextField(FieldId::Cell)));
    }
    /// The same in the input line. `false` if the cell has a single format.
    pub(super) fn paint_rich_line(&mut self, o: &mut Vec<Command>, bbox: Rect, t: &Theme) -> bool {
        self.follow_letters();
        let Some(e) = self.tabs.get(self.current).and_then(|p| p.cell.as_ref()).and_then(|c| c.rich.as_ref()) else { return false };
        let rows = rows(&mut self.fonts, &e.text, None);
        self.paint_letter_rows(o, FieldId::Formula, bbox, rows, t);
        true
    }
}

/// The menu about letters: from the bar, or with a right click on the text being edited.
fn letters_options(now: &letters::Letters, bar: bool) -> Vec<bar::Choice> {
    use letters::Op;
    let mark = |on: bool, s: &str| format!("{}{}", if on { "✓ " } else { "     " }, crate::lang::tr(s));
    let mut v = vec![];
    if !bar {
        v.extend([op(mark(now.bold, "Negrita"), "", Action::Bold), op(mark(now.italic, "Cursiva"), "", Action::Italic), op(mark(now.underline.is_some(), "Subrayado"), "", Action::Underline)]);
    }
    v.extend([
        op(mark(now.strike > 0, "Tachado"), "", Action::Strike),
        op(mark(now.position > 0, "Superíndice"), "", Action::Letters(Op::Position(1))),
        op(mark(now.position < 0, "Subíndice"), "", Action::Letters(Op::Position(-1))),
        rule(),
        op(mark(false, "Quitar formato"), "", Action::ClearFormat),
        op(mark(false, "Carácter…"), "", Action::Letters(Op::Dialog)),
    ]);
    v
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;
    use crate::clip::{Memory, Offer, Ready};

    fn sheet() -> Bench {
        let mut b = Bench::new();
        b.action(Action::New);
        b
    }
    fn typing(b: &mut Bench, t: &str) {
        for c in t.chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
    }
    fn select(b: &mut Bench, a: usize, z: usize) {
        let f = &mut b.app.cell_edit().unwrap().field;
        f.set(a, false);
        f.set(z, true);
    }
    /// Each part of A1 with the marks of its letters.
    fn seen(b: &mut Bench) -> String {
        let v = b.app.sheet_view().unwrap();
        let h = v.sheet().unwrap();
        let x = h.cell(0, 0).unwrap();
        let t = v.workbook.edit_text(&h, 0, 0);
        let Some(r) = v.workbook.rich_runs(x) else { return t };
        let mut o = t[..r[0].begin].to_string();
        for (i, k) in r.iter().enumerate() {
            let s = &t[k.begin..r.get(i + 1).map_or(t.len(), |x| x.begin)];
            let marks: String = [(k.font.bold, 'b'), (k.font.italic, 'i'), (k.font.strike, 's'), (k.font.position > 0, '^'), (k.font.position < 0, '_'), (k.font.color == Some(0xFF0000), 'r')].iter().filter(|m| m.0).map(|m| m.1).collect();
            o += &if marks.is_empty() { s.to_string() } else { format!("[{marks}:{s}]") };
        }
        o
    }

    #[test]
    fn formats_a_part_while_editing() {
        let mut b = sheet();
        typing(&mut b, "agua H2O");
        select(&mut b, 0, 4);
        b.action(Action::Bold);
        assert!(b.app.is_editing() && b.app.appearance().unwrap().bold);
        select(&mut b, 6, 7);
        b.app.key(Key::Char('B'), Mods { ctrl: true, shift: true, ..Default::default() }, Some("B"));
        b.app.make(Action::Color(false, Some(0xFF0000)));
        // What is typed inside goes on the same way.
        b.app.cell_edit().unwrap().field.set(2, false);
        typing(&mut b, "x");
        b.key(Key::Enter, false);
        assert_eq!(seen(&mut b), "[b:agxua] H[_r:2]O");
        let v = b.app.sheet_view().unwrap();
        assert_eq!(v.sheet().unwrap().style(0, 0), 0, "the cell itself has not changed");
        // Undone in one step, and done again.
        b.action(Action::Undo);
        assert!(b.app.sheet_view().unwrap().sheet().unwrap().cell(0, 0).is_none());
        b.action(Action::Redo);
        assert_eq!(seen(&mut b), "[b:agxua] H[_r:2]O");
        // Edited again, it is shown with its formats and a click finds its letter.
        b.key(Key::Up, false);
        b.key(Key::F2, false);
        for which in [FieldId::Cell, FieldId::Formula] {
            let e = b.app.cell_edit().unwrap().rich.as_ref().unwrap();
            let r = &e.drawn.iter().find(|d| d.0 == which).unwrap().1[0];
            assert_eq!(r.pieces.len(), 4);
            let (x, y) = (r.x_of(3), r.y + 3.);
            assert_eq!(b.app.rich_byte_at(which, x + 0.1, y), Some(3));
            b.click(x + 0.1, y);
            assert_eq!(b.app.cell_edit().unwrap().field.cur, 3);
        }
        // Left as it was, nothing is written.
        let version = b.app.tabs[0].editor.as_ref().unwrap().version();
        b.key(Key::Enter, false);
        assert_eq!(b.app.tabs[0].editor.as_ref().unwrap().version(), version);
        // Without format, plain text; and chosen before typing.
        b.key(Key::Up, false);
        b.key(Key::F2, false);
        b.key(Key::Char('a'), true);
        b.app.make(Action::ClearFormat);
        b.key(Key::End, false);
        b.app.make(Action::Strike);
        typing(&mut b, "!?");
        b.key(Key::Enter, false);
        assert_eq!(seen(&mut b), "agxua H2O[s:!?]");
    }

    #[test]
    fn whole_text_formula_and_dialog() {
        let mut b = sheet();
        typing(&mut b, "todo");
        b.key(Key::Char('a'), true);
        b.app.key(Key::Char('1'), Mods { ctrl: true, ..Default::default() }, Some("1"));
        b.paint();
        assert!(b.app.dialog.is_some());
        b.app.make(Action::Dialog(dialog::Act::Toggle(71)));
        b.app.make(Action::Dialog(dialog::Act::Choose(75, 1)));
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none() && b.app.is_editing());
        b.key(Key::Enter, false);
        assert_eq!(seen(&mut b), "todo");
        b.key(Key::Up, false);
        let a = b.app.appearance().unwrap();
        assert!(a.italic && a.position == 1, "all the text alike is a format of the cell");
        // In a formula there are no parts: the format is of the cell.
        typing(&mut b, "=1+1");
        b.app.make(Action::Bold);
        assert!(!b.app.is_editing() && b.app.appearance().unwrap().bold);
        // The cell too can be raised, with the menu of the bar.
        b.app.make(Action::Letters(letters::Op::Position(1)));
        assert_eq!(b.app.appearance().unwrap().position, 0);
        typing(&mut b, "x");
        b.action(Action::Letters(letters::Op::Menu));
        assert!(b.app.menu.is_some());
    }

    #[test]
    fn copies_pastes_and_replaces_with_format() {
        let mut b = sheet();
        typing(&mut b, "uno dos uno");
        select(&mut b, 0, 3);
        b.app.make(Action::Italic);
        select(&mut b, 0, 5);
        let Some(WindowCommand::Copy(s)) = b.key(Key::Char('c'), true) else { panic!() };
        let o = Offer::new(s, b.app.take_extra());
        assert!(o.html().unwrap().contains("<i>uno</i>"));
        b.key(Key::End, false);
        b.app.paste_from(&mut Memory(Some(o)));
        b.key(Key::Enter, false);
        assert_eq!(seen(&mut b), "[i:uno] dos uno[i:uno] d");
        b.app.query = Some(TextField::new("uno"));
        b.app.replacement = Some(TextField::new("cuatro"));
        b.app.find_again();
        b.app.replace(true);
        assert_eq!(seen(&mut b), "[i:cuatro] dos cuatro[i:cuatro] d");
        b.app.close_search();
        // From another program, and without its formats.
        b.key(Key::Home, true);
        typing(&mut b, "a ");
        let html = "<p>b <b>c</b></p>";
        let offer = || Memory(Some(Offer::new("b c".into(), Some(Arc::new(Ready(clip::HTML, Arc::new(html.as_bytes().to_vec())))))));
        b.app.paste_from(&mut offer());
        b.app.values_only = true;
        b.app.paste_from(&mut offer());
        b.key(Key::Enter, false);
        assert_eq!(seen(&mut b), "a b [b:cb c]");
    }
}
