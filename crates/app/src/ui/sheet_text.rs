//! Writing in a shape over the cells of a sheet, in its place: it opens with a double click, Enter,
//! F2 or just typing, and goes to the workbook when it is left, as a cell does.
use super::impress::letter_format::{for_slides, letters_of};
use super::letters::{Change, Letters};
use super::sheet::other_size;
use super::*;
use ::spreadsheet::objects_many::Item;
use ::spreadsheet::shape_words::InShape;
use ::spreadsheet::shapes::Shape;
use crate::sheet_view::writing::Writing;
use ooxml::text_edit::{BodyPos, ParaFormat, TextFormat};
use ooxml::tree::Elem;

/// What was copied from a text, with its look, and what the clipboard says if it is still that.
pub(super) struct TextCopy {
    said: String,
    what: (Vec<Elem>, String),
    /// Where its links lead.
    links: Vec<(String, Arc<str>)>,
}

impl App {
    fn writing(&mut self) -> Option<&mut Writing> {
        self.sheet_view()?.writing.as_deref_mut()
    }
    pub(super) fn written_selection(&mut self) -> Option<String> {
        self.writing().map(|w| w.chosen_text()).filter(|s| !s.is_empty())
    }
    pub(super) fn writes_in_shape(&self) -> bool {
        matches!(self.view(), Some(View::Sheet(v)) if v.is_writing())
    }
    /// Changes what is being written, and lays it out: the next key may need it.
    pub(super) fn on_writing(&mut self, f: impl FnOnce(&mut Writing)) {
        if let Some(w) = self.writing() {
            f(w);
        }
        let p = self.tabs.get_mut(self.current);
        if let Some(View::Sheet(v)) = p.map(|p| &mut p.view) {
            v.lay_writing(&mut self.fonts);
        }
    }
    /// Puts the cursor in the text of the shape that is chosen, at a point or at its end. `false` if it
    /// is not a shape that can be written in here.
    pub(super) fn enter_shape_text(&mut self, at: Option<(f32, f32)>) -> bool {
        let [Item::Object(k)] = self.picks()[..] else { return false };
        let Some(View::Sheet(v)) = self.view() else { return false };
        let Some(which) = v.member_to_write(k, at) else { return false };
        self.write_in_member(k, which, at)
    }
    fn write_in_member(&mut self, k: usize, (member, shape): (usize, Shape), at: Option<(f32, f32)>) -> bool {
        // Why not is already said.
        if !self.confirm_cell(0, 0) || !self.can_edit() {
            return true;
        }
        let p = &mut self.tabs[self.current];
        let (View::Sheet(v), Some(e)) = (&mut p.view, &mut p.editor) else { return false };
        let tree = match e.take_text(&v.workbook, v.idx, k, member) {
            Ok(t) => t,
            Err(e) => {
                p.note = Some(e);
                return true;
            }
        };
        v.writing = Some(Writing::new((v.idx, k, member), &shape, tree).into());
        v.lay_writing(&mut self.fonts);
        if !v.writes_somewhere() {
            // One letter over another, as in some WordArt.
            v.writing = None;
            return false;
        }
        v.selected = Some(k);
        match at {
            Some((x, y)) => v.write_at(x, y, false),
            None => v.reveal_picks(),
        }
        self.focus = None;
        true
    }
    /// What was written goes to the workbook, as one step. `false` if it cannot, and it stays open.
    pub(super) fn leave_shape_text(&mut self) -> bool {
        let Some(v) = self.sheet_view() else { return true };
        let Some(w) = v.writing.take() else { return true };
        if !w.changed() {
            return true;
        }
        if v.idx != w.sheet {
            v.go_to_sheet(w.sheet);
        }
        let done = self.edit(|e, v| {
            let moves = e.moves();
            let r = e.put_text(&mut v.workbook, w.sheet, w.object, w.member, w.body(), &w.links);
            v.same_places(moves, e.moves());
            r
        }).is_some();
        if let Some(v) = self.sheet_view() {
            v.selected = Some(w.object);
            if !done {
                v.writing = Some(w);
            }
        }
        done
    }

    // ---------- Words found in the shapes ----------

    /// Goes to a piece of the text of a shape, and chooses it: in its text or, if it cannot be written in,
    /// the shape.
    pub(super) fn show_in_shape(&mut self, x: &InShape) {
        if !self.leave_shape_text() {
            return;
        }
        let Some(v) = self.sheet_view() else { return };
        if v.idx != x.sheet {
            v.go_to_sheet(x.sheet);
        }
        v.pick(vec![Item::Object(x.object)]);
        v.reveal_picks();
        let Some(which) = v.this_member(x.object, x.member) else { return };
        let focus = self.focus;
        // Only to be read, or protected: it is seen with the shape chosen, and nothing is said.
        let p = &mut self.tabs[self.current];
        let note = p.note.take();
        self.write_in_member(x.object, which, None);
        self.tabs[self.current].note = note;
        self.focus = focus;
        self.on_writing(|w| {
            w.go(x.a, false);
            w.go(x.b, true);
        });
    }
    /// Writes over a word of the text of a shape, if it is still there.
    pub(super) fn change_in_shape(&mut self, x: &InShape, was: &str, fresh: &str) -> Result<(), String> {
        const CHANGED: &str = "el texto ha cambiado";
        if let Some(w) = self.writing().filter(|w| (w.sheet, w.object, w.member) == x.shape()) {
            if w.says(x.a.p).get(x.a.i..x.b.i) != Some(was) {
                return Err(CHANGED.into());
            }
            self.on_writing(|w| w.write_over(x.a, x.b, fresh));
            return Ok(());
        }
        let v = self.sheet_view().ok_or("no es una hoja")?;
        if v.paragraph_of(x).as_ref().and_then(|s| s.get(x.a.i..x.b.i)) != Some(was) {
            return Err(CHANGED.into());
        }
        // Why not is already said.
        self.edit(|e, v| e.replace_in_shapes(&mut v.workbook, x.sheet, &[(*x, fresh.to_string())], false, &[]));
        Ok(())
    }
    /// Whether there is one of the words underlined in the shapes at that point.
    pub(super) fn over_wrong_word(&self, x: f32, y: f32) -> bool {
        let Some(View::Sheet(v)) = self.view() else { return false };
        let x = self.sheet_x(x, y);
        inside(v.body(), x, y) && v.object_at(x, y).is_some_and(|k| v.wrong_word_at(x, y).is_some_and(|w| w.0.object == k))
    }
    pub(super) fn shape_word_at(&mut self, x: f32, y: f32) -> Option<(spelling::Place, String, String)> {
        let v = self.sheet_view()?;
        let (at, word) = v.wrong_word_at(x, y)?;
        Some((spelling::Place::Shape(at), word, v.spell.code()))
    }

    // ---------- Mouse ----------

    /// A press in the text that is being written.
    pub(super) fn shape_text_press(&mut self, a: Option<Action>, m: Mods, x: f32, y: f32, times: u32) -> bool {
        if a.is_some() || self.menu.is_some() || self.dialog.is_some() || !self.writes_in_shape() {
            return false;
        }
        let x = self.sheet_x(x, y);
        let Some(v) = self.sheet_view().filter(|v| inside(v.body(), x, y) && v.over_writing(x, y)) else { return false };
        v.write_at(x, y, m.shift);
        if times == 2 && self.sheet_equation_click(x, y) {
            return true;
        }
        if times > 1 {
            if let Some(w) = self.writing() {
                w.take(times > 2);
            }
            return true;
        }
        self.dnd = Drag::ShapeText;
        true
    }
    pub(super) fn shape_text_drag(&mut self, x: f32, y: f32) {
        if let Some(v) = self.sheet_view() {
            v.write_at(x, y, true);
        }
    }
    /// The menu of the text, with the right button on it.
    pub(super) fn shape_text_menu(&mut self, x: f32, y: f32) -> bool {
        if self.area(x, y).is_some() || !self.writes_in_shape() {
            return false;
        }
        let sx = self.sheet_x(x, y);
        if !self.sheet_view().is_some_and(|v| inside(v.body(), sx, y) && v.over_writing(sx, y)) {
            return false;
        }
        if self.word_menu(x, y) {
            return true;
        }
        let Some(v) = self.sheet_view() else { return false };
        // What is chosen stays so.
        if v.writing.as_ref().is_some_and(|w| w.cur == w.anchor) {
            v.write_at(sx, y, false);
        }
        let mut all = vec![op("Cortar", "Ctrl+X", Action::Cut), op("Copiar", "Ctrl+C", Action::Copy), op("Pegar", "Ctrl+V", Action::Paste), rule(), op("Seleccionar todo", "Ctrl+A", Action::All), op("Párrafo…", "", impress::objects::obj(impress::OpO::Paragraph))];
        all.extend(self.shape_link_menu());
        self.open_menu(x, y, all);
        true
    }

    // ---------- Keyboard ----------

    /// With a shape chosen: what opens its text. Returns whether it did.
    pub(super) fn opens_shape_text(&mut self, k: Key, m: Mods, text: Option<&str>) -> bool {
        if m.ctrl || m.alt {
            return false;
        }
        let s = match k {
            Key::Enter | Key::F2 if !m.shift => String::new(),
            Key::Char(_) => text.unwrap_or("").chars().filter(|c| !c.is_control()).collect(),
            _ => return false,
        };
        if matches!(k, Key::Char(_)) && s.is_empty() || !self.enter_shape_text(None) {
            return false;
        }
        if !s.is_empty() && self.writes_in_shape() {
            self.type_in_shape(&s);
        }
        true
    }
    /// The keys while a shape is written in. `None` if it is for something else.
    pub(super) fn shape_text_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<Option<WindowCommand>> {
        // In a field, as that of the search, the keys are for it.
        if !self.writes_in_shape() || self.focus.is_some() {
            return None;
        }
        // The panel goes on from word to word with the one of the text chosen.
        if self.spell_key(k) {
            return Some(None);
        }
        if k == Key::F7 && !m.ctrl && !m.alt && !m.shift {
            self.spell_cmd(spelling::Oo::Check);
            return Some(None);
        }
        if !m.alt && self.writing().is_some_and(|w| w.moves(k, m)) {
            return Some(None);
        }
        match k {
            Key::Esc => {
                if !self.leave_shape_text() {
                    // It cannot be put there: at least the way out is not closed.
                    self.sheet_view()?.writing = None;
                }
            }
            Key::Backspace | Key::Delete if !m.alt => self.on_writing(|w| w.erase(k == Key::Backspace, m.ctrl)),
            Key::Enter if !m.alt => {
                if !m.shift {
                    self.autocorrect_shape("\n");
                }
                self.on_writing(|w| w.split(m.shift))
            }
            // As in a slide: in a list, or where a paragraph starts, it is another level of it.
            Key::Tab if !m.ctrl && !m.alt => {
                let w = self.writing()?;
                let (a, b) = w.range();
                if m.shift || a.p != b.p || b == (BodyPos { p: a.p, i: 0 }) || w.paragraph().is_some_and(|p| p.bullet > 0) {
                    self.shape_paragraph_cmd(Action::Indent(if m.shift { -1 } else { 1 }));
                } else {
                    self.type_in_shape("\t");
                }
            }
            Key::Char(_) if !m.ctrl && !m.alt => {
                let s: String = text.unwrap_or("").chars().filter(|c| !c.is_control()).collect();
                if !s.is_empty() {
                    self.type_in_shape(&s);
                }
            }
            // Orders: those for the text go to it, and the rest leave it first.
            Key::Char(_) => return None,
            _ => {
                if !self.leave_shape_text() {
                    return Some(None);
                }
                return None;
            }
        }
        Some(None)
    }
    pub(super) fn type_in_shape(&mut self, s: &str) {
        self.on_writing(|w| w.write(s));
        self.autocorrect_shape(s);
    }
    fn autocorrect_shape(&mut self, written: &str) {
        let Some((cur, para)) = self.writing().filter(|w| w.cur == w.anchor).map(|w| (w.cur, w.says(w.cur.p))) else { return };
        let Some(x) = para.get(..cur.i).and_then(|before| self.correction(written, before, false)) else { return };
        let format = super::autocorrect::format_of(&x);
        self.on_writing(|w| w.correct(x.from, x.until, &x.text, &format));
    }
    /// What was copied here, if the clipboard still says that.
    pub(super) fn own_text_copy(&self, s: &str) -> Option<&TextCopy> {
        let clean = |s: &str| s.replace("\r\n", "\n").trim_end().to_string();
        self.calc.text_copy.as_ref().filter(|c| clean(&c.said) == clean(s))
    }
    pub(super) fn paste_in_shape(&mut self, s: &str, plain: bool) {
        let own = self.own_text_copy(s).filter(|_| !plain).map(|c| (c.what.0.clone(), c.links.clone()));
        let s = &s.replace("\r\n", "\n");
        self.on_writing(|w| match own {
            Some((v, links)) => w.paste(v, &links),
            None if s.is_empty() => {}
            None => w.write(s),
        });
    }

    // ---------- Orders ----------

    /// The orders that are for the text that is being written. `None` if it is another one.
    pub(super) fn shape_text_order(&mut self, a: Action) -> Option<Option<WindowCommand>> {
        if let Some(r) = self.shape_link_order(a) {
            return Some(r);
        }
        if !matches!(a, Action::Undo | Action::Redo | Action::All | Action::Copy | Action::Cut) || !self.writes_in_shape() {
            return None;
        }
        match a {
            Action::Undo | Action::Redo => self.on_writing(|w| w.undo(a == Action::Redo)),
            Action::All => self.writing()?.all(),
            _ => {
                let w = self.writing()?;
                let said = w.chosen_text();
                if said.is_empty() {
                    return Some(None);
                }
                let what = w.chosen();
                let links = w.links_of(&what.0);
                let html = w.chosen_page();
                if let Some(h) = html {
                    self.offer(crate::clip::Ready(crate::clip::HTML, Arc::new(h.into_bytes())));
                }
                self.calc.text_copy = Some(TextCopy { said: said.clone(), what, links });
                if a == Action::Cut {
                    self.on_writing(|w| w.erase(true, false));
                }
                return Some(Some(WindowCommand::Copy(said)));
            }
        }
        Some(None)
    }
    /// The letters at the cursor, with what the next ones will have.
    pub(super) fn written_letters(&self) -> Option<Letters> {
        let Some(View::Sheet(v)) = self.view() else { return None };
        let w = v.writing.as_ref()?;
        // The sheet does not paint the rest.
        Some(Letters { fx: None, overline: None, ..letters_of(w.letter()?, &w.pending) })
    }
    /// The same for the bar, with the side of the paragraph.
    pub(super) fn show_written_letters(&self, a: &mut bar::Appearance) -> bool {
        let Some(l) = self.written_letters() else { return false };
        (a.font, a.size, a.bold, a.italic, a.underline, a.strike, a.position, a.color) = (l.font, l.size, l.bold, l.italic, l.underline.is_some(), l.strike > 0, l.position, l.color);
        if let Some(View::Sheet(v)) = self.view() {
            a.can = v.writing.as_ref().map_or(a.can, |w| w.can_go_back());
            (a.align, a.list) = v.writing.as_ref().and_then(|w| w.paragraph()).map_or((0, 0), |p| (p.align, p.bullet));
            a.v_align = v.writing.as_ref().map(|w| w.stands());
        }
        true
    }
    pub(super) fn change_written_letters(&mut self, v: &[Change]) -> bool {
        if !self.writes_in_shape() {
            return false;
        }
        let v: Vec<TextFormat> = v.iter().filter_map(|c| for_slides(c, 0)).collect();
        self.on_writing(|w| w.format(&v));
        true
    }
    pub(super) fn change_written_paragraphs(&mut self, x: impl Fn(&[(usize, u8)]) -> Vec<ParaFormat>) -> bool {
        let Some(now) = self.writing().map(|w| w.lists()) else { return false };
        let v = x(&now);
        self.on_writing(|w| w.paragraphs(&v, &now));
        true
    }
    /// An order of the bar or of the keys. Returns whether it was for the letters or the paragraphs.
    pub(super) fn written_letters_cmd(&mut self, a: Action) -> bool {
        let Some(now) = self.written_letters() else { return false };
        match a {
            _ if self.shape_paragraph_cmd(a) => {}
            Action::VAlign(x) => self.on_writing(|w| w.stand(x as usize)),
            _ => {
                let Some(f) = format_asked(a, &now) else { return false };
                let d = if let Action::Size(d) = a { Some(d) } else { None };
                self.on_writing(|w| if !d.is_some_and(|d| w.grow(d)) { w.format(&f) });
            }
        }
        true
    }
}
/// What an order changes in letters that are now like that.
pub(super) fn format_asked(a: Action, now: &Letters) -> Option<Vec<TextFormat>> {
    Some(vec![match a {
        Action::Bold => TextFormat::Bold(!now.bold),
        Action::Italic => TextFormat::Italic(!now.italic),
        Action::Underline => TextFormat::Underline(now.underline.is_none()),
        Action::Strike => TextFormat::Strike(now.strike == 0),
        Action::Size(d) => TextFormat::Size(other_size(now.size, d)),
        Action::SetSize(i) => TextFormat::Size(i as f32 / 10.),
        Action::Font(n) => TextFormat::Font(n.into()),
        Action::Color(false, c) => TextFormat::Color(c),
        // Without a size, each program would give them its own.
        Action::ClearFormat => return Some(vec![TextFormat::Clear, TextFormat::Size(11.)]),
        _ => return None,
    }])
}
