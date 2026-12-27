//! Panel to write an equation in LibreOffice Math syntax, with a live preview and a palette.
use super::*;
use ooxml::text_edit::BodyPos;
use document::equations::{layout, syntax, Drawn, Equation};

const WIDTH: f32 = 600.;
const HEIGHT: f32 = 344.;
/// Palette: what the button shows and what it writes.
const PIECES: [(&str, &str); 18] = [
    ("{a} over {b}", "{} over {}"),
    ("sqrt{x}", "sqrt{}"),
    ("nroot{n}{x}", "nroot{}{}"),
    ("x^n", "^{}"),
    ("x_i", "_{}"),
    ("sum", "sum from{} to{} "),
    ("int", "int from{} to{} "),
    ("prod", "prod from{} to{} "),
    ("lim", "lim from{} "),
    ("left( x right)", "left( right)"),
    ("left[ x right]", "left[ right]"),
    ("matrix{a # b ## c # d}", "matrix{ # ## # }"),
    ("vec a", "vec{}"),
    ("%alpha", "%alpha "),
    ("%pi", "%pi "),
    ("infinity", "infinity "),
    ("<=", "<= "),
    ("+-", "+- "),
];
/// What a button of the palette writes, as it is written.
pub(super) fn piece(i: u8) -> &'static str {
    PIECES.get(i as usize).map_or("", |p| p.0)
}
/// Not a palette button: the backdrop, which does nothing.
const BACKGROUND: u8 = u8::MAX;

pub(super) struct EquationPanel {
    tab: u64,
    pub field: TextField,
    /// The equation being changed, or where the new one goes.
    of: Of,
    original: String,
    block: bool,
    /// Last text read, so that it is not read again on every frame.
    read_back: Option<(String, Equation)>,
}

/// Where an equation is, or is going to be.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Of {
    New,
    /// In a text document, its number.
    Text(u32),
    /// In a slide: the shape, its text and the place.
    Slide(usize, u32, u32, BodyPos),
    /// In the shape of a sheet that is being written.
    Sheet(BodyPos),
}
impl EquationPanel {
    /// What is typed in it, for the recovery copy of a tab.
    pub fn unaccepted(&self, tab: u64) -> Option<&str> {
        (self.tab == tab && self.field.text != self.original && super::unaccepted::counts(&self.field.text, false)).then_some(self.field.text.as_str())
    }
}

impl App {
    /// Opens the panel for the selected equation, or for a new one. With `existing_only`
    /// (a double click) it only opens on an equation, and says whether it did.
    pub(super) fn open_equation(&mut self, existing_only: bool) -> bool {
        if self.slides().is_some() {
            return self.open_slide_equation(existing_only);
        }
        if self.sheet_view().is_some() {
            return self.open_sheet_equation(existing_only);
        }
        if let Err(e) = self.prepare_word() {
            if !existing_only {
                self.notify(e);
            }
            return false;
        }
        let Some(View::Word(v)) = self.view() else { return false };
        let any = v.selected_equation(existing_only);
        if existing_only && any.is_none() {
            return false;
        }
        match any {
            Some((id, e)) => self.ask_equation(Of::Text(id), Some(&e)),
            None => self.ask_equation(Of::New, None),
        }
        true
    }
    /// Shows the panel with an equation, or empty.
    pub(super) fn ask_equation(&mut self, of: Of, e: Option<&Equation>) {
        let (text, block) = e.map_or_else(Default::default, |e| (syntax::write(&e.root), e.block));
        let mut field = TextField::new(&text);
        field.all();
        self.equation = Some(EquationPanel { tab: self.tabs[self.current].id, field, of, original: text, block, read_back: None });
        self.focus = Some(FieldId::Equation);
    }
    pub(super) fn close_equation(&mut self, accept: bool) {
        self.focus = None;
        let Some(p) = self.equation.take().filter(|p| accept && self.tabs.get(self.current).is_some_and(|x| x.id == p.tab)) else { return };
        let t = p.field.text.trim();
        // Untouched, the equation stays exactly as it was.
        if p.of != Of::New && t == p.original.trim() {
            return;
        }
        let row = syntax::read(t);
        if self.slides().is_some() {
            return self.put_slide_equation(p.of, &row);
        }
        if self.sheet_view().is_some() {
            return self.put_sheet_equation(p.of, &row);
        }
        match p.of {
            Of::Text(id) => self.edit_word(|e, s| e.change_equation(s, id, &row)),
            Of::New if !row.is_empty() => self.edit_word(|e, s| e.paste_in_gap(s, |e| e.insert_equation(s, &row))),
            _ => {}
        }
    }
    pub(super) fn equation_piece(&mut self, i: u8) {
        let (Some(p), Some((_, s))) = (&mut self.equation, PIECES.get(i as usize)) else { return };
        let c = &mut p.field;
        let begin = c.range().0;
        c.put(s);
        let inside = s.find("{}").map(|k| k + 1).or_else(|| s.starts_with("left").then(|| s.find(' ').map_or(s.len(), |k| k + 1)));
        if let Some(k) = inside {
            (c.cur, c.anchor) = (begin + k, begin + k);
        }
        self.focus = Some(FieldId::Equation);
    }
    /// Alt+=, which in some keyboards is typed with Shift over the 0. In a sheet it adds up.
    pub(super) fn asks_for_equation(&mut self, k: Key, m: Mods) -> bool {
        let keys = m.alt && !m.ctrl && (k == Key::Char('=') || k == Key::Char('0') && m.shift);
        keys && self.can_edit() && (matches!(self.view(), Some(View::Word(_))) || self.slides().is_some())
    }
    pub(super) fn equation_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<WindowCommand> {
        match k {
            Key::Esc => self.close_equation(false),
            Key::Enter => self.close_equation(true),
            Key::Char('v') if m.ctrl => return Some(WindowCommand::Paste),
            _ => {
                if let Some(p) = &mut self.equation {
                    p.field.key(k, m, text);
                }
            }
        }
        None
    }
    /// Draws `e` with its left end at `x` and its baseline at `y`, no wider than `w` nor taller than `h`.
    #[allow(clippy::too_many_arguments)]
    fn draw_equation(&mut self, o: &mut Vec<Command>, e: &Equation, x: f32, y: f32, w: f32, h: f32, size: f32, color: u32) -> Arc<Drawn> {
        let mut d = layout(e, size, color, &mut self.fonts);
        let height = d.height + d.depth;
        if d.width > w || height > h {
            let k = (w / d.width.max(1.)).min(h / height.max(1.)).max(0.2);
            d = layout(e, size * k, color, &mut self.fonts);
        }
        for p in &d.commands {
            let mut p = p.clone();
            ::layout::translate(&mut p, x, y);
            o.push(p);
        }
        d
    }
    pub(super) fn paint_equation(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(p) = &mut self.equation else { return };
        if p.read_back.as_ref().is_none_or(|l| l.0 != p.field.text) {
            let e = Equation::fresh(syntax::read(&p.field.text), p.block);
            p.read_back = Some((p.field.text.clone(), e));
        }
        let (field, fresh, e) = (p.field.clone(), p.of == Of::New, p.read_back.as_ref().map(|l| l.1.clone()).unwrap_or_else(|| Equation::fresh(vec![], false)));
        let width = WIDTH.min(aw - 8.);
        let (x, y) = (((aw - width) / 2.).max(2.), ((ah - HEIGHT) / 3.).max(2.));
        self.areas.push(([0., 0., aw, ah], Action::EquationPiece(BACKGROUND)));
        self.dialog_panel(o, [x, y, width, HEIGHT], [aw, ah], 12., if fresh { "Insertar ecuación" } else { "Cambiar ecuación" }, t);
        self.areas.push(([x, y, width, HEIGHT], Action::TextField(FieldId::Equation)));
        let c = [x + 12., y + 40., width - 24., 28.];
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
        o.extend(render::frame(c[0], c[1], c[2], c[3], 1., self.field_edge(t)));
        let face = self.fonts.find("DejaVu Sans Mono", false, false);
        let es = self.paint_field(o, &field, [c[0] + 6., c[1] + 1., c[2] - 12., c[3] - 2.], &face, 13., t.text, t);
        self.drawn_fields.push((FieldId::Equation, es));
        self.areas.push((c, Action::TextField(FieldId::Equation)));
        // Palette: two rows of buttons, each showing what it writes.
        let (bw, bh) = ((width - 24.) / 9., 38.);
        for (i, (sample, _)) in PIECES.iter().enumerate() {
            let (bx, by) = (x + 12. + (i % 9) as f32 * bw, y + 76. + (i / 9) as f32 * (bh + 4.));
            let b = [bx + 2., by, bw - 4., bh];
            let over = inside(b, self.mouse.0, self.mouse.1);
            o.push(Command::Rect { x: b[0], y: b[1], w: b[2], h: b[3], color: if over { t.over } else { t.field } });
            o.extend(render::frame(b[0], b[1], b[2], b[3], 1., t.line));
            let m = Equation::fresh(syntax::read(sample), false);
            let d = layout(&m, 15., t.text, &mut self.fonts);
            let k = ((b[2] - 8.) / d.width.max(1.)).min((bh - 6.) / (d.height + d.depth).max(1.)).min(1.);
            let size = 15. * k;
            let d = layout(&m, size, t.text, &mut self.fonts);
            let base = b[1] + (bh + d.height - d.depth) / 2.;
            self.draw_equation(o, &m, b[0] + (b[2] - d.width) / 2., base, b[2], bh, size, t.text);
            self.areas.push((b, Action::EquationPiece(i as u8)));
        }
        // Preview.
        let v = [x + 12., y + 164., width - 24., HEIGHT - 214.];
        o.push(Command::Rect { x: v[0], y: v[1], w: v[2], h: v[3], color: 0xFFFFFF });
        o.extend(render::frame(v[0], v[1], v[2], v[3], 1., t.line));
        if e.root.is_empty() {
            let s = crate::lang::tr("Escribe, por ejemplo: {a} over {b}, sqrt{x}, x^2, sum from{i=1} to{n} i");
            let lines = self.lines(s, v[2] - 20., 13., 3);
            for (i, l) in lines.iter().enumerate() {
                self.raw_label(o, l, v[0] + 10., v[1] + v[3] / 2. + (i as f32 - (lines.len() - 1) as f32 / 2.) * 18., 13., crate::LIGHT.muted, false);
            }
        } else {
            let size = 22.;
            let d = layout(&e, size, 0, &mut self.fonts);
            let (w, h) = (v[2] - 20., v[3] - 16.);
            let k = (w / d.width.max(1.)).min(h / (d.height + d.depth).max(1.)).min(1.);
            let (aw2, al, pr) = (d.width * k, d.height * k, d.depth * k);
            let base = v[1] + (v[3] + al - pr) / 2.;
            self.draw_equation(o, &e, v[0] + (v[2] - aw2) / 2., base, w, h, size, 0);
        }
        let yb = y + HEIGHT - 40.;
        let from = self.foot_buttons(o, x + width - 12., yb, &[("Aceptar", Action::CloseEquation(true)), ("Cancelar", Action::CloseEquation(false))], t);
        let room = from - x - 16.;
        if self.width("Sintaxis de LibreOffice Math", 12., false) < room {
            self.label(o, "Sintaxis de LibreOffice Math", x + 12., yb + 15., 12., t.muted, false);
        }
    }
}
