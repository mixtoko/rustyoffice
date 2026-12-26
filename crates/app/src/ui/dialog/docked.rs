//! What a dialog lends to the side panel (`impress::side_panel`): its controls in a narrow column,
//! with small arrows in its numbers, and accepting it without closing it.
use super::*;

/// Room for a row of controls in the panel, and for the name before a list and before a number.
pub(in crate::ui) const ROOM: f32 = 230.;
const NAME: f32 = 104.;
const LONG_NAME: f32 = 156.;
const NUMBER: f32 = ROOM - LONG_NAME;
/// A field this wide in its dialog has words, and not a number.
const WORDS: f32 = 150.;
/// How wide the arrows of a number are.
const ARROWS: f32 = 15.;

/// The name of a field in its column.
pub(in crate::ui) fn name(w: f32, s: &str) -> Control {
    Control::Column(w, vec![vec![Control::Label(s.to_string())]])
}
/// A field, or a list, after its name.
pub(in crate::ui) fn named(s: &str, c: Control) -> Vec<Control> {
    vec![name(room_for(&c), s), fitted(c)]
}
/// Two numbers with their short names in one row.
pub(in crate::ui) fn pair(a: &str, x: u8, b: &str, y: u8) -> Vec<Control> {
    vec![name(48., a), Control::TextField { id: x, width: 63. }, name(48., b), Control::TextField { id: y, width: 63. }]
}
fn room_for(c: &Control) -> f32 {
    if matches!(c, Control::Color { .. }) || matches!(c, Control::TextField { width, .. } if *width < WORDS) { LONG_NAME } else { NAME }
}
fn fitted(c: Control) -> Control {
    let most = ROOM - NAME;
    match c {
        Control::Dropdown { id, options, selected, .. } => Control::Dropdown { id, width: most, options, selected },
        Control::Combo { id, width, kind } => Control::Combo { id, width: width.min(most), kind },
        Control::TextField { id, width } => Control::TextField { id, width: if width < WORDS { NUMBER } else { most } },
        c => c,
    }
}
/// The rows of a dialog in a narrow column: each name with what goes with it, one under another.
pub(in crate::ui) fn narrow_rows(rows: Vec<Vec<Control>>) -> Vec<Vec<Control>> {
    fn apart(c: Control, to: &mut Vec<Control>) {
        match c {
            Control::Column(_, v) => v.into_iter().flatten().for_each(|c| apart(c, to)),
            c => to.push(c),
        }
    }
    let mut out: Vec<Vec<Control>> = vec![];
    for row in rows {
        let mut flat = vec![];
        row.into_iter().for_each(|c| apart(c, &mut flat));
        let (mut waits, mut filled) = (false, false);
        for c in flat {
            match c {
                // What values it admits is said when it is not one of them.
                Control::Muted(_) if filled => {}
                Control::Tabs { .. } | Control::Sample(_) | Control::Area(..) => {}
                Control::Label(s) => {
                    out.push(vec![name(NAME, &s)]);
                    waits = true;
                }
                c if waits => {
                    if let Some(r) = out.last_mut() {
                        if let Some(Control::Column(w, _)) = r.first_mut() {
                            *w = room_for(&c);
                        }
                        r.push(fitted(c));
                    }
                    (waits, filled) = (false, true);
                }
                c => out.push(vec![c]),
            }
        }
    }
    out
}

impl Dialog {
    /// Its rows for the panel, and the unit of its numbers if it goes with the title.
    pub(in crate::ui) fn brief(&mut self) -> Vec<Vec<Control>> {
        self.with_content(|q, d| q.before(d));
        self.what.brief(self)
    }
    pub(in crate::ui) fn brief_unit(&self) -> Option<String> {
        self.what.brief_unit()
    }
    /// It takes the place of the same one as it was before a change: what is known of its controls
    /// until they are painted.
    pub(in crate::ui) fn instead_of(&mut self, old: Dialog) {
        (self.order, self.bboxes, self.numbers, self.focus) = (old.order, old.bboxes, old.numbers, old.focus);
    }
    /// The controls that take the keyboard, in order.
    pub(in crate::ui) fn stops(&self) -> impl Iterator<Item = u8> + '_ {
        self.order.iter().map(|x| x.0)
    }
    pub(in crate::ui) fn is_field(&self, id: u8) -> bool {
        self.order.iter().any(|x| x.0 == id && x.1.is_text())
    }
    /// Whether the arrows change the number of that field.
    pub(in crate::ui) fn is_number(&self, id: u8) -> bool {
        self.numbers.contains_key(&id)
    }
    /// The number of the field `id`, `n` steps further. Whether it changed.
    pub(in crate::ui) fn step_field(&mut self, id: u8, n: i64) -> bool {
        self.focus = id;
        let was = self.text(id).to_string();
        self.step_number(n) && self.text(id) != was
    }
}

impl App {
    /// Accepts the dialog that is lent and leaves it there. Why not, if it cannot be.
    pub(in crate::ui) fn accept_docked(&mut self) -> Result<(), String> {
        let Some(mut d) = self.dialog.take() else { return Ok(()) };
        d.note = None;
        let r = d.with_content(|q, d| q.accept(self, d));
        self.dialog = Some(d);
        r
    }
    /// Those rows as they fit in the panel, and how tall they are.
    pub(in crate::ui) fn fit_docked(&mut self, rows: Vec<Vec<Control>>) -> (Vec<Vec<Control>>, f32) {
        let mut v: Vec<Vec<Control>> = vec![];
        for mut row in rows {
            // A long name goes over its field.
            let long = matches!(&row[..], [Control::Column(w, n), _, ..] if matches!(&n[..], [l] if matches!(&l[..], [Control::Label(s)] if self.width(&measures::label(s), SIZE, false) > *w - 6.)));
            if long {
                let first = row.remove(0);
                v.push(vec![match first {
                    Control::Column(_, n) => Control::Column(ROOM, n),
                    c => c,
                }]);
                if let Some(Control::Dropdown { width, .. }) = row.first_mut() {
                    *width = ROOM;
                }
            }
            v.push(row);
        }
        self.flow(&mut v, ROOM);
        self.wrap_notes(&mut v, ROOM);
        let h = v.iter().map(Self::row_height).sum();
        (v, h)
    }
    /// Draws them, and small arrows in the numbers: `arrow` says what each one does.
    pub(in crate::ui) fn paint_docked(&mut self, o: &mut Vec<Command>, d: &mut Dialog, rows: Vec<Vec<Control>>, [x, y]: [f32; 2], frame: [f32; 2], arrows: impl Fn(u8, bool) -> Action, t: &Theme) {
        d.order.clear();
        d.bboxes.clear();
        d.numbers.clear();
        (d.named, d.last_field) = (None, None);
        self.dialog_rows(o, d, rows, x, y, frame, t);
        for (id, ..) in d.order.iter().filter(|x| x.1 == Kind::TextField) {
            let Some(c) = d.bboxes.get(id).filter(|c| d.numbers.contains_key(id) && c[2] > 40.) else { continue };
            for up in [true, false] {
                let q = [c[0] + c[2] - ARROWS - 1., c[1] + if up { 1. } else { c[3] / 2. }, ARROWS, c[3] / 2. - 1.];
                if inside(q, self.mouse.0, self.mouse.1) {
                    o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.over });
                }
                let (mx, my, r) = (q[0] + q[2] / 2., q[1] + q[3] / 2., if up { 1.5 } else { -1.5 });
                for s in [-3., 3.] {
                    o.push(Command::Line { x0: mx + s, y0: my + r, x1: mx, y1: my - r, thickness: 1.2, color: t.muted, dash: render::Dash::Solid });
                }
                self.areas.push((q, arrows(*id, up)));
            }
        }
    }
}
