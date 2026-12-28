//! Drawing by hand over a text or a sheet: the pencil and the marker of the slides, and an eraser that takes
//! away whole lines. What is drawn is kept as freehand lines, as any other shape. They stay in the hand until Esc.
use super::impress::pen_tool::{COLORS, MARKER, OPACITY, PENCIL};
use super::impress::stroke::simplify;
use super::slides::ink::apart;
use super::*;
use crate::word_view::Line;
use ::spreadsheet::objects_many::Item;
use ::spreadsheet::protection::Permission;
use ooxml::ink::Stroke;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Tool {
    Pencil,
    Marker,
    Eraser,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum PencilCmd {
    /// Takes it, or leaves it if it was the one in the hand.
    Hold(Tool),
    /// The menu with the colours, and one of them.
    Colors,
    Color(u8),
    /// The same with how thick the line is.
    Widths,
    Width(u8),
}
const WIDTHS: [(&str, f32); 3] = [("Fino", 0.5), ("Medio", 1.), ("Grueso", 2.)];
/// How far from a line the eraser still takes it, on the screen.
const REACH: f32 = 6.;
/// More points than anyone draws in one go.
const MAX_POINTS: usize = 20_000;

/// Where something is drawn: a sheet, or a page of a text.
#[derive(Clone, Copy, PartialEq)]
struct Paper {
    tab: u64,
    leaf: usize,
}
/// A line that the eraser can take away: which one, and where it goes on the paper.
struct Rubbed {
    id: u32,
    lines: Vec<Line>,
    reach: f32,
    gone: bool,
}
enum Doing {
    Drawing(Vec<(f32, f32)>),
    /// Where it was last.
    Rubbing(Vec<Rubbed>, (f32, f32)),
}
pub(super) struct Pencil {
    /// What is in the hand, and in which tab.
    held: Option<(u64, Tool)>,
    colors: [u8; 2],
    width: u8,
    now: Option<(Paper, Doing)>,
    /// Where it began, in the window and on the paper.
    from: [(f32, f32); 2],
}
impl Default for Pencil {
    fn default() -> Pencil {
        Pencil { held: None, colors: [0, 4], width: 1, now: None, from: Default::default() }
    }
}
pub(super) const fn order(c: PencilCmd) -> Action {
    Action::Shared(shared::Cmd::Pencil(c))
}

impl App {
    fn pencil_held(&self) -> Option<Tool> {
        let tab = self.tabs.get(self.current)?.id;
        self.pencil.held.filter(|h| h.0 == tab && (self.is_word_layout() || matches!(self.view(), Some(View::Sheet(_)))) && !self.is_reading()).map(|h| h.1)
    }
    /// Whether the mouse draws, for its pointer.
    pub(super) fn draws_by_hand(&self) -> bool {
        self.pencil_held().is_some()
    }
    pub(super) fn pencil_state(&self, c: PencilCmd) -> (Option<bool>, bool) {
        match c {
            PencilCmd::Hold(t) => (Some(self.pencil_held() == Some(t)), true),
            _ => (None, true),
        }
    }
    pub(super) fn pencil_cmd(&mut self, c: PencilCmd) {
        let marker = matches!(self.pencil.held, Some((_, Tool::Marker)));
        let held = self.pencil_held();
        let p = &mut self.pencil;
        match c {
            PencilCmd::Hold(t) if held == Some(t) => self.drop_pencil(),
            PencilCmd::Hold(t) => self.hold_pencil(t),
            PencilCmd::Colors | PencilCmd::Widths => {
                let row = |k: usize, now: u8, name: &str, c: PencilCmd| op(format!("{}{}", if k == now as usize { "✓ " } else { bar::NO_MARK }, crate::lang::tr(name)), "", order(c));
                let v = if c == PencilCmd::Colors {
                    let now = p.colors[marker as usize];
                    COLORS.iter().enumerate().map(|(k, c)| row(k, now, c.0, PencilCmd::Color(k as u8))).collect()
                } else {
                    let now = p.width;
                    WIDTHS.iter().enumerate().map(|(k, w)| row(k, now, w.0, PencilCmd::Width(k as u8))).collect()
                };
                let (x, y) = self.menu_pos;
                self.open_menu(x, y, v);
            }
            PencilCmd::Color(k) => {
                p.colors[marker as usize] = k.min(COLORS.len() as u8 - 1);
                self.hold_to_draw();
            }
            PencilCmd::Width(k) => {
                p.width = k.min(WIDTHS.len() as u8 - 1);
                self.hold_to_draw();
            }
        }
    }
    /// Who chooses a colour is going to draw.
    fn hold_to_draw(&mut self) {
        if matches!(self.pencil_held(), None | Some(Tool::Eraser)) {
            self.hold_pencil(Tool::Pencil);
        }
    }
    fn hold_pencil(&mut self, t: Tool) {
        let Some(p) = self.tabs.get(self.current) else { return };
        let (tab, csv) = (p.id, p.editor.as_ref().is_some_and(|e| e.is_csv()));
        if let Some(v) = self.sheet_view() {
            // Said before drawing, not after.
            if v.sheet().is_some_and(|h| h.forbids(Permission::Objects)) {
                return self.warn("La hoja está protegida");
            }
            if csv {
                return self.warn("Un CSV no guarda formas: guárdalo como Excel u ODS");
            }
            v.pick(vec![]);
            self.drop_drawing();
            self.focus = None;
        } else {
            if let Err(e) = self.prepare_word() {
                return self.notify(e);
            }
            self.leave_objects();
        }
        self.pencil.held = Some((tab, t));
        self.pencil.now = None;
        self.notify(match t {
            Tool::Eraser => "Arrastra sobre las líneas dibujadas a mano para borrarlas. Esc lo deja",
            _ => "Arrastra para dibujar. Esc lo deja",
        });
    }
    pub(super) fn drop_pencil(&mut self) {
        if self.pencil.held.is_none() {
            return;
        }
        (self.pencil.held, self.pencil.now) = (None, None);
        if self.dnd == Drag::Pencil {
            self.dnd = Drag::No;
        }
        if let Some(p) = self.tabs.get_mut(self.current) {
            p.note = None;
        }
    }
    /// Esc leaves what is being drawn, and then what is in the hand. Whether it was for that.
    pub(super) fn pencil_key(&mut self, k: Key) -> bool {
        if k != Key::Esc || self.menu.is_some() || self.pencil_held().is_none() {
            return false;
        }
        if self.pencil.now.take().is_some() {
            self.dnd = Drag::No;
        } else {
            self.drop_pencil();
        }
        true
    }
    /// The paper under a point of the window, and which place of it: in points of a page, or in those of a sheet.
    fn on_paper(&mut self, x: f32, y: f32) -> Option<(Paper, (f32, f32))> {
        let tab = self.tabs.get(self.current)?.id;
        let sx = self.sheet_x(x, y);
        if let Some(v) = self.sheet_view() {
            let p = v.sheet_point(sx, y).filter(|_| v.over_cells(sx, y))?;
            return Some((Paper { tab, leaf: v.idx }, ((p.0 * 0.75) as f32, (p.1 * 0.75) as f32)));
        }
        let (leaf, x, y) = self.vw_layout()?.in_page_at(x, y)?;
        Some((Paper { tab, leaf }, (x, y)))
    }
    /// The place of that paper that is there, also out of it.
    fn along_paper(&mut self, on: Paper, x: f32, y: f32) -> Option<(f32, f32)> {
        if self.tabs.get(self.current)?.id != on.tab {
            return None;
        }
        let sx = self.sheet_x(x, y);
        if let Some(v) = self.sheet_view() {
            let p = v.sheet_point(sx, y).filter(|_| v.idx == on.leaf)?;
            return Some(((p.0.max(0.) * 0.75) as f32, (p.1.max(0.) * 0.75) as f32));
        }
        let v = self.vw_layout()?;
        let ([ox, oy, ..], k) = (v.to_screen(on.leaf, [0.; 4]), v.scale().max(0.01));
        Some(((x - ox) / k, (y - oy) / k))
    }
    /// How many pixels of the window a point of the paper is.
    fn paper_scale(&mut self) -> f32 {
        if let Some(v) = self.sheet_view() {
            return (v.zoom() * 4. / 3.).max(0.01);
        }
        self.vw_layout().map_or(1., |v| v.scale()).max(0.01)
    }
    pub(super) fn pencil_press(&mut self, a: Option<Action>, x: f32, y: f32) -> bool {
        if !(a.is_none() || objects::of_an_object(a)) || self.menu.is_some() || self.dialog.is_some() || !inside(self.content, x, y) {
            return false;
        }
        let Some(tool) = self.pencil_held() else { return false };
        if self.is_editing() {
            self.drop_pencil();
            return false;
        }
        let Some((on, at)) = self.on_paper(x, y) else { return false };
        let doing = if tool == Tool::Eraser { Doing::Rubbing(self.lines_drawn(on), at) } else { Doing::Drawing(vec![at]) };
        self.pencil.now = Some((on, doing));
        self.pencil.from = [(x, y), at];
        self.dnd = Drag::Pencil;
        self.pencil_drag(x, y);
        true
    }
    pub(super) fn pencil_drag(&mut self, x: f32, y: f32) {
        let Some(on) = self.pencil.now.as_ref().map(|n| n.0) else { return };
        let (Some(at), k) = (self.along_paper(on, x, y), self.paper_scale()) else { return };
        match &mut self.pencil.now {
            Some((_, Doing::Drawing(v))) => {
                if v.len() < MAX_POINTS && v.last().is_none_or(|p| (p.0 - at.0).hypot(p.1 - at.1) * k >= 1.) {
                    v.push(at);
                }
            }
            Some((_, Doing::Rubbing(v, from))) => {
                for r in v.iter_mut().filter(|r| !r.gone) {
                    r.gone = r.lines.iter().flat_map(|l| l.windows(2)).any(|p| apart((*from, at), (p[0], p[1])) <= r.reach + REACH / k);
                }
                *from = at;
            }
            None => {}
        }
    }
    fn stroke_of(&self, points: Vec<(f32, f32)>) -> Stroke {
        let marker = matches!(self.pencil.held, Some((_, Tool::Marker)));
        let color = COLORS[self.pencil.colors[marker as usize] as usize % COLORS.len()].1;
        let wide = WIDTHS[self.pencil.width as usize % WIDTHS.len()].1;
        Stroke { points, color, width: wide * if marker { MARKER } else { PENCIL }, opacity: if marker { OPACITY } else { 1. } }
    }
    pub(super) fn pencil_release(&mut self) {
        let k = self.paper_scale();
        match self.pencil.now.take() {
            Some((on, Doing::Drawing(v))) => {
                let s = self.stroke_of(simplify(&v, 0.5 / k));
                self.keep_stroke(on, s);
            }
            Some((on, Doing::Rubbing(v, _))) => self.rub_out(on, v.iter().filter(|r| r.gone).map(|r| r.id).collect()),
            None => {}
        }
    }
    fn keep_stroke(&mut self, on: Paper, mut s: Stroke) {
        if let Some(v) = self.sheet_view() {
            // In a sheet from right to left the columns go the other way, and what is drawn does not.
            if v.sheet().is_some_and(|h| h.rtl) {
                let [x, _, w, _] = s.bbox();
                s.points.iter_mut().for_each(|p| p.0 = 2. * x + w - p.0);
            }
            self.edit(|e, v| e.insert_ink(&mut v.workbook, on.leaf, &s));
            return;
        }
        let [x, y, ..] = s.bbox();
        let Some(v) = self.vw_layout() else { return };
        let ([px, py, ..], seen) = (v.to_screen(on.leaf, [x, y, 0., 0.]), v.seen_from());
        let Some((at, [left, top])) = v.paragraph_at(px, py) else { return self.notify("Aquí no se puede dibujar: empieza dentro de la página") };
        self.edit_word(|e, _| e.insert_ink((at, at), &s, x - left, y - top));
        // The place it hangs from may be out of the window: what is being drawn over does not move.
        if let Some(v) = self.vw_layout() {
            v.see_from(seen);
        }
    }
    fn rub_out(&mut self, on: Paper, ids: Vec<u32>) {
        if ids.is_empty() {
            return;
        }
        if self.sheet_view().is_some() {
            let items: Vec<Item> = ids.iter().map(|k| Item::Object(*k as usize)).collect();
            self.edit(|e, v| e.remove_items(&mut v.workbook, on.leaf, &items));
            return;
        }
        let seen = self.vw_layout().map(|v| v.seen_from());
        self.edit_word(|e, s| e.as_one(|e| ids.iter().try_fold(s, |s, id| e.delete_object(s, *id))));
        if let Some((v, seen)) = self.vw_layout().zip(seen) {
            v.see_from(seen);
        }
    }
    /// The lines drawn by hand that there are in a paper.
    fn lines_drawn(&mut self, on: Paper) -> Vec<Rubbed> {
        if let Some(v) = self.sheet_view() {
            let Some(h) = v.sheet() else { return vec![] };
            let all = h.objects.iter().enumerate().filter(|o| !o.1.hidden);
            return all.filter_map(|(k, o)| {
                let ::spreadsheet::Content::Shape(s) = &o.content else { return None };
                let ::spreadsheet::shapes::Outline::Custom(g) = &s.outline else { return None };
                if s.fill.is_some() || s.border.is_none() || !s.text.trim().is_empty() {
                    return None;
                }
                let b = h.item_box(Item::Object(k))?.map(|v| (v * 0.75) as f32);
                Some(Rubbed { id: k as u32, lines: crate::word_view::lines_of(g, b, if h.rtl { -s.rotation } else { s.rotation }, (s.flip.0 != h.rtl, s.flip.1)), reach: s.width * 0.375, gone: false })
            }).collect();
        }
        let v = self.vw_layout().map_or(vec![], |v| v.lines_by_hand(on.leaf));
        v.into_iter().map(|(id, lines, width)| Rubbed { id, lines, reach: width / 2., gone: false }).collect()
    }
    /// What is being drawn, as it will be, and what the eraser has gone over.
    pub(super) fn paint_pencil(&mut self, o: &mut Vec<Command>, t: &Theme) {
        let Some((on, doing)) = self.pencil.now.take() else { return };
        let k = self.paper_scale();
        let area = self.content;
        o.push(Command::Clip { x: area[0], y: area[1], w: area[2], h: area[3] });
        match &doing {
            Doing::Drawing(v) => {
                let s = self.stroke_of(v.clone());
                self.paint_line(o, on, v, (s.width * k, s.color, s.opacity));
            }
            Doing::Rubbing(v, _) => {
                for r in v.iter().filter(|r| r.gone) {
                    for l in &r.lines {
                        self.paint_line(o, on, l, (2. * r.reach * k + 4., t.accent, 0.5));
                    }
                }
            }
        }
        o.push(Command::EndClip);
        self.pencil.now = Some((on, doing));
    }
    fn paint_line(&mut self, o: &mut Vec<Command>, on: Paper, v: &[(f32, f32)], (thickness, color, alpha): (f32, u32, f32)) {
        let mut points: Vec<(f32, f32)> = v.iter().filter_map(|p| self.on_window(on, *p)).collect();
        let Some(first) = points.first().copied() else { return };
        if points.len() == 1 {
            points.push((first.0 + 0.1, first.1));
        }
        o.push(Command::Figure(Box::new(render::Figure { contours: vec![(points, false)], fill: None, stroke: Some(render::Stroke { color, thickness, alpha, dash: render::Dash::Solid, cap: render::LineCap::Round, join: render::LineJoin::Round }) })));
    }
    fn on_window(&mut self, on: Paper, p: (f32, f32)) -> Option<(f32, f32)> {
        if let Some(v) = self.sheet_view() {
            let way = if v.rtl() { -1. } else { 1. };
            let (k, [w, at]) = (self.paper_scale(), self.pencil.from);
            return Some((w.0 + (p.0 - at.0) * k * way, w.1 + (p.1 - at.1) * k));
        }
        let [x, y, ..] = self.vw_layout()?.to_screen(on.leaf, [p.0, p.1, 0., 0.]);
        Some((x, y))
    }
}

#[cfg(test)]
#[path = "pencil_tests.rs"]
mod tests;
