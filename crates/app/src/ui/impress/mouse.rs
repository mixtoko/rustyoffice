//! Mouse and keyboard in the presentation editing view.
use super::paint::{rotate, cursor_pos};
use super::*;

/// The rotation handle, after the eight sizing ones.
pub(super) const ROTATION_HANDLE: u8 = 8;
/// A millimetre, in points: what an arrow key moves; with Shift, ten.
pub(super) const STEP: f32 = 72. / 25.4;

impl SlidesView {
    /// Whether a corner of a shape keeps its proportions without Shift, as those of a picture do.
    fn keeps_ratio(&self, id: u32, handle: u8) -> bool {
        handle % 2 == 0 && self.shape(id).is_some_and(|f| f.look.keep_ratio)
    }
    pub(in crate::ui) fn to_slide(&self, x: f32, y: f32) -> (f32, f32) {
        let s = self.position;
        ((x - s.ox) / s.k, (y - s.oy) / s.k)
    }
    /// Over the slide being edited, or around it.
    pub(in crate::ui) fn on_page(&self, x: f32, y: f32) -> bool {
        self.extra.mode == Mode::Normal && inside(self.position.canvas, x, y)
    }
    /// Thumbnail under the mouse.
    pub(in crate::ui) fn thumb_at(&self, x: f32, y: f32) -> Option<usize> {
        let s = self.position;
        if !inside(s.panel, x, y) || s.step <= 0. {
            return None;
        }
        let q = y - s.panel[1] + self.scroll_off;
        let i = self.minis(|i| self.mini_y(i) <= q).checked_sub(1)?;
        (self.closed(i).is_none() && q - self.mini_y(i) <= s.mini.1 + 4.).then_some(i)
    }
    /// Nearest gap between thumbnails, to drop one.
    fn gap_at(&self, y: f32) -> usize {
        let s = self.position;
        let q = y - s.panel[1] + self.scroll_off - s.step / 2.;
        self.minis(|i| self.mini_y(i) <= q)
    }
    /// Handle of the selection under the mouse.
    pub(in crate::ui) fn handle_at(&self, x: f32, y: f32) -> Option<(u32, u8)> {
        if self.sel.len() != 1 || self.text.is_some() {
            return None;
        }
        // Lines are moved by their ends, not by a box. What is protected is not held by any.
        let f = self.shape(self.sel[0]).filter(|f| !f.line && !f.lock.size)?;
        if self.rotation_handle(f).is_some_and(|p| (p.0 - x).abs() <= 7. && (p.1 - y).abs() <= 7.) {
            return Some((f.id, ROTATION_HANDLE));
        }
        let k = self.handles(f).iter().position(|p| (p.0 - x).abs() <= 6. && (p.1 - y).abs() <= 6.)?;
        Some((f.id, k as u8))
    }
    pub fn cursor(&self, x: f32, y: f32) -> Cursor {
        if self.extra.mode == Mode::Outline {
            return Cursor::Text;
        }
        if !matches!(self.extra.mode, Mode::Normal | Mode::NotesPage) {
            return if self.grid_thumb_at(x, y).is_some() || self.grid_head_at(x, y).is_some() { Cursor::Hand } else { Cursor::Arrow };
        }
        if !inside(self.position.canvas, x, y) {
            return Cursor::Arrow;
        }
        if self.tool().is_some() {
            return Cursor::Crosshair;
        }
        if let Some(c) = self.curve_cursor(x, y) {
            return c;
        }
        if let Some(c) = self.together_cursor(x, y) {
            return c;
        }
        if self.warp_grip(x, y).is_some() {
            return Cursor::Hand;
        }
        if self.crop_grip(x, y).is_some() || self.grip_at(x, y).is_some() {
            return Cursor::Crosshair;
        }
        if let Some((_, a)) = self.handle_at(x, y) {
            return if a == ROTATION_HANDLE { Cursor::Hand } else if a % 4 == 1 { Cursor::RowResize } else if a % 4 == 3 { Cursor::ColResize } else { Cursor::Crosshair };
        }
        let (sx, sy) = self.to_slide(x, y);
        if let Some(t) = &self.text {
            if self.shape(t.shape).is_some_and(|f| over(f, sx, sy, 0.)) {
                return Cursor::Text;
            }
        }
        match self.shape_at(sx, sy).and_then(|id| self.shape(id)) {
            Some(f) if !f.track.is_empty() => Cursor::Text,
            Some(f) if f.lock.place => Cursor::Arrow,
            Some(_) => Cursor::Hand,
            None => match self.guide_grab(x, y) {
                Some(Gesture::Guide { vertical, .. }) => if vertical { Cursor::ColResize } else { Cursor::RowResize },
                _ => Cursor::Arrow,
            },
        }
    }
    /// Text position under a point of the slide.
    pub(in crate::ui) fn pos_at(&self, id: u32, sx: f32, sy: f32) -> BodyPos {
        let Some(f) = self.shape(id) else { return BodyPos::default() };
        // In a table, the cell being written in, or the one under the point.
        let tv = match self.text.as_ref().filter(|t| t.shape == id) {
            Some(t) => self.tv_of(id, t.body),
            None => self.cell_at(id, sx, sy).map(|c| &c.text).or(f.text.as_ref()),
        };
        let Some(tv) = tv else { return BodyPos::default() };
        let (sx, sy) = rotate((sx, sy), f, -f.text_rotation());
        let far = |h: &presentation::Checkpoint| if sy < h.y { h.y - sy } else if sy > h.y + h.h { sy - h.y - h.h } else { 0. };
        let Some(m) = tv.checkpoints.iter().min_by(|a, b| far(a).total_cmp(&far(b))) else { return BodyPos::default() };
        let row: Vec<&presentation::Checkpoint> = tv.checkpoints.iter().filter(|h| h.para == m.para && h.line == m.line).collect();
        // Past the ends of the line, its start or its end, by the direction of the paragraph.
        let rtl = tv.paragraphs.get(m.para).is_some_and(|q| q.rtl);
        let (first, last) = tv.line_ends(m.para, m.line).unwrap_or_default();
        let side = |end: bool| if end { last } else { first };
        for (k, h) in row.iter().enumerate() {
            if sx < h.x + h.shape.width * h.size {
                let i = match sx <= h.x {
                    true if k == 0 => side(rtl),
                    true => if h.shape.rtl { h.end } else { h.begin },
                    false => h.byte_at(sx - h.x).min(h.end),
                };
                return BodyPos { p: h.para, i: i.min(last) };
            }
        }
        BodyPos { p: m.para, i: side(!rtl) }
    }
    /// Starts typing in a shape.
    pub(in crate::ui) fn write_to(&mut self, id: u32, pos: Option<BodyPos>, end: BodyPos) {
        let Some(tv) = self.shape(id).and_then(|f| f.text.clone().or_else(|| f.cells.first().map(|c| c.text.clone()))) else { return };
        let p = pos.unwrap_or(end);
        self.sel = vec![id];
        self.text = Some(InText { shape: id, body: tv.body, cur: p, anchor: p, pending: vec![], x: None });
    }
}
/// Whether a point falls inside the shape, taking its rotation into account.
pub(super) fn over(f: &ShapeView, sx: f32, sy: f32, tol: f32) -> bool {
    if let Some(d) = super::stroke::connector_distance(f, (sx, sy)) {
        return d <= tol * 1.5;
    }
    if f.line {
        // Near the segment, not anywhere in its box.
        let [mut a, mut b] = super::stroke::ends(f);
        // A dimension line may be away from what it measures.
        if let Some(d) = f.measure.map(|m| m.distance) {
            let len = (b.0 - a.0).hypot(b.1 - a.1).max(0.01);
            let (x, y) = ((b.1 - a.1) / len * d, (a.0 - b.0) / len * d);
            (a, b) = ((a.0 + x, a.1 + y), (b.0 + x, b.1 + y));
        }
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0. { (((sx - a.0) * dx + (sy - a.1) * dy) / l2).clamp(0., 1.) } else { 0. };
        return (sx - a.0 - t * dx).hypot(sy - a.1 - t * dy) <= tol * 1.5;
    }
    let (x, y) = if f.rotation != 0. { rotate((sx, sy), f, -f.rotation) } else { (sx, sy) };
    let [a, b, w, h] = f.bbox;
    let t = if f.line { tol * 1.5 } else { tol };
    x >= a - t && x <= a + w + t && y >= b - t && y <= b + h + t
}
/// New box when dragging a handle. With Shift it keeps the aspect ratio.
pub(super) fn resized_box(c: [f32; 4], handle: u8, d: (f32, f32), shift: bool) -> [f32; 4] {
    let [mut x0, mut y0, w, h] = c;
    let (mut x1, mut y1) = (x0 + w, y0 + h);
    let (left, right, up, bottom) = (matches!(handle, 0 | 6 | 7), matches!(handle, 2 | 3 | 4), matches!(handle, 0..=2), matches!(handle, 4..=6));
    if left {
        x0 += d.0;
    }
    if right {
        x1 += d.0;
    }
    if up {
        y0 += d.1;
    }
    if bottom {
        y1 += d.1;
    }
    if shift && handle % 2 == 1 && w > 0. && h > 0. {
        // From a side, the other two grow evenly.
        if up || bottom {
            let more = ((y1 - y0).abs() / h - 1.) * w / 2.;
            (x0, x1) = (x0 - more, x1 + more);
        } else {
            let more = ((x1 - x0).abs() / w - 1.) * h / 2.;
            (y0, y1) = (y0 - more, y1 + more);
        }
    } else if shift && w > 0. && h > 0. {
        let (nw, nh) = ((x1 - x0).abs(), (y1 - y0).abs());
        let k = (nw / w).max(nh / h);
        let (nw, nh) = (w * k, h * k);
        if left {
            x0 = x1 - nw;
        } else {
            x1 = x0 + nw;
        }
        if up {
            y0 = y1 - nh;
        } else {
            y1 = y0 + nh;
        }
    }
    let (a, b) = (x0.min(x1), y0.min(y1));
    [a, b, (x1 - x0).abs().max(1.), (y1 - y0).abs().max(if h <= 0. { 0. } else { 1. })]
}
/// The word at a place of a text.
pub(super) fn word_at(s: &str, i: usize) -> (usize, usize) {
    let i = presentation::edit::whole(s, i);
    let next = s.get(i..).and_then(|r| r.chars().next()).map_or(0, |c| c.len_utf8());
    let a = neighbor(s, (i + next).min(s.len()), -1, true);
    let b = neighbor(s, i, 1, true);
    (a, s[..b].trim_end().len().max(a))
}
/// Neighbouring letter in a text, or the start or end of the word. Always between two letters,
/// also from inside one.
fn neighbor(t: &str, i: usize, d: i32, word: bool) -> usize {
    let letter = |c: char| c.is_alphanumeric() || c == '_';
    let i = presentation::edit::whole(t, i);
    if d < 0 {
        let mut v = t[..i].char_indices().rev().peekable();
        let Some((mut p, _)) = v.next() else { return 0 };
        if word {
            let mut inside = t[p..].starts_with(letter);
            for (q, c) in v {
                if inside && !letter(c) {
                    break;
                }
                inside |= letter(c);
                p = q;
            }
        }
        p
    } else {
        let mut v = t[i..].char_indices().map(|(p, c)| (p + i, c));
        let Some((p, c)) = v.next() else { return t.len() };
        if !word {
            return p + c.len_utf8();
        }
        let mut outside = !letter(c);
        for (q, c) in v {
            if outside && letter(c) {
                return q;
            }
            outside |= !letter(c);
        }
        t.len()
    }
}

impl App {
    pub(super) fn slides_view(&mut self) -> Option<(&mut SlidesView, &mut Fonts)> {
        let f = &mut self.fonts;
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Slides(v)) => Some((v, f)),
            _ => None,
        }
    }
    pub(in crate::ui) fn slides_click(&mut self, x: f32, y: f32, m: Mods, times: u32) -> Option<WindowCommand> {
        if self.mode_click(x, y, m, times).is_some() {
            return None;
        }
        let (v, _) = self.slides_view()?;
        let s = v.position;
        if let Err(e) = v.leave_notes() {
            self.notify(e);
        }
        let (v, _) = self.slides_view()?;
        if inside(s.panel, x, y) {
            v.panel_focus = true;
            // The keys are for the slides from now on, also when it is the one in view.
            v.leave_text();
            v.sel.clear();
            if self.section_click(x, y, m, times) {
                return None;
            }
            let (v, _) = self.slides_view()?;
            if let Some(i) = v.thumb_at(x, y) {
                if let Err(e) = v.pick(i, m) {
                    self.notify(e);
                }
                let (v, _) = self.slides_view()?;
                v.gesture = Gesture::Mini { de: i, a: i, moved: false };
                self.dnd = Drag::Impress;
            }
            return None;
        }
        v.panel_focus = false;
        if !inside(s.canvas, x, y) {
            return None;
        }
        if let Err(e) = self.prepare_slides() {
            self.notify(e);
            return None;
        }
        self.dnd = Drag::Impress;
        if let Some(v) = self.slides() {
            v.extra.mods = m;
        }
        if self.curve_click(x, y, m, times) {
            return None;
        }
        let (v, f) = self.slides_view()?;
        v.ensure(f);
        let (sx, sy) = v.to_slide(x, y);
        if v.tool().is_none() {
            if let Some(k) = v.comment_at(x, y) {
                v.gesture = Gesture::Comment { k, from: (sx, sy), d: (0., 0.) };
                return None;
            }
        }
        if let Some(g) = v.crop_grip(x, y) {
            v.gesture = g;
            return None;
        }
        v.extra.crop = None;
        // Shift in a table chooses up to another cell.
        if m.shift && v.text.is_some() && v.drag_cells(sx, sy) {
            v.gesture = Gesture::Text;
            return None;
        }
        v.extra.cells = None;
        // While typing: the cursor is placed or text is selected.
        if let Some(t) = v.text.clone() {
            // Another cell of the same table.
            if let Some(c) = v.cell_at(t.shape, sx, sy).filter(|c| c.text.body != t.body && v.shape(t.shape).is_some_and(|f| over(f, sx, sy, 2.))).map(|c| c.text.body) {
                if let Some(e) = &mut v.editor {
                    e.close_group();
                }
                v.write_cell(t.shape, c, BodyPos::default());
            }
            let t = v.text.clone()?;
            if v.shape(t.shape).is_some_and(|f| over(f, sx, sy, 2.)) {
                let pos = v.pos_at(t.shape, sx, sy);
                let i = v.current;
                if let Some(e) = &mut v.editor {
                    e.close_group();
                }
                let para = if times >= 2 { v.editor.as_mut().map(|e| e.logical(i, t.body, pos.p)) } else { None };
                if let Some(x) = &mut v.text {
                    x.pending.clear();
                    x.x = None;
                    match para {
                        Some(s) if times == 2 => {
                            let (a, b) = word_at(&s, pos.i);
                            (x.anchor, x.cur) = (BodyPos { p: pos.p, i: a }, BodyPos { p: pos.p, i: b });
                        }
                        Some(s) => (x.anchor, x.cur) = (BodyPos { p: pos.p, i: 0 }, BodyPos { p: pos.p, i: s.len() }),
                        None => {
                            x.cur = pos;
                            if !m.shift {
                                x.anchor = pos;
                            }
                        }
                    }
                }
                v.gesture = Gesture::Text;
                return None;
            }
            v.leave_text();
            self.drop_empty_box();
        }
        let (v, _) = self.slides_view()?;
        if v.extra.beside.is_some() {
            self.put_beside((sx, sy));
            return None;
        }
        if v.tool().is_some() {
            self.tool_click(sx, sy);
            return None;
        }
        if let Some(g) = v.warp_grip(x, y).or_else(|| v.grip_at(x, y)).or_else(|| v.together_grip(x, y)) {
            v.gesture = g;
            return None;
        }
        if let Some((id, handle)) = v.handle_at(x, y) {
            if handle == ROTATION_HANDLE {
                let g = v.shape(id).map_or(0., |f| f.rotation);
                v.gesture = Gesture::Rotate { id, g0: g, g, shift: m.shift };
                return None;
            }
            let c = v.shape(id).map_or([0.; 4], |f| f.bbox);
            // Pictures and what is set so keep their proportions; Shift does the opposite.
            let keep = v.keeps_ratio(id, handle);
            v.gesture = Gesture::Size { id, handle, bbox0: c, bbox: c, from: (sx, sy), shift: m.shift != keep, flip: (false, false) };
            return None;
        }
        if let Some(g) = v.guide_grab(x, y).filter(|g| matches!(g, Gesture::Guide { k: None, .. }) || v.shape_at(sx, sy).is_none()) {
            v.gesture = g;
            return None;
        }
        if !m.shift && self.group_click((sx, sy), times) {
            return None;
        }
        let (v, _) = self.slides_view()?;
        // With Alt, the one behind the chosen one; after the last, the first again.
        let behind = v.sel.first().copied().filter(|_| m.alt && v.sel.len() == 1).filter(|id| v.shape(*id).is_some_and(|f| over(f, sx, sy, 2.)));
        match behind.and_then(|id| v.shape_below(sx, sy, Some(id))).or_else(|| v.shape_at(sx, sy)) {
            Some(id) => {
                if m.shift {
                    // One already chosen is left out when it is let go without having been moved.
                    v.extra.unpick = v.sel.contains(&id).then_some(id);
                    if v.extra.unpick.is_none() {
                        v.sel.push(id);
                    }
                    v.gesture = Gesture::Move { from: (sx, sy), d: (0., 0.), shift: true, write: None };
                    return None;
                }
                let f = v.shape(id)?;
                let empty = !f.track.is_empty();
                let already = v.sel == [id];
                let cell = v.cell_at(id, sx, sy).map(|c| c.text.body);
                if let Some(c) = cell.filter(|_| already || times >= 2) {
                    v.write_cell(id, c, BodyPos::default());
                    let pos = v.pos_at(id, sx, sy);
                    v.write_cell(id, c, pos);
                    v.gesture = Gesture::Text;
                    return None;
                }
                if f.text.is_some() && (empty || times >= 2) {
                    let pos = v.pos_at(id, sx, sy);
                    v.write_to(id, Some(pos), pos);
                    v.gesture = Gesture::Text;
                    return None;
                }
                // The label of a line is typed or asked for with a double click.
                let write = (already && f.text.is_some() && !f.line && v.on_letters(f, (sx, sy))).then_some(id);
                if !v.sel.contains(&id) {
                    v.sel = vec![id];
                }
                v.gesture = Gesture::Move { from: (sx, sy), d: (0., 0.), shift: false, write };
            }
            None => {
                // With Shift, what the frame takes is added to what was chosen.
                if !m.shift {
                    v.sel.clear();
                }
                v.gesture = Gesture::Frame { from: (sx, sy), until: (sx, sy) };
            }
        }
        None
    }
    pub(in crate::ui) fn slides_drag(&mut self, x: f32, y: f32) -> (bool, Cursor) {
        if let Some(r) = self.mode_drag(x, y) {
            return r;
        }
        let still = (x - self.pressed.0).abs() < 3. && (y - self.pressed.1).abs() < 3.;
        let Some((v, _)) = self.slides_view() else { return (false, Cursor::Arrow) };
        let (sx, sy) = v.to_slide(x, y);
        let c = match v.gesture.clone() {
            // With Ctrl it is a copy that moves.
            Gesture::Move { .. } if !still && !v.extra.mods.ctrl && v.held() => {
                v.gesture = Gesture::Nothing;
                self.notify(super::protect::HELD);
                return (true, Cursor::Arrow);
            }
            Gesture::Move { from, write, .. } => {
                let shift = v.extra.mods.shift;
                let d = if still { (0., 0.) } else { (sx - from.0, sy - from.1) };
                // With Shift, only horizontally or vertically.
                let d = if shift { if d.0.abs() > d.1.abs() { (d.0, 0.) } else { (0., d.1) } } else { d };
                let d = v.snap_delta(v.sel.first().and_then(|id| v.shape(*id)).map(|f| f.bbox), d);
                let d = if still { d } else { v.snap_objects(d) };
                v.gesture = Gesture::Move { from, d, shift, write };
                Cursor::Hand
            }
            Gesture::Size { id, handle, bbox0, from, .. } => {
                let shift = v.extra.mods.shift != v.keeps_ratio(id, handle);
                let (d, alt) = ((sx - from.0, sy - from.1), v.extra.mods.alt);
                let turned = v.shape(id).filter(|f| f.rotation != 0.);
                let bbox = match turned {
                    Some(f) => hit::resized_turned(f, bbox0, handle, d, shift, alt),
                    None => v.snap_box(transform::resized(bbox0, handle, d, shift, alt), handle),
                };
                let flip = v.shape(id).map_or((false, false), |f| hit::crossed(f, bbox0, handle, d, alt));
                v.gesture = Gesture::Size { id, handle, bbox0, bbox, from, shift, flip };
                Cursor::Crosshair
            }
            Gesture::Frame { from, .. } => {
                v.gesture = Gesture::Frame { from, until: (sx, sy) };
                Cursor::Arrow
            }
            Gesture::Text if v.drag_cells(sx, sy) => Cursor::Arrow,
            Gesture::Text => {
                if let Some(id) = v.text.as_ref().map(|t| t.shape) {
                    let p = v.pos_at(id, sx, sy);
                    if let Some(t) = &mut v.text {
                        t.cur = p;
                    }
                }
                Cursor::Text
            }
            Gesture::Mini { de, moved, .. } => {
                let a = v.gap_at(y);
                v.gesture = Gesture::Mini { de, a, moved: moved || !still };
                Cursor::Hand
            }
            Gesture::Section { i, moved, .. } => {
                let a = v.section_gap(y);
                v.gesture = Gesture::Section { i, a, moved: moved || !still };
                Cursor::Hand
            }
            Gesture::Rotate { id, g0, .. } => {
                let shift = v.extra.mods.shift;
                if let Some(f) = v.shape(id) {
                    let [fx, fy, fw, fh] = f.bbox;
                    let (cx, cy) = (fx + fw / 2., fy + fh / 2.);
                    // Clockwise from straight up, as PowerPoint counts it.
                    let mut g = (sx - cx).atan2(cy - sy).to_degrees().rem_euclid(360.);
                    // Shift, or the grid of a drawing, turns in steps of 15 degrees.
                    let coarse = shift || v.grid();
                    let step = if coarse { 15. } else { 1. };
                    g = (g / step).round() * step;
                    if !coarse {
                        // Square angles hold a little.
                        let r = (g / 90.).round() * 90.;
                        if (g - r).abs() <= 3. {
                            g = r;
                        }
                    }
                    v.gesture = Gesture::Rotate { id, g0, g: g.rem_euclid(360.), shift };
                }
                Cursor::Hand
            }
            Gesture::Crop { .. } => {
                v.crop_drag(sx, sy);
                Cursor::Crosshair
            }
            Gesture::Comment { k, from, .. } => {
                v.gesture = Gesture::Comment { k, from, d: if still { (0., 0.) } else { (sx - from.0, sy - from.1) } };
                Cursor::Hand
            }
            Gesture::Nothing => Cursor::Arrow,
            Gesture::Create { .. } | Gesture::Freehand { .. } | Gesture::Endpoint { .. } => self.drawing_drag(sx, sy),
            Gesture::Curve(_) => self.curve_drag(x, y),
            Gesture::SizeAll { .. } | Gesture::TurnAll { .. } => v.together_drag(sx, sy),
            Gesture::Warp { .. } => {
                v.warp_drag(sx, sy);
                Cursor::Hand
            }
            Gesture::Guide { k, vertical, at } => {
                v.gesture = Gesture::Guide { k, vertical, at: if still { at } else if vertical { sx } else { sy } };
                if vertical { Cursor::ColResize } else { Cursor::RowResize }
            }
        };
        (true, c)
    }
    pub(in crate::ui) fn slides_release(&mut self, _x: f32, _y: f32) -> Option<WindowCommand> {
        let (v, _) = self.slides_view()?;
        let g = std::mem::take(&mut v.gesture);
        let unpick = v.extra.unpick.take();
        match g {
            Gesture::Move { d: (0., 0.), .. } if unpick.is_some() => v.sel.retain(|id| Some(*id) != unpick),
            Gesture::Move { d: (0., 0.), write: Some(id), from, .. } => {
                // Second click on a selected shape: the cursor goes where it was clicked.
                let pos = v.pos_at(id, from.0, from.1);
                v.write_to(id, Some(pos), pos);
            }
            Gesture::Move { d, .. } if d != (0., 0.) && v.extra.mods.ctrl => self.copy_dragged(d),
            Gesture::Move { d, .. } if d != (0., 0.) => {
                let bboxes: Vec<(u32, [f32; 4])> = v.sel.iter().filter_map(|id| v.shape(*id)).map(|f| (f.id, [f.bbox[0] + d.0, f.bbox[1] + d.1, f.bbox[2], f.bbox[3]])).collect();
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_boxes(v.current, &bboxes));
            }
            Gesture::Rotate { id, g0, g, .. } if (g - g0).abs() > 0.01 => {
                let bbox = v.shape(id).map_or([0.; 4], |f| f.bbox);
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.rotate_shapes(v.current, &[(id, bbox, g)]));
            }
            Gesture::Size { id, bbox, bbox0, flip, .. } if bbox != bbox0 => self.size_release(id, bbox, flip),
            Gesture::Frame { from, until } => {
                let (x0, y0, x1, y1) = (from.0.min(until.0), from.1.min(until.1), from.0.max(until.0), from.1.max(until.1));
                if x1 - x0 > 2. || y1 - y0 > 2. {
                    // What is seen of a turned one, not the box it would have.
                    let inside = |f: &ShapeView| {
                        let [x, y, w, h] = transform::extent(f.bbox, f.rotation);
                        x >= x0 && y >= y0 && x + w <= x1 && y + h <= y1
                    };
                    let taken: Vec<u32> = v.shapes().iter().filter(|f| inside(f) && !v.sel.contains(&f.id)).map(|f| f.id).collect();
                    v.sel.extend(taken);
                }
            }
            Gesture::Mini { a, moved: true, .. } if v.picked().len() > 1 => {
                v.extra.pick_one = false;
                let p = v.picked();
                let k = p.iter().position(|j| *j == v.current).unwrap_or(0);
                self.with_slides(|v, _| {
                    let at = v.editor.as_mut().ok_or("no se puede editar")?.move_slides(&p, a)?;
                    (v.current, v.extra.picked, v.extra.anchor) = (at + k, (at..at + p.len()).collect(), at);
                    Ok(())
                });
            }
            Gesture::Mini { moved: false, .. } => v.pick_released(),
            Gesture::Mini { de, a, moved: true } if a != de && a != de + 1 => {
                let target = if a > de { a - 1 } else { a };
                self.with_slides(|v, _| {
                    v.editor.as_mut().ok_or("no se puede editar")?.move_slide(de, target)?;
                    v.current = target;
                    Ok(())
                });
            }
            Gesture::Section { i, a, moved: true } => {
                self.with_slides(|v, _| {
                    let at = v.editor.as_mut().ok_or("no se puede editar")?.move_section_to(i, a)?;
                    v.pick_section(at)
                });
            }
            g @ Gesture::Crop { .. } => self.crop_release(g),
            Gesture::Curve(g) => self.curve_release(g),
            g @ (Gesture::SizeAll { .. } | Gesture::TurnAll { .. }) => self.together_release(g),
            Gesture::Warp { id, k, to } => self.warp_release(id, k, to),
            Gesture::Guide { k, vertical, at } => self.guide_release(k, vertical, at),
            Gesture::Comment { k, d, .. } => self.comment_release(k, d),
            g @ (Gesture::Create { .. } | Gesture::Freehand { .. } | Gesture::Endpoint { .. }) => self.drawing_release(g),
            _ => {}
        }
        None
    }
    pub(in crate::ui) fn slides_wheel(&mut self, dx: f64, dy: f64) {
        if self.mode_wheel(dx, dy).is_some() {
            return;
        }
        let (x, y) = self.mouse;
        let Some((v, _)) = self.slides_view() else { return };
        if inside(v.position.canvas, x, y) && v.wheel_zoom(dx as f32, dy as f32) {
            return;
        }
        if inside(v.position.panel, x, y) {
            v.scroll_off = (v.scroll_off + dy as f32).max(0.);
        } else if inside(v.position.canvas, x, y) && dy.abs() > 0. {
            // The wheel moves between slides, as on the Impress canvas.
            let i = v.current as i64 + dy.signum() as i64;
            if i >= 0 {
                if let Err(e) = v.go_to(i as usize) {
                    self.notify(e);
                }
            }
        }
    }
    /// Layout for a new slide after the current one: after the title slide, the content one.
    pub(super) fn next_layout(&mut self) -> u8 {
        let Some((v, _)) = self.slides_view() else { return 0 };
        let i = v.current;
        let Some(e) = &mut v.editor else { return 1 };
        match e.layout_of(i) {
            Some(0) | None if e.layouts().len() > 1 => {
                // In an ODP each layout is a master of its own, with its places: that of the title has the
                // text in the middle in all of its layouts.
                let is = |n: &str| ["Título y objetos", "Title and Content", ooxml::word("Título y objetos")].iter().any(|w| n.ends_with(w));
                e.layouts().iter().position(|n| n.split_once(" · ").is_some_and(|(m, d)| is(m) && is(d))).unwrap_or(1) as u8
            }
            Some(k) => k as u8,
            None => 0,
        }
    }
    pub(in crate::ui) fn slides_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> bool {
        // With the mouse still down, everything stays where it was, and chosen.
        if k == Key::Esc {
            if let Some((v, _)) = self.slides_view().filter(|(v, _)| matches!(v.gesture, Gesture::Move { .. } | Gesture::Size { .. } | Gesture::Rotate { .. } | Gesture::Endpoint { .. })) {
                v.gesture = Gesture::Nothing;
                return true;
            }
        }
        if let Some(r) = self.outline_key(k, m, text).filter(|r| *r || !m.ctrl) {
            return r;
        }
        // In the sorter, Ctrl shortcuts (new slide, duplicate) still work.
        if let Some(r) = self.mode_key(k, m) {
            if r || !m.ctrl {
                return r;
            }
        }
        let rows = self.drawn_fields.iter().find(|e| e.0 == FieldId::Notes).and_then(|e| e.1.rich.clone());
        let Some((v, _)) = self.slides_view() else { return false };
        if let Some(c) = &mut v.notes_field {
            match k {
                Key::Up | Key::Down | Key::Home | Key::End if !m.ctrl && !m.alt && rows.as_ref().is_some_and(|r| r.move_by_rows(c, k, m.shift)) => {}
                Key::Esc => {
                    if let Err(e) = v.leave_notes() {
                        self.notify(e);
                    }
                }
                Key::Enter => c.insert("\n"),
                Key::Tab => c.insert("\t"),
                _ => {
                    c.key(k, m, text);
                    if !m.ctrl && !m.alt {
                        self.autocorrect_notes(text.unwrap_or(""));
                    }
                }
            }
            return true;
        }
        if m.ctrl {
            match k {
                Key::Char('m') => {
                    if self.prepare_slides().is_ok() {
                        let d = self.next_layout();
                        self.impress_op(Op::New(d));
                    }
                    return true;
                }
                Key::Char('d') => {
                    let (v, _) = self.slides_view().expect("vista");
                    if v.sel.is_empty() {
                        self.impress_op(Op::Duplicate);
                    } else {
                        // Also the one being typed in, and not the whole slide.
                        v.leave_text();
                        self.duplicate_apart();
                    }
                    return true;
                }
                _ => {}
            }
        }
        if k == Key::Enter && m.ctrl && !m.alt && !m.shift {
            self.next_text();
            return true;
        }
        let (v, _) = self.slides_view().expect("vista");
        // The slides turn whatever is selected.
        if matches!(k, Key::PageUp | Key::PageDown) && !m.ctrl && !m.alt && !m.shift {
            v.leave_text();
            v.sel.clear();
        }
        if v.text.is_some() {
            return self.text_key(k, m, text);
        }
        if !v.sel.is_empty() {
            // With Alt, a dot of the screen; with Ctrl, a point.
            let step = if m.alt { 1. / v.position.k.max(0.01) } else if m.ctrl { 1. } else if m.shift { 10. * STEP } else { STEP };
            let d = match k {
                Key::Left => Some((-step, 0.)),
                Key::Right => Some((step, 0.)),
                Key::Up => Some((0., -step)),
                Key::Down => Some((0., step)),
                _ => None,
            };
            if let Some(d) = d {
                let bboxes: Vec<(u32, [f32; 4])> = v.sel.iter().filter_map(|id| v.shape(*id)).map(|f| (f.id, [f.bbox[0] + d.0, f.bbox[1] + d.1, f.bbox[2], f.bbox[3]])).collect();
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_boxes(v.current, &bboxes));
                return true;
            }
            match k {
                Key::Delete | Key::Backspace => {
                    self.impress_op(Op::DeleteShapes);
                }
                Key::Esc => v.sel.clear(),
                Key::Tab => {
                    let f = v.shapes();
                    if !f.is_empty() {
                        let k = f.iter().position(|x| Some(&x.id) == v.sel.last()).map_or(0, |k| k as i64 + if m.shift { -1 } else { 1 });
                        let id = f[k.rem_euclid(f.len() as i64) as usize].id;
                        v.sel = vec![id];
                    }
                }
                Key::Enter | Key::F2 => {
                    let Some(id) = v.sel.first().copied() else { return true };
                    let i = v.current;
                    let Some(tv) = v.shape(id).and_then(|f| f.text.clone().or_else(|| f.cells.first().map(|c| c.text.clone()))) else {
                        // A chart has its dialog, as with a double click.
                        if let Some(a) = crate::ui::dialog::edit_chart().order.filter(|_| self.chosen_chart()) {
                            self.make(a);
                        } else if !self.object_choices().is_empty() {
                            self.embedded_op(crate::ui::embedded::Op::Open);
                        }
                        return true;
                    };
                    let end = v.editor.as_mut().map(|e| e.text_end(i, tv.body)).unwrap_or_default();
                    v.write_to(id, None, end);
                    // Enter selects all the text, as in PowerPoint.
                    if k == Key::Enter {
                        if let Some(t) = &mut v.text {
                            t.anchor = BodyPos::default();
                        }
                    }
                }
                Key::Char(_) if !m.ctrl && !m.alt => {
                    let Some(id) = v.sel.first().copied().filter(|_| v.sel.len() == 1) else { return true };
                    self.type_in(id);
                    return self.text_key(k, m, text);
                }
                _ => return false,
            }
            return true;
        }
        if v.panel_focus && self.slides_by_key(k, m) {
            return true;
        }
        let Some((v, _)) = self.slides_view() else { return false };
        let n = v.num();
        let i = v.current;
        let go_to = match k {
            Key::PageUp | Key::Up | Key::Left => Some(i.saturating_sub(1)),
            Key::PageDown | Key::Down | Key::Right => Some((i + 1).min(n.saturating_sub(1))),
            Key::Home => Some(0),
            Key::End => Some(n.saturating_sub(1)),
            _ => None,
        };
        if let Some(j) = go_to {
            // Several that were picked are not any more, as in the sorter: deleting would take them all.
            v.extra.picked.clear();
            if let Err(e) = v.go_to(j) {
                self.notify(e);
            }
            return true;
        }
        match k {
            Key::Delete | Key::Backspace if v.panel_focus => {
                self.impress_op(Op::DeleteSlide);
            }
            Key::Enter if v.panel_focus => {
                if self.prepare_slides().is_ok() {
                    let d = self.next_layout();
                    self.impress_op(Op::New(d));
                }
            }
            Key::Tab => {
                // The shapes of a file just opened are not known until it is prepared to be changed.
                if let Err(e) = self.prepare_slides() {
                    self.notify(e);
                    return true;
                }
                let f = &mut self.fonts;
                let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return false };
                v.ensure(f);
                let fs = v.shapes();
                if let Some(x) = if m.shift { fs.last() } else { fs.first() } {
                    v.sel = vec![x.id];
                }
            }
            // From the panel too: after making a slide there, its title is what is typed next.
            Key::Char(c) if c != ' ' && !m.ctrl && !m.alt && text.is_some() => return self.type_in_empty() && self.text_key(k, m, text),
            _ => return false,
        }
        true
    }
    fn text_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> bool {
        let f = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return false };
        v.ensure(f);
        let Some(t) = v.text.clone() else { return false };
        let i = v.current;
        let (a, b) = t.range();
        if k == Key::Tab && !m.ctrl && self.tab_in_table(m.shift) {
            return true;
        }
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return false };
        if v.chosen_cells().is_some() && matches!(k, Key::Delete | Key::Backspace) {
            self.empty_cells();
            return true;
        }
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return false };
        v.extra.cells = None;
        let moves = matches!(k, Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End);
        if moves {
            let Some(e) = v.editor.as_mut() else { return false };
            e.close_group();
            let long = e.long(i, t.body);
            let tv = v.current_text_view().cloned().unwrap_or_default();
            let c = t.cur;
            // In right-to-left text the arrows still go where they point.
            let rtl = tv.checkpoints.iter().find(|h| h.para == c.p && h.begin <= c.i && c.i <= h.end).is_some_and(|h| h.shape.rtl);
            let k = match k {
                Key::Left if rtl => Key::Right,
                Key::Right if rtl => Key::Left,
                k => k,
            };
            let fresh = match k {
                Key::Left | Key::Right if a != b && !m.shift => {
                    if k == Key::Left {
                        a
                    } else {
                        b
                    }
                }
                Key::Left if c.i > 0 => {
                    let s = v.editor.as_mut().map(|e| e.logical(i, t.body, c.p)).unwrap_or_default();
                    BodyPos { p: c.p, i: neighbor(&s, c.i, -1, m.ctrl) }
                }
                Key::Left if c.p > 0 => BodyPos { p: c.p - 1, i: long.get(c.p - 1).copied().unwrap_or(0) },
                Key::Right if c.i < long.get(c.p).copied().unwrap_or(0) => {
                    let s = v.editor.as_mut().map(|e| e.logical(i, t.body, c.p)).unwrap_or_default();
                    BodyPos { p: c.p, i: neighbor(&s, c.i, 1, m.ctrl) }
                }
                Key::Right if c.p + 1 < long.len() => BodyPos { p: c.p + 1, i: 0 },
                Key::Home | Key::End if m.ctrl => {
                    if k == Key::Home {
                        BodyPos::default()
                    } else {
                        BodyPos { p: long.len().saturating_sub(1), i: long.last().copied().unwrap_or(0) }
                    }
                }
                Key::Home | Key::End => {
                    let ends = tv.line_around(c.p, c.i);
                    BodyPos { p: c.p, i: ends.map_or(c.i, |(a, b)| if k == Key::Home { a } else { b }) }
                }
                Key::Up | Key::Down => {
                    let Some((x, y, h)) = cursor_pos(&tv, c) else { return true };
                    let xd = t.x.unwrap_or(x);
                    let ty = if k == Key::Up { y - h * 0.5 } else { y + h * 1.5 };
                    let inside = tv.checkpoints.iter().any(|q| ty >= q.y && ty <= q.y + q.h);
                    let p = if inside {
                        // In points of the unrotated shape.
                        let f = v.shape(t.shape).cloned();
                        let q = match &f {
                            Some(f) => rotate((xd, ty), f, f.text_rotation()),
                            None => (xd, ty),
                        };
                        v.pos_at(t.shape, q.0, q.1)
                    } else if k == Key::Up {
                        BodyPos::default()
                    } else {
                        BodyPos { p: long.len().saturating_sub(1), i: long.last().copied().unwrap_or(0) }
                    };
                    if let Some(x) = &mut v.text {
                        x.cur = p;
                        if !m.shift {
                            x.anchor = p;
                        }
                        x.x = Some(xd);
                        x.pending.clear();
                    }
                    return true;
                }
                _ => c,
            };
            if let Some(x) = &mut v.text {
                x.cur = fresh;
                if !m.shift {
                    x.anchor = fresh;
                }
                x.x = None;
                x.pending.clear();
            }
            return true;
        }
        match k {
            Key::Esc => {
                v.leave_text();
                v.sel = vec![t.shape];
                self.drop_empty_box();
            }
            Key::Backspace | Key::Delete => {
                let (d, h) = if a != b {
                    (a, b)
                } else {
                    let e = v.editor.as_mut().expect("editor");
                    let long = e.long(i, t.body);
                    let s = e.logical(i, t.body, a.p);
                    if k == Key::Backspace {
                        if a.i > 0 {
                            (BodyPos { p: a.p, i: neighbor(&s, a.i, -1, m.ctrl) }, a)
                        } else if a.p > 0 {
                            (BodyPos { p: a.p - 1, i: long.get(a.p - 1).copied().unwrap_or(0) }, a)
                        } else {
                            return true;
                        }
                    } else if a.i < s.len() {
                        (a, BodyPos { p: a.p, i: neighbor(&s, a.i, 1, m.ctrl) })
                    } else if a.p + 1 < long.len() {
                        (a, BodyPos { p: a.p + 1, i: 0 })
                    } else {
                        return true;
                    }
                };
                self.in_text(|e, i, t| e.delete_text(i, t.shape, t.body, d, h));
            }
            Key::Enter if m.shift => self.in_text(|e, i, t| {
                let (a, b) = t.range();
                e.line_break(i, t.shape, t.body, a, b)
            }),
            Key::Enter => self.in_text(|e, i, t| {
                let (a, b) = t.range();
                e.split(i, t.shape, t.body, a, b)
            }),
            Key::Tab => {
                let has_bullet = v.current_text_view().and_then(|tv| tv.paragraphs.get(a.p)).is_some_and(|p| p.bullet > 0);
                // A title has no levels: its second one would be in the small letters of any text.
                let title = v.shape(t.shape).is_some_and(|f| matches!(f.placeholder.as_deref(), Some("title" | "ctrTitle")));
                if a.p != b.p || m.shift || !title && (a.i == 0 && b.i == 0 || has_bullet) {
                    self.make(Action::Indent(if m.shift { -1 } else { 1 }));
                } else {
                    self.in_text(|e, i, t| {
                        let (a, b) = t.range();
                        e.write(i, t.shape, t.body, a, b, "\t", &t.pending)
                    });
                }
            }
            Key::Char(_) if !m.ctrl && !m.alt => {
                let s: String = text.unwrap_or("").chars().filter(|c| !c.is_control()).collect();
                if s.is_empty() {
                    return false;
                }
                self.in_text(|e, i, t| {
                    let (a, b) = t.range();
                    e.write(i, t.shape, t.body, a, b, &s, &t.pending)
                });
                self.autocorrect_slides(&s);
            }
            _ => return false,
        }
        true
    }
}
