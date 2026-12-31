//! The rulers of RustyWriter: the margins of the page, and the indents and tab stops of the
//! paragraph with the cursor, to see them and to move them with the mouse. What is dragged is
//! only drawn; the document changes once, on release. Hidden, they do nothing at all.
use ooxml::light_sort::LightSort as _;
use super::*;
use crate::settings::Units;
use crate::word_view::RuledPage;
use document::edit::{PageSetup, ParaChange};
use document::{Align, TabStop};
use std::time::{Duration, Instant};

pub(super) const SIZE_R: f32 = 20.;
const KEY: &str = "reglas";
const KINDS: [(Align, bool); 4] = [(Align::Left, false), (Align::Center, false), (Align::Right, false), (Align::Left, true)];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Grab {
    /// Top, right, bottom, left.
    Margin(usize),
    FirstLine,
    /// The rest of the lines, with the first one where it is.
    Hanging,
    /// All of them.
    Left,
    Right,
    Tab(usize),
    NewTab,
}
/// The paragraph with the cursor, kept while neither it nor the document changes.
#[derive(Clone, Debug, PartialEq)]
struct Para {
    tab: u64,
    version: Option<u64>,
    p: u32,
    left: f32,
    right: f32,
    first: f32,
    tabs: Vec<TabStop>,
    columns: (usize, f32, Vec<(f32, f32)>, bool),
    /// Its indents and tab stops count from the right.
    rtl: bool,
}
impl Para {
    /// Where, on the page, a distance from its starting side is.
    fn place(&self, sides: (f32, f32), v: f32) -> f32 {
        if self.rtl { sides.1 - v } else { sides.0 + v }
    }
    /// The same, for its right indent, which counts from the other side.
    fn end(&self, sides: (f32, f32)) -> f32 {
        if self.rtl { sides.0 + self.right } else { sides.1 - self.right }
    }
}
struct Dragging {
    tab: u64,
    grab: Grab,
    from: (f32, f32),
    at: (f32, f32),
    /// Without going to the marks of the ruler.
    free: bool,
    page: RuledPage,
    /// Sides of the box of the paragraph.
    sides: (f32, f32),
    para: Option<Para>,
    kind: (Align, bool),
    units: Units,
}
/// Where what is dragged ends up.
#[derive(Clone, Debug, PartialEq)]
enum Moved {
    Nothing,
    Margin(usize, f32),
    Para(ParaChange),
    /// All the tab stops, and the one that moves (none if it is taken away).
    Tabs(Vec<TabStop>, Option<f32>),
}

#[derive(Default)]
pub(in crate::ui) struct Ruler {
    /// `None` until a document is seen.
    on: Option<bool>,
    kind: usize,
    para: Option<Para>,
    drag: Option<Dragging>,
    last: Option<(Instant, f32, f32)>,
}
impl Ruler {
    pub(super) fn on(&mut self) -> bool {
        *self.on.get_or_insert_with(|| crate::settings::current().value(KEY) != Some("no"))
    }
    pub(super) fn toggle(&mut self) {
        let on = !self.on();
        self.on = Some(on);
        (self.para, self.drag) = (None, None);
        // The settings are of the whole process: a test that hides the rulers would hide them from the others.
        if cfg!(test) {
            return;
        }
        // Not being able to remember it is no reason to bother.
        let _ = crate::settings::change(|a| a.set(KEY, if on { "si" } else { "no" }));
    }
    pub(super) fn next_kind(&mut self) {
        self.kind = (self.kind + 1) % KINDS.len();
    }
    #[cfg(test)]
    pub(super) fn forget_click(&mut self) {
        self.last = None;
    }
    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some()
    }
    pub(super) fn cursor(&self) -> Option<Cursor> {
        self.drag.as_ref().map(|d| cursor_for(d.grab))
    }
}
fn cursor_for(g: Grab) -> Cursor {
    match g {
        Grab::Margin(0 | 2) => Cursor::RowResize,
        Grab::Margin(_) => Cursor::ColResize,
        Grab::NewTab => Cursor::Arrow,
        _ => Cursor::Hand,
    }
}
/// Quarters of a centimetre, sixteenths of an inch, whole millimetres or six points.
fn snapped(v: f32, u: Units, free: bool) -> f32 {
    let step = match u {
        Units::Cm => u.points() / 4.,
        Units::Inches => u.points() / 16.,
        Units::Mm => u.points(),
        Units::Points => 6.,
    };
    if free { v } else { (v / step).round() * step }
}

impl Dragging {
    fn moved(&self) -> Moved {
        let (dx, dy) = ((self.at.0 - self.from.0) / self.page.k, (self.at.1 - self.from.1) / self.page.k);
        let still = (self.at.0 - self.from.0).abs() < 2. && (self.at.1 - self.from.1).abs() < 2.;
        if still && self.grab != Grab::NewTab {
            return Moved::Nothing;
        }
        let snap = |v: f32| snapped(v, self.units, self.free);
        if let Grab::Margin(i) = self.grab {
            let m = self.page.margin;
            let delta = [dy, -dx, -dy, dx][i];
            let size = if i % 2 == 0 { self.page.height } else { self.page.width };
            // Room for the text is always left.
            let most = (size - m[(i + 2) % 4] - 36.).max(0.);
            return Moved::Margin(i, snap(m[i] + delta).clamp(0., most));
        }
        let Some(p) = &self.para else { return Moved::Nothing };
        // Right to left, everything is measured from the other side of the page.
        let across = |v: f32| if p.rtl { self.page.width - v } else { v };
        let (dx, sides) = if p.rtl { (-dx, (across(self.sides.1), across(self.sides.0))) } else { (dx, self.sides) };
        let width = sides.1 - sides.0;
        let change = |left: f32, right: f32, first: f32| {
            let d = |v: f32, was: f32| ((v - was).abs() > 0.01).then_some(v);
            Moved::Para(ParaChange { left: d(left, p.left), right: d(right, p.right), first_line: d(first, p.first), ..Default::default() })
        };
        // It does not leave the page, nor cross the other side.
        let least = -sides.0;
        let most = (width - p.right - 14.).max(least);
        match self.grab {
            Grab::FirstLine => change(p.left, p.right, snap(p.left + p.first + dx).clamp(least, most) - p.left),
            Grab::Hanging => {
                let left = snap(p.left + dx).clamp(least, most);
                change(left, p.right, p.left + p.first - left)
            }
            Grab::Left => change(snap(p.left + dx).clamp(least, most), p.right, p.first),
            Grab::Right => {
                let least = sides.1 - self.page.width;
                change(p.left, snap(p.right - dx).clamp(least, (width - p.left.max(p.left + p.first) - 14.).max(least)), p.first)
            }
            Grab::Tab(_) | Grab::NewTab => {
                let mut v = p.tabs.clone();
                let (was, mut stop) = match self.grab {
                    Grab::Tab(i) if i < v.len() => {
                        let t = v.remove(i);
                        (t.pos, t)
                    }
                    _ => {
                        let pos = across((self.from.0 - self.page.x) / self.page.k) - sides.0;
                        (pos, TabStop { pos, kind: self.kind.0, decimal: self.kind.1, leader: None })
                    }
                };
                // Dragged off the ruler, it goes away.
                if (self.at.1 - self.from.1).abs() > 1.6 * SIZE_R {
                    return Moved::Tabs(v, None);
                }
                stop.pos = snap(was + dx).clamp(0., (self.page.width - sides.0).max(0.));
                v.retain(|t| (t.pos - stop.pos).abs() >= 0.5);
                v.push(stop);
                v.light_sort_by(|a, b| a.pos.total_cmp(&b.pos));
                Moved::Tabs(v, Some(stop.pos))
            }
            Grab::Margin(_) => Moved::Nothing,
        }
    }
}

/// Labels every so many units and marks between them, so that they are never on top of each
/// other: units per label and marks per label.
fn steps(px: f32, u: Units) -> (f32, usize) {
    let label = [1., 2., 5., 10., 20., 50., 100., 200.].into_iter().find(|n| n * px >= 26.).unwrap_or(500.);
    let marks = if label > 1. {
        if matches!(label, 2. | 20. | 200.) { 2 } else { 5 }
    } else {
        let most = if u == Units::Inches { [8, 4] } else { [4, 2] };
        most.into_iter().find(|n| px / *n as f32 >= 6.).unwrap_or(2)
    };
    (label, marks)
}

impl App {
    /// Takes the room of the rulers from the document.
    pub(super) fn reserve_ruler(&mut self) {
        if !self.writer_layout.ruler.on() || self.is_web() {
            return;
        }
        let c = &mut self.content;
        if c[2] > 200. && c[3] > 120. {
            *c = [c[0] + SIZE_R, c[1] + SIZE_R, c[2] - SIZE_R, c[3] - SIZE_R];
        }
    }
    /// The page, the paragraph with the cursor and the sides of its box.
    fn ruled(&mut self) -> Option<(RuledPage, Option<(Para, (f32, f32))>)> {
        let tab = self.layout_tab();
        let cached = self.writer_layout.ruler.para.take();
        let v = self.vw_layout()?;
        let page = v.ruled_page()?;
        let Some((p, ..)) = page.cursor.filter(|_| v.is_editing()) else { return Some((page, None)) };
        let version = v.version();
        let para = cached.filter(|c| c.tab == tab && c.version == version && c.p == p).or_else(|| {
            let columns = v.section().map_or((1, 36., vec![], false), |s| (s.columns, s.column_gap, s.column_widths.clone(), s.rtl));
            let q = v.with_editor(|e| e.paragraph(p).map(|x| (x.prop.left, x.prop.right, x.prop.first_line, x.prop.tabs.clone(), x.prop.rtl))).flatten()?;
            Some(Para { tab, version, p, left: q.0, right: q.1, first: q.2, tabs: q.3, columns, rtl: q.4 })
        });
        let sides = para.as_ref().and_then(|a| v.ruled_box(&page, a.columns.0, a.columns.1, &a.columns.2, a.columns.3));
        self.writer_layout.ruler.para = para.clone();
        Some((page, para.zip(sides)))
    }
    /// What there is at a point of a ruler.
    fn ruler_hit(&mut self, vertical: bool, x: f32, y: f32) -> Option<(Grab, RuledPage, Option<(Para, (f32, f32))>)> {
        let (page, para) = self.ruled()?;
        let m = page.margin;
        // The margins are taken by their grey side, for the indents are usually on the line.
        if vertical {
            let (a, b) = (page.y + m[0] * page.k, page.y + (page.height - m[2]) * page.k);
            let g = if (a - 9. ..=a + 4.).contains(&y) { Grab::Margin(0) } else if (b - 4. ..=b + 9.).contains(&y) { Grab::Margin(2) } else { return None };
            return Some((g, page, para));
        }
        let at = |v: f32| page.x + v * page.k;
        let down = y - (self.whole()[1] - SIZE_R);
        let near = |v: f32, d: f32| (at(v) - x).abs() <= d;
        let mark = para.as_ref().and_then(|(p, s)| {
            if near(p.place(*s, p.left + p.first), 5.) && down < 9. {
                return Some(Grab::FirstLine);
            }
            if near(p.place(*s, p.left), 5.) && down >= 9. {
                return Some(if down < 15. { Grab::Hanging } else { Grab::Left });
            }
            if near(p.end(*s), 5.) && down >= 9. {
                return Some(Grab::Right);
            }
            p.tabs.iter().position(|t| near(p.place(*s, t.pos), 4.)).map(Grab::Tab)
        });
        let (l, r) = (at(m[3]), at(page.width - m[1]));
        let g = match mark {
            Some(g) => g,
            None if (l - 9. ..l).contains(&x) => Grab::Margin(3),
            None if x > r && x <= r + 9. => Grab::Margin(1),
            None => {
                let (_, (a, b)) = para.as_ref()?;
                if x < at(*a) || x > at(*b) {
                    return None;
                }
                Grab::NewTab
            }
        };
        Some((g, page, para))
    }
    pub(in crate::ui) fn ruler_cursor(&mut self, vertical: bool, x: f32, y: f32) -> Cursor {
        self.ruler_hit(vertical, x, y).map_or(Cursor::Arrow, |h| cursor_for(h.0))
    }
    pub(super) fn ruler_press(&mut self, vertical: bool) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let (x, y) = self.mouse;
        let c = self.content;
        if let Some(v) = self.vw_layout().filter(|v| v.current_selection().is_none()) {
            // Without a cursor yet, it goes to what is being looked at.
            if let Some((p, _)) = v.paragraph_at(c[0] + c[2] / 2., c[1] + c[3] / 2.) {
                v.cursor_at(p);
            }
        }
        let twice = self.writer_layout.ruler.last.is_some_and(|(t, a, b)| t.elapsed() < Duration::from_millis(400) && (a - x).abs() < 4. && (b - y).abs() < 4.);
        self.writer_layout.ruler.last = Some((Instant::now(), x, y));
        let Some((grab, page, para)) = self.ruler_hit(vertical, x, y) else { return };
        if twice {
            // A double click opens the dialog with the exact measures.
            self.writer_layout.ruler.last = None;
            match grab {
                Grab::Margin(_) => self.layout_page_cmd(Am::PageFormat),
                Grab::Tab(_) | Grab::NewTab => self.open_para_form(2),
                _ => self.open_para_form(0),
            }
            return;
        }
        // The margins are those of the section with the cursor.
        if page.cursor.is_none() {
            return;
        }
        let r = &mut self.writer_layout.ruler;
        let (para, sides) = para.map_or((None, (0., 0.)), |(p, s)| (Some(p), s));
        r.drag = Some(Dragging { tab: self.tabs.get(self.current).map_or(0, |t| t.id), grab, from: (x, y), at: (x, y), free: self.ctrl_pressed, page, sides, para, kind: KINDS[r.kind], units: measures::unit() });
        self.dnd = Drag::WriterLayout;
    }
    pub(super) fn ruler_cancel(&mut self) {
        self.writer_layout.ruler.drag = None;
        self.dnd = Drag::No;
    }
    /// Whether what is dragged is of the ruler.
    pub(super) fn ruler_drag(&mut self, x: f32, y: f32) -> bool {
        let Some(d) = &mut self.writer_layout.ruler.drag else { return false };
        d.at = (x, y);
        true
    }
    /// Where the marks of the first line, the left and the right are across the window, and 90 points on.
    #[cfg(test)]
    pub(super) fn ruler_marks(&mut self) -> [f32; 4] {
        let Some((page, Some((p, s)))) = self.ruled() else { panic!("no ruler") };
        [p.place(s, p.left + p.first), p.place(s, p.left), p.end(s), p.place(s, 90.)].map(|x| page.x + x * page.k)
    }
    pub(super) fn ruler_release(&mut self, x: f32, y: f32) -> bool {
        let Some(mut d) = self.writer_layout.ruler.drag.take() else { return false };
        d.at = (x, y);
        if d.tab != self.layout_tab() {
            return true;
        }
        let change = match d.moved() {
            Moved::Nothing => return true,
            Moved::Margin(i, v) => {
                let Some(s) = self.current_section() else { return true };
                let mut p = PageSetup::from_section(&s);
                // What is dragged on the left of an even page is the outer margin, and the gutter is apart.
                let facing = matches!(self.view(), Some(View::Word(v)) if v.document().is_some_and(|x| x.mirrored) && v.pages.get(d.page.page_idx).is_some_and(|g| g.number % 2 == 0));
                let i = if facing && i % 2 == 1 { 4 - i } else { i };
                let v = if i == (if s.gutter_top { 0 } else { 3 }) { (v - s.gutter).max(0.) } else { v };
                if (p.margin[i] - v).abs() > 0.01 {
                    p.margin[i] = v;
                    self.edit_in_background(|e, s| e.page_format(s, &p));
                }
                return true;
            }
            Moved::Para(c) => c,
            Moved::Tabs(v, _) => d.para.filter(|p| p.tabs != v).map_or_else(Default::default, |p| ParaChange { tabs: Some(v), tabs_were: Some(p.tabs), ..Default::default() }),
        };
        if !change.is_empty() {
            self.edit_word(|e, s| e.paragraph_format(s, &change, None));
        }
        true
    }

    pub(super) fn paint_ruler(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        if !self.writer_layout.ruler.on() || self.is_web() {
            return;
        }
        let c = self.content;
        let panel = if self.writer_layout.nav.is_some() { PANEL_WIDTH } else { 0. };
        // There was no room for them.
        if c[0] < SIZE_R || c[0] != SIZE_R && c[0] < panel + SIZE_R {
            return;
        }
        let Some((mut page, mut para)) = self.ruled() else { return };
        let line = 1. / self.e;
        let whole = self.whole();
        let across = [c[0], whole[1] - SIZE_R, c[2], SIZE_R];
        let down = [c[0] - SIZE_R, c[1], SIZE_R, c[3]];
        o.push(Command::Rect { x: 0., y: across[1], w: aw, h: SIZE_R, color: t.bar });
        o.push(Command::Rect { x: down[0], y: whole[1], w: SIZE_R, h: whole[3], color: t.bar });
        // What is dragged is drawn where it will be.
        let mut guide = None;
        if let Some(d) = &self.writer_layout.ruler.drag {
            page.margin = d.page.margin;
            let at = |v: f32| page.x + v * page.k;
            match d.moved() {
                Moved::Margin(i, v) => {
                    page.margin[i] = v;
                    guide = Some(match i {
                        0 => (true, page.y + v * page.k, v),
                        2 => (true, page.y + (page.height - v) * page.k, v),
                        1 => (false, at(page.width - v), v),
                        _ => (false, at(v), v),
                    });
                }
                Moved::Para(change) => {
                    if let Some((p, s)) = &mut para {
                        p.left = change.left.unwrap_or(p.left);
                        p.right = change.right.unwrap_or(p.right);
                        p.first = change.first_line.unwrap_or(p.first);
                        guide = Some(match d.grab {
                            Grab::FirstLine => (false, at(p.place(*s, p.left + p.first)), p.left + p.first),
                            Grab::Right => (false, at(p.end(*s)), p.right),
                            _ => (false, at(p.place(*s, p.left)), p.left),
                        });
                    }
                }
                Moved::Tabs(v, moving) => {
                    if let Some((p, s)) = &mut para {
                        p.tabs = v;
                        guide = moving.map(|m| (false, at(p.place(*s, m)), m));
                    }
                }
                Moved::Nothing => {}
            }
        }
        let u = measures::unit();
        let m = page.margin;
        let origin = para.as_ref().map_or(m[3], |(p, s)| p.place(*s, 0.));
        self.paint_scale(o, across, false, (page.x, page.k), page.width, (m[3], page.width - m[1]), origin, u, t);
        // Beside what is seen of the page.
        let down = if page.seen[0] > 0. {
            let from = down[1].max(page.y + page.seen[0]);
            [down[0], from, down[2], ((down[1] + down[3]).min(page.y + page.seen[0] + page.seen[1]) - from).max(0.)]
        } else {
            down
        };
        self.paint_scale(o, down, true, (page.y, page.k), page.height, (m[0], page.height - m[2]), m[0], u, t);
        if let Some((p, sides)) = &para {
            let at = |v: f32| page.x + v * page.k;
            let y = across[1];
            o.push(Command::Clip { x: across[0], y, w: across[2], h: SIZE_R });
            for s in &p.tabs {
                paint_stop(o, at(p.place(*sides, s.pos)), y + SIZE_R - 3., (s.kind, s.decimal), t.text);
            }
            let first = at(p.place(*sides, p.left + p.first));
            o.push(Command::Polygon { points: vec![(first - 5., y + 1.), (first + 5., y + 1.), (first + 5., y + 3.), (first, y + 8.), (first - 5., y + 3.)], color: t.accent });
            for (i, x) in [at(p.place(*sides, p.left)), at(p.end(*sides))].into_iter().enumerate() {
                o.push(Command::Polygon { points: vec![(x, y + 9.), (x + 5., y + 14.), (x - 5., y + 14.)], color: t.accent });
                if i == 0 {
                    o.push(Command::Rect { x: x - 5., y: y + 15., w: 10., h: 4., color: t.accent });
                }
            }
            o.push(Command::EndClip);
        }
        o.push(Command::Rect { x: 0., y: c[1] - line, w: aw, h: line, color: t.line });
        o.push(Command::Rect { x: c[0] - line, y: c[1], w: line, h: c[3], color: t.line });
        access::named(across, "Regla horizontal");
        access::named(down, "Regla vertical");
        self.areas.push((across, Action::WriterLayout(Am::Ruler(false))));
        self.areas.push((down, Action::WriterLayout(Am::Ruler(true))));
        // The kind of tab stop, in the corner.
        let corner = [down[0], across[1], SIZE_R, SIZE_R];
        if inside(corner, self.mouse.0, self.mouse.1) {
            o.push(Command::Rect { x: corner[0], y: corner[1], w: SIZE_R, h: SIZE_R - line, color: t.over });
        }
        paint_stop(o, corner[0] + SIZE_R / 2., corner[1] + SIZE_R - 6., KINDS[self.writer_layout.ruler.kind], t.text);
        self.areas.push((corner, Action::WriterLayout(Am::RulerTab)));
        if let Some((level, p, v)) = guide {
            let (x0, y0, x1, y1) = if level { (c[0], p, c[0] + c[2], p) } else { (p, c[1], p, c[1] + c[3]) };
            if inside([c[0], c[1], c[2], c[3]], x0.max(c[0]), y0.max(c[1])) {
                o.push(Command::Line { x0, y0, x1, y1, thickness: 1., color: t.accent, dash: render::Dash::Dashed });
            }
            let s = format!("{} {}", measures::show_in(v, u), u.symbol());
            let w = self.raw_width(&s, 12., false) + 12.;
            let (x, y) = if level { (c[0] + 6., p + 4.) } else { (p + 6., c[1] + 6.) };
            o.push(Command::Rect { x, y, w, h: 20., color: t.bar });
            o.extend(render::frame(x, y, w, 20., 1., t.line));
            self.raw_label(o, &s, x + 6., y + 10., 12., t.text, false);
        }
    }
    /// Numbers and marks from `origin`, on both sides, and the margins in grey.
    #[allow(clippy::too_many_arguments)]
    fn paint_scale(&mut self, o: &mut Vec<Command>, r: Rect, vertical: bool, (from, k): (f32, f32), length: f32, text: (f32, f32), origin: f32, u: Units, t: &Theme) {
        let (r0, r1) = if vertical { (r[1], r[1] + r[3]) } else { (r[0], r[0] + r[2]) };
        // Of the page, what can be seen.
        let (a, b) = (from.max(r0), (from + length * k).min(r1));
        if b <= a {
            return;
        }
        o.push(Command::Clip { x: r[0], y: r[1], w: r[2], h: r[3] });
        let bar = |o: &mut Vec<Command>, p: f32, q: f32, color: u32| {
            let (p, q) = (p.max(a), q.min(b));
            if q > p {
                o.push(if vertical { Command::Rect { x: r[0] + 3., y: p, w: SIZE_R - 6., h: q - p, color } } else { Command::Rect { x: p, y: r[1] + 3., w: q - p, h: SIZE_R - 6., color } });
            }
        };
        bar(o, a, b, t.line);
        bar(o, from + text.0 * k, from + text.1 * k, t.field);
        let px = u.points() * k;
        let (label, marks) = steps(px, u);
        let step = label * px / marks as f32;
        let zero = from + origin * k;
        let (first, last) = (((a - zero) / step).ceil() as i32, ((b - zero) / step).floor() as i32);
        let middle = if vertical { r[0] } else { r[1] } + SIZE_R / 2.;
        // They are also outside the text, where it is darker.
        let number = accessibility::readable(t.muted, t.line, 4.5);
        // The box of the line spares the numbers of the ends.
        for i in first..=last.min(first + 2000) {
            let p = zero + i as f32 * step;
            if i % marks as i32 == 0 {
                if i != 0 && p - a > 6. && b - p > 6. {
                    let n = (i / marks as i32).unsigned_abs() as f32 * label;
                    let s = format!("{n}");
                    let (x, y) = if vertical { (middle, p) } else { (p, middle) };
                    self.raw_label(o, &s, x, y, 10., number, true);
                }
                continue;
            }
            let h = if marks % 2 == 0 && i.rem_euclid(marks as i32) == marks as i32 / 2 { 3. } else { 1.5 };
            let w = 1. / self.e;
            o.push(if vertical { Command::Rect { x: middle - h, y: p, w: 2. * h, h: w, color: t.muted } } else { Command::Rect { x: p, y: middle - h, w, h: 2. * h, color: t.muted } });
        }
        o.push(Command::EndClip);
    }
}
/// The sign of a tab stop; `y` is its foot.
fn paint_stop(o: &mut Vec<Command>, x: f32, y: f32, (kind, decimal): (Align, bool), color: u32) {
    o.push(Command::Rect { x: x - 0.75, y: y - 7., w: 1.5, h: 7., color });
    let (a, b) = match (decimal, kind) {
        (true, _) | (_, Align::Center) => (-4., 4.),
        (_, Align::Right) => (-5.5, 0.75),
        _ => (-0.75, 5.5),
    };
    o.push(Command::Rect { x: x + a, y: y - 1.5, w: b - a, h: 1.5, color });
    if decimal {
        o.push(Command::Rect { x: x + 2.5, y: y - 5., w: 1.5, h: 1.5, color });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> RuledPage {
        RuledPage { page_idx: 0, x: 100., y: 50., k: 1., width: 600., height: 800., seen: [0., 800.], margin: [72., 72., 72., 72.], cursor: Some((1, 100., 100.)) }
    }
    fn drag(grab: Grab, dx: f32, dy: f32) -> Dragging {
        let stop = |pos| TabStop { pos, kind: Align::Left, decimal: false, leader: Some('.') };
        let para = Para { tab: 1, version: None, p: 1, left: 36., right: 0., first: -18., tabs: vec![stop(72.), stop(144.)], columns: (1, 36., vec![], false), rtl: false };
        Dragging { tab: 1, grab, from: (300., 40.), at: (300. + dx, 40. + dy), free: true, page: page(), sides: (72., 528.), para: Some(para), kind: KINDS[2], units: Units::Inches }
    }
    fn change(d: Dragging) -> (Option<f32>, Option<f32>, Option<f32>) {
        match d.moved() {
            Moved::Para(c) => (c.left, c.right, c.first_line),
            x => panic!("{x:?}"),
        }
    }
    #[test]
    fn indents() {
        assert_eq!(change(drag(Grab::FirstLine, 18., 0.)), (None, None, Some(0.)));
        // The first line stays where it is.
        assert_eq!(change(drag(Grab::Hanging, 18., 0.)), (Some(54.), None, Some(-36.)));
        assert_eq!(change(drag(Grab::Left, 18., 0.)), (Some(54.), None, None));
        assert_eq!(change(drag(Grab::Right, -20., 0.)), (None, Some(20.), None));
        // Neither off the page nor past the other side.
        assert_eq!(change(drag(Grab::Left, -5000., 0.)).0, Some(-72.));
        assert_eq!(change(drag(Grab::Left, 5000., 0.)).0, Some(442.));
        assert_eq!(change(drag(Grab::Right, 5000., 0.)).1, Some(-72.));
        assert_eq!(drag(Grab::Left, 1., 1.).moved(), Moved::Nothing);
        // To the marks of the ruler, unless it is free.
        let mut d = drag(Grab::Left, 19., 0.);
        d.free = false;
        assert_eq!(change(d).0, Some(54.));
    }
    #[test]
    fn right_to_left_it_counts_from_the_right() {
        let rtl = |g, dx| {
            let mut d = drag(g, dx, 0.);
            d.para.as_mut().unwrap().rtl = true;
            d
        };
        let p = rtl(Grab::Left, 0.).para.unwrap();
        assert_eq!((p.place((72., 528.), 36.), p.end((72., 528.))), (492., 72.));
        // To the left, further in.
        assert_eq!(change(rtl(Grab::Left, -18.)).0, Some(54.));
        assert_eq!(change(rtl(Grab::Right, 20.)).1, Some(20.));
        // Clicked at 200 points of the page: 328 from the right side of the text.
        assert!(matches!(rtl(Grab::NewTab, 0.).moved(), Moved::Tabs(_, Some(x)) if x == 328.));
    }
    #[test]
    fn margins_leave_room() {
        assert_eq!(drag(Grab::Margin(3), 10., 0.).moved(), Moved::Margin(3, 82.));
        assert_eq!(drag(Grab::Margin(1), 10., 0.).moved(), Moved::Margin(1, 62.));
        assert_eq!(drag(Grab::Margin(0), 0., 5000.).moved(), Moved::Margin(0, 692.));
        assert_eq!(drag(Grab::Margin(2), 0., 5000.).moved(), Moved::Margin(2, 0.));
    }
    #[test]
    fn tab_stops() {
        let pos = |d: Dragging| match d.moved() {
            Moved::Tabs(v, m) => (v.iter().map(|t| t.pos).collect::<Vec<_>>(), m, v.last().and_then(|t| t.leader)),
            x => panic!("{x:?}"),
        };
        // It keeps its leader, and one on top of another is one.
        assert_eq!(pos(drag(Grab::Tab(0), 100., 0.)), (vec![144., 172.], Some(172.), Some('.')));
        assert_eq!(pos(drag(Grab::Tab(0), 72., 0.)).0, [144.]);
        assert_eq!(pos(drag(Grab::Tab(1), 0., 60.)), (vec![72.], None, Some('.')));
        // A click puts one where the pointer is.
        assert_eq!(pos(drag(Grab::NewTab, 0., 0.)), (vec![72., 128., 144.], Some(128.), Some('.')));
    }
    #[test]
    fn numbers_never_touch() {
        for u in Units::ALL {
            for zoom in [0.25, 0.5, 1., 2., 5.] {
                let px = u.points() * zoom * 96. / 72.;
                let (label, marks) = steps(px, u);
                assert!(label * px >= 26. && label * px / marks as f32 >= 5., "{zoom}: {label} {marks}");
            }
        }
    }
}
