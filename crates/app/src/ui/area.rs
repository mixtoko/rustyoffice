//! Panel for typing the header or the footer.
use super::*;

const WIDTH: f32 = 380.;

pub(super) struct HeaderFooterPanel {
    tab: u64,
    footer: bool,
    pub field: TextField,
    pub(super) number: bool,
    /// What is there has something that cannot be kept here.
    more: bool,
}

impl App {
    pub(super) fn open_header_footer(&mut self, footer: bool) {
        if matches!(self.view(), Some(View::Word(_))) {
            if let Err(e) = self.prepare_word() {
                return self.notify(e);
            }
        }
        let z = match self.view() {
            Some(View::Sheet(_)) => return self.open_sheet_header(footer),
            Some(View::Word(v)) => v.area(footer),
            _ => None,
        };
        let Some((t, number, more)) = z else { return };
        // A footer with nothing yet is mostly wanted for the number.
        let number = number || footer && t.is_empty() && !more;
        let mut field = TextField::new(&t);
        field.all();
        self.header_footer_panel = Some(HeaderFooterPanel { tab: self.tabs[self.current].id, footer, field, number, more });
        self.focus = Some(FieldId::Story);
    }
    pub(super) fn mark_number(&mut self) {
        if let Some(z) = &mut self.header_footer_panel {
            z.number = !z.number;
        }
    }
    pub(super) fn close_header_footer(&mut self, accept: bool) {
        self.focus = None;
        let Some(z) = self.header_footer_panel.take().filter(|z| accept && self.tabs.get(self.current).is_some_and(|p| p.id == z.tab)) else { return };
        let t = z.field.text.trim().to_string();
        match self.view() {
            Some(View::Sheet(_)) => {
                self.edit(|e, v| e.set_header_footer(&mut v.workbook, v.idx, z.footer, &t, z.number));
            }
            Some(View::Word(_)) => self.edit_word(|e, s| e.set_header_footer(s, z.footer, &t, z.number)),
            _ => {}
        }
    }
    pub(super) fn header_footer_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<WindowCommand> {
        match k {
            Key::Esc => self.close_header_footer(false),
            Key::Enter => self.close_header_footer(true),
            Key::Char('v') if m.ctrl => return Some(WindowCommand::Paste),
            _ => {
                if let Some(z) = &mut self.header_footer_panel {
                    z.field.key(k, m, text);
                }
            }
        }
        None
    }
    pub(super) fn paint_header_footer(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(z) = &self.header_footer_panel else { return };
        let (footer, field, number, more) = (z.footer, z.field.clone(), z.number, z.more);
        let height = 144. + if more { 24. } else { 0. };
        let (x, y) = (((aw - WIDTH) / 2.).max(2.), ((ah - height) / 3.).max(2.));
        self.areas.push(([0., 0., aw, ah], Action::Story(false)));
        o.push(Command::Overlay { x: x + 2., y: y + 3., w: WIDTH, h: height, color: 0, alpha: 0.18 });
        o.push(Command::Rect { x, y, w: WIDTH, h: height, color: t.bar });
        o.extend(render::frame(x, y, WIDTH, height, 1., t.line));
        self.areas.push(([x, y, WIDTH, height], Action::TextField(FieldId::Story)));
        self.label(o, if footer { "Pie de página" } else { "Encabezado" }, x + 12., y + 18., SIZE, t.text, false);
        let c = [x + 12., y + 34., WIDTH - 24., 28.];
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
        o.extend(render::frame(c[0], c[1], c[2], c[3], 1., t.accent));
        let face = self.fonts.find("Carlito", false, false);
        let e = self.paint_field(o, &field, [c[0] + 6., c[1] + 1., c[2] - 12., c[3] - 2.], &face, SIZE, t.text, t);
        self.drawn_fields.push((FieldId::Story, e));
        self.areas.push((c, Action::TextField(FieldId::Story)));
        let q = [x + 12., y + 74., 14., 14.];
        self.paint_check(o, q, number, t);
        self.label(o, "Número de página", x + 34., y + 81., SIZE, t.text, false);
        self.areas.push(([x + 8., y + 68., 200., 26.], Action::HeaderFooterNumber));
        let mut yb = y + 102.;
        if more {
            self.label(o, "Sustituye al actual, que lleva más cosas.", x + 12., yb + 6., 13., t.muted, false);
            yb += 24.;
        }
        let w = self.button(o, "Aceptar", x + 8., yb, 30., Action::Story(true), t);
        self.button(o, "Cancelar", x + 14. + w, yb, 30., Action::Story(false), t);
    }
    /// Check box.
    pub(super) fn paint_check(&self, o: &mut Vec<Command>, q: Rect, on: bool, t: &Theme) {
        super::access::check(q, on, false);
        o.push(Command::Rect { x: q[0], y: q[1], w: 14., h: 14., color: if on { t.accent } else { t.field } });
        o.extend(render::frame(q[0], q[1], 14., 14., 1., if on { t.accent } else { t.muted }));
        if on {
            for (a, b) in [((3., 7.), (6., 10.)), ((6., 10.), (11., 4.))] {
                o.push(Command::Line { x0: q[0] + a.0, y0: q[1] + a.1, x1: q[0] + b.0, y1: q[1] + b.1, thickness: 1.6, color: 0xFFFFFF, dash: render::Dash::Solid });
            }
        }
    }
}
