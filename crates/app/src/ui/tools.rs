//! Everyday tools that work the same in RustyWriter, RustyCalc, RustyImpress and RustyDraw,
//! as in LibreOffice: find options (match case, whole words, regular expressions) and the
//! list of every result.
use super::*;
use ::spreadsheet::objects_many::Item;
use crate::sheet_view::hits::Hit;
use search::{RegexError, Options, Pattern};

pub(super) mod contrast;
mod links;
pub(super) mod special_chars;
pub(super) mod properties;
mod keyboard;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Hr {
    /// Find option: match case (0), whole words (1), regular expression (2), all the sheets (3),
    /// accents aside (4), only in what is selected (5), whole cells (6) or in the formulas (7).
    Choice(u8),
    /// The options that only the sheets have, in a menu.
    More,
    /// Shows or hides the list of every result.
    FindAll,
    /// Selects everything found.
    SelectAll,
    /// A row of that list.
    Hit(u32),
    /// File > Properties.
    Properties,
    /// A click that does nothing: a panel covers what is under it.
    Nothing,
    SpecialChars,
    Character(char),
    /// Closes the open panel.
    ClosePanel,
    /// Hyperlinks in slides and drawings; copying it, also in the cells of a sheet.
    Link,
    OpenLink,
    CopyLink,
    RemoveLink,
}

#[derive(Default)]
pub(super) struct Tools {
    pub options: Options,
    /// Searches all the sheets of a workbook.
    pub everywhere: bool,
    /// Only the cells that are what is looked for, with nothing else.
    pub whole: bool,
    /// In the formulas instead of their results, if it has been chosen: replacing looks in them,
    /// since a result cannot be changed.
    pub formulas: Option<bool>,
    /// Why the regular expression being typed is not valid.
    pub failure: Option<RegexError>,
    pub list: Option<List>,
    pub special_chars: Option<special_chars::Panel>,
    /// What is being typed to go along an open list.
    spelled: super::dialog::Spelled,
    /// Special characters used lately (read from the settings when first needed).
    pub recent: Option<Vec<char>>,
}

/// The list of every result, under the find bar.
#[derive(Default)]
pub(super) struct List {
    /// First row in view.
    from: usize,
}
const LIST_ROWS: usize = 10;
const ROW_HEIGHT: f32 = 22.;

pub(super) fn failure_text(f: RegexError) -> &'static str {
    match f {
        RegexError::Paren => "Falta un paréntesis",
        RegexError::Bracket => "Corchete sin cerrar",
        RegexError::Repeat => "Repetición sin nada antes",
        RegexError::Escape => "Escape desconocido",
        RegexError::TooComplex => "Expresión demasiado larga",
    }
}

impl App {
    /// The search being typed, ready with the options; `None` if there is none or it is not
    /// a valid regular expression (and then the bar says why).
    pub(super) fn master(&mut self) -> Option<Pattern> {
        let s = self.query.as_ref()?.text.clone();
        self.master_of(&s)
    }
    pub(super) fn master_of(&mut self, s: &str) -> Option<Pattern> {
        match Pattern::new(s, self.herr.options) {
            Ok(p) => {
                self.herr.failure = None;
                let sheet = matches!(self.view(), Some(View::Sheet(_)));
                let p = if self.herr.whole && sheet { p.whole() } else { p };
                let p = if sheet { p.as_written() } else { p };
                Some(p.with_format(self.shared.format.clone()))
            }
            Err(f) => {
                self.herr.failure = Some(f);
                None
            }
        }
    }
    /// Text documents keep their own copy of the options, which replacing uses.
    pub(super) fn cycle_options(&mut self) {
        let (o, f) = (self.herr.options, self.shared.format.clone());
        if !f.empty() && matches!(self.view(), Some(View::Word(_))) {
            let _ = self.load_word();
        }
        if let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            v.search = o;
            v.format = f;
        }
        let (everywhere, formulas) = (self.herr.everywhere, self.in_formulas());
        if let Some(v) = self.sheet_view() {
            (v.everywhere, v.in_formulas) = (everywhere, formulas);
        }
    }
    fn in_formulas(&self) -> bool {
        self.herr.formulas.unwrap_or(self.replacement.is_some())
    }
    pub(super) fn tools_op(&mut self, h: Hr) -> Option<WindowCommand> {
        match h {
            Hr::More => self.open_find_menu(),
            Hr::Choice(i) => {
                let o = &mut self.herr.options;
                match i {
                    4 => o.accents = !o.accents,
                    8 => {
                        o.similar = !o.similar;
                        o.regex &= !o.similar;
                    }
                    5 => self.only_selected(),
                    3 => self.herr.everywhere = !self.herr.everywhere,
                    0 => o.caps = !o.caps,
                    1 => o.word = !o.word,
                    6 => self.herr.whole = !self.herr.whole,
                    7 => self.herr.formulas = Some(!self.in_formulas()),
                    _ => {
                        o.regex = !o.regex;
                        o.similar &= !o.regex;
                    }
                }
                self.find_again();
            }
            Hr::FindAll => {
                self.herr.list = match self.herr.list.take() {
                    Some(_) => None,
                    None => Some(List::default()),
                };
                if self.query.is_none() {
                    self.make(Action::Find);
                }
            }
            Hr::Hit(k) => self.go_to_result(k as usize),
            Hr::SelectAll => self.select_all_found(),
            Hr::Properties => self.open_properties(),
            Hr::Nothing => {}
            Hr::SpecialChars => self.open_special_chars(),
            Hr::Character(c) => self.insert_char(c),
            Hr::ClosePanel => self.herr.special_chars = None,
            Hr::Link => self.open_slide_link(),
            Hr::CopyLink => return self.slide_link_address().or_else(|| self.cell_link_address()).map(WindowCommand::Copy),
            Hr::OpenLink => return self.go_to_slide_link(),
            Hr::RemoveLink => self.remove_slide_link(),
        }
        None
    }
    /// The find options of a sheet that are used less.
    fn open_find_menu(&mut self) {
        let on = [self.herr.whole, self.in_formulas()];
        let items = [("Celdas enteras", "Alt+L"), ("En las fórmulas", "Alt+M")];
        let v = items.iter().zip(on).enumerate().map(|(i, ((s, k), on))| bar::op(format!("{}{}", if on { "✓ " } else { "     " }, crate::lang::tr(s)), k, Action::Herr(Hr::Choice(6 + i as u8)))).collect();
        let Some(c) = self.areas.iter().find(|z| z.1 == Action::Herr(Hr::More)).map(|z| z.0) else { return };
        self.open_menu(c[0], c[1] + c[3] + 1., v);
    }
    fn several_sheets(&self) -> bool {
        matches!(self.view(), Some(View::Sheet(v)) if v.workbook.sheets.iter().filter(|h| !h.hidden).count() > 1)
    }
    /// Whether the search is only in what was selected; none if there is nothing to choose.
    pub(super) fn selection_to_search(&self) -> Option<bool> {
        match self.view() {
            Some(View::Word(v)) if v.slides.is_none() => (v.within().is_some() || v.selects_paragraphs()).then_some(v.within().is_some()),
            Some(View::Sheet(v)) => {
                let r = v.selections();
                // Merged cells are one.
                let one = |r: &::spreadsheet::Range| (r.f0, r.c0) == (r.f1, r.c1) || v.workbook.sheets.get(v.idx).is_some_and(|h| h.merged.contains(r));
                let many = r.len() > 1 || r.first().is_some_and(|r| !one(r));
                (v.only.is_some() || many || !v.chosen_with_words().is_empty()).then_some(v.only.is_some())
            }
            _ => None,
        }
    }
    /// The search opened over several selected paragraphs, cells or shapes is only in them: going to
    /// the first result selects another thing. With one shape it is offered.
    pub(super) fn search_what_is_selected(&mut self) {
        if matches!(self.view(), Some(View::Sheet(v)) if v.chosen_with_words().len() == 1) {
            return;
        }
        if self.selection_to_search() == Some(false) {
            self.only_selected();
        }
    }
    /// The search opens with the words that are selected or, if there are none, with what was looked
    /// for last: its results are marked, and the view goes to them with Enter.
    pub(super) fn offer_search(&mut self) {
        const LONGEST: usize = 200;
        let last = self.habits.last_query.clone();
        let s = match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Word(v)) if v.within().is_none() => v.copy(),
            Some(View::Slides(v)) => v.selected_text().unwrap_or_default(),
            _ => String::new(),
        };
        let s = s.trim();
        if !s.is_empty() && s.len() <= LONGEST && !s.contains(['\n', '\t', '\u{1}']) {
            self.query = Some(TextField::new(s));
            self.find_again();
            self.habits.first_hit &= !self.was_on_hit();
        } else if !last.is_empty() {
            self.query = Some(TextField::new(&last));
            self.find_again_here();
            self.habits.offered = self.query.is_some();
        }
    }
    pub(super) fn go_to_hit(&mut self, d: i32) {
        if self.habits.offered {
            self.find_again();
        }
        // The first time it is to the first one from the cursor.
        let first = std::mem::take(&mut self.habits.first_hit);
        self.next(if first && d > 0 { 0 } else { d });
    }
    /// With what was found selected in a document just opened, the ribbon tells how it is: that needs the editor.
    pub(super) fn write_where_found(&mut self) {
        if matches!(self.view(), Some(View::Word(v)) if v.found_unread()) {
            // If it cannot be edited, that is said on writing.
            let _ = self.load_word();
        }
    }
    /// What has just been found was already selected, so the next one is another.
    pub(super) fn was_on_hit(&mut self) -> bool {
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Sheet(v)) => v.was_on_hit(),
            Some(View::Word(v)) => v.hit_selected(),
            Some(View::Slides(v)) => v.was_on_match(),
            _ => false,
        }
    }
    fn only_selected(&mut self) {
        let Some(p) = self.tabs.get_mut(self.current) else { return };
        let moves = Some(p.editor.as_ref().map_or(0, ::spreadsheet::edit::Editor::moves));
        match &mut p.view {
            View::Word(v) => {
                let on = v.within().is_none();
                v.search_selection(on);
            }
            View::Sheet(v) => {
                v.only = match v.only.take() {
                    Some(_) => None,
                    None => {
                        let objects = v.chosen_with_words();
                        let ranges = if objects.is_empty() { v.selections() } else { vec![] };
                        Some(crate::sheet_view::Only { sheet: v.idx, ranges, objects, moves })
                    }
                }
            }
            _ => {}
        }
    }
    /// Selects all the results at once and leaves the search, so that a format or a key is for them.
    fn select_all_found(&mut self) {
        if !self.leave_shape_text() {
            return;
        }
        let n = match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Word(v)) => v.select_matches(),
            Some(View::Sheet(v)) => {
                let i = v.idx;
                let r: Vec<_> = v.matches.iter().filter(|m| m.0 == i).map(|m| ::spreadsheet::Range::single(m.1, m.2)).collect();
                if r.is_empty() {
                    // Only in shapes: these are chosen.
                    let mut objects: Vec<usize> = v.in_shapes.iter().filter(|x| x.sheet == i).map(|x| x.object).collect();
                    objects.dedup();
                    v.pick(objects.iter().map(|k| Item::Object(*k)).collect());
                    objects.len()
                } else {
                    v.choose_many(&r);
                    v.selections().len().min(r.len())
                }
            }
            _ => 0,
        };
        if n > 0 {
            self.close_search();
            self.notify(if n == 1 { crate::lang::tr("1 resultado").to_string() } else { trf!("{} resultados", n) });
        }
    }
    fn go_to_result(&mut self, k: usize) {
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Sheet(v)) if k < v.hit_count() => v.which = k,
            Some(View::Word(v)) if k < v.matches.len() => v.which = k,
            Some(View::Slides(v)) if k < v.extra.matches.len() => v.extra.which = k,
            _ => return,
        }
        self.habits.first_hit = false;
        self.next(0);
        if let Some(l) = &mut self.herr.list {
            // The chosen row stays in view.
            if k < l.from {
                l.from = k;
            } else if k >= l.from + LIST_ROWS {
                l.from = k + 1 - LIST_ROWS;
            }
        }
    }
    /// Entries of the File menu for every app.
    pub(super) fn tools_file_menu(&self) -> Vec<bar::Choice> {
        let doc = self.tabs.get(self.current).is_some_and(|p| !p.is_loading && matches!(p.view, View::Sheet(_) | View::Word(_) | View::Slides(_)));
        if !doc {
            return vec![];
        }
        vec![bar::op("Propiedades…", "", Action::Herr(Hr::Properties))]
    }
    /// Entries of the Tools menu for every app.
    pub(super) fn tools_menu(&self, mark: &dyn Fn(bool, &str) -> String) -> Vec<bar::Choice> {
        if !matches!(self.view(), Some(View::Sheet(_) | View::Word(_) | View::Slides(_))) {
            return vec![];
        }
        let mut v = vec![bar::op(mark(false, "Caracteres especiales…"), "", Action::Herr(Hr::SpecialChars))];
        v.extend(self.typography_tools(mark));
        v
    }
    /// Panels of this module that take every key, before anything else.
    pub(super) fn tools_panel_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<Option<WindowCommand>> {
        self.bar_key(k, m).or_else(|| self.special_chars_key(k, m, text)).or_else(|| self.link_key(k, m))
    }
    pub(super) fn paint_tools(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        self.paint_special_chars(o, aw, ah, t);
    }
    /// Results and the current one, in any kind of document.
    pub(super) fn match_count(&self) -> (usize, usize) {
        match self.view() {
            Some(View::Sheet(v)) => (v.hit_count(), v.which),
            Some(View::Word(v)) => (v.matches.len(), v.which),
            Some(View::Slides(v)) => (v.extra.matches.len(), v.extra.which),
            _ => (0, 0),
        }
    }
    /// Keys for the find bar's options and its list, before the bar's own keys.
    pub(super) fn tools_key(&mut self, k: Key, m: Mods) -> Option<Option<WindowCommand>> {
        self.query.as_ref()?;
        if m.alt && !m.ctrl {
            let sheet = matches!(self.view(), Some(View::Sheet(_)));
            let a = match k {
                Key::Char('c') => Hr::Choice(0),
                Key::Char('w') => Hr::Choice(1),
                Key::Char('r') => Hr::Choice(2),
                Key::Char('q') => Hr::Choice(4),
                Key::Char('p') => Hr::Choice(8),
                Key::Char('x') if self.selection_to_search().is_some() => Hr::Choice(5),
                Key::Char('s') if self.several_sheets() => Hr::Choice(3),
                Key::Char('l') if sheet => Hr::Choice(6),
                Key::Char('m') if sheet => Hr::Choice(7),
                Key::Enter => Hr::FindAll,
                Key::Char('f') => return Some(self.shared_cmd(shared::Cmd::FindFormat)),
                _ => return None,
            };
            return Some(self.tools_op(a));
        }
        self.herr.list.as_ref()?;
        let (n, c) = self.match_count();
        match k {
            Key::Esc => self.herr.list = None,
            Key::Up | Key::Down if n > 0 => {
                let d = if k == Key::Up { n - 1 } else { 1 };
                self.go_to_result((c + d) % n);
            }
            Key::PageUp | Key::PageDown if n > 0 => {
                let k2 = if k == Key::PageUp { c.saturating_sub(LIST_ROWS) } else { (c + LIST_ROWS).min(n - 1) };
                self.go_to_result(k2);
            }
            _ => return None,
        }
        Some(None)
    }
    /// Wheel over the list scrolls it.
    pub(super) fn tools_wheel(&mut self, dy: f64) -> bool {
        let Some(c) = self.areas.iter().find(|z| z.1 == Action::Herr(Hr::FindAll) && z.0[3] > 40.).map(|z| z.0) else { return false };
        if !inside(c, self.mouse.0, self.mouse.1) {
            return false;
        }
        let n = self.match_count().0;
        if let Some(l) = &mut self.herr.list {
            l.from = (l.from as i64 + self.wheel.rows(("matches", 0), dy, 3)).clamp(0, n.saturating_sub(LIST_ROWS) as i64) as usize;
        }
        true
    }

    // ---------- Drawing ----------

    /// The option toggles, ending at `right`. Returns the width they take.
    pub(super) fn option_buttons(&mut self, o: &mut Vec<Command>, right: f32, y: f32, t: &Theme) -> f32 {
        let b = self.herr.options;
        let format = !self.shared.format.empty();
        let choice = |i| Action::Herr(Hr::Choice(i));
        let mut buttons = vec![
            ("Aa", b.caps, "Distinguir mayúsculas (Alt+C)", choice(0)),
            ("á=a", b.accents, "No distinguir los acentos (Alt+Q)", choice(4)),
            ("«ab»", b.word, "Solo palabras completas (Alt+W)", choice(1)),
            ("a≈o", b.similar, "Palabras parecidas (Alt+P)", choice(8)),
            (".*", b.regex, "Expresiones regulares (Alt+R)", choice(2)),
            ("A¶", format, "Buscar por formato y estilo (Alt+F)", Action::Shared(shared::Cmd::FindFormat)),
        ];
        if self.several_sheets() {
            buttons.push((crate::lang::tr("Hojas"), self.herr.everywhere, "Buscar en todas las hojas (Alt+S)", choice(3)));
        }
        if let Some(on) = self.selection_to_search() {
            buttons.push((crate::lang::tr("Selección"), on, "Buscar solo en lo elegido (Alt+X)", choice(5)));
        }
        if matches!(self.view(), Some(View::Sheet(_))) {
            buttons.push(("…", self.herr.whole || self.in_formulas(), "Celdas enteras o en las fórmulas", Action::Herr(Hr::More)));
        }
        let widths: Vec<f32> = buttons.iter().map(|x| self.raw_width(x.0, 13., false) + 12.).collect();
        let total: f32 = widths.iter().sum::<f32>() + 2. * widths.len() as f32;
        let mut bx = right - total;
        for ((s, on, help, action), w) in buttons.into_iter().zip(widths) {
            let c = [bx, y, w, 26.];
            let over = inside(c, self.mouse.0, self.mouse.1);
            if on || over {
                o.push(Command::Rect { x: c[0], y: c[1], w, h: 26., color: t.over });
            }
            if on {
                o.extend(render::frame(c[0], c[1], w, 26., 1., t.accent));
            }
            if over {
                self.help = Some((help, self.mouse.0, self.mouse.1));
            }
            self.raw_label(o, s, bx + 6., y + 13., 13., t.text, false);
            access::named(c, help);
            access::pressed(c, on);
            self.areas.push((c, action));
            bx += w + 2.;
        }
        total
    }
    /// The list of every result, under the find bar at `x, y` and `w` wide.
    pub(super) fn paint_results(&mut self, o: &mut Vec<Command>, x: f32, y: f32, w: f32, t: &Theme) {
        let Some(from) = self.herr.list.as_ref().map(|l| l.from) else { return };
        let (n, which) = self.match_count();
        let rows = n.clamp(1, LIST_ROWS.max(1));
        let h = 28. + rows as f32 * ROW_HEIGHT + 6.;
        o.push(Command::Overlay { x: x + 2., y: y + 3., w, h, color: 0, alpha: 0.15 });
        o.push(Command::Rect { x, y, w, h, color: t.bar });
        o.extend(render::frame(x, y, w, h, 1., t.line));
        // Covers what is under it; the wheel scrolls it.
        self.areas.push(([x, y, w, h], Action::Herr(Hr::FindAll)));
        let title = match n {
            0 => crate::lang::tr("Sin resultados").to_string(),
            1 => crate::lang::tr("1 resultado").to_string(),
            n => trf!("{} resultados", n),
        };
        self.raw_label(o, &title, x + 10., y + 14., 13., t.muted, false);
        if n > 0 && matches!(self.view(), Some(View::Sheet(_) | View::Word(_))) {
            let w2 = self.width("Elegir todos", SIZE, false) + 20.;
            self.button(o, "Elegir todos", x + w - w2 - 4., y + 2., 24., Action::Herr(Hr::SelectAll), t);
        }
        let from = from.min(n.saturating_sub(LIST_ROWS));
        let mut yy = y + 28.;
        for k in from..(from + LIST_ROWS).min(n) {
            let (position, text) = self.result_row(k);
            let c = [x + 3., yy, w - 6., ROW_HEIGHT];
            if k == which {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.active_header });
            } else if inside(c, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.over });
            }
            self.raw_clipped(o, &position, x + 10., yy + ROW_HEIGHT / 2., 90., 13., t.muted);
            self.raw_clipped(o, &text, x + 104., yy + ROW_HEIGHT / 2., w - 116., 13., t.text);
            self.areas.push((c, Action::Herr(Hr::Hit(k as u32))));
            yy += ROW_HEIGHT;
        }
    }
    /// Where result `k` is and its text around it.
    fn result_row(&mut self, k: usize) -> (String, String) {
        let outside = (String::new(), String::new());
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Sheet(v)) => {
                let (i, f, c) = match v.hit(k) {
                    Some(Hit::Cell(i, f, c)) => (i, f, c),
                    Some(Hit::Shape(x)) => {
                        let kind = crate::lang::tr("Forma");
                        let (s, [a, b]) = v.told_around(&x).unwrap_or_default();
                        let place = if v.everywhere { format!("{} {kind}", v.workbook.sheets[x.sheet].name) } else { kind.to_string() };
                        return (place, context(&s, a, b));
                    }
                    None => return outside,
                };
                let Some(h) = v.workbook.sheets.get(i) else { return outside };
                let cell = ::spreadsheet::r1c1::name(::spreadsheet::Range::single(f, c));
                (if v.everywhere { format!("{} {cell}", h.name) } else { cell }, v.workbook.visible(h, f, c))
            }
            Some(View::Word(v)) => {
                let Some((i, r)) = v.matches.get(k) else { return outside };
                let (Some(&(q0, a, _)), Some(&(q1, _, b))) = (r.first(), r.last()) else { return outside };
                let Some(p) = v.pages.get(*i) else { return outside };
                // The pieces of the page around it, as one line.
                let (mut t, mut from, mut until) = (String::new(), 0, 0);
                for (q, x) in p.texts.iter().enumerate().take(q1 + 8).skip(q0.saturating_sub(8)) {
                    if q == q0 {
                        from = t.len() + a;
                    }
                    if q == q1 {
                        until = t.len() + b;
                    }
                    t += &x.shape.text;
                    if x.following == layout::After::Paragraph && q >= q1 {
                        break;
                    } else if x.following == layout::After::Paragraph && q < q0 {
                        // Only the paragraph of the result.
                        t.clear();
                    } else if x.following != layout::After::Nothing {
                        t.push(' ');
                    }
                }
                (trf!("Página {}", i + 1), context(&t, from, until))
            }
            Some(View::Slides(v)) => {
                let drawing = v.is_drawing();
                let Some(h) = v.extra.matches.get(k).cloned() else { return outside };
                let t = v.editor.as_mut().map(|e| e.logical(h.slide, h.body, h.from.p)).unwrap_or_default();
                let position = if drawing { trf!("Página {}", h.slide + 1) } else { trf!("Diapositiva {}", h.slide + 1) };
                (position, context(&t, h.from.i, if h.until.p == h.from.p { h.until.i } else { t.len() }))
            }
            _ => outside,
        }
    }
}

/// A short piece of `t` around bytes `a..b`, on one line.
fn context(t: &str, a: usize, b: usize) -> String {
    let (a, b) = (a.min(t.len()), b.min(t.len()).max(a.min(t.len())));
    if !t.is_char_boundary(a) || !t.is_char_boundary(b) {
        return t.chars().take(80).collect();
    }
    let before: Vec<char> = t[..a].chars().rev().take(24).collect();
    let mut s: String = before.into_iter().rev().collect();
    if s.len() < a {
        s.insert(0, '…');
    }
    s += &t[a..b];
    s.extend(t[b..].chars().take(60));
    s.replace(['\n', '\t'], " ")
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    fn write(b: &mut Bench, s: &str) {
        for c in s.chars() {
            let t = c.to_string();
            let k = if c == '\n' { Key::Enter } else { Key::Char(c.to_lowercase().next().unwrap_or(c)) };
            b.app.key(k, Mods::default(), Some(&t));
        }
        b.paint();
    }
    fn alt(b: &mut Bench, k: Key) {
        b.app.key(k, Mods { alt: true, ..Default::default() }, None);
        b.paint();
    }
    fn find(b: &mut Bench, s: &str) {
        b.key(Key::Char('f'), true);
        if let Some(c) = &mut b.app.query {
            c.all();
            c.insert("");
        }
        write(b, s);
    }

    /// Selecting what was found in a long table looks at the table once, not once for each.
    #[test]
    fn all_the_matches_of_a_table() {
        let mut q = ooxml::Package::from_bytes(document::edit::Editor::blank().bytes().unwrap()).unwrap();
        let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
        let row = format!("<w:tr>{}</w:tr>", "<w:tc><w:p><w:r><w:t>una casa</w:t></w:r></w:p></w:tc>".repeat(2));
        let table = format!("<w:body><w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid>{}</w:tbl>", row.repeat(200));
        q.set("word/document.xml", x.replacen("<w:body>", &table, 1).into_bytes());
        let mut b = Bench::new();
        b.open("t.docx", &q.write().unwrap());
        b.app.prepare_word().unwrap();
        find(&mut b, "casa");
        b.action(Action::Herr(Hr::FindAll));
        let n = crate::word_view::CELL_ENDS.get();
        b.action(Action::Herr(Hr::SelectAll));
        b.paint();
        b.action(Action::Copy);
        let n = crate::word_view::CELL_ENDS.get() - n;
        assert!((1..10).contains(&n), "{n}");
    }
    /// Results in all the sheets, one after another, and replaced in one step.
    #[test]
    fn all_the_sheets() {
        let mut b = Bench::table();
        b.a("F1");
        b.type_chars("Norte lejano");
        b.action(Action::NewSheet);
        b.a("B3");
        b.type_chars("al norte");
        b.a("A1");
        find(&mut b, "norte");
        let state = |b: &Bench| match b.app.view() {
            Some(View::Sheet(v)) => (v.hit_count(), v.which, v.idx),
            _ => panic!("not a sheet"),
        };
        assert_eq!(state(&b).0, 1);
        let here = state(&b).2;
        alt(&mut b, Key::Char('s'));
        let (n, _, _) = state(&b);
        assert!(n >= 3, "{n}");
        // It does not leave the sheet until it is asked to, and comes back around.
        assert_eq!(state(&b).2, here);
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..n {
            b.action(Action::Next(1));
            seen.insert((state(&b).2, state(&b).1));
        }
        assert_eq!(seen.len(), n);
        assert_eq!(seen.iter().map(|x| x.0).collect::<std::collections::BTreeSet<_>>().len(), 2);
        b.action(Action::Herr(Hr::FindAll));
        assert!(b.app.result_row(0).0.contains(' '), "{:?}", b.app.result_row(0));
        b.action(Action::Herr(Hr::FindAll));
        // Looking at another sheet does not move away from it.
        b.action(Action::Sheet(here));
        assert_eq!(state(&b).2, here);
        b.action(Action::ReplaceField);
        write(&mut b, "Sur");
        // One by one: that of another sheet is shown first, and changed the second time.
        let (all, _, _) = state(&b);
        b.action(Action::Replace(false));
        // It was the only one here: the next one is shown.
        assert_eq!((state(&b).0, state(&b).2), (all - 1, 1 - here));
        b.action(Action::Sheet(here));
        b.action(Action::Replace(false));
        assert_eq!((state(&b).0, state(&b).2), (all - 1, 1 - here));
        b.action(Action::Replace(false));
        assert_eq!(state(&b).0, all - 2);
        b.action(Action::Undo);
        b.action(Action::Undo);
        assert_eq!(state(&b).0, all);
        b.action(Action::Sheet(here));
        b.action(Action::Replace(true));
        let text = |b: &Bench, i: usize, a: &str| {
            let Some(View::Sheet(v)) = b.app.view() else { panic!("not a sheet") };
            let (f, c) = ::spreadsheet::cell_ref(a).unwrap();
            v.workbook.visible(&v.workbook.sheets[i], f, c)
        };
        let other = 1 - here;
        assert_eq!((text(&b, here, "B3"), text(&b, other, "F1")), ("al Sur".into(), "Sur lejano".into()));
        b.action(Action::CloseSearch);
        b.key(Key::Char('z'), true);
        assert_eq!((text(&b, here, "B3"), text(&b, other, "F1")), ("al norte".into(), "Norte lejano".into()));
    }

    #[test]
    fn whole_cells_formulas_and_the_selection() {
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.app.paste("ab\t1\nabc\t2\nab\t=B1+B2\nx\t3\n");
        b.paint();
        find(&mut b, "ab");
        let got = |b: &Bench| match b.app.view() {
            Some(View::Sheet(v)) => v.matches.iter().map(|m| (m.1, m.2)).collect::<Vec<_>>(),
            _ => panic!("not a sheet"),
        };
        assert_eq!(got(&b), [(0, 0), (1, 0), (2, 0)]);
        alt(&mut b, Key::Char('l'));
        assert_eq!(got(&b), [(0, 0), (2, 0)]);
        alt(&mut b, Key::Char('l'));
        find(&mut b, "3");
        assert_eq!(got(&b), [(2, 1), (3, 1)]);
        find(&mut b, "b1");
        assert!(got(&b).is_empty());
        alt(&mut b, Key::Char('m'));
        assert_eq!(got(&b), [(2, 1)]);
        // Replaced in the formula itself.
        b.action(Action::ReplaceField);
        write(&mut b, "B4");
        b.action(Action::Replace(true));
        let text = |b: &Bench, f, c| match b.app.view() {
            Some(View::Sheet(v)) => v.workbook.visible(&v.workbook.sheets[0], f, c),
            _ => String::new(),
        };
        assert_eq!(text(&b, 2, 1), "5");
        b.action(Action::CloseSearch);
        // One cell alone is no place to search in.
        b.a("A1");
        find(&mut b, "ab");
        alt(&mut b, Key::Char('x'));
        assert_eq!(got(&b).len(), 3);
        b.action(Action::CloseSearch);
        b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read("A2:A3").unwrap());
        find(&mut b, "ab");
        assert_eq!(got(&b), [(1, 0), (2, 0)]);
        alt(&mut b, Key::Char('x'));
        assert_eq!(got(&b).len(), 3);
        b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read("A2:A3").unwrap());
        alt(&mut b, Key::Char('x'));
        assert_eq!(got(&b), [(1, 0), (2, 0)]);
        // Going through them does not narrow it, and closing the bar forgets it.
        b.action(Action::Next(1));
        b.action(Action::Next(1));
        assert_eq!(got(&b), [(1, 0), (2, 0)]);
        b.action(Action::Herr(Hr::More));
        b.key(Key::Esc, false);
        b.action(Action::CloseSearch);
        b.a("A1");
        find(&mut b, "ab");
        assert_eq!(got(&b).len(), 3);
    }

    #[test]
    fn each_option_has_its_key() {
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.app.paste("casa\ncosa\ncasas y cosas\n");
        b.a("D9");
        find(&mut b, "casa");
        let press = |b: &mut Bench, k: char| b.app.key(Key::Char(k), Mods { alt: true, ..Default::default() }, None);
        let state = |b: &Bench| (b.app.herr.options.similar, b.app.herr.whole, b.app.in_formulas());
        assert_eq!((state(&b), b.app.match_count().0), ((false, false, false), 2));
        press(&mut b, 'p');
        assert_eq!((state(&b), b.app.match_count().0), ((true, false, false), 3));
        press(&mut b, 'l');
        assert_eq!((state(&b), b.app.match_count().0), ((true, true, false), 2));
        press(&mut b, 'p');
        assert_eq!((state(&b), b.app.match_count().0), ((false, true, false), 1));
        press(&mut b, 'm');
        assert_eq!(state(&b), (false, true, true));
    }
    /// What was selected to search in is a place of the workbook as it was: if sheets, rows or
    /// columns move, «replace all» must not change other cells.
    #[test]
    fn the_selection_is_forgotten_when_the_workbook_moves() {
        use ::spreadsheet::edit::{Axis2, Editor};
        use ::spreadsheet::Workbook;
        type Change = fn(&mut Editor, &mut Workbook) -> Result<(), String>;
        let changes: [(&str, Change); 9] = [
            ("insert rows", |e, l| e.insert(l, 0, Axis2::Rows, 0, 1)),
            ("delete rows", |e, l| e.remove_rows(l, 0, 0, 1)),
            ("insert columns", |e, l| e.insert(l, 0, Axis2::Columns, 0, 1)),
            ("delete columns", |e, l| e.insert(l, 0, Axis2::Columns, 0, -1)),
            ("move the sheet", |e, l| e.move_sheet(l, 0, 1)),
            ("insert a sheet", |e, l| e.add_sheet(l, 0).and_then(|i| e.move_sheet(l, i, 0))),
            ("delete the sheet", |e, l| e.remove_sheet(l, 0)),
            ("hide the sheet", |e, l| e.hide_sheet(l, 0, true)),
            ("move cells", |e, l| e.insert(l, 0, Axis2::Rows, 2, 3)),
        ];
        for (name, change) in changes {
            for undone in [false, true] {
                let mut b = Bench::new();
                b.app.make(Action::New);
                b.action(Action::NewSheet);
                for i in [1, 0] {
                    b.app.sheet_view().unwrap().go_to_sheet(i);
                    b.a("A1");
                    // Only those of the first sheet with a «yes» are going to be selected.
                    b.app.paste(if i == 0 { "ab\tab\tno\nab\tab\tyes\nab\tab\tyes\nab\tab\tno\nab\tab\tno\n" } else { "ab\tab\tno\nab\tab\tno\nab\tab\tno\nab\tab\tno\n" });
                }
                let run = |b: &mut Bench| b.app.edit(|e, v| change(e, &mut v.workbook)).unwrap_or_else(|| panic!("{name}: {:?}", b.app.tabs[0].note));
                if undone {
                    run(&mut b);
                    b.app.sheet_view().unwrap().go_to_sheet(0);
                }
                let place = if undone { "A1:B1" } else { "A2:B3" };
                b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read(place).unwrap());
                find(&mut b, "ab");
                assert_eq!(b.app.sheet_view().unwrap().only.as_ref().map(|x| x.ranges.len()), Some(1), "{name}");
                b.action(Action::ReplaceField);
                write(&mut b, "zz");
                let had = |b: &mut Bench| {
                    let l = &b.app.sheet_view().unwrap().workbook;
                    l.sheets.iter().map(|h| (0..12).flat_map(|f| (0..5).map(move |c| (f, c))).filter(|(f, c)| l.visible(h, *f, *c) == "zz").count()).sum::<usize>()
                };
                if undone { b.app.sheet_undo(false) } else { run(&mut b) }
                b.paint();
                b.app.replace(true);
                // The bar is closed: nothing is replaced until it is asked for again.
                assert!(b.app.query.is_none(), "{name}, undone: {undone}");
                assert_eq!(had(&mut b), 0, "{name}, undone: {undone}");
                assert!(b.app.sheet_view().unwrap().only.is_none(), "{name}, undone: {undone}");
            }
        }
        // Writing in the cells does not move them.
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.app.paste("ab\nab\nab\n");
        b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read("A2:A3").unwrap());
        find(&mut b, "ab");
        b.action(Action::ReplaceField);
        write(&mut b, "zz");
        b.action(Action::Replace(false));
        b.app.sheet_undo(false);
        b.action(Action::Replace(true));
        let l = &b.app.sheet_view().unwrap().workbook;
        assert_eq!((0..3).map(|f| l.visible(&l.sheets[0], f, 0)).collect::<Vec<_>>(), ["ab", "zz", "zz"]);
    }
    /// The results of a search that began before a change are of cells that may be others now.
    #[test]
    fn late_results_of_before_a_change_are_not_used() {
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.app.paste(&format!("x\naguja\n{}aguja\n", "x\n".repeat(60_000)));
        b.wait();
        b.app.sheet_view().unwrap().choose(::spreadsheet::Range::single(0, 0));
        find(&mut b, "aguja");
        assert!(b.app.sheet_view().unwrap().only.is_none());
        assert!(b.app.searching.is_some());
        // What is left is searched here and now, before the other one ends.
        b.app.edit(|e, v| e.remove_rows(&mut v.workbook, 0, 2, 59_990)).unwrap();
        let now = |b: &mut Bench| b.app.sheet_view().unwrap().matches.clone();
        let right = now(&mut b);
        assert_eq!(right, [(0, 1, 0), (0, 12, 0)]);
        assert!(b.app.searching.is_none());
        while let Ok(e) = b.rx.recv_timeout(std::time::Duration::from_millis(500)) {
            b.app.handle_event(e);
        }
        assert_eq!(now(&mut b), right);
    }
    /// A file that changes on disk is another workbook.
    #[test]
    fn the_selection_is_forgotten_when_the_file_is_read_again() {
        let mut b = Bench::new();
        let tmp = testdir::TempDir::new("only-reload");
        let p = tmp.join("a.csv");
        std::fs::write(&p, "ab\nab\nab\n").unwrap();
        b.app.open(p.clone());
        b.wait();
        b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read("A2:A3").unwrap());
        find(&mut b, "ab");
        assert_eq!(b.app.match_count().0, 2);
        std::fs::write(&p, "ab\nab\nab\nab and more\n").unwrap();
        b.app.open(p);
        b.wait();
        assert!(b.app.query.is_none() && b.app.sheet_view().unwrap().only.is_none());
    }

    /// Ten sheets of 100,000 rows. SHEETS=1 looks only in the first one, NONE=1 in none.
    /// `cargo test --release -p app time_all_the_sheets -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn time_all_the_sheets() {
        let line = |i: usize| format!("{i};Cliente {};{}.5;Zona {};2026-01-05\n", i * 7919 % 9000, i % 977, i % 13);
        let mut l = ::spreadsheet::csv::read((0..100_000).map(line).collect(), "a".into());
        l.sheets = vec![l.sheets[0].clone(); 10];
        let mut b = Bench::new();
        b.app.add_tab("a".into(), View::Sheet(Box::new(crate::sheet_view::SheetView::fresh(l))));
        if std::env::var("NONE").is_ok() {
            return;
        }
        find(&mut b, "");
        if std::env::var("SHEETS").is_err() {
            b.app.tools_op(Hr::Choice(3));
        }
        let t = std::time::Instant::now();
        write(&mut b, "Cliente 777");
        println!("eleven keys, painted: {:?}", t.elapsed());
        let (l, sheets, p) = match b.app.view() {
            Some(View::Sheet(v)) => (v.workbook.clone(), v.scope(), b.app.master_of("Cliente 777").unwrap()),
            _ => panic!("not a sheet"),
        };
        let t = std::time::Instant::now();
        let n = crate::sheet_view::found(&l, &sheets, &p, &Default::default());
        println!("the search: {:?}, {} found", t.elapsed(), n.len());
        let t = std::time::Instant::now();
        if let Some(View::Sheet(v)) = b.app.tabs.last_mut().map(|t| &mut t.view) {
            v.set_hits(n, vec![]);
            v.next(1);
        }
        b.paint();
        println!("its results: {:?}", t.elapsed());
        let t = std::time::Instant::now();
        b.app.searching = None;
        b.app.replacement = Some(TextField::new("Otro"));
        b.app.replace(true);
        println!("all replaced: {:?}", t.elapsed());
    }

    #[test]
    fn short_context() {
        assert_eq!(context("hola mundo", 5, 10), "hola mundo");
        let t = format!("{}clave{}", "x".repeat(40), "y".repeat(100));
        let c = context(&t, 40, 45);
        assert!(c.starts_with('…') && c.contains("clave") && c.chars().count() < 100, "{c}");
        assert_eq!(context("ñ", 1, 1), "ñ");
    }

    #[test]
    fn sheet_with_options_and_regexes() {
        let mut b = Bench::new();
        b.action(Action::New);
        write(&mut b, "Dos\ndos y tres\nadosado\n23\n");
        find(&mut b, "dos");
        assert_eq!(b.app.match_count().0, 3);
        alt(&mut b, Key::Char('w'));
        assert_eq!(b.app.match_count().0, 2, "solo palabras completas");
        alt(&mut b, Key::Char('c'));
        assert_eq!(b.app.match_count().0, 1, "y con mayúsculas");
        alt(&mut b, Key::Char('c'));
        alt(&mut b, Key::Char('w'));
        // A regular expression: numbers of two digits.
        alt(&mut b, Key::Char('r'));
        find(&mut b, "^\\d\\d$");
        assert_eq!(b.app.match_count().0, 1);
        // Not valid: no results, and the bar says why.
        find(&mut b, "(\\d");
        assert_eq!((b.app.match_count().0, b.app.herr.failure), (0, Some(RegexError::Paren)));
        // Replace every match with a group.
        find(&mut b, "(\\w+) y (\\w+)");
        b.app.make(Action::ReplaceField);
        write(&mut b, "$2 o $1");
        b.app.make(Action::Replace(true));
        let Some(View::Sheet(v)) = b.app.view() else { panic!() };
        let h = v.sheet().unwrap();
        assert_eq!(v.workbook.visible(&h, 1, 0), "tres o dos");
    }

    #[test]
    fn results_list() {
        let mut b = Bench::new();
        let rows: String = (0..30).map(|i| format!("fila {i};x\n")).collect();
        b.open("l.csv", rows.as_bytes());
        find(&mut b, "fila");
        assert_eq!(b.app.match_count().0, 30);
        alt(&mut b, Key::Enter);
        assert!(b.app.herr.list.is_some());
        // Ten rows in view, each a place and its text.
        let rows: Vec<_> = b.app.areas.iter().filter(|z| matches!(z.1, Action::Herr(Hr::Hit(_)))).collect();
        assert_eq!(rows.len(), LIST_ROWS);
        assert_eq!(b.app.result_row(2), ("A3".to_string(), "fila 2".to_string()));
        b.action(Action::Herr(Hr::Hit(4)));
        assert_eq!(b.app.match_count().1, 4);
        // Arrows move along it, also past the rows in view.
        for _ in 0..8 {
            b.key(Key::Down, false);
        }
        assert_eq!(b.app.match_count().1, 12);
        assert_eq!(b.app.herr.list.as_ref().map(|l| l.from), Some(3));
        b.key(Key::Esc, false);
        assert!(b.app.herr.list.is_none() && b.app.query.is_some(), "Esc closes the list first");
        b.key(Key::Esc, false);
        assert!(b.app.query.is_none());
    }

    #[test]
    fn text_with_regexes() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        write(&mut b, "uno 12 dos 345\ntres 6");
        b.key(Key::Char('h'), true);
        alt(&mut b, Key::Char('r'));
        write(&mut b, "\\d+");
        assert_eq!(b.app.match_count().0, 3);
        alt(&mut b, Key::Enter);
        assert_eq!(b.app.result_row(1).1, "uno 12 dos 345");
        b.app.focus = Some(FieldId::ReplaceField);
        write(&mut b, "[&]");
        b.app.make(Action::Replace(true));
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let mut t = vec![];
        document::paragraphs(&v.editor().unwrap().doc.sections[0].blocks, &mut |p| t.push(p.text()));
        assert_eq!(t, ["uno [12] dos [345]", "tres [6]"]);
    }

    #[test]
    fn found_in_the_selection_and_all_chosen() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        write(&mut b, "camion camión\nCamión rojo\ncamión");
        let editor = |b: &mut Bench, f: &mut dyn FnMut(&mut document::edit::Editor)| match &mut b.app.tabs[0].view {
            View::Word(v) => v.with_editor_mut(|e| f(e)).unwrap(),
            _ => panic!(),
        };
        // Several paragraphs selected: it starts by looking only there.
        b.key(Key::Home, true);
        b.app.key(Key::Down, Mods { shift: true, ..Default::default() }, None);
        b.app.key(Key::End, Mods { shift: true, ..Default::default() }, None);
        b.paint();
        find(&mut b, "camión");
        assert_eq!((b.app.selection_to_search(), b.app.match_count().0), (Some(true), 2));
        alt(&mut b, Key::Char('q'));
        assert_eq!(b.app.match_count().0, 3, "accents aside");
        alt(&mut b, Key::Char('r'));
        alt(&mut b, Key::Char('p'));
        assert!(b.app.herr.options.similar && !b.app.herr.options.regex && b.app.match_count().0 >= 3, "similar");
        alt(&mut b, Key::Char('p'));
        alt(&mut b, Key::Char('x'));
        assert_eq!(b.app.match_count().0, 4, "everywhere");
        // All of them chosen, and what is done next is for all.
        alt(&mut b, Key::Enter);
        b.action(Action::Herr(Hr::SelectAll));
        assert!(b.app.query.is_none());
        b.key(Key::Char('b'), true);
        let mut bold = vec![];
        editor(&mut b, &mut |e| document::paragraphs(&e.doc.sections[0].blocks, &mut |p| bold.extend(p.chunks.iter().filter(|c| c.prop.bold).filter_map(|c| if let document::RunContent::Text(t) = &c.content { Some(t.clone()) } else { None }))));
        assert_eq!(bold, ["camion", "camión", "Camión", "camión"]);
    }

    /// Found in a review: replacing all, undoing and replacing again closed the program.
    #[test]
    fn the_selection_searched_survives_undoing() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        write(&mut b, "hola\n");
        b.key(Key::Char('b'), true);
        write(&mut b, "ñandú azul marino");
        b.key(Key::Home, true);
        b.app.key(Key::Down, Mods { shift: true, ..Default::default() }, None);
        for _ in 0..5 {
            b.app.key(Key::Right, Mods { shift: true, ..Default::default() }, None);
        }
        b.paint();
        find(&mut b, "");
        b.app.shared.format.bold = Some(true);
        b.app.find_again();
        assert_eq!((b.app.selection_to_search(), b.app.match_count().0), (Some(true), 1));
        b.app.make(Action::ReplaceField);
        write(&mut b, "X");
        for _ in 0..3 {
            b.app.make(Action::Replace(true));
            assert_eq!(text_of(&mut b), ["hola", "X azul marino"]);
            b.app.make(Action::Undo);
            assert_eq!((text_of(&mut b), b.app.match_count().0), (vec!["hola".to_string(), "ñandú azul marino".into()], 1));
        }
    }
    fn text_of(b: &mut Bench) -> Vec<String> {
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let mut t = vec![];
        document::paragraphs(&v.editor().unwrap().doc.sections[0].blocks, &mut |p| t.push(p.text()));
        t
    }

    #[test]
    fn replacing_goes_into_the_formulas() {
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.app.paste("1\t5\n1\t=A1+1\n2\t=A2*3\n");
        b.paint();
        let got = |b: &Bench| match b.app.view() {
            Some(View::Sheet(v)) => v.matches.iter().map(|m| (m.1, m.2)).collect::<Vec<_>>(),
            _ => panic!("not a sheet"),
        };
        // Searching looks at what is seen, and replacing at what is written.
        find(&mut b, "a");
        assert!(got(&b).is_empty());
        b.action(Action::ReplaceField);
        assert_eq!(got(&b), [(1, 1), (2, 1)]);
        write(&mut b, "$a$");
        b.action(Action::Replace(true));
        let text = |b: &Bench| match b.app.view() {
            Some(View::Sheet(v)) => [1, 2].map(|f| v.workbook.edit_text(&v.workbook.sheets[0], f, 1)),
            _ => Default::default(),
        };
        assert_eq!(text(&b), ["=$A$1+1", "=$A$2*3"]);
        assert_eq!(b.app.tabs[b.app.current].note.as_deref(), Some("2 celdas cambiadas (2 con fórmula)"));
        b.action(Action::Undo);
        assert_eq!(text(&b), ["=A1+1", "=A2*3"]);
        // What would not be a formula changes nothing, and it is said.
        b.app.replacement = Some(TextField::new(")"));
        b.action(Action::Replace(true));
        assert_eq!(text(&b), ["=A1+1", "=A2*3"]);
        assert!(b.app.tabs[b.app.current].note.is_some());
        // Whoever turns it off has it off, and the results stay.
        b.app.focus = Some(FieldId::Search);
        alt(&mut b, Key::Char('m'));
        assert!(got(&b).is_empty());
        b.action(Action::ReplaceField);
        b.action(Action::ReplaceField);
        assert!(got(&b).is_empty());
    }

    #[test]
    fn a_new_text_is_the_rtf_it_is_saved_as() {
        let d = testdir::TempDir::new("rtf");
        std::fs::create_dir_all(&d).unwrap();
        let mut b = Bench::new();
        b.action(Action::NewDocument);
        for c in "Año {1}".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        let id = b.app.tabs[b.app.current].id;
        b.app.save_to(id, d.join("a.rtf"));
        let r = std::fs::read_to_string(d.join("a.rtf")).unwrap();
        assert!(r.starts_with("{\\rtf1") && r.contains("A\\u241?o \\{1\\}"), "{r}");
        let p = &b.app.tabs[b.app.current];
        assert!(!p.is_modified() && p.path == d.join("a.rtf"));
        // One that has its own file leaves a copy, and goes on with it.
        b.app.save_to(id, d.join("b.docx"));
        b.app.key(Key::Char('x'), Mods::default(), Some("x"));
        b.app.save_to(id, d.join("c.rtf"));
        let p = &b.app.tabs[b.app.current];
        assert!(p.is_modified() && p.path == d.join("b.docx") && d.join("c.rtf").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
