//! Writing where it is seen: the titles of a chart, in the four programs, and the notes of a sheet
//! that are always in view. The field is over the thing while it is written, and whatever is done
//! elsewhere leaves it, which is one step.
use ooxml::light_sort::LightSort as _;
use super::dialog::ChartPlace;
use super::*;
use render::Face;
use render::charts::{titles_under, TitleAt, Which};

/// How wide a note is, without its margins.
const NOTE: f32 = 200.;
/// Around the text.
const EDGE: f32 = 8.;
/// Longer lines than this are not cut in pieces to be seen.
const MOST_WRAPPED: usize = 20_000;
/// Most steps that can be undone in it.
const MOST_STEPS: usize = 200;

enum What {
    Title {
        place: ChartPlace,
        /// The size of the chart when it was found, for another one.
        of: (f32, f32),
        at: TitleAt,
        back: u32,
    },
    Note(usize, (u32, u32)),
}
struct Seen {
    area: Rect,
    /// The pieces of `text`, which may not be any more the one of the field.
    lines: Vec<(usize, usize)>,
    text: String,
    /// How wide a line can be, in ems.
    width: f32,
    face: Arc<Face>,
    size: f32,
    step: f32,
    centred: bool,
}
pub(super) struct InPlace {
    tab: u64,
    what: What,
    pub field: TextField,
    before: String,
    /// Where the cursor goes as soon as it is known where the letters are.
    click: Option<(f32, f32)>,
    seen: Option<Seen>,
    /// The field as it was before each step, and before each one undone.
    back: Vec<TextField>,
    again: Vec<TextField>,
    /// The last one known: its text changes from more than one place.
    last: TextField,
    /// What is typed goes with the last step.
    typing: bool,
}
impl InPlace {
    /// Another step if the text has changed. `typed`: letters in a row are only one.
    fn step(&mut self, typed: bool) {
        if self.field.text != self.last.text {
            if !(typed && self.typing) {
                self.back.push(self.last.clone());
                let more = self.back.len().saturating_sub(MOST_STEPS);
                self.back.drain(..more);
            }
            self.again.clear();
            self.typing = typed;
        } else if self.field.cur != self.last.cur {
            self.typing = false;
        }
        self.last = self.field.clone();
    }
    fn undo(&mut self, again: bool) {
        self.step(false);
        let (from, to) = if again { (&mut self.again, &mut self.back) } else { (&mut self.back, &mut self.again) };
        let Some(was) = from.pop() else { return };
        to.push(std::mem::replace(&mut self.field, was));
        self.field.set(self.field.cur, false);
        (self.last, self.typing) = (self.field.clone(), false);
    }
    /// What it will say, if it is something else.
    fn written(&self) -> Option<&str> {
        let s = self.field.text.trim_end();
        (s != self.before.trim_end()).then_some(s)
    }
}
/// What is being written over a sheet, for a copy of its workbook.
pub(super) struct OverSheet {
    what: Over,
    pub text: String,
}
enum Over {
    Title(usize, ::spreadsheet::ChartAt, Which),
    Note(usize, (u32, u32)),
}
impl OverSheet {
    pub(super) fn put(&self, e: &mut ::spreadsheet::edit::Editor, l: &mut Workbook) -> Result<(), String> {
        if e.is_csv() {
            return Err(String::new());
        }
        match self.what {
            Over::Title(sheet, at, which) => {
                let g = l.sheets.get(sheet).and_then(|h| h.chart(at)).ok_or_else(String::new)?;
                let mut g = l.refreshed_chart(g, sheet);
                which.set(&mut g, &self.text);
                e.set_chart(l, sheet, at, &g)
            }
            Over::Note(sheet, cell) => e.set_comment(l, sheet, cell, (!self.text.trim().is_empty()).then(|| self.text.clone())),
        }
    }
}

/// The pieces of a text that fit in a width, in ems.
fn wrapped(s: &str, width: f32, shape: &mut dyn FnMut(&str) -> Arc<render::Shape>) -> Vec<(usize, usize)> {
    let mut v = vec![];
    let mut from = 0;
    for l in s.split('\n') {
        let end = from + l.len();
        let mut start = from;
        if l.len() <= MOST_WRAPPED {
            let mut wide: Vec<(usize, f32)> = shape(l).glyphs.iter().map(|g| (g.byte as usize, g.advance)).collect();
            wide.light_sort_by_key(|x| x.0);
            let (mut x, mut space) = (0., None::<(usize, f32)>);
            for (b, w) in wide {
                let at = from + b;
                let blank = l[b..].starts_with(char::is_whitespace);
                if x + w > width && !blank && at > start {
                    let (cut, before) = space.filter(|p| p.0 > start).unwrap_or((at, x));
                    v.push((start, cut));
                    (start, x, space) = (cut, x - before, None);
                }
                x += w;
                if blank {
                    space = Some((at + l[b..].chars().next().map_or(1, char::len_utf8), x));
                }
            }
        }
        v.push((start, end));
        from = end + 1;
    }
    v
}

impl App {
    fn this_tab(&self) -> Option<u64> {
        self.tabs.get(self.current).map(|p| p.id)
    }
    /// The chart where it is in the window, and what a point measures there.
    pub(super) fn chart_on_screen(&mut self, place: ChartPlace) -> Option<(Rect, f32)> {
        let near = self.selected_object_id();
        match (place, self.tabs.get_mut(self.current).map(|p| &mut p.view)?) {
            (ChartPlace::Sheet { sheet, object, member }, View::Sheet(v)) if v.idx == sheet => v.chart_box(::spreadsheet::ChartAt { object, member }),
            (ChartPlace::Word(Some(id)), View::Word(v)) if near == Some(id) => {
                let o = v.find_object(id, 0).filter(|o| o.turn == 0. && o.bbox[2] > 0.)?;
                let b = v.to_screen(o.page_idx, o.bbox);
                Some((b, b[2] / o.bbox[2]))
            }
            (ChartPlace::Slide(i, Some(id)), View::Slides(v)) if v.current == i => {
                let b = v.shape(id).filter(|f| f.rotation == 0.)?.bbox;
                let (x, y) = v.to_screen(None, (b[0], b[1]));
                let k = v.position.k;
                Some(([x, y, b[2] * k, b[3] * k], k))
            }
            _ => None,
        }
    }
    /// What the field buttons of a pivot chart leave between its top and its title.
    pub(super) fn title_room(&self, place: ChartPlace, g: &ooxml::chart::Chart) -> f32 {
        match (place, self.tabs.get(self.current).map(|p| &p.view)) {
            (ChartPlace::Sheet { object, member: None, .. }, Some(View::Sheet(v))) => v.buttons_room(g, object),
            _ => 0.,
        }
    }
    /// A double click on a title of a chart, in the window: `true` if it is being written, or cannot be.
    pub(super) fn write_title_at(&mut self, place: ChartPlace, (x, y): (f32, f32)) -> bool {
        if !self.can_edit() {
            return false;
        }
        let Some((b, unit)) = self.chart_on_screen(place).filter(|(b, _)| inside(*b, x, y)) else { return false };
        // The one of the sheet is drawn with what its cells say.
        let Some(g) = self.chart_of(place) else { return false };
        let drawn = self.sheet_view().map(|v| v.workbook.drawn_chart(&g, v.idx)).unwrap_or_else(|| g.clone());
        let room = self.title_room(place, &g);
        let found = titles_under(&drawn, (b[2], b[3]), unit, room, &mut self.fonts).into_iter().find(|t| {
            let [p, q, w, h] = t.area;
            inside([b[0] + p - 4., b[1] + q - 4., w + 8., h + 8.], x, y)
        });
        let Some(at) = found else { return false };
        if let (ChartPlace::Sheet { .. }, Some(h)) = (place, self.sheet_view().and_then(|v| v.sheet())) {
            if h.forbids(::spreadsheet::protection::Permission::Objects) {
                self.warn("La hoja está protegida");
                return true;
            }
        }
        let back = if let ooxml::chart::AxisLine::Color(c) = g.area.fill { c } else { 0xFFFFFF };
        let before = at.which.text(&g).to_string();
        self.write_in_place(What::Title { place, of: (b[2], b[3]), at, back }, before, Some((x, y)))
    }
    /// Writes in the note of a cell, if it is one of those in view.
    pub(super) fn write_note(&mut self, sheet: usize, cell: (u32, u32), click: Option<(f32, f32)>) -> bool {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return false;
        }
        let Some(h) = self.sheet_view().filter(|v| v.idx == sheet).and_then(|v| v.sheet()) else { return false };
        // One with answers is not a single text.
        let Some(before) = h.comments.get(&cell).filter(|_| h.visible_notes.contains(&cell) && !h.threads.contains_key(&cell)).cloned() else { return false };
        if h.forbids(::spreadsheet::protection::Permission::Objects) {
            self.warn("La hoja está protegida");
            return false;
        }
        self.write_in_place(What::Note(sheet, cell), before, click)
    }
    fn write_in_place(&mut self, what: What, before: String, click: Option<(f32, f32)>) -> bool {
        let Some(tab) = self.this_tab() else { return false };
        self.leave_in_place();
        self.focus = None;
        self.dnd = Drag::No;
        self.in_place = Some(InPlace { tab, what, field: TextField::new(&before), last: TextField::new(&before), before, click, seen: None, back: vec![], again: vec![], typing: false });
        true
    }
    /// What was written stays, as one step.
    pub(super) fn leave_in_place(&mut self) {
        let Some(p) = self.in_place.take() else { return };
        let Some(s) = p.written().map(str::to_string) else { return };
        // Closed, there is nowhere to put it.
        let Some(tab) = self.tabs.iter().position(|t| t.id == p.tab) else { return };
        let current = std::mem::replace(&mut self.current, tab);
        let same = match p.what {
            What::Title { place, at, .. } => match self.chart_of(place).filter(|g| at.which.text(g) == p.before) {
                Some(mut g) => {
                    at.which.set(&mut g, &s);
                    // If it cannot be, it is said there why.
                    self.put_chart(place, &g, None);
                    true
                }
                None => false,
            },
            What::Note(sheet, cell) => {
                let same = self.sheet_view().and_then(|v| v.workbook.sheets.get(sheet)).and_then(|h| h.comments.get(&cell)) == Some(&p.before);
                if same {
                    self.edit(|e, v| e.set_comment(&mut v.workbook, sheet, cell, (!s.trim().is_empty()).then(|| s.clone())));
                }
                same
            }
        };
        if !same {
            // The file may have been read again meanwhile.
            self.warn(&trf!("Eso ha cambiado mientras tanto, y no se ha puesto lo que escribías: «{}»", s));
        }
        self.current = current;
    }
    /// What is being written over a tab, if it says something else.
    pub(super) fn written_in_place(&self, tab: u64) -> Option<&str> {
        self.in_place.as_ref().filter(|p| p.tab == tab)?.written()
    }
    /// The same, when it is over a sheet.
    pub(super) fn written_over_sheet(&self, tab: u64) -> Option<OverSheet> {
        let text = self.written_in_place(tab)?.to_string();
        let what = match self.in_place.as_ref()?.what {
            What::Title { place: ChartPlace::Sheet { sheet, object, member }, at: TitleAt { which, .. }, .. } => Over::Title(sheet, ::spreadsheet::ChartAt { object, member }, which),
            What::Note(sheet, cell) => Over::Note(sheet, cell),
            _ => return None,
        };
        Some(OverSheet { what, text })
    }
    /// Undoes or does again a step of what is being written: `false` if nothing is.
    pub(super) fn undo_in_place(&mut self, again: bool) -> bool {
        let Some(p) = self.in_place.as_mut() else { return false };
        p.undo(again);
        true
    }
    /// The cell whose note is being written, not to draw it twice.
    pub(super) fn note_in_place(&self) -> Option<(u32, u32)> {
        self.in_place.as_ref().and_then(|p| if let What::Note(_, c) = p.what { Some(c) } else { None })
    }

    // ---------- Keys and mouse ----------

    pub(super) fn in_place_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<Option<WindowCommand>> {
        self.in_place_lines();
        let p = self.in_place.as_mut()?;
        p.step(false);
        let one = p.field.cur == p.field.anchor && text.is_some_and(|t| t.chars().count() == 1);
        let r = self.in_place_does(k, m, text);
        if let Some(p) = &mut self.in_place {
            p.step(one && matches!(k, Key::Char(_)) && !m.ctrl);
        }
        r
    }
    fn in_place_does(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<Option<WindowCommand>> {
        let p = self.in_place.as_mut()?;
        let lines = match &p.what {
            What::Title { at, .. } => at.which == Which::Chart && m.shift,
            What::Note(..) => !m.ctrl,
        };
        let plain = !m.ctrl && !m.alt;
        match k {
            Key::Enter if lines => p.field.insert("\n"),
            Key::Esc | Key::Enter | Key::Tab => self.leave_in_place(),
            Key::Char('v') if m.ctrl && !m.alt => return Some(Some(WindowCommand::Paste)),
            Key::Char('c' | 'x') if m.ctrl && !m.alt => {
                let s = p.field.selected().to_string();
                if k == Key::Char('x') {
                    p.field.insert("");
                }
                return Some((!s.is_empty()).then_some(WindowCommand::Copy(s)));
            }
            Key::Char('z') if m.ctrl && !m.alt => p.undo(m.shift),
            Key::Char('y') if m.ctrl && !m.alt && !m.shift => p.undo(true),
            Key::Up | Key::Down if plain => self.in_place_line(if k == Key::Up { -1 } else { 1 }, m.shift),
            Key::Home | Key::End if plain => {
                let i = p.field.cur;
                let (a, b) = p.seen.as_ref().and_then(|s| s.lines.iter().rev().find(|l| l.0 <= i)).copied().unwrap_or((0, p.field.text.len()));
                // At the end of a line that goes on, the cursor would be seen in the next one.
                let last = p.field.text.get(a..b).unwrap_or("").char_indices().next_back().filter(|_| p.field.text.get(b..).is_some_and(|t| t.starts_with(|c| c != '\n'))).map_or(b, |c| a + c.0);
                p.field.set(if k == Key::Home { a } else { last }, m.shift);
            }
            _ => {
                if !p.field.plain_key(k, m, text) && !matches!(k, Key::Char(_) if plain) {
                    // Anything else is for the document, with this already in it.
                    self.leave_in_place();
                    return None;
                }
            }
        }
        Some(None)
    }
    /// What is pasted is only text, with its lines if there is room for them.
    pub(super) fn paste_in_place(&mut self, s: &str) -> bool {
        let Some(p) = &mut self.in_place else { return false };
        let s = s.replace("\r\n", "\n").replace('\r', "\n");
        let several = !matches!(&p.what, What::Title { at, .. } if at.which != Which::Chart);
        let s: String = s.trim_end_matches('\n').chars().map(|c| if c == '\n' && !several || c == '\t' { ' ' } else { c }).filter(|c| *c == '\n' || !c.is_control()).collect();
        p.step(false);
        p.field.insert(&s);
        p.step(false);
        true
    }
    /// The lines of what it says now: several keys, or a click, can come before it is drawn again.
    fn in_place_lines(&mut self) {
        let Some(p) = &mut self.in_place else { return };
        let Some(s) = p.seen.as_mut().filter(|s| s.text != p.field.text) else { return };
        s.text.clone_from(&p.field.text);
        let (fonts, face) = (&mut self.fonts, s.face.clone());
        s.lines = wrapped(&s.text, s.width, &mut |l| fonts.shape_line(&face, l, None));
    }
    fn in_place_line(&mut self, d: i32, extend: bool) {
        let Some((i, s)) = self.in_place.as_ref().and_then(|p| Some((p.field.cur, p.seen.as_ref()?))) else { return };
        let l = s.lines.iter().rposition(|l| l.0 <= i).unwrap_or(0);
        let to = l as i32 + d;
        let (y, last) = (s.area[1] + EDGE / 2. + (to as f32 + 0.5) * s.step, s.lines.len() as i32);
        if to < 0 || to >= last {
            let end = self.in_place.as_ref().map_or(0, |p| p.field.text.len());
            self.in_place.iter_mut().for_each(|p| p.field.set(if to < 0 { 0 } else { end }, extend));
        } else if let Some((x, _)) = self.in_place_caret() {
            self.in_place_go(x, y, extend);
        }
    }
    /// The left of a line and its letters.
    fn in_place_shape(&mut self, l: usize) -> Option<(f32, Arc<render::Shape>)> {
        let p = self.in_place.as_ref()?;
        let s = p.seen.as_ref()?;
        let (a, b) = *s.lines.get(l)?;
        let shape = self.fonts.shape_line(&s.face, p.field.text.get(a..b)?, None);
        let (x, w) = (s.area[0] + EDGE, s.area[2] - 2. * EDGE);
        let left = if s.centred { (w - shape.width * s.size) / 2. } else if shape.rtl { w - shape.width * s.size } else { 0. };
        Some((x + left.max(0.), shape))
    }
    /// Where the cursor is, and in which line.
    fn in_place_caret(&mut self) -> Option<(f32, usize)> {
        let p = self.in_place.as_ref()?;
        let (s, i) = (p.seen.as_ref()?, p.field.cur);
        let l = s.lines.iter().rposition(|l| l.0 <= i).unwrap_or(0);
        let (from, size) = (s.lines.get(l)?.0, s.size);
        let (x, shape) = self.in_place_shape(l)?;
        Some((x + shape.x_of(i - from) * size, l))
    }
    fn in_place_go(&mut self, x: f32, y: f32, extend: bool) {
        self.in_place_lines();
        let Some(s) = self.in_place.as_ref().and_then(|p| p.seen.as_ref()) else { return };
        let l = (((y - s.area[1] - EDGE / 2.) / s.step).max(0.) as usize).min(s.lines.len().saturating_sub(1));
        let (from, size) = (s.lines.get(l).map_or(0, |l| l.0), s.size);
        let Some((left, shape)) = self.in_place_shape(l) else { return };
        let i = from + shape.byte_at((x - left) / size);
        self.in_place.iter_mut().for_each(|p| p.field.set(i, extend));
    }
    /// A press in the window: `true` if it was for the field, or for a note in view. Another one leaves it.
    pub(super) fn in_place_press(&mut self, a: Option<Action>, m: Mods, x: f32, y: f32, times: u32) -> bool {
        if let Some(p) = &self.in_place {
            if !p.seen.as_ref().is_some_and(|s| inside(s.area, x, y)) {
                self.leave_in_place();
            } else {
                self.in_place_go(x, y, m.shift);
                if let Some(p) = &mut self.in_place {
                    match times {
                        2 => _ = p.field.word(),
                        3.. => p.field.all(),
                        _ => {}
                    }
                }
                self.dnd = Drag::InPlace;
                return true;
            }
        }
        if a.is_some() || !inside(self.content, x, y) || !self.nothing_over() {
            return false;
        }
        let Some(cell) = self.pinned.iter().rev().find(|n| inside(n.0, x, y)).map(|n| n.1) else { return false };
        if !self.confirm_cell(0, 0) {
            return true;
        }
        let Some(v) = self.sheet_view() else { return false };
        let i = v.idx;
        v.choose(::spreadsheet::Range::single(cell.0, cell.1));
        if times == 2 && !self.write_note(i, cell, Some((x, y))) {
            self.make(Action::Dialog(dialog::Act::Open(dialog::Open::Thread)));
        }
        true
    }
    pub(super) fn in_place_drag(&mut self, x: f32, y: f32) {
        self.in_place_go(x, y, true);
    }

    // ---------- Drawing ----------

    pub(super) fn paint_in_place(&mut self, o: &mut Vec<Command>, t: &Theme) {
        let Some((place, note)) = self.in_place.as_ref().filter(|p| self.this_tab() == Some(p.tab)).map(|p| match p.what {
            What::Title { place, .. } => (Some(place), None),
            What::Note(_, c) => (None, Some(c)),
        }) else { return };
        let body = self.sheet_view().map(|v| v.body()).unwrap_or(self.content);
        // Out of sight, it is still being written.
        let chart = place.and_then(|p| self.chart_on_screen(p));
        let corner = note.and_then(|c| self.sheet_view().map(|v| v.note_corner(c)));
        let g = place.filter(|_| chart.is_some()).and_then(|p| self.chart_of(p));
        let room = place.zip(g.as_ref()).map_or(0., |(p, g)| self.title_room(p, g));
        let Some(p) = &mut self.in_place else { return };
        p.seen = None;
        let (face, size, color, back) = match (&mut p.what, chart) {
            (What::Title { of, at, back, .. }, Some((b, unit))) => {
                if (b[2], b[3]) != *of {
                    // Another zoom.
                    *of = (b[2], b[3]);
                    let drawn = g.map(|g| if let Some(View::Sheet(v)) = self.tabs.get(self.current).map(|p| &p.view) { v.workbook.drawn_chart(&g, v.idx) } else { g });
                    if let Some(new) = drawn.and_then(|g| titles_under(&g, *of, unit, room, &mut self.fonts).into_iter().find(|x| x.which == at.which)) {
                        *at = new;
                    }
                }
                (at.face.clone(), at.size, at.color, *back)
            }
            (What::Note(..), _) => (self.fonts.find("Carlito", false, false), SIZE, t.text, if self.dark { t.bar } else { 0xFFFFE1 }),
            _ => return,
        };
        let text = p.field.text.clone();
        let width = chart.map_or(NOTE, |c| (c.0[2] - 2. * EDGE).max(60.));
        let fonts = &mut self.fonts;
        let lines = wrapped(&text, width / size, &mut |l| fonts.shape_line(&face, l, None));
        let wide = lines.iter().map(|(a, b)| fonts.shape_line(&face, &text[*a..*b], None).width * size).fold(0f32, f32::max);
        let step = if note.is_some() { 18. } else { face.height() * size };
        let h = lines.len() as f32 * step + EDGE;
        let area = match (&p.what, chart, corner) {
            (What::Title { at, .. }, Some((c, _)), _) => {
                let [x, y, w, height] = at.area;
                let wide = wide.max(40.) + 2. * EDGE;
                let top = if at.up { y + height / 2. - h / 2. } else { y - EDGE / 2. };
                [c[0] + x + w / 2. - wide / 2., c[1] + top, wide, h]
            }
            (_, _, Some((x, y, left))) => [if left { x - NOTE - 2. * EDGE } else { x }, y, NOTE + 2. * EDGE, h],
            _ => return,
        };
        // Whole in the view if it fits.
        let inside_of = |p: f32, w: f32, (a, b): (f32, f32)| p.min(a + b - w).max(a);
        let area = if note.is_some() { area } else { [inside_of(area[0], area[2], (body[0], body[2])), area[1], area[2], area[3]] };
        p.seen = Some(Seen { area, lines, text: text.clone(), width: width / size, face: face.clone(), size, step, centred: note.is_none() });
        let (a, b) = p.field.range();
        let click = p.click.take();
        if let Some((x, y)) = click {
            self.in_place_go(x, y, false);
        }
        let [x, y, w, h] = area;
        o.push(Command::Clip { x: body[0], y: body[1], w: body[2], h: body[3] });
        o.push(Command::Rect { x, y, w, h, color: back });
        o.extend(render::frame(x, y, w, h, 1., t.accent));
        let count = self.in_place.as_ref().and_then(|p| p.seen.as_ref()).map_or(0, |s| s.lines.len());
        for l in 0..count {
            let top = y + EDGE / 2. + l as f32 * step;
            if top > body[1] + body[3] || top + step < body[1] {
                continue;
            }
            let Some((left, shape)) = self.in_place_shape(l) else { break };
            let (from, to) = self.in_place.as_ref().and_then(|p| p.seen.as_ref()).map_or((0, 0), |s| s.lines[l]);
            if click.is_none() && a < b && a <= to && b >= from {
                for (p, q) in shape.spans(a.max(from) - from, b.min(to) - from) {
                    o.push(Command::Overlay { x: left + p * size, y: top, w: (q - p) * size, h: step, color: t.accent, alpha: 0.3 });
                }
            }
            let base = top + (step - face.height() * size) / 2. + (face.ascent + face.line_gap) * size;
            o.push(Command::Text { x: left, y: base, size, color, shape, rotation: 0. });
        }
        if let Some((cx, l)) = self.in_place_caret() {
            let top = y + EDGE / 2. + l as f32 * step;
            o.push(Command::Rect { x: cx, y: top, w: 1.3, h: step, color });
            self.compose.field = Some([cx, top, 1.3, step]);
        }
        o.push(Command::EndClip);
        self.areas.push((area, Action::TextField(FieldId::Common)));
        super::access::field(area, &text);
    }
}

#[cfg(test)]
#[path = "in_place_tests.rs"]
mod tests;
