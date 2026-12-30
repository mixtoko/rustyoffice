//! Images, shapes and text boxes on the page: choose with a click, move by dragging, resize by
//! the handles, and the menu with wrapping, turning, border, crop and alternative text.
use super::dialog::{length, chosen_color, pick_color, Dialog, Target, Value};
use super::*;
use super::super::objects::Then;
use document::edit::{NewShape, ShapeKind, TextPos, Wrapper};
use presentation::edit::DASHES;

/// The line of the list for a dash; those not offered, as the nearest one.
fn dash_of(name: &str) -> usize {
    let near = match name {
        "dot" => "sysDot",
        "lgDashDot" | "lgDashDotDot" | "sysDashDot" | "sysDashDotDot" => "dashDot",
        x if DASHES.iter().any(|d| d.1 == x) => x,
        _ => "dash",
    };
    DASHES.iter().position(|d| d.1 == near).unwrap_or(0)
}

/// Moves an object, or a copy of it that is `id` from then on, in one step.
fn leave(e: &mut Editor, s: Selection, id: &mut u32, copy: bool, to: impl FnOnce(&mut Editor, Selection, u32) -> Result<Selection, String>) -> Result<Selection, String> {
    e.as_one(|e| {
        let mut s = s;
        if copy {
            let (after, new) = e.duplicate_objects(s, &[*id])?;
            (s, *id) = (after, *new.first().ok_or("no se encuentra el objeto")?);
        }
        to(e, s, *id)
    })
}
const SCALE: &str = "Escala (% del original)";
const TURN: &str = "Giro (grados)";
pub(super) const FITS_TEXT: &str = "Ajustar el alto al texto";
/// How big a picture is by itself, in points, without what is cropped.
fn natural_size(b: &[u8], clip: [f32; 4]) -> Option<(f32, f32)> {
    let (w, h) = crate::clip::own_points(b)?;
    let side = |all: f32, a: f32, b: f32| all * (1. - a - b);
    Some((side(w, clip[0], clip[2]), side(h, clip[1], clip[3]))).filter(|s| s.0 >= 0.5 && s.1 >= 0.5)
}
fn percent(v: f32) -> String {
    crate::regional::decimal(format!("{}", (v * 1000.).round() / 10.))
}
/// The width, the height and the percentage go together while they are typed.
pub(super) fn follow_size(d: &mut Dialog) {
    let Target::Size(_, prop, of_file) = d.para else { return };
    let to = |d: &Dialog, i: usize| d.length(i, 1. ..=4000.).ok();
    match (d.focus, of_file) {
        (3, Some((w, h))) if !d.is_same(3) => {
            if let Some(p) = number(&d.text(3)).map(|p| p / 100.).filter(|p| *p > 0.) {
                (d.fields[0].1, d.fields[1].1) = (length(w * p), length(h * p));
            }
        }
        (0, _) if !d.is_same(0) => {
            let Some(w) = to(d, 0) else { return };
            if d.is_checked(2) {
                d.fields[1].1 = length(w / prop.max(0.01));
            }
            if let Some((n, _)) = of_file {
                d.fields[3].1 = Value::Text(TextField::new(&percent(w / n)));
            }
        }
        (1, _) if !d.is_same(1) && d.is_checked(2) => {
            let Some(h) = to(d, 1) else { return };
            d.fields[0].1 = length(h * prop);
            if let Some((n, _)) = of_file {
                d.fields[3].1 = Value::Text(TextField::new(&percent(h * prop / n)));
            }
        }
        _ => {}
    }
}

pub(super) struct Selected {
    pub tab: u64,
    pub ov: ObjectView,
    /// Others chosen with it, on the same page.
    pub more: Vec<ObjectView>,
}
/// Dragging the chosen object (`handle` is the handle, or none to move it).
#[derive(Clone, Copy)]
pub(super) struct ObjectDrag {
    handle: Option<u8>,
    from: (f32, f32),
    until: (f32, f32),
    /// What becomes of the choice if it is let go where it was.
    then: Then,
}
impl ObjectDrag {
    /// Where it leaves the box `c` of an object turned like that, and its angle. With Shift it goes
    /// straight, turns in steps of 15 degrees, or a corner keeps the proportion, which those of a
    /// picture (`image`) do without it; with Alt, it grows from its centre. `None` if it does not move.
    fn result(&self, c: Rect, turn: f32, m: Mods, image: bool) -> Option<(Rect, f32)> {
        let d = (self.until.0 - self.from.0, self.until.1 - self.from.1);
        if d.0.abs() < 4. && d.1.abs() < 4. {
            return None;
        }
        Some(match self.handle {
            Some(TURNS) => (c, angle_to(c, self.until.0, self.until.1, m.shift)),
            Some(h) => {
                let keep = m.shift != (image && h % 2 == 0);
                (stretch_turned(c, turn, h, d, keep, m.alt), turn)
            }
            None => {
                let d = if !m.shift { d } else if d.0.abs() > d.1.abs() { (d.0, 0.) } else { (0., d.1) };
                ([c[0] + d.0, c[1] + d.1, c[2], c[3]], turn)
            }
        })
    }
}
/// A shape chosen in the menu, waiting to be drawn on the page.
pub(super) struct Pen {
    tab: u64,
    kind: ShapeKind,
    /// From where and to where it is being drawn.
    drawn: Option<((f32, f32), (f32, f32))>,
}
const WRAPS: [(&str, Wrapper); 6] = [
    ("En línea con el texto (como carácter)", Wrapper::Inline),
    ("Cuadrado", Wrapper::Square),
    ("Estrecho", Wrapper::Narrow),
    ("Arriba y abajo", Wrapper::TopAndBottom),
    ("Detrás del texto", Wrapper::Behind),
    ("Delante del texto", Wrapper::InFront),
];
const SHAPES: [(&str, ShapeKind); 6] = [
    ("Cuadro de texto", ShapeKind::TextBox),
    ("Rectángulo", ShapeKind::Rectangle),
    ("Rectángulo redondeado", ShapeKind::Rounded),
    ("Elipse", ShapeKind::Ellipse),
    ("Flecha", ShapeKind::Arrow),
    ("Línea", ShapeKind::Line),
];
/// A shape as it is put when nobody says its size.
fn usual(kind: ShapeKind) -> NewShape {
    let (frame, line) = (kind == ShapeKind::TextBox, kind == ShapeKind::Line);
    NewShape {
        x: None,
        y: 0.,
        kind,
        text: String::new(),
        fill: if line { None } else { Some(if frame { 0xFFFFFF } else { 0x4472C4 }) },
        shape_outline: Some((if line { 1.5 } else { 1. }, if frame { 0 } else { 0x2F528F })),
        width: CM * if line { 6. } else { 5. },
        height: CM * if line { 0. } else { 3. },
    }
}
/// Half the side of a handle, in window pixels.
const T: f32 = 4.;
/// The handle that turns, after the eight that change the size, and how far it is from the box.
const TURNS: u8 = 8;
const AWAY: f32 = 22.;
/// How far a copy is left from the one it is made of, in points, as on a slide.
const APART: f32 = 18.;

/// A point turned over the centre of a box, clockwise.
pub(super) fn turned(p: (f32, f32), c: Rect, degrees: f32) -> (f32, f32) {
    if degrees == 0. {
        return p;
    }
    let (ox, oy) = (c[0] + c[2] / 2., c[1] + c[3] / 2.);
    let (s, k) = degrees.to_radians().sin_cos();
    let (dx, dy) = (p.0 - ox, p.1 - oy);
    (ox + dx * k - dy * s, oy + dx * s + dy * k)
}
/// Where the handle that turns a box is.
fn turning(c: Rect, turn: f32) -> (f32, f32) {
    turned((c[0] + c[2] / 2., c[1] - AWAY), c, turn)
}
/// The angle that leaves that handle towards a point.
pub(crate) fn angle_to(c: Rect, x: f32, y: f32, coarse: bool) -> f32 {
    let g = (x - c[0] - c[2] / 2.).atan2(c[1] + c[3] / 2. - y).to_degrees();
    let step = if coarse { 15. } else { 1. };
    let g = (g / step).round() * step;
    // Square angles hold a little.
    let r = (g / 90.).round() * 90.;
    (if (g - r).abs() <= 3. { r } else { g }).rem_euclid(360.)
}
/// The outline of a box, turned as it is.
fn outline(o: &mut Vec<Command>, c: Rect, turn: f32, color: u32) {
    if turn == 0. {
        return o.extend(render::frame(c[0], c[1], c[2], c[3], 1., color));
    }
    let p = [0, 2, 4, 6].map(|k| handles(c, turn)[k]);
    for (a, b) in (0..4).map(|k| (p[k], p[(k + 1) % 4])) {
        o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: 1., color, dash: render::Dash::Solid });
    }
}

/// The eight handles, clockwise from the top left corner, of a box turned like that.
pub(super) fn handles(c: Rect, turn: f32) -> [(f32, f32); 8] {
    let [x, y, w, h] = c;
    [(x, y), (x + w / 2., y), (x + w, y), (x + w, y + h / 2.), (x + w, y + h), (x + w / 2., y + h), (x, y + h), (x, y + h / 2.)].map(|p| turned(p, c, turn))
}
/// The box after dragging a handle by (dx, dy) in the window, for one that is turned: it grows
/// along its own sides, and the side or the corner in front stays where it is seen.
fn stretch_turned(c: Rect, turn: f32, t: u8, (dx, dy): (f32, f32), proportional: bool, centered: bool) -> Rect {
    let (ox, oy) = turned((dx, dy), [0.; 4], -turn);
    let twice = if centered { 2. } else { 1. };
    let mut n = stretch(c, t, ox * twice, oy * twice, proportional);
    if centered {
        (n[0], n[1]) = (c[0] + (c[2] - n[2]) / 2., c[1] + (c[3] - n[3]) / 2.);
    }
    let (x, y) = turned((n[0] + n[2] / 2., n[1] + n[3] / 2.), c, turn);
    [x - n[2] / 2., y - n[3] / 2., n[2], n[3]]
}
/// The box after dragging a handle by (dx, dy), that keeps the proportion if asked to: from a side,
/// the other two grow evenly.
fn stretch(c: Rect, t: u8, dx: f32, dy: f32, proportional: bool) -> Rect {
    let [mut x, mut y, mut w, mut h] = c;
    let (left, right, up, bottom) = (matches!(t, 0 | 6 | 7), matches!(t, 2 | 3 | 4), matches!(t, 0..=2), matches!(t, 4..=6));
    if left {
        x += dx;
        w -= dx;
    }
    if right {
        w += dx;
    }
    if up {
        y += dy;
        h -= dy;
    }
    if bottom {
        h += dy;
    }
    // What was thinner, as a line, may stay so.
    let (w, h) = (w.max(c[2].min(4.)), h.max(c[3].min(4.)));
    if proportional && t % 2 == 1 && c[2] > 0. && c[3] > 0. {
        let k = if up || bottom { h / c[3] } else { w / c[2] };
        let (nw, nh) = (c[2] * k, c[3] * k);
        let nx = if left { c[0] + c[2] - nw } else if right { c[0] } else { c[0] + (c[2] - nw) / 2. };
        let ny = if up { c[1] + c[3] - nh } else if bottom { c[1] } else { c[1] + (c[3] - nh) / 2. };
        return [nx, ny, nw, nh];
    }
    if proportional && t % 2 == 0 && c[2] > 0. && c[3] > 0. {
        // The larger change decides.
        let k = (w / c[2]).max(h / c[3]);
        let (nw, nh) = (c[2] * k, c[3] * k);
        let nx = if left { c[0] + c[2] - nw } else { c[0] };
        let ny = if up { c[1] + c[3] - nh } else { c[1] };
        return [nx, ny, nw, nh];
    }
    [if left { c[0] + c[2] - w } else { x }, if up { c[1] + c[3] - h } else { y }, w, h]
}

impl App {
    /// Bytes and extension of the chosen picture, for copying it.
    pub(in crate::ui) fn selected_image(&mut self) -> Option<(Vec<u8>, String)> {
        let id = self.writer_layout.object.as_ref().filter(|o| o.tab == self.layout_tab())?.ov.id;
        self.vw_layout()?.with_editor_mut(|e| e.image_data(id)).flatten()
    }
    /// Id of the chosen object, in this tab.
    pub(in crate::ui) fn selected_object_id(&self) -> Option<u32> {
        self.writer_layout.object.as_ref().filter(|s| s.tab == self.layout_tab()).map(|s| s.ov.id)
    }
    /// Its box on the page, in points.
    pub(in crate::ui) fn chosen_box(&mut self) -> Option<Rect> {
        self.refreshed_selection().map(|o| o.bbox)
    }
    pub(in crate::ui) fn layout_dialog_open(&self) -> bool {
        self.writer_layout.dialog.is_some()
    }
    pub(in crate::ui) fn object_selected(&self) -> bool {
        self.writer_layout.object.as_ref().is_some_and(|o| o.tab == self.layout_tab())
    }
    /// Chooses an object, where it is now.
    pub(in crate::ui) fn choose_object(&mut self, id: u32) {
        let tab = self.layout_tab();
        let Some(v) = self.vw_layout() else { return };
        if let Some(ov) = v.find_object(id, 0) {
            self.writer_layout.object = Some(Selected { tab, ov, more: vec![] });
        }
    }
    /// Where the middle of the chosen object is in the window.
    pub(in crate::ui) fn chosen_middle(&mut self) -> Option<(f32, f32)> {
        let o = self.refreshed_selection()?;
        let b = self.vw_layout()?.to_screen(o.page_idx, o.bbox);
        Some((b[0] + b[2] / 2., b[1] + b[3] / 2.))
    }
    /// Its box in the window.
    pub(in crate::ui) fn chosen_on_screen(&mut self) -> Option<Rect> {
        let o = self.refreshed_selection()?;
        Some(self.vw_layout()?.to_screen(o.page_idx, o.bbox))
    }
    /// The chosen object, with its place brought up to date.
    pub(in crate::ui) fn refreshed_selection(&mut self) -> Option<ObjectView> {
        let id = self.layout_tab();
        let e = self.writer_layout.object.as_ref().filter(|o| o.tab == id)?.ov;
        let ov = self.vw_layout()?.object_now(e);
        match (ov, &mut self.writer_layout.object) {
            (Some(ov), Some(s)) => s.ov = ov,
            _ => self.writer_layout.object = None,
        }
        ov
    }
    fn can_turn(&mut self, id: u32) -> bool {
        // Asked on every frame, and looking for it goes through the document.
        let tab = self.layout_tab();
        let Some(of) = self.vw_layout().and_then(|v| v.version()).map(|n| (tab, n, id)) else { return false };
        if let Some((_, yes)) = self.writer_layout.turns.filter(|t| t.0 == of) {
            return yes;
        }
        let yes = self.vw_layout().and_then(|v| v.with_editor(|e| e.can_turn(id))).unwrap_or(false);
        self.writer_layout.turns = Some((of, yes));
        yes
    }
    /// The turned shape that is written in is seen straight, once the mouse is let go.
    pub(in crate::ui) fn straighten(&mut self) {
        if !matches!(self.dnd, Drag::No) {
            return;
        }
        let Some(p) = self.tabs.get_mut(self.current) else { return };
        let chosen = self.writer_layout.object.as_ref().filter(|o| o.tab == p.id).map(|o| o.ov.id);
        if let View::Word(v) = &mut p.view {
            v.straighten(&mut self.fonts, chosen);
            v.as_on_screen(&mut self.fonts, self.content[2]);
        }
    }
    /// The pages of the document as they are printed and exported.
    pub(in crate::ui) fn as_printed(&mut self) {
        if let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            v.as_printed(&mut self.fonts);
        }
    }
    pub(super) fn selected_box(&mut self) -> Option<(ObjectView, Rect)> {
        let ov = self.refreshed_selection()?;
        let c = self.vw_layout()?.to_screen(ov.page_idx, ov.bbox);
        Some((ov, c))
    }
    /// The mouse over a handle of the chosen object, or over any object.
    pub(in crate::ui) fn over_object(&mut self, x: f32, y: f32) -> Option<Cursor> {
        if !self.is_word_layout() || self.writer_layout.dialog.is_some() {
            return None;
        }
        if let Some(c) = self.over_crop(x, y) {
            return Some(c);
        }
        if let Some((ov, c)) = self.selected_box() {
            let near = |p: &(f32, f32), r: f32| (p.0 - x).abs() <= r && (p.1 - y).abs() <= r;
            if near(&turning(c, ov.turn), 7.) && self.can_turn(ov.id) {
                return Some(Cursor::Hand);
            }
            if let Some(k) = handles(c, ov.turn).iter().position(|p| near(p, T + 2.)) {
                // Turned, a side goes the way it is seen.
                let k = (k + (ov.turn / 45.).round() as usize) % 8;
                return Some(match k {
                    1 | 5 => Cursor::RowResize,
                    3 | 7 => Cursor::ColResize,
                    _ => Cursor::Crosshair,
                });
            }
        }
        if self.over_table_handle(x, y) {
            return Some(Cursor::Hand);
        }
        self.vw_layout()?.over_object(x, y).then_some(Cursor::Arrow)
    }
    /// A click on the document: on an object, it is chosen and starts to move. `true` if it was.
    pub(in crate::ui) fn press_layout(&mut self, x: f32, y: f32, times: u32, m: Mods) -> bool {
        self.mods = m;
        if !self.is_word_layout() || self.writer_layout.dialog.is_some() {
            return false;
        }
        if let Some(p) = self.pen_now() {
            p.drawn = Some(((x, y), (x, y)));
            self.dnd = Drag::WriterLayout;
            return true;
        }
        if self.links_box() {
            self.click_to_link(x, y);
            return true;
        }
        if self.crop_press(x, y) {
            return true;
        }
        if self.table_click(x, y) || self.table_gap_click(x, y, m) || times == 2 && self.fit_column_at(x, y) || self.column_click(x, y) || self.table_side_click(x, y, m) {
            return true;
        }
        if let Some((ov, c)) = self.selected_box() {
            let near = |p: &(f32, f32), r: f32| (p.0 - x).abs() <= r && (p.1 - y).abs() <= r;
            let turns = near(&turning(c, ov.turn), 7.) && self.can_turn(ov.id);
            if let Some(t) = if turns { Some(TURNS as usize) } else { handles(c, ov.turn).iter().position(|p| near(p, T + 2.)) } {
                self.writer_layout.drag_obj = Some(ObjectDrag { handle: Some(t as u8), from: (x, y), until: (x, y), then: Then::Nothing });
                self.dnd = Drag::WriterLayout;
                return true;
            }
        }
        let _ = self.click_word();
        let id = self.layout_tab();
        let chosen = self.all_chosen();
        let Some(v) = self.vw_layout() else { return false };
        // In the shape that is written in, a click is for its text.
        if let Some(p) = v.inside_written(x, y).filter(|_| !m.alt && !m.ctrl) {
            self.writer_layout.object = None;
            // With no letters yet, the cursor stays where it is.
            return p == 0;
        }
        // With Alt, the one behind the chosen one; after the last, the first again.
        let top = chosen.first().filter(|_| m.alt && chosen.len() == 1).map(|o| o.id);
        let Some(ov) = v.object_below(x, y, top, m.ctrl).or_else(|| v.object_below(x, y, None, m.ctrl)).filter(|_| !v.on_linked_text(x, y)) else {
            self.writer_layout.object = None;
            return false;
        };
        let had = chosen.iter().any(|o| o.id == ov.id);
        let then = if m.shift && had && chosen.len() > 1 {
            Then::Leave
        } else if m.shift && (had || self.choose_also(ov)) {
            Then::Nothing
        } else {
            let Some(v) = self.vw_layout() else { return false };
            v.cursor_at(ov.position);
            if had && chosen.len() > 1 {
                Then::Only
            } else {
                self.writer_layout.object = Some(Selected { tab: id, ov, more: vec![] });
                Then::Nothing
            }
        };
        if times >= 2 && !m.shift {
            if self.write_in_chosen(Some((x, y))) {
                return true;
            }
            if self.can_edit() && self.chosen_picture() {
                self.dnd = Drag::No;
                self.make(Action::Dialog(crate::ui::dialog::Act::Open(crate::ui::dialog::Open::Picture)));
                return true;
            }
        }
        self.writer_layout.drag_obj = Some(ObjectDrag { handle: None, from: (x, y), until: (x, y), then });
        self.writer_layout.pressed = Some(ov.id);
        self.dnd = Drag::WriterLayout;
        true
    }
    pub(in crate::ui) fn layout_drag(&mut self, x: f32, y: f32) {
        if self.ruler_drag(x, y) {
            return;
        }
        if self.table_drag(x, y) || self.column_drag(x) {
            return;
        }
        if let Some((_, until)) = self.pen_now().and_then(|p| p.drawn.as_mut()) {
            *until = (x, y);
            return;
        }
        if self.crop_drag(x, y) {
            return;
        }
        if let Some(t) = &mut self.writer_layout.drag_obj {
            t.until = (x, y);
        }
    }
    /// Where the drag says that the chosen one goes, in the window: its box and its angle.
    #[cfg(test)]
    pub(in crate::ui) fn object_goes(&mut self) -> Option<(u32, [f32; 5])> {
        let (t, m) = (self.writer_layout.drag_obj?, self.mods);
        let (ov, c) = self.selected_box()?;
        let (n, turn) = t.result(c, ov.turn, m, self.is_image(ov.id))?;
        // One in line goes where its text does.
        let at = if ov.floating { [n[0], n[1]] } else { [f32::NAN; 2] };
        (ov.floating || t.handle.is_some()).then_some((ov.id, [at[0], at[1], n[2], n[3], turn]))
    }
    /// Where the chosen one is.
    #[cfg(test)]
    pub(in crate::ui) fn object_is(&mut self) -> Option<(u32, [f32; 5])> {
        let (ov, n) = self.selected_box()?;
        Some((ov.id, [n[0], n[1], n[2], n[3], ov.turn]))
    }
    pub(in crate::ui) fn layout_release(&mut self, x: f32, y: f32) {
        let inside = crate::inside(self.content, x, y);
        let seen = self.vw_layout().filter(|_| inside).map(|v| v.seen_from().1);
        self.layout_let_go(x, y);
        // What was dragged is where the mouse is: the view does not go off to the cursor.
        if let (Some(v), Some(y)) = (self.vw_layout(), seen) {
            v.scroll_to(true, y);
        }
    }
    fn layout_let_go(&mut self, x: f32, y: f32) {
        if self.ruler_release(x, y) {
            return;
        }
        if self.table_release(x, y) || self.column_release(x) {
            return;
        }
        if self.pen_now().is_some_and(|p| p.drawn.is_some()) {
            return self.draw_shape(x, y);
        }
        if self.crop_let_go(x, y) {
            return;
        }
        let Some(mut t) = self.writer_layout.drag_obj.take() else { return };
        t.until = (x, y);
        let m = self.mods;
        let Some((ov, c)) = self.selected_box() else { return };
        let Some((n, turn)) = t.result(c, ov.turn, m, self.is_image(ov.id)) else {
            let Some(id) = self.writer_layout.pressed else { return };
            return match t.then {
                Then::Only => self.choose_object(id),
                Then::Leave => {
                    let mut all = self.all_chosen();
                    all.retain(|o| o.id != id);
                    self.leave_chosen(all);
                }
                Then::Nothing | Then::Follow { .. } => {}
            };
        };
        let id = ov.id;
        match t.handle {
            Some(TURNS) => {
                if (turn - ov.turn).rem_euclid(360.) > 0.01 {
                    self.edit_word(|e, s| e.turn_object(s, id, turn));
                }
            }
            Some(_) => {
                let Some(k) = self.vw_layout().map(|v| v.scale().max(0.01)) else { return };
                self.set_box_of(ov, c, n, |e, s| e.object_size(s, id, n[2] / k, n[3] / k));
            }
            None if ov.floating => {
                let by = (n[0] - c[0], n[1] - c[1]);
                let all = self.all_chosen();
                if all.len() > 1 {
                    return self.drop_several(&all, m.ctrl, by, (t.from.0 + by.0, t.from.1 + by.1));
                }
                let Some(v) = self.vw_layout() else { return };
                let (Some(mouse), Some(to)) = (v.in_page_at(t.from.0 + by.0, t.from.1 + by.1), v.in_page_at(n[0], n[1])) else { return };
                if let Some(new) = self.drop_object(id, m.ctrl, mouse, to).filter(|new| *new != id) {
                    return self.choose_object(new);
                }
            }
            None => {
                let Some((d, _)) = self.vw_layout().and_then(|v| v.paragraph_at(x, y)) else { return };
                if m.ctrl {
                    return self.copy_chosen(&[ov], Some(d), [0.; 2]);
                }
                self.edit_word(|e, s| e.move_inline(s, id, d));
            }
        }
        self.relocate_selected();
    }
    /// Changes an object whose box in the window goes from `c` to `n`. Floating, from the left or the top,
    /// it also moves.
    pub(super) fn set_box_of(&mut self, ov: ObjectView, c: Rect, n: Rect, change: impl FnOnce(&mut Editor, Selection) -> Result<Selection, String>) {
        let Some(v) = self.vw_layout() else { return };
        let moves = ov.floating && ((n[0] - c[0]).abs() > 0.01 || (n[1] - c[1]).abs() > 0.01);
        let target = if moves { v.paragraph_at(n[0], n[1]) } else { None };
        let page_idx = v.in_page_at(n[0], n[1]);
        self.edit_word(|e, s| {
            e.as_one(|e| {
                let s = change(e, s)?;
                match (target, page_idx) {
                    (Some((d, [left, top])), Some((_, px, py))) => e.move_object_to(s, ov.id, px - left, d, py - top),
                    _ => Ok(s),
                }
            })
        });
    }
    fn is_image(&self, id: u32) -> bool {
        matches!(self.view(), Some(View::Word(v)) if v.with_editor(|e| e.object_info(id)).flatten().is_some_and(|i| i.image))
    }
    /// Several floating objects, or copies of them, that much further in the window, dropped with the
    /// mouse at a point. In their page each hangs from where it did; in another, from the paragraph there.
    fn drop_several(&mut self, all: &[ObjectView], copy: bool, by: (f32, f32), mouse: (f32, f32)) {
        let Some(v) = self.vw_layout() else { return };
        let k = v.scale().max(0.01);
        let Some((page, ..)) = v.in_page_at(mouse.0, mouse.1) else { return };
        if page == all[0].page_idx {
            let by = [by.0 / k, by.1 / k];
            if copy {
                return self.copy_chosen(all, None, by);
            }
            let boxes: Vec<_> = all.iter().map(|o| (o.id, v.hung_box(o))).collect();
            self.edit_word(|e, s| e.nudge_objects(s, &boxes, by));
            return self.leave_chosen(all.to_vec());
        }
        let Some((d, [left, top])) = v.paragraph_at(mouse.0, mouse.1) else { return };
        let o = v.to_screen(page, [0.; 4]);
        let to: Vec<_> = all.iter().map(|x| (x.id, v.to_screen(x.page_idx, x.bbox))).map(|(id, c)| (id, (c[0] + by.0 - o[0]) / k - left, (c[1] + by.1 - o[1]) / k - top)).collect();
        let mut ids = vec![];
        self.edit_word(|e, s| {
            e.as_one(|e| {
                let mut s = s;
                for (id, x, y) in to {
                    let mut id = id;
                    if copy {
                        let (after, new) = e.duplicate_objects(s, &[id])?;
                        (s, id) = (after, *new.first().ok_or("no se encuentra el objeto")?);
                    }
                    s = e.move_object_to(s, id, x, d, y)?;
                    ids.push(id);
                }
                Ok(s)
            })
        });
        self.choose_objects(&ids);
    }
    /// Copies of some, chosen in their place: next to them and that much further, or in a point of the
    /// text if they are in line.
    fn copy_chosen(&mut self, all: &[ObjectView], at: Option<TextPos>, by: [f32; 2]) {
        let mut ids = vec![];
        let Some(hung) = self.vw_layout().map(|v| all.iter().map(|o| v.hung_box(o)).collect::<Vec<_>>()) else { return };
        self.edit_word(|e, s| {
            e.as_one(|e| {
                let old: Vec<u32> = all.iter().map(|o| o.id).collect();
                let (s, new) = match at {
                    Some(to) => {
                        let c = e.copy_objects(&all.iter().map(|o| (o.id, o.bbox)).collect::<Vec<_>>())?;
                        e.paste_objects((to, to), &c)?
                    }
                    None => e.duplicate_objects(s, &old)?,
                };
                ids.clone_from(&new);
                if by == [0.; 2] {
                    return Ok(s);
                }
                let boxes: Vec<_> = new.into_iter().zip(hung).collect();
                e.nudge_objects(s, &boxes, by)
            })
        });
        self.choose_objects(&ids);
    }
    /// The cursor goes to its text, if it is a shape: to a point of the window, or to its end. That of a
    /// WordArt, which is not on the page as text, is asked for. `false` if it takes none.
    pub(super) fn write_in_chosen(&mut self, at: Option<(f32, f32)>) -> bool {
        if self.enter_chosen(at) {
            return true;
        }
        let id = self.selected_object_id();
        let shape = id.is_some_and(|id| self.vw_layout().and_then(|v| v.with_editor(|e| e.object_info(id))).flatten().is_some_and(|i| i.shape));
        if shape {
            self.object_cmd(Am::ShapeText);
        }
        shape
    }
    /// What is chosen is a picture, alone.
    fn chosen_picture(&mut self) -> bool {
        let Some(id) = self.selected_object_id().filter(|_| self.all_chosen().len() < 2) else { return false };
        self.vw_layout().and_then(|v| v.with_editor(|e| e.object_info(id))).flatten().is_some_and(|i| i.image && !i.shape)
    }
    /// The same, only if it can be written in on the page.
    pub(super) fn enter_chosen(&mut self, at: Option<(f32, f32)>) -> bool {
        if self.all_chosen().len() > 1 && at.is_none() {
            return false;
        }
        let Some(ov) = self.refreshed_selection() else { return false };
        if self.prepare_word().is_err() || !self.vw_layout().is_some_and(|v| v.enter_shape(ov, at)) {
            return false;
        }
        self.writer_layout.object = None;
        if at.is_some() {
            // What is dragged from here is chosen in the text.
            self.dnd = Drag::Selection;
        }
        true
    }
    /// From the text of a shape, the shape is chosen. `false` if the cursor is in none.
    pub(super) fn leave_shape(&mut self) -> bool {
        let Some(id) = self.vw_layout().and_then(|v| v.shape_written_in()) else { return false };
        self.choose_object(id);
        let Some(ov) = self.refreshed_selection() else { return false };
        if let Some(v) = self.vw_layout() {
            v.cursor_at(ov.position);
        }
        true
    }
    /// The chosen object is let go if it goes in the line of a cell of a table: Tab is of the cells there.
    pub(super) fn leave_for_cell(&mut self) -> bool {
        if !self.object_selected() || self.all_chosen().len() > 1 {
            return false;
        }
        let Some(ov) = self.refreshed_selection().filter(|o| !o.floating) else { return false };
        let Some(v) = self.vw_layout() else { return false };
        let before = v.current_selection();
        v.cursor_at(ov.position);
        if !v.in_table() {
            if let Some((_, to)) = before {
                v.cursor_at(to);
            }
            return false;
        }
        self.writer_layout.object = None;
        true
    }
    /// The one that follows with the keyboard, from the top of the document to its end, and it is seen.
    pub(in crate::ui) fn next_object(&mut self, back: bool) {
        let Some(now) = self.refreshed_selection() else { return };
        let Some(v) = self.vw_layout() else { return };
        let Some(to) = v.object_after(now, back) else { return };
        v.cursor_at(to.position);
        v.reveal_object(to);
        self.leave_chosen(vec![to]);
    }
    /// Leaves a floating object at a point of a page (`to`), dropped with the mouse at another. The
    /// text goes round it in its new place, and the paragraph it hangs from may go elsewhere, to
    /// another column or page, and take it along: then it hangs from the one that is there now.
    /// With `copy`, that is done with a copy. Which one has been left there.
    pub(super) fn drop_object(&mut self, id: u32, copy: bool, mouse: (usize, f32, f32), to: (usize, f32, f32)) -> Option<u32> {
        const TRIES: usize = 4;
        // How far it was left, and what it was hung from.
        let mut best: Option<(f32, TextPos, [f32; 2])> = None;
        for k in 0..=TRIES {
            let Some(v) = self.vw_layout() else { return None };
            let at = v.to_screen(mouse.0, [mouse.1, mouse.2, 0., 0.]);
            let Some((d, [left, top])) = v.paragraph_at(at[0], at[1]) else { return None };
            let (mut p, mut y) = (d, [to.1 - left, to.2 - top]);
            if let Some(b) = best {
                // The last one is the best there was.
                if k == TRIES || (b.1, b.2) == (p, y) {
                    (p, y) = (b.1, b.2);
                }
                if self.in_word(|v, f| if v.undo(f, false) { Ok(()) } else { Err("no se puede editar".into()) }).is_none() {
                    return None;
                }
            }
            let before = self.vw_layout().and_then(|v| v.version());
            let mut left = id;
            self.edit_word(|e, s| leave(e, s, &mut left, copy, |e, s, id| e.move_object_to(s, id, y[0], p, y[1])));
            let Some(v) = self.vw_layout().filter(|v| v.version() != before) else { return None };
            let there = v.find_object(left, to.0);
            let far = there.map_or(f32::MAX, |o| if o.page_idx == to.0 { (o.bbox[0] - to.1).hypot(o.bbox[1] - to.2) } else { 10_000. });
            if far < 2. || k == TRIES || best.is_some_and(|b| (b.1, b.2) == (p, y)) {
                // What the text goes round does not hang from it below its body: there it is placed from the page.
                if there.is_some_and(|o| o.page_idx == to.0 && to.2 > o.bbox[1] + 2. && (o.bbox[0] - to.1).abs() < 2.) {
                    self.in_word(|v, f| if v.undo(f, false) { Ok(()) } else { Err("no se puede editar".into()) })?;
                    left = id;
                    self.edit_word(|e, s| leave(e, s, &mut left, copy, |e, s, id| e.move_object_on_page(s, id, y[0], p, to.2).or_else(|_| e.move_object_to(s, id, y[0], p, y[1]))));
                }
                return Some(left);
            }
            if best.is_none_or(|b| far < b.0) {
                best = Some((far, p, y));
            }
        }
        None
    }
    /// The object that is chosen in the text in view.
    pub(in crate::ui) fn chosen_drawing(&mut self) -> Option<u32> {
        let tab = self.layout_tab();
        self.writer_layout.object.as_ref().filter(|s| s.tab == tab).map(|s| s.ov.id)
    }
    /// The shape waiting to be drawn in this document.
    fn pen_now(&mut self) -> Option<&mut Pen> {
        let tab = self.layout_tab();
        self.writer_layout.pen.as_mut().filter(|p| p.tab == tab)
    }
    /// The next drag draws this one.
    pub(super) fn take_pen(&mut self, kind: ShapeKind) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let tab = self.layout_tab();
        self.writer_layout.object = None;
        self.drop_pencil();
        self.writer_layout.pen = Some(Pen { tab, kind, drawn: None });
        self.notify("Arrastra en la página para dibujarla. Un clic la pone con el tamaño normal; Intro, donde está el cursor; Esc lo deja.");
    }
    /// Nothing is chosen, nor waits to be drawn.
    pub(in crate::ui) fn leave_objects(&mut self) {
        (self.writer_layout.object, self.writer_layout.pen) = (None, None);
    }
    /// Without drawing it; `put` leaves one of the usual size at the cursor.
    pub(super) fn leave_pen(&mut self, put: bool) {
        let Some(p) = self.writer_layout.pen.take() else { return };
        self.dnd = Drag::No;
        self.tabs[self.current].note = None;
        if put {
            let (x, y) = self.vw_layout().and_then(|v| v.cursor_point()).map_or((None, 0.), |p| (Some(p.0), p.1));
            self.put_shape_at(None, NewShape { x, y, ..usual(p.kind) });
        }
    }
    /// A line down from where the cursor is.
    pub(in crate::ui) fn put_vertical_line(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let (x, y) = self.vw_layout().and_then(|v| v.cursor_point()).map_or((None, 0.), |p| (Some(p.0), p.1));
        let line = usual(ShapeKind::Line);
        self.put_shape_at(None, NewShape { x, y, width: 0., height: line.width, ..line });
    }
    /// Puts a new shape in the paragraph of that place, on that page, or in that of the cursor. It is left
    /// chosen, and a text box with the cursor inside.
    fn put_shape_at(&mut self, at: Option<(TextPos, usize)>, f: NewShape) {
        let mut new = None;
        self.edit_word(|e, s| {
            let s = e.insert_shape(at.map_or(s, |(at, _)| (at, at)), &f)?;
            new = e.object_at(TextPos { p: s.1.p, i: s.1.i.saturating_sub(1) });
            Ok(s)
        });
        let tab = self.layout_tab();
        let Some(v) = self.vw_layout() else { return };
        let Some(ov) = new.and_then(|id| v.find_object(id, at.map_or(0, |at| at.1))) else { return };
        // The view may have moved to where it hangs from.
        v.reveal_object(ov);
        self.writer_layout.object = Some(Selected { tab, ov, more: vec![] });
        if f.kind == ShapeKind::TextBox {
            self.write_in_chosen(None);
        }
    }
    /// Whether the mouse draws, for its pointer.
    pub(in crate::ui) fn draws_shape(&self) -> bool {
        self.writer_layout.pen.as_ref().is_some_and(|p| p.tab == self.layout_tab()) && self.is_word_layout()
    }
    /// The end of the drawing: the shape goes where it was drawn, or with its usual size if there
    /// was only a click.
    fn draw_shape(&mut self, x: f32, y: f32) {
        let Some(Pen { kind, drawn: Some((a, _)), .. }) = self.writer_layout.pen.take() else { return };
        self.tabs[self.current].note = None;
        let line = kind == ShapeKind::Line;
        let click = (x - a.0).abs() < 4. && (y - a.1).abs() < 4.;
        let (a, (x, y)) = if click { (a, (x, y)) } else { draw_over::aimed(a, (x, y), self.mods, line) };
        let Some(v) = self.vw_layout() else { return };
        let k = v.scale().max(0.01);
        let new = usual(kind);
        let (w, h) = if click { (new.width, new.height) } else { ((x - a.0).abs() / k, (y - a.1).abs() / k) };
        // From the corner at the top left, whichever way it was drawn.
        let (x0, y0) = if click { a } else { (a.0.min(x), a.1.min(y)) };
        // A line that goes up.
        let rises = line && !click && (x - a.0) * (y - a.1) < 0.;
        let (Some((at, [left, top])), Some((page_idx, px, py))) = (v.paragraph_at(x0, y0), v.in_page_at(x0, y0)) else { return self.notify("Aquí no se puede dibujar: empieza dentro de la página") };
        self.put_shape_at(Some((at, page_idx)), NewShape { x: Some(px - left), y: py - top, width: w, height: if rises { -h } else { h }, ..new });
    }
    fn paint_pen(&mut self, o: &mut Vec<Command>, t: &Theme) {
        let area = self.content;
        let m = self.mods;
        let Some(&mut Pen { kind, drawn: Some((a, b)), .. }) = self.pen_now() else { return };
        let line = kind == ShapeKind::Line;
        let (a, b) = draw_over::aimed(a, b, m, line);
        let c = [a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs()];
        o.push(Command::Clip { x: area[0], y: area[1], w: area[2], h: area[3] });
        if line {
            // As dots: there is no slanted line among the commands of the window.
            let n = (c[2].max(c[3]) / 3.).clamp(1., 1000.) as usize;
            for i in 0..=n {
                let k = i as f32 / n as f32;
                o.push(Command::Rect { x: a.0 + (b.0 - a.0) * k - 1., y: a.1 + (b.1 - a.1) * k - 1., w: 2., h: 2., color: t.accent });
            }
        } else {
            o.push(Command::Overlay { x: c[0], y: c[1], w: c[2], h: c[3], color: t.accent, alpha: 0.15 });
            o.extend(render::frame(c[0], c[1], c[2], c[3], 1., t.accent));
        }
        o.push(Command::EndClip);
    }
    pub(in crate::ui) fn paint_object(&mut self, o: &mut Vec<Command>, t: &Theme) {
        self.paint_pen(o, t);
        if self.paint_crop(o) {
            return;
        }
        let Some((ov, c)) = self.selected_box() else { return };
        let turns = self.can_turn(ov.id);
        let area = self.content;
        // Only inside the document.
        let short = |x: f32, y: f32| inside(area, x, y);
        o.push(Command::Clip { x: area[0], y: area[1], w: area[2], h: area[3] });
        let accent = t.accent;
        for ov in self.more_chosen() {
            let Some(c) = self.vw_layout().map(|v| v.to_screen(ov.page_idx, ov.bbox)) else { continue };
            outline(o, c, ov.turn, accent);
        }
        outline(o, c, ov.turn, accent);
        if turns {
            let ((ax, ay), (x, y)) = (handles(c, ov.turn)[1], turning(c, ov.turn));
            o.push(Command::Line { x0: ax, y0: ay, x1: x, y1: y, thickness: 1., color: accent, dash: render::Dash::Solid });
            for (r, color) in [(5., accent), (3.5, 0xFFFFFF)] {
                let points = (0..16).map(|k| (k as f32 * std::f32::consts::TAU / 16.).sin_cos()).map(|(s, k)| (x + r * k, y + r * s)).collect();
                o.push(Command::Polygon { points, color });
            }
        }
        for (x, y) in handles(c, ov.turn) {
            if short(x, y) {
                o.push(Command::Rect { x: x - T, y: y - T, w: 2. * T, h: 2. * T, color: 0xFFFFFF });
                o.extend(render::frame(x - T, y - T, 2. * T, 2. * T, 1., accent));
            }
        }
        let held = self.writer_layout.drag_obj;
        if let Some((n, turn)) = held.and_then(|d| d.result(c, ov.turn, self.mods, self.is_image(ov.id))) {
            // Those chosen with it go along.
            let others = if held.is_some_and(|d| d.handle.is_none()) { self.more_chosen() } else { vec![] };
            let others = others.iter().filter_map(|x| Some((self.vw_layout()?.to_screen(x.page_idx, x.bbox), x.turn)));
            let all: Vec<(Rect, f32)> = others.map(|(b, turn)| ([b[0] + n[0] - c[0], b[1] + n[1] - c[1], b[2], b[3]], turn)).chain([(n, turn)]).collect();
            for (n, turn) in all {
                if turn == 0. {
                    o.push(Command::Overlay { x: n[0], y: n[1], w: n[2], h: n[3], color: accent, alpha: 0.15 });
                }
                outline(o, n, turn, accent);
            }
        }
        o.push(Command::EndClip);
    }
    /// Right click on an object: its menu. `true` if there was one.
    pub(in crate::ui) fn object_menu(&mut self, x: f32, y: f32) -> bool {
        if !self.is_word_layout() || self.writer_layout.dialog.is_some() {
            return false;
        }
        let _ = self.prepare_word();
        let id = self.layout_tab();
        let Some(v) = self.vw_layout() else { return false };
        // Over the text that is being written, the menu of the text.
        if v.inside_written(x, y).is_some() {
            return false;
        }
        let Some(ov) = v.object_at_point(x, y) else { return false };
        v.cursor_at(ov.position);
        let info = v.with_editor(|e| e.object_info(ov.id)).flatten();
        // One of those chosen together does not leave out the others.
        if !matches!(&self.writer_layout.object, Some(s) if s.tab == id && (s.ov.id == ov.id || s.more.iter().any(|o| o.id == ov.id))) {
            self.writer_layout.object = Some(Selected { tab: id, ov, more: vec![] });
        }
        let Some(i) = info else { return false };
        let mut m = vec![op("Ajuste del texto…", "", Action::WriterLayout(Am::WrapMenu))];
        if self.chosen_chart() {
            let links = self.chart_link_choices();
            m.splice(0..0, [crate::ui::dialog::edit_chart(), crate::ui::save_picture::chart_entry()].into_iter().chain(links));
        }
        if i.image {
            m.extend([op("Girar 90° a la derecha", "", Action::WriterLayout(Am::Rotate(true))), op("Girar 90° a la izquierda", "", Action::WriterLayout(Am::Rotate(false)))]);
        }
        m.splice(0..0, [op("Cortar", "Ctrl+X", Action::Cut), op("Copiar", "Ctrl+C", Action::Copy), op("Pegar", "Ctrl+V", Action::Paste), rule()]);
        m.extend(Self::object_tools(i.image, i.shape, i.wrapper));
        m.extend([rule(), op("Tamaño…", "", Action::WriterLayout(Am::Size))]);
        if i.wrapper != Wrapper::Inline {
            m.push(op("Posición y separación…", "", Action::WriterLayout(Am::FramePosition)));
        }
        if i.image {
            m.extend([op("Recortar", "", Action::WriterLayout(Am::Crop)), op("Recortar en %…", "", Action::WriterLayout(Am::CropNumbers))]);
        }
        let groups = self.group_options();
        let mut inside = self.object_choices();
        inside.extend(self.diagram_choice());
        // A group has no border of its own, nor has an object.
        if inside.is_empty() && !groups.iter().any(|g| g.order == Some(Action::WriterLayout(Am::Ungroup))) {
            m.push(op(if i.shape { "Contorno…" } else { "Borde…" }, "", Action::WriterLayout(Am::Border)));
        }
        if i.shape {
            m.extend([op("Relleno…", "", Action::WriterLayout(Am::Fill)), op("Efectos…", "", Action::WriterLayout(Am::Effects)), op("Texto de la forma…", "", Action::WriterLayout(Am::ShapeText)), crate::ui::shared::usual::entry()]);
        }
        m.extend(self.link_options(ov.id));
        if !groups.is_empty() {
            m.push(rule());
            m.extend(groups);
        }
        m.extend([op("Hipervínculo…", "", Action::WriterLayout(Am::ObjectLink)), op("Texto alternativo…", "", Action::WriterLayout(Am::AltText)), op("Insertar leyenda…", "", Action::WriterLayout(Am::Legend)), rule(), op("Duplicar", "Ctrl+D", Action::WriterLayout(Am::Duplicate)), op("Eliminar", "Supr", Action::WriterLayout(Am::DeleteObject))]);
        m.splice(0..0, inside);
        if !self.more_chosen().is_empty() {
            // These are for one alone.
            let all = [Am::WrapMenu, Am::Border, Am::Fill, Am::Effects, Am::Group, Am::More(more_tools::More::AlignMenu), Am::Duplicate, Am::DeleteObject].map(Action::WriterLayout);
            let any = |a: &Action| all.contains(a) || matches!(a, Action::Cut | Action::Copy | Action::Paste);
            m.iter_mut().filter(|c| c.order.is_some_and(|a| !any(&a))).for_each(|c| c.off = true);
        }
        self.menu_pos = (x, y);
        self.open_menu(x, y, m);
        true
    }
    /// What goes in the Insert menu.
    pub(in crate::ui) fn layout_insert_options(&self) -> Vec<bar::Choice> {
        let mut v = vec![op("Cuadro de texto", "", Action::WriterLayout(Am::Draw(0))), op("Forma…", "", Action::WriterLayout(Am::ShapesMenu))];
        let several = matches!(self.view(), Some(View::Word(w)) if !w.in_table() && w.with_editor(|_| ()).is_some() && w.cursor_pos().is_some());
        v.extend(self.cover_options());
        if several {
            v.push(op("Convertir texto en tabla…", "", Action::WriterLayout(Am::TextToTable)));
        }
        v
    }
    pub(in crate::ui) fn object_cmd(&mut self, a: Am) {
        let tab = self.layout_tab();
        if let Am::ShapesMenu = a {
            let v = SHAPES.iter().enumerate().skip(1).map(|(i, f)| op(f.0, "", Action::WriterLayout(Am::Draw(i as u8)))).chain([rule(), op("Más formas…", "", Action::WriterLayout(Am::MoreShapes))]).collect();
            self.open_menu(self.mouse.0, self.mouse.1, v);
            return;
        }
        if let Am::Draw(i) = a {
            if let Some(s) = SHAPES.get(i as usize) {
                self.take_pen(s.1);
            }
            return;
        }
        let Some(ov) = self.refreshed_selection() else {
            // Looked for by its name, with nothing chosen.
            if a == Am::Duplicate {
                self.notify("Elige antes un objeto");
            }
            return;
        };
        let id = ov.id;
        let Some(i) = self.vw_layout().and_then(|v| v.with_editor(|e| e.object_info(id))).flatten() else { return };
        match a {
            Am::WrapMenu => {
                let v = WRAPS.iter().enumerate().map(|(k, e)| op(format!("{}{}", if e.1 == i.wrapper { "✓ " } else { "     " }, crate::lang::tr(e.0)), "", Action::WriterLayout(Am::Wrap(k as u8)))).collect();
                self.open_menu(self.mouse.0, self.mouse.1, v);
            }
            Am::Wrap(k) => {
                let Some(e) = WRAPS.get(k as usize) else { return };
                let how = e.1;
                self.each_chosen(id, &|ed, s, id| if how == Wrapper::Narrow { super::outline_wrap::close(ed, s, id) } else { ed.wrap(s, id, how) });
            }
            Am::Rotate(right_side) => {
                let data = self.vw_layout().and_then(|v| v.with_editor_mut(|e| e.image_data(id))).flatten();
                let Some((b, _)) = data else { return self.notify("Esta imagen no se puede girar".to_string()) };
                let Some((g, ext)) = render::canvas::rotate_image(&b, right_side) else { return self.notify("Esta imagen no se puede girar".to_string()) };
                self.edit_word(|ed, s| super::outline_wrap::repainted(ed, s, id, |ed, s| ed.change_image(s, id, g, ext, true)));
            }
            Am::DeleteObject => {
                let ids: Vec<u32> = std::iter::once(id).chain(self.more_chosen().iter().map(|o| o.id)).collect();
                self.edit_word(|ed, s| {
                    ed.as_one(|ed| {
                        let mut s = s;
                        for id in &ids {
                            s = ed.delete_object(s, *id)?;
                        }
                        Ok(s)
                    })
                });
                self.writer_layout.object = None;
            }
            Am::Duplicate => {
                let all = self.all_chosen();
                self.copy_chosen(&all, None, if ov.floating { [APART; 2] } else { [0.; 2] });
            }
            Am::Size => {
                let mut fields = vec![("Ancho (cm)", length(i.width)), ("Alto (cm)", length(i.height)), ("Mantener la proporción", Value::Check(i.image))];
                let of_file = if i.image { self.vw_layout().and_then(|v| v.with_editor_mut(|e| e.image_data(id))).flatten().and_then(|d| natural_size(&d.0, i.clip)) } else { None };
                if let Some((w, _)) = of_file {
                    fields.push((SCALE, Value::Text(TextField::new(&percent(i.width / w)))));
                }
                if self.vw_layout().and_then(|v| v.with_editor(|e| e.can_turn(id))) == Some(true) {
                    fields.push((TURN, Value::Text(TextField::new(&crate::regional::decimal(format!("{}", (ov.turn * 100.).round() / 100.))))));
                }
                if let Some(grows) = i.grows {
                    fields.push((FITS_TEXT, Value::Check(grows)));
                }
                let d = Dialog::new("Tamaño", Target::Size(id, i.width / i.height.max(0.01), of_file), fields, tab);
                self.open_layout_dialog(d);
            }
            Am::Crop => self.crop_chosen(ov),
            Am::CropNumbers => {
                let p = percent;
                let d = Dialog::new("Recortar (en % de la imagen)", Target::Clip(id, i.clip), vec![("Izquierda", Value::Text(TextField::new(&p(i.clip[0])))), ("Arriba", Value::Text(TextField::new(&p(i.clip[1])))), ("Derecha", Value::Text(TextField::new(&p(i.clip[2])))), ("Abajo", Value::Text(TextField::new(&p(i.clip[3]))))], tab);
                self.open_layout_dialog(d);
            }
            Am::Border if i.shape && self.open_line_of_text() => {}
            Am::Fill if self.open_area_of_text() => {}
            Am::Effects => {
                if !self.open_effects_of_text() {
                    self.notify("Esta forma no admite efectos");
                }
            }
            Am::Border => {
                let p = self.vw_layout().and_then(|v| v.with_editor_mut(|e| e.object_paint(id))).flatten();
                let (g, c) = p.as_ref().and_then(|p| p.line).map_or((0.75, None), |b| ((b.0 * 100.).round() / 100., Some(b.1)));
                let dash = p.map_or(0, |p| dash_of(&p.dash));
                let kinds = Value::Choose(dash, DASHES.iter().map(|x| crate::lang::tr(x.0).to_string()).collect());
                let d = Dialog::new(if i.shape { "Contorno" } else { "Borde" }, Target::Border(id), vec![("Color", pick_color(c)), ("Grosor (pt)", Value::Text(TextField::new(&crate::regional::decimal(format!("{g}"))))), ("Trazo", kinds)], tab);
                self.open_layout_dialog(d);
            }
            Am::Fill => {
                let p = self.vw_layout().and_then(|v| v.with_editor_mut(|e| e.object_paint(id))).flatten();
                let mut fields = vec![("Color", pick_color(p.as_ref().and_then(|p| p.fill)))];
                if p.is_some_and(|p| p.other_fill) {
                    fields.push(("Dejar el degradado, la imagen o la trama que tiene", Value::Check(true)));
                }
                let d = Dialog::new("Relleno", Target::Fill(id), fields, tab);
                self.open_layout_dialog(d);
            }
            Am::AltText => {
                let d = Dialog::new("Texto alternativo", Target::AltText(id), vec![("Descripción", Value::Text(TextField::new(&i.alt_text))), ("Nombre", Value::Text(TextField::new(&i.name)))], tab);
                self.open_layout_dialog(d);
            }
            Am::ObjectLink => {
                let l = self.vw_layout().and_then(|v| v.with_editor(|e| e.object_link(id))).flatten().unwrap_or_default();
                let d = Dialog::new("Enlace", Target::ObjectLink(id), vec![("Dirección (vacía: sin enlace)", Value::Text(TextField::new(&l)))], tab);
                self.open_layout_dialog(d);
            }
            Am::ShapeText => {
                let s = self.vw_layout().and_then(|v| v.with_editor(|e| e.shape_text(id))).flatten().unwrap_or_default();
                let d = Dialog::new("Texto de la forma (Mayús+Intro: otra línea)", Target::ShapeText(id), vec![("Texto", Value::Lines(TextField::new(&s)))], tab);
                self.open_layout_dialog(d);
            }
            _ => {}
        }
    }
    /// After a change that moves the object somewhere else.
    pub(super) fn relocate_selected(&mut self) {
        if let Some(o) = &mut self.writer_layout.object {
            o.ov.position.i = u32::MAX;
            o.more.iter_mut().for_each(|o| o.position.i = u32::MAX);
        }
    }
    /// The same to all that are chosen, if this is one of them: those that can. They stay chosen,
    /// wherever they go.
    pub(super) fn each_chosen(&mut self, id: u32, f: &dyn Fn(&mut Editor, Selection, u32) -> Result<Selection, String>) {
        let mut ids: Vec<u32> = self.all_chosen().iter().map(|o| o.id).collect();
        if !ids.contains(&id) {
            ids = vec![id];
        }
        self.edit_word(|e, s| {
            e.as_one(|e| {
                let (mut s, mut done, mut failed) = (s, false, None);
                for id in &ids {
                    match f(e, s, *id) {
                        Ok(n) => (s, done) = (n, true),
                        Err(x) => failed = Some(x),
                    }
                }
                failed.filter(|_| !done).map_or(Ok(s), Err)
            })
        });
        self.relocate_selected();
    }
    pub(super) fn accept_object(&mut self, d: &Dialog) -> Result<(), String> {
        let num = |i: usize, what: &str| number(&d.text(i)).ok_or(trf!("{}: escribe un número", crate::lang::tr(what)));
        match d.para {
            Target::Size(id, prop, of_file) => {
                let (mut w, mut h) = (d.length(0, 1. ..=4000.)?, d.length(1, 1. ..=4000.)?);
                // A percentage gives it the proportion of its file.
                let scaled = of_file.zip(number(&d.text(3))).is_some_and(|((a, b), p)| !d.is_same(3) && (a * p / 100. - w).abs() < 0.5 && (b * p / 100. - h).abs() < 0.5);
                if d.is_checked(2) && !scaled {
                    // The one that was changed decides.
                    let before = self.vw_layout().and_then(|v| v.with_editor(|e| e.object_info(id))).flatten();
                    if before.is_some_and(|a| (a.width - w).abs() < 0.5) {
                        w = h * prop;
                    } else {
                        h = w / prop.max(0.01);
                    }
                }
                if !(1. ..=4000.).contains(&w) || !(1. ..=4000.).contains(&h) {
                    return Err("Ese tamaño no cabe en una página".into());
                }
                let sized = !d.is_same(0) || !d.is_same(1);
                let changed = |name: &str| d.fields.iter().position(|f| f.0 == name).filter(|k| !d.is_same(*k));
                let degrees = changed(TURN).map(|k| num(k, TURN)).transpose()?;
                let grows = changed(FITS_TEXT).map(|k| d.is_checked(k));
                self.edit_word(|e, s| {
                    e.as_one(|e| {
                        let s = if sized { e.object_size(s, id, w, h)? } else { s };
                        // Before turning it: then it no longer grows.
                        let s = grows.map_or(Ok(s), |g| e.object_grows(s, id, g))?;
                        degrees.map_or(Ok(s), |g| e.turn_object(s, id, g))
                    })
                });
            }
            Target::Clip(id, was) => {
                let mut r = was;
                for (k, what) in ["Izquierda", "Arriba", "Derecha", "Abajo"].iter().enumerate() {
                    if !d.is_same(k) {
                        r[k] = num(k, what)? / 100.;
                    }
                }
                if r.iter().enumerate().any(|(k, v)| !d.is_same(k) && !(0. ..=0.9).contains(v)) || r[0] + r[2] > 0.95 || r[1] + r[3] > 0.95 {
                    return Err("Cada lado va de 0 a 90 y tiene que quedar algo que ver".into());
                }
                self.edit_word(|e, s| e.crop_object(s, id, r));
            }
            Target::Border(id) => {
                let g = num(1, "Grosor")?;
                if !d.is_same(1) && !(0.25..=20.).contains(&g) {
                    return Err("El grosor va de 0,25 a 20 puntos".into());
                }
                let b = chosen_color(&d.fields[0].1, None).map(|c| (g, c));
                let dash = (!d.is_same(2)).then(|| DASHES[d.selected(2).min(DASHES.len() - 1)].1);
                self.each_chosen(id, &|e, s, id| e.object_line(s, id, b, dash));
            }
            Target::Fill(id) => {
                let c = chosen_color(&d.fields[0].1, None);
                self.each_chosen(id, &|e, s, id| e.object_fill(s, id, c));
            }
            Target::AltText(id) => {
                let t = d.text(0);
                let name = (d.fields.len() > 1).then(|| d.text(1));
                self.edit_word(|e, s| e.describe_object(s, id, name.as_deref(), &t));
            }
            Target::ObjectLink(id) => {
                let t = d.text(0);
                let t = t.trim();
                if !t.is_empty() && document::edit::is_valid_target(t).is_none() {
                    return Err("Esa dirección no vale: pon una web (https://…), un correo o #marcador".into());
                }
                self.edit_word(|e, s| e.set_object_link(s, id, (!t.is_empty()).then_some(t)));
            }
            Target::ShapeText(id) => {
                let t = d.text(0);
                self.edit_word(|e, s| e.set_shape_text(s, id, &t));
            }
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stretch_by_corners_and_sides() {
        let c = [10., 10., 100., 50.];
        let r = |v: Rect| v.map(|x| (x * 100.).round() / 100.);
        assert_eq!(r(stretch(c, 4, 20., 0., true)), [10., 10., 120., 60.]);
        assert_eq!(stretch(c, 3, 20., 5., false), [10., 10., 120., 50.]);
        assert_eq!(stretch(c, 0, -10., 0., false), [0., 10., 110., 50.]);
        let p = r(stretch(c, 0, -10., 0., true));
        assert_eq!((p[2], p[3], p[0] + p[2], p[1] + p[3]), (110., 55., 110., 60.));
        // It never turns inside out.
        assert!(stretch(c, 4, -500., -500., false)[2] >= 4.);
    }
    /// The corner in front of the one that is dragged stays where it is seen.
    #[test]
    fn stretch_what_is_turned() {
        let c = [10., 10., 100., 50.];
        let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01;
        for turn in [0., 30., 90., 200.] {
            for (t, front) in [(0, 4), (3, 7), (4, 0), (5, 1)] {
                let n = stretch_turned(c, turn, t, (7., 12.), false, false);
                assert!(near(handles(c, turn)[front], handles(n, turn)[front]), "{turn} {t}");
            }
            // And the one that is dragged goes with the mouse.
            let n = stretch_turned(c, turn, 4, (7., 12.), false, false);
            let a = handles(c, turn)[4];
            assert!(near((a.0 + 7., a.1 + 12.), handles(n, turn)[4]));
            let (x, y) = turning(c, turn);
            assert_eq!(angle_to(c, x, y, false), turn);
        }
        assert_eq!((angle_to(c, 160., 33., false), angle_to(c, 100., -50., true)), (90., 30.));
    }
}
