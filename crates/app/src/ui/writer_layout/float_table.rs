//! Tables with a place of their own and the text round them: what their properties say of it, and
//! moving them by their handle or with the arrows.
use super::dialog::{length, Dialog, Line, Value};
use super::frame_ui::{choose, place, places, ACROSS, DOWN};
use super::*;
use crate::ui::writer_clip::MM;
use crate::word_view::TableBox;
use document::edit::{TablePart, TableProps};
use document::typography::TableFloat;
use document::{Align, Place, RelativeTo};

/// Where the fields of the place begin among those of the table.
const FIRST: usize = 7;
/// What Word leaves between the text and the sides of a table that is taken out of it.
const SIDES: f32 = 7.05;
/// Turns to leave a table where it was dropped.
const TRIES: usize = 4;

/// The table being dragged by its handle, or the last one that was.
pub(super) struct Held {
    tab: u64,
    t: TableBox,
    /// From where to where, while the button is down.
    drag: Option<((f32, f32), (f32, f32))>,
    /// The document as it was left: with any other change the arrows are for the text again.
    version: Option<u64>,
}

/// The place that a table of the text gets at first: where it is.
fn usual(align: Align, indent: f32) -> TableFloat {
    let h = match align {
        Align::Center => (RelativeTo::Margin, Place::Aligned(0.5)),
        Align::Right => (RelativeTo::Margin, Place::Aligned(1.)),
        _ => (RelativeTo::Text, Place::Offset(indent)),
    };
    TableFloat { h, v: (RelativeTo::Text, Place::Offset(0.)), distance: [0., SIDES, 0., SIDES], overlap: true }
}
pub(super) fn fields(p: &TableProps) -> Vec<(&'static str, Value)> {
    let f = p.float.unwrap_or_else(|| usual(p.align, p.indent));
    let (h, v) = (place(f.h.1), place(f.v.1));
    vec![
        ("Ajuste del texto", Value::Choose(p.float.is_some() as usize, ["Ninguno", "Alrededor"].iter().map(|x| crate::lang::tr(x).to_string()).collect())),
        ("Horizontal: desde", choose(&ACROSS, f.h.0)),
        ("Vertical: desde", choose(&DOWN, f.v.0)),
        ("Colocación horizontal", places(0, h.0)),
        ("Colocación vertical", places(1, v.0)),
        ("Distancia horizontal (cm)", length(h.1)),
        ("Distancia vertical (cm)", length(v.1)),
        ("Separación por arriba (cm)", length(f.distance[0])),
        ("Separación por la izquierda (cm)", length(f.distance[3])),
        ("Separación por abajo (cm)", length(f.distance[2])),
        ("Separación por la derecha (cm)", length(f.distance[1])),
        ("Permitir superposición con otras tablas", Value::Check(f.overlap)),
    ]
}
pub(super) fn lines() -> Vec<Line> {
    [&[0][..], &[1], &[2], &[3], &[4], &[5], &[6]].map(Line::Of).into_iter().chain([Line::Group("Posición en la página")]).chain([&[7][..], &[8, 9], &[10, 11], &[12, 13], &[14, 16], &[15, 17], &[18]].map(Line::Of)).collect()
}
/// What is chosen for the place is for a table that has one; a distance that is typed, for one at a
/// distance; and down from the text there is nothing to be aligned in.
pub(super) fn follow_place(d: &mut Dialog) {
    let at = d.focus;
    if at <= FIRST || d.is_same(at) {
        return;
    }
    let mut set = |i: usize, to: usize| if let Value::Choose(k, _) = &mut d.fields[i].1 { *k = to };
    set(FIRST, 1);
    match at - FIRST {
        5 => set(FIRST + 3, 0),
        6 => set(FIRST + 4, 0),
        _ => {}
    }
    if d.selected(FIRST + 2) == 2 && d.selected(FIRST + 4) != 0 {
        let (i, to) = if at == FIRST + 4 { (FIRST + 2, 1) } else { (FIRST + 4, 0) };
        if let Value::Choose(k, _) = &mut d.fields[i].1 {
            *k = to;
        }
    }
}
pub(super) fn chosen(d: &Dialog) -> Result<Option<TableFloat>, String> {
    if d.selected(FIRST) == 0 {
        return Ok(None);
    }
    let at = |choice: usize, distance: usize| -> Result<Place, String> {
        Ok(match d.selected(FIRST + choice) {
            0 => Place::Offset(d.length(FIRST + distance, -55. * CM..=55. * CM)?),
            k => Place::Aligned((k.min(3) - 1) as f32 / 2.),
        })
    };
    let gap = |i: usize| d.length(FIRST + i, 0. ..=7. * CM);
    Ok(Some(TableFloat {
        h: (ACROSS[d.selected(FIRST + 1).min(2)].1, at(3, 5)?),
        v: (DOWN[d.selected(FIRST + 2).min(2)].1, at(4, 6)?),
        distance: [gap(7)?, gap(10)?, gap(9)?, gap(8)?],
        overlap: d.is_checked(FIRST + 11),
    }))
}

impl App {
    /// The table with the handle on the screen, if it can be moved.
    fn shown_handle(&self) -> Option<(TableBox, Rect)> {
        if self.writer_layout.dialog.is_some() || self.writer_layout.object.is_some() || self.draws_shape() {
            return None;
        }
        let Some(View::Word(v)) = self.view() else { return None };
        v.table_handle().filter(|_| v.editor().is_some_and(|e| !e.forms_only()))
    }
    pub(super) fn over_table_handle(&self, x: f32, y: f32) -> bool {
        self.shown_handle().is_some_and(|(_, c)| inside(c, x, y))
    }
    /// A press on the handle: the whole table is chosen, and starts to move.
    pub(super) fn table_click(&mut self, x: f32, y: f32) -> bool {
        self.writer_layout.table = None;
        let Some((t, _)) = self.shown_handle().filter(|h| inside(h.1, x, y)) else { return false };
        // A paragraph of its own, and not of a table that is in its first cell.
        let Some(t) = self.vw_layout().and_then(|v| v.table_box(t.p, t.page_idx)) else { return false };
        let p = t.p;
        let done = self.in_word(|v, _| {
            let s = v.editor().ok_or("sin editor")?.select_cells(p, TablePart::Table)?;
            v.go_to_pos(s);
            Ok(())
        });
        if done.is_none() {
            return true;
        }
        let version = self.vw_layout().and_then(|v| v.version());
        self.writer_layout.table = Some(Held { tab: self.layout_tab(), t, drag: Some(((x, y), (x, y))), version });
        self.dnd = Drag::WriterLayout;
        true
    }
    pub(super) fn table_drag(&mut self, x: f32, y: f32) -> bool {
        let Some((_, to)) = self.writer_layout.table.as_mut().and_then(|h| h.drag.as_mut()) else { return false };
        *to = (x, y);
        true
    }
    pub(super) fn table_release(&mut self, x: f32, y: f32) -> bool {
        let Some((from, _)) = self.writer_layout.table.as_mut().and_then(|h| h.drag.take()) else { return false };
        let (dx, dy) = (x - from.0, y - from.1);
        let tab = self.layout_tab();
        let Some(t) = self.writer_layout.table.as_ref().filter(|h| h.tab == tab).map(|h| h.t) else { return true };
        if dx.hypot(dy) < 3. {
            return true;
        }
        let Some(v) = self.vw_layout() else { return true };
        let c = v.to_screen(t.page_idx, t.bbox);
        // The page is the one under the mouse.
        let (Some(page), Some(corner)) = (v.in_page_at(x, y), v.in_page_at(c[0] + dx, c[1] + dy)) else { return true };
        let to = if page.0 == corner.0 { corner } else { (page.0, page.1 + c[0] + dx - x, page.2) };
        self.drop_table(t, to);
        true
    }
    /// No longer the one that the arrows move. `true` if it was being dragged.
    pub(super) fn leave_table(&mut self) -> bool {
        let dragged = self.writer_layout.table.take().is_some_and(|h| h.drag.is_some());
        if dragged {
            self.dnd = Drag::No;
        }
        dragged
    }
    /// An arrow moves the table that was taken by its handle, as it does with a shape: 1 mm, 10 with
    /// Shift, one pixel with Alt. False if it is for the text.
    pub(super) fn nudge_table(&mut self, k: Key, m: Mods) -> bool {
        let tab = self.layout_tab();
        let Some(h) = self.writer_layout.table.as_ref().filter(|h| h.tab == tab && h.drag.is_none()) else { return false };
        let (t, version) = (h.t, h.version);
        let Some(v) = self.vw_layout().filter(|v| v.version() == version) else { return false };
        // The cursor has gone elsewhere, or it is a table of the text.
        let whole = v.current_selection().zip(v.editor()).is_some_and(|(s, e)| s.0 != s.1 && e.table_float(t.p).is_some() && e.select_cells(t.p, TablePart::Table).is_ok_and(|w| e.normalized(w) == e.normalized(s)));
        if !whole {
            return false;
        }
        let step = if m.alt { 1. / v.scale().max(0.01) } else { MM * if m.shift { 10. } else { 1. } };
        let (dx, dy) = match k {
            Key::Left => (-step, 0.),
            Key::Right => (step, 0.),
            Key::Up => (0., -step),
            _ => (0., step),
        };
        self.drop_table(t, (t.page_idx, t.bbox[0] + dx, t.bbox[1] + dy));
        true
    }

    /// Leaves the corner of a table at a point of a page, with the text round it. The text goes round
    /// it in its new place and takes along the paragraph it hangs from: what it is off is looked at,
    /// and it is left again.
    fn drop_table(&mut self, t: TableBox, to: (usize, f32, f32)) {
        let Some(v) = self.vw_layout() else { return };
        let (Some(e), Some(g)) = (v.editor(), v.pages.get(to.0)) else { return };
        let was = e.table_float(t.p);
        let near = v.table_anchor(t.p, to);
        let mut f = was.unwrap_or_else(|| usual(Align::Left, 0.));
        // One that was at a side, or in the text, from then on is at a distance.
        f.h = match f.h {
            (RelativeTo::Text, Place::Offset(x)) if was.is_some() && to.0 == t.page_idx => (RelativeTo::Text, Place::Offset(x + to.1 - t.bbox[0])),
            (RelativeTo::Page, _) => (RelativeTo::Page, Place::Offset(to.1)),
            _ => (RelativeTo::Margin, Place::Offset(to.1 - g.margin[3])),
        };
        let (y, hangs) = match f.v.0 {
            RelativeTo::Page => (to.2, false),
            RelativeTo::Margin => (to.2 - g.margin[0], false),
            RelativeTo::Text => (near.map_or(0., |n| to.2 - n.1), true),
        };
        f.v.1 = Place::Offset(y);
        let same = to.0 == t.page_idx && was.is_some();
        let anchor = match near {
            Some(n) if hangs || !same => Some(n.0),
            // The text of the page is all of a paragraph from before: it still hangs from its own.
            None if same => {
                if let (Some(TableFloat { v: (RelativeTo::Text, Place::Offset(y)), .. }), true) = (was, hangs) {
                    f.v.1 = Place::Offset(y + to.2 - t.bbox[1]);
                }
                None
            }
            None => return self.notify(crate::lang::tr("En esa página no empieza ningún párrafo del que pueda colgar la tabla")),
            _ => None,
        };
        // How far it was left, and how.
        let mut best: Option<(f32, TableFloat)> = None;
        let mut left = t;
        for k in 0..=TRIES {
            let last = k == TRIES;
            if let Some(b) = best {
                if last {
                    f = b.1;
                }
                if self.in_word(|v, f| if v.undo(f, false) { Ok(()) } else { Err("no se puede editar".into()) }).is_none() {
                    return;
                }
            }
            let before = self.vw_layout().and_then(|v| v.version());
            self.edit_word(|e, s| e.move_table(s, t.p, anchor, &f));
            let Some(v) = self.vw_layout().filter(|v| v.version() != before) else { return };
            let Some(now) = v.table_box(t.p, to.0) else { return };
            left = now;
            let off = (to.1 - now.bbox[0], to.2 - now.bbox[1]);
            let far = if now.page_idx == to.0 { off.0.hypot(off.1) } else { 10_000. };
            // As near as it can be written.
            if last || far < 0.1 || now.page_idx != to.0 && k > 0 {
                break;
            }
            if best.is_some_and(|b| b.0 <= far) {
                // It gets no closer: the other one again.
                f = best.map_or(f, |b| b.1);
                continue;
            }
            best = Some((far, f));
            if now.page_idx != to.0 {
                break;
            }
            for (at, by) in [(&mut f.h.1, off.0), (&mut f.v.1, off.1)] {
                if let Place::Offset(x) = at {
                    *x += by;
                }
            }
        }
        let version = self.vw_layout().and_then(|v| v.version());
        self.writer_layout.table = Some(Held { tab: self.layout_tab(), t: left, drag: None, version });
    }

    pub(super) fn paint_table_handle(&self, o: &mut Vec<Command>, t: &Theme) {
        let Some((b, c)) = self.shown_handle() else { return };
        let area = self.content;
        o.push(Command::Clip { x: area[0], y: area[1], w: area[2], h: area[3] });
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: 0xFFFFFF });
        o.extend(render::frame(c[0], c[1], c[2], c[3], 1., t.accent));
        // An arrow to each side.
        let (x, y) = (c[0] + c[2] / 2., c[1] + c[3] / 2.);
        for (dx, dy) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
            o.push(Command::Line { x0: x, y0: y, x1: x + dx * 4., y1: y + dy * 4., thickness: 1., color: t.accent, dash: render::Dash::Solid });
            let tip = |k: f32, side: f32| (x + dx * k + dy * side, y + dy * k + dx * side);
            o.push(Command::Polygon { points: vec![tip(5.5, 0.), tip(3., 2.), tip(3., -2.)], color: t.accent });
        }
        let held = self.writer_layout.table.as_ref().filter(|h| h.tab == self.layout_tab()).and_then(|h| h.drag);
        if let (Some(((x0, y0), (x, y))), Some(View::Word(v))) = (held.filter(|((a, b), (x, y))| (x - a).hypot(y - b) >= 3.), self.view()) {
            let c = v.to_screen(b.page_idx, b.bbox);
            let (x, y) = (c[0] + x - x0, c[1] + y - y0);
            o.push(Command::Overlay { x, y, w: c[2], h: c[3], color: t.accent, alpha: 0.15 });
            o.extend(render::frame(x, y, c[2], c[3], 1., t.accent));
        }
        o.push(Command::EndClip);
    }
}
