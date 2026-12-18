//! Help while typing formulas, in the cell and in the bar: a list of the functions that
//! start with what has been typed and, inside the parentheses, the syntax with the current
//! argument highlighted. The data comes from `sheet::catalog`.
//! Names and separators follow the engine's locale; arguments and help, the interface language.
use super::sheet::{word, CellEdit};
use super::*;
use ::spreadsheet::catalog::{self, Function};

/// What the help remembers while a cell is being typed.
#[derive(Clone, Default)]
pub(super) struct Help {
    /// Word for which a choice was made with the arrows, and which one.
    word: String,
    selected: usize,
    /// Text for which the list was closed with Esc: it does not come back until it changes.
    closed: Option<String>,
    /// Typing happens in the formula bar and not in the cell.
    bar: bool,
}

const MAX: usize = 8;
const ROW_H: f32 = 22.;

impl App {
    fn editing(&self) -> Option<&CellEdit> {
        self.tabs.get(self.current).and_then(|p| p.cell.as_ref())
    }
    fn cell_edit_mut(&mut self) -> Option<&mut CellEdit> {
        self.tabs.get_mut(self.current).and_then(|p| p.cell.as_mut())
    }
    /// Word that can be completed, the functions that start with it and the chosen one.
    fn candidates(&self) -> Option<(Vec<&'static Function>, usize)> {
        let c = self.editing()?;
        let t = &c.field.text;
        if !t.starts_with('=') || c.field.cur != c.field.anchor || c.arrowhead.is_some() || c.help.closed.as_deref() == Some(t) {
            return None;
        }
        if t[..c.field.cur].matches('"').count() % 2 == 1 {
            return None;
        }
        let p = word(&t[..c.field.cur]);
        if p.chars().count() < 2 || t[c.field.cur..].starts_with(|c: char| c.is_alphanumeric() || c == '(') {
            return None;
        }
        let v = catalog::suggestions(p, MAX);
        if v.is_empty() {
            return None;
        }
        let i = if c.help.word == p { c.help.selected.min(v.len() - 1) } else { 0 };
        Some((v, i))
    }
    /// Functions that start with what is being typed.
    pub(super) fn suggested(&self) -> Vec<String> {
        self.candidates().map_or(vec![], |(v, _)| v.iter().map(|f| f.name().to_string()).collect())
    }
    pub(super) fn complete(&mut self, f: &str) {
        let Some(c) = self.cell_edit_mut() else { return };
        let n = word(&c.field.text[..c.field.cur]).len();
        c.field.anchor = c.field.cur - n;
        c.field.insert(&format!("{f}("));
        self.mark();
    }
    /// A click on the cell or on the formula bar while typing.
    pub(super) fn type_in_bar(&mut self, bar: bool) {
        if let Some(c) = self.cell_edit_mut() {
            c.help.bar = bar;
        }
    }
    /// Arrows, Tab, Enter and Esc while the list is open. Returns whether they were its own.
    pub(super) fn help_key(&mut self, k: Key, m: Mods) -> bool {
        if m.ctrl || m.alt || (m.shift && k != Key::Tab) {
            return false;
        }
        let Some((v, i)) = self.candidates() else { return false };
        let n = v.len();
        match k {
            Key::Tab | Key::Enter => self.complete(v[i].name()),
            Key::Up | Key::Down => {
                let Some(c) = self.cell_edit_mut() else { return false };
                c.help.word = word(&c.field.text[..c.field.cur]).to_string();
                c.help.selected = if k == Key::Down { (i + 1) % n } else { (i + n - 1) % n };
            }
            Key::Esc => {
                let Some(c) = self.cell_edit_mut() else { return false };
                c.help.closed = Some(c.field.text.clone());
            }
            _ => return false,
        }
        self.mark();
        true
    }

    /// Draws the list or the syntax next to what is being typed: under the cell (`cell`,
    /// if visible) or under the formula bar.
    pub(super) fn paint_formula_help(&mut self, o: &mut Vec<Command>, t: &Theme, cell: Option<Rect>) {
        let Some(c) = self.editing() else { return };
        if !c.field.text.starts_with('=') {
            return;
        }
        let (text, cur, bar) = (c.field.text.clone(), c.field.cur, c.help.bar);
        let Some(z) = self.sheet_view().map(|v| v.body()) else { return };
        let anchor = if bar || cell.is_none() {
            // Below the bar, near the cursor; the bar leaves FORMULA_X px on the left.
            let fx = super::calc_tools::FORMULA_X;
            let before = &text[..cur - word(&text[..cur]).len()];
            let width = (z[2] - fx - 10.).max(10.);
            let dx = (self.width(&text[..cur], SIZE, false) - width + 4.).max(0.);
            let x = (fx + self.width(before, SIZE, false) - dx).clamp(fx, (z[0] + z[2] - 120.).max(fx));
            [x - 8., z[1] - FORMULA_HEIGHT - 1., 0., FORMULA_HEIGHT]
        } else {
            cell.unwrap_or_default()
        };
        if let Some((v, i)) = self.candidates() {
            self.paint_list(o, t, &v, i, anchor, z);
        } else if let Some((f, n)) = text.get(..cur).and_then(catalog::open_call) {
            self.paint_syntax(o, t, f, n, anchor, z);
        }
    }

    fn paint_list(&mut self, o: &mut Vec<Command>, t: &Theme, v: &[&'static Function], selected: usize, b: Rect, z: Rect) {
        let w = v.iter().map(|f| self.raw_width(f.name(), SIZE, false)).fold(0f32, f32::max) + 70.;
        let height = v.len() as f32 * ROW_H + 4.;
        let x = b[0].min(z[0] + z[2] - w - 2.).max(z[0]);
        let bottom = b[1] + b[3] + height + 4. < z[1] + z[3];
        let y = if bottom { b[1] + b[3] + 3. } else { (b[1] - height - 3.).max(z[1]) };
        o.push(Command::Rect { x, y, w, h: height, color: t.bar });
        o.extend(render::frame(x, y, w, height, 1., t.line));
        for (i, f) in v.iter().enumerate() {
            let c = [x + 1., y + 2. + i as f32 * ROW_H, w - 2., ROW_H];
            if i == selected || inside(c, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.over });
            }
            self.raw_label(o, f.name(), c[0] + 8., c[1] + ROW_H / 2., SIZE, t.text, false);
            if i == selected {
                self.label(o, "Tab", c[0] + w - 34., c[1] + ROW_H / 2., 12., t.muted, false);
            }
            self.areas.push((c, Action::Complete(i as u8)));
        }
        // Beside it, what the chosen one does.
        let f = v[selected];
        let width = 300f32.min(z[0] + z[2] - x - w - 12.);
        let (cx, width) = if width >= 160. { (x + w + 4., width) } else { (x, w.max(220.).min(z[2] - 4.)) };
        let cy = if width >= 160. && cx > x { y } else if bottom { y + height + 3. } else { y - 3. };
        self.paint_card(o, t, f, None, [cx, cy, width, 0.], !(cx == x && !bottom), z);
    }

    fn paint_syntax(&mut self, o: &mut Vec<Command>, t: &Theme, f: &'static Function, n: usize, b: Rect, z: Rect) {
        let width = 420f32.min(z[2] - 4.);
        let x = b[0].min(z[0] + z[2] - width - 2.).max(z[0]);
        let bottom = b[1] + b[3] + 90. < z[1] + z[3];
        let y = if bottom { b[1] + b[3] + 3. } else { b[1] - 3. };
        self.paint_card(o, t, f, Some(n), [x, y, width, 0.], bottom, z);
    }

    /// Box with the syntax (argument `n` highlighted) and what the function does.
    /// `c[1]` is the top edge if `bottom` and the bottom edge otherwise.
    #[allow(clippy::too_many_arguments)]
    fn paint_card(&mut self, o: &mut Vec<Command>, t: &Theme, f: &'static Function, n: Option<usize>, c: Rect, bottom: bool, z: Rect) {
        let english = crate::lang::english();
        let syntax = if english { f.syntax_at } else { f.syntax };
        let args: Vec<&str> = if syntax.is_empty() { vec![] } else { syntax.split(';').collect() };
        let current = n.and_then(|n| f.current_argument(n));
        let separator = format!("{} ", ::ooxml::regional::current().separator);
        let normal = self.fonts.find("Carlito", false, false);
        let bold = self.fonts.find("Carlito", true, false);
        // Pieces of the syntax and where to break the line if it does not fit.
        let mut chunks: Vec<(String, bool)> = vec![(format!("{}(", f.name()), false)];
        for (i, a) in args.iter().enumerate() {
            chunks.push((a.to_string(), Some(i) == current));
            if i + 1 < args.len() {
                chunks.push((separator.clone(), false));
            }
        }
        chunks.push((")".into(), false));
        let mut lines: Vec<Vec<(String, bool)>> = vec![vec![]];
        let mut x = 0.;
        for (s, r) in chunks {
            let w = self.fonts.width(if r { &bold } else { &normal }, &s) * SIZE;
            if x + w > c[2] - 16. && x > 0. {
                lines.push(vec![]);
                x = 0.;
            }
            x += w;
            if let Some(l) = lines.last_mut() {
                l.push((s, r));
            }
        }
        let text = self.lines(if english { f.help_at } else { f.help }, c[2] - 16., 13., 4);
        let height = lines.len() as f32 * 19. + text.len() as f32 * 17. + 14.;
        let y = if bottom { c[1] } else { (c[1] - height).max(z[1]) };
        o.push(Command::Rect { x: c[0], y, w: c[2], h: height, color: t.field });
        o.extend(render::frame(c[0], y, c[2], height, 1., t.line));
        let mut yy = y + 7. + 19. / 2.;
        for l in lines {
            let mut xx = c[0] + 8.;
            for (s, r) in l {
                let face = if r { &bold } else { &normal };
                let shape = self.fonts.shape_text(face, &s);
                let w = shape.width * SIZE;
                o.push(Command::Text { x: xx, y: yy + face.x_height * SIZE * 0.62, size: SIZE, color: if r { t.accent } else { t.text }, shape, rotation: 0. });
                xx += w;
            }
            yy += 19.;
        }
        yy += 17. / 2. - 19. / 2. + 2.;
        for l in text {
            self.raw_label(o, &l, c[0] + 8., yy, 13., t.muted, false);
            yy += 17.;
        }
    }
}
