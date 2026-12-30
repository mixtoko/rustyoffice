//! Slide sorter: every slide as a thumbnail, to reorder by dragging. The master view, which
//! edits on the normal canvas, has its own module (`master`).
use ooxml::light_sort::LightSort as _;
use super::more::Mode;
use super::sections::GRID_HEAD as HEAD;
use super::*;

/// Where the grid of thumbnails was drawn.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::ui) struct Grid {
    pub x0: f32,
    pub y0: f32,
    pub cw: f32,
    pub rh: f32,
    pub tw: f32,
    pub th: f32,
    pub n: usize,
    pub scroll_off: f32,
    /// Below the last row.
    pub end: f32,
    /// Least width of a cell, once the size is chosen.
    pub cell: Option<f32>,
    pub area: Rect,
}
const CELL_WIDTH: f32 = 250.;
/// The narrowest and the widest they are made.
const CELL_WIDTHS: (f32, f32) = (90., 900.);

/// The slides of a section, or all of them, which begin a row.
#[derive(Debug, Clone, Copy)]
pub(in crate::ui) struct Band {
    from: usize,
    to: usize,
    /// Top of its first row, from that of the grid.
    y: f32,
    head: bool,
    closed: bool,
}

impl SlidesView {
    /// Slides the slide commands act on: the picked ones, in order, or else the current one.
    pub(in crate::ui) fn picked(&self) -> Vec<usize> {
        let n = self.num();
        let mut p: Vec<usize> = self.extra.picked.iter().copied().filter(|i| *i < n).collect();
        if !p.contains(&self.current) {
            return vec![self.current];
        }
        p.light_sort();
        p.dedup();
        p
    }
    /// Whether slide `i` is drawn as picked.
    pub(in crate::ui) fn is_picked(&self, i: usize) -> bool {
        i == self.current || (self.extra.picked.contains(&i) && self.extra.picked.contains(&self.current))
    }
    /// A click on slide `i` of the sorter or the panel: Ctrl adds or takes it, Shift picks the
    /// range from the last plain click, and a plain click picks only it.
    pub(in crate::ui) fn pick(&mut self, i: usize, m: Mods) -> Result<(), String> {
        let mut p = self.picked();
        self.extra.pick_one = false;
        if m.ctrl {
            if let Some(k) = p.iter().position(|j| *j == i) {
                if p.len() > 1 {
                    p.remove(k);
                    let next = if i == self.current { p[k.min(p.len() - 1)] } else { self.current };
                    self.extra.picked = p;
                    return self.go_to(next);
                }
                return Ok(());
            }
            p.push(i);
            self.extra.picked = p;
            self.extra.anchor = i;
        } else if m.shift {
            let a = if self.extra.anchor < self.num() { self.extra.anchor } else { self.current };
            self.extra.picked = (a.min(i)..=a.max(i)).collect();
        } else if p.len() > 1 && p.contains(&i) {
            // Several are dragged together; a click without dragging leaves only this one.
            self.extra.pick_one = true;
        } else {
            self.extra.picked.clear();
            self.extra.anchor = i;
        }
        self.go_to(i)
    }
    /// Scrolls the sorter to the slide in view.
    pub(super) fn current_in_grid(&mut self) {
        let (_, ty) = self.thumb_pos(self.current);
        let (n, b) = (self.extra.grid.n, self.band_of(self.current));
        // The heading of the first row is seen with it.
        let top = if b.is_some_and(|b| b.head && self.current < b.from + n) { ty - HEAD } else { ty };
        let r = &mut self.extra.grid;
        let rh = if b.is_some_and(|b| b.closed) { 0. } else { r.rh };
        if top < r.area[1] {
            r.scroll_off -= r.area[1] - top + 14.;
        } else if ty + rh > r.area[1] + r.area[3] {
            r.scroll_off += ty + rh - r.area[1] - r.area[3];
        }
    }
    /// The keys are for the slides: in the sorter, or in the panel after a click there.
    pub(in crate::ui) fn on_slides(&self) -> bool {
        self.extra.mode == Mode::Sorter || self.panel_focus && self.extra.mode == Mode::Normal && self.sel.is_empty() && self.text.is_none() && self.notes_field.is_none()
    }
    /// After a press on a thumbnail that did not drag.
    pub(in crate::ui) fn pick_released(&mut self) {
        if std::mem::take(&mut self.extra.pick_one) {
            self.extra.picked.clear();
            self.extra.anchor = self.current;
        }
    }
    /// The sorter or the master instead of the normal view.
    pub(super) fn paint_mode(&mut self, l: &mut Canvas, painter: &mut Painter, f: &mut Fonts, area: Rect, e: f32, t: &Theme) {
        let [x, y, w, h] = area;
        // Nothing else of the normal view answers while this is shown.
        self.position = TextPos { panel: [x, y, 0., h], canvas: area, notes: [x, y + h, w, 0.], ox: x, oy: y, k: 0., mini: (0., 0.), step: 0. };
        l.rect(x * e, y * e, w * e, h * e, t.background);
        self.paint_grid(l, painter, f, area, e, t);
    }
    fn measure_grid(&mut self, area: Rect) {
        let [x, y, w, h] = area;
        let ratio = self.cell_ratio();
        let n = ((w - 20.) / self.extra.grid.cell.unwrap_or(CELL_WIDTH)).floor().max(1.) as usize;
        let cw = (w - 20.) / n as f32;
        let tw = (cw - 36.).max(20.);
        let th = tw * ratio;
        let rh = th + 40.;
        self.place_heads();
        let num = self.num();
        let mut starts: Vec<usize> = self.extra.heads.iter().map(|h| h.0).filter(|i| *i < num).collect();
        let bare = starts.first() != Some(&0);
        if bare {
            starts.insert(0, 0);
        }
        let mut end = 0.;
        let mut bands = vec![];
        for (k, &from) in starts.iter().enumerate() {
            let to = starts.get(k + 1).copied().unwrap_or(num);
            let (head, closed) = (k > 0 || !bare, self.closed(from).is_some());
            let y = end + if head { HEAD } else { 0. };
            end = y + if closed { 0. } else { (to - from).div_ceil(n) as f32 * rh };
            bands.push(Band { from, to, y, head, closed });
        }
        self.extra.folds.bands = bands;
        let r = &mut self.extra.grid;
        r.end = end;
        r.scroll_off = r.scroll_off.min((end + 20. - h).max(0.)).max(0.);
        (r.x0, r.y0, r.cw, r.rh, r.tw, r.th, r.n, r.area) = (x + 10., y + 14., cw, rh, tw, th, n, area);
    }
    /// Larger or smaller slides, a column less or more, or the usual ones with 0. What is under
    /// the mouse stays in its place.
    fn zoom_grid(&mut self, d: i32, mouse: (f32, f32)) {
        let r = self.extra.grid;
        let w = r.area[2] - 20.;
        if w <= 0. || self.num() == 0 {
            return;
        }
        let i = self.grid_thumb_at(mouse.0, mouse.1).unwrap_or(self.current);
        let before = self.thumb_pos(i).1;
        self.extra.grid.cell = if d == 0 {
            None
        } else {
            let (least, most) = ((w / CELL_WIDTHS.1).ceil().max(1.), (w / CELL_WIDTHS.0).floor().max(1.));
            // A little less, so that so many do fit.
            Some(w / (r.n as f32 - d.signum() as f32).clamp(least, most.max(least)) - 0.01)
        };
        self.measure_grid(r.area);
        self.extra.grid.scroll_off += self.thumb_pos(i).1 - before;
        self.measure_grid(r.area);
    }
    /// Top left corner of a slide's thumbnail.
    fn thumb_pos(&self, i: usize) -> (f32, f32) {
        let r = &self.extra.grid;
        let (k, y) = self.band_of(i).map_or((i, 0.), |b| (if b.closed { 0 } else { i - b.from }, b.y));
        let (f, c) = (k / r.n.max(1), k % r.n.max(1));
        (r.x0 + c as f32 * r.cw + (r.cw - r.tw) / 2., r.y0 + y + f as f32 * r.rh - r.scroll_off)
    }
    /// The one slide `i` is in, or the last one.
    fn band_of(&self, i: usize) -> Option<Band> {
        let v = &self.extra.folds.bands;
        v.get(v.partition_point(|b| b.from <= i).checked_sub(1)?).copied()
    }
    /// First slide of the section whose heading is there.
    pub(super) fn grid_head_at(&self, x: f32, y: f32) -> Option<usize> {
        let r = &self.extra.grid;
        let q = y - r.y0 + r.scroll_off;
        self.extra.folds.bands.iter().find(|b| b.head && inside(r.area, x, y) && (b.y - HEAD..b.y - 6.).contains(&q)).map(|b| b.from)
    }
    /// Where a section dragged there would go: the start of the nearest one, or the end.
    fn grid_section_gap(&self, y: f32) -> usize {
        let r = &self.extra.grid;
        let q = y - r.y0 + r.scroll_off;
        let v = &self.extra.folds.bands;
        let k = v.partition_point(|b| b.y < q);
        // The edges round the mouse: where the band it is in begins, and the next one.
        let Some(b) = k.checked_sub(1).map(|k| &v[k]) else { return 0 };
        let end = v.get(k).map_or(r.end, |n| n.y - HEAD);
        if q - (b.y - HEAD) < end - q { b.from } else { b.to }
    }
    /// The slide a row up or down of slide `i`, past folded sections.
    fn row_from(&self, i: usize, down: bool) -> usize {
        let (n, v) = (self.extra.grid.n.max(1), &self.extra.folds.bands);
        let last = self.num().saturating_sub(1);
        let Some(k) = v.partition_point(|b| b.from <= i).checked_sub(1) else { return i };
        let b = v[k];
        let (at, len) = (i - b.from, b.to - b.from);
        let open = |b: &&Band| !b.closed;
        if down {
            if !b.closed && at / n < (len - 1) / n {
                return (i + n).min(b.to - 1);
            }
            return v[k + 1..].iter().find(open).map_or(if b.closed { i } else { last.min(b.to - 1) }, |b| (b.from + at % n).min(b.to - 1));
        }
        if !b.closed && at >= n {
            return i - n;
        }
        v[..k].iter().rev().find(open).map_or(if b.closed { i } else { b.from }, |b| (b.from + (b.to - b.from - 1) / n * n + at % n).min(b.to - 1))
    }
    /// The next slide, or the one before, that is not in a folded section.
    fn open_from(&self, i: usize, back: bool) -> usize {
        let mut j = i;
        loop {
            j = match if back { j.checked_sub(1) } else { Some(j + 1).filter(|j| *j < self.num()) } {
                Some(j) => j,
                None => return i,
            };
            match self.closed(j) {
                Some(v) => j = if back { v.start } else { v.end - 1 },
                None => return j,
            }
        }
    }
    fn paint_grid(&mut self, l: &mut Canvas, painter: &mut Painter, f: &mut Fonts, area: Rect, e: f32, t: &Theme) {
        self.measure_grid(area);
        let r = self.extra.grid;
        let cell = ((r.tw * e).round() as usize, (r.th * e).round() as usize);
        if self.thumbs_width != cell {
            self.thumbnails.clear();
            self.thumbs_width = cell;
        }
        let [_, y, _, h] = area;
        l.push_clip(area[0] * e, y * e, area[2] * e, h * e);
        let face = f.find("Carlito", false, false);
        let mut o = vec![];
        let n = self.num();
        let mut views = vec![];
        let bands = std::mem::take(&mut self.extra.folds.bands);
        let mut seen = vec![];
        for b in &bands {
            let top = r.y0 + b.y - r.scroll_off;
            if top - HEAD > y + h {
                break;
            }
            if b.head && top > y {
                self.paint_head(&mut o, f, t, b.from, [r.x0 + 6., top - HEAD, area[2] - 32.]);
            }
            if !b.closed {
                let first = b.from + ((r.scroll_off - 14. - b.y) / r.rh).floor().max(0.) as usize * r.n;
                let rows = ((y + h - top) / r.rh).floor().max(-1.) as isize + 1;
                seen.extend(first..b.to.min(b.from + rows as usize * r.n));
            }
        }
        self.extra.folds.bands = bands;
        for i in seen {
            let (tx, ty) = self.thumb_pos(i);
            let show = self.show(i);
            views.push(show);
            let (num_x, num_y) = (tx + r.tw / 2., ty + r.th + 20.);
            let [tx, ty, tw, th] = page_sizes::within([tx, ty, r.tw, r.th], self.size_of(i));
            let (wp, hp) = ((tw * e).round() as usize, (th * e).round() as usize);
            if !self.thumbnails.contains_key(&show) {
                if let Some(p) = self.page(i, f) {
                    self.keep_thumbnail(show, &p, (wp, hp), painter);
                }
            }
            if i == self.current {
                l.rect((tx - 4.) * e, (ty - 4.) * e, (tw + 8.) * e, (th + 8.) * e, t.accent);
            } else if self.is_picked(i) {
                l.rect((tx - 3.) * e, (ty - 3.) * e, (tw + 6.) * e, (th + 6.) * e, t.accent);
            } else {
                l.rect((tx - 1.) * e, (ty - 1.) * e, (tw + 2.) * e, (th + 2.) * e, t.line);
            }
            if let Some(m) = self.thumbnails.get(&show) {
                l.dump((tx * e).round() as i32, (ty * e).round() as i32, m.w, m.h, &m.px);
            }
            let hidden = self.hidden(i);
            if hidden {
                l.overlay(tx * e, ty * e, tw * e, th * e, t.bar, 0.55);
                o.push(Command::Line { x0: tx, y0: ty + th, x1: tx + tw, y1: ty, thickness: 1., color: t.muted, dash: render::Dash::Solid });
            }
            let num = f.shape_text(&face, &(i + 1).to_string());
            let color = if self.is_picked(i) { t.accent } else if hidden { t.muted } else { t.text };
            o.push(Command::Text { x: num_x - num.width * 13. / 2., y: num_y, size: 13., color, shape: num, rotation: 0. });
        }
        let across = |y: f32| Command::Rect { x: r.x0 + 6., y, w: area[2] - 32., h: 3., color: t.accent };
        if let Gesture::Mini { de, a, moved: true } = self.gesture {
            // From above, it stays in the section that ends there.
            let after = a >= n || de < a && self.extra.heads.iter().any(|h| h.0 == a);
            let k = if after { a.min(n).saturating_sub(1) } else { a };
            let (tx, ty) = self.thumb_pos(k);
            let x = if after { tx + r.tw + (r.cw - r.tw) / 4. - 1.5 } else { tx - (r.cw - r.tw) / 4. - 1.5 };
            o.push(if self.closed(k).is_some() { across(ty - 8.) } else { Command::Rect { x, y: ty - 4., w: 3., h: r.th + 8., color: t.accent } });
        }
        if let Gesture::Section { a, moved: true, .. } = self.gesture {
            let y = self.band_of(a).filter(|_| a < n).map_or(r.end, |b| b.y - HEAD);
            o.push(across(r.y0 + y - r.scroll_off - 3.));
        }
        painter.paint(l, &o, e, 0., 0.);
        l.pop_clip();
        // Only what is in view stays drawn when there are many.
        if self.thumbnails.len() > 3 * views.len() + 32 {
            self.thumbnails.retain(|v, _| views.contains(v));
        }
    }
    /// Slide under the mouse in the sorter.
    pub(in crate::ui) fn grid_thumb_at(&self, x: f32, y: f32) -> Option<usize> {
        let r = &self.extra.grid;
        if !inside(r.area, x, y) || r.rh <= 0. {
            return None;
        }
        let q = y - r.y0 + r.scroll_off;
        let v = &self.extra.folds.bands;
        let b = v.get(v.partition_point(|b| b.y <= q).checked_sub(1)?).filter(|b| !b.closed)?;
        let f = ((q - b.y) / r.rh).floor();
        let c = ((x - r.x0) / r.cw).floor();
        if f < 0. || c < 0. || c as usize >= r.n {
            return None;
        }
        let i = b.from + f as usize * r.n + c as usize;
        let (tx, ty) = self.thumb_pos(i);
        (i < b.to && x >= tx - 4. && x <= tx + r.tw + 4. && y >= ty - 4. && y <= ty + r.th + 4.).then_some(i)
    }
    /// Gap between thumbnails nearest to the mouse, to drop one.
    fn grid_gap(&self, x: f32, y: f32) -> usize {
        let r = &self.extra.grid;
        let q = y - r.y0 + r.scroll_off;
        let v = &self.extra.folds.bands;
        let Some(b) = v.get(v.partition_point(|b| b.y - HEAD / 2. <= q).saturating_sub(1)) else { return 0 };
        if b.closed {
            return b.to;
        }
        let f = ((q - b.y) / r.rh).floor().max(0.) as usize;
        let c = ((x - r.x0) / r.cw + 0.5).floor().clamp(0., r.n as f32) as usize;
        (b.from + f * r.n + c).min(b.to)
    }
}

impl App {
    /// Shift with the arrows picks more slides, as with a click; with Ctrl too, moves the picked ones.
    pub(super) fn slides_by_key(&mut self, k: Key, m: Mods) -> bool {
        if !m.shift || m.alt {
            return false;
        }
        let Some(v) = self.slides().filter(|v| v.on_slides()) else { return false };
        let sorter = v.extra.mode == Mode::Sorter;
        if m.ctrl {
            let back = matches!(k, Key::Up | Key::Left);
            if back || matches!(k, Key::Down | Key::Right) {
                self.object_op(OpO::Deck(super::deck::DeckCmd::MoveOne(back)));
                if let Some(v) = self.slides().filter(|_| sorter) {
                    v.current_in_grid();
                }
                return true;
            }
            return false;
        }
        let (i, last) = (v.current, v.num().saturating_sub(1));
        let to = match k {
            Key::Left => i.saturating_sub(1),
            Key::Right => i + 1,
            Key::Up if sorter => v.row_from(i, false),
            Key::Down if sorter => v.row_from(i, true),
            Key::Up => i.saturating_sub(1),
            Key::Down => i + 1,
            Key::Home => 0,
            Key::End => last,
            _ => return false,
        };
        if v.picked().len() < 2 {
            v.extra.anchor = i;
        }
        if let Err(e) = v.pick(to.min(last), m) {
            self.notify(e);
            return true;
        }
        if let Some(v) = self.slides().filter(|_| sorter) {
            v.current_in_grid();
        }
        true
    }
    pub(in crate::ui) fn in_sorter(&mut self) -> bool {
        self.slides_mode() == Some(Mode::Sorter)
    }
    /// The zoom, in the sorter, is of its slides. Whether it is in view.
    pub(in crate::ui) fn sorter_zoom(&mut self, d: i32) -> bool {
        let mouse = self.mouse;
        let there = self.in_sorter();
        if let Some(v) = self.slides().filter(|_| there) {
            v.zoom_grid(d, mouse);
        }
        there
    }
    fn slides_mode(&mut self) -> Option<Mode> {
        self.slides().map(|v| v.extra.mode).filter(|m| !matches!(m, Mode::Normal | Mode::NotesPage))
    }
    /// Mouse down in the sorter or master. None if the normal view should answer.
    pub(super) fn mode_click(&mut self, x: f32, y: f32, m: Mods, times: u32) -> Option<()> {
        let mode = self.slides_mode()?;
        if mode == Mode::Master {
            return self.press_master(x, y);
        }
        if mode == Mode::Outline {
            self.outline_click(x, y, m.shift, times)?;
            self.slides()?.gesture = Gesture::Text;
            self.dnd = Drag::Impress;
            return Some(());
        }
        let v = self.slides()?;
        if let Some(i) = v.grid_thumb_at(x, y) {
            if let Err(e) = v.pick(i, if times >= 2 { Mods::default() } else { m }) {
                self.notify(e);
                return Some(());
            }
            let v = self.slides()?;
            if times >= 2 {
                v.extra.mode = Mode::Normal;
                return Some(());
            }
            v.gesture = Gesture::Mini { de: i, a: i, moved: false };
            self.dnd = Drag::Impress;
            return Some(());
        }
        self.section_click(x, y, m, times);
        Some(())
    }
    pub(super) fn mode_drag(&mut self, x: f32, y: f32) -> Option<(bool, Cursor)> {
        let mode = self.slides_mode().filter(|m| matches!(m, Mode::Sorter | Mode::Outline))?;
        let still = (x - self.pressed.0).abs() < 4. && (y - self.pressed.1).abs() < 4.;
        if mode == Mode::Outline {
            if !still && matches!(self.slides()?.gesture, Gesture::Text) {
                self.outline_click(x, y, true, 1);
            }
            return Some((true, Cursor::Text));
        }
        let v = self.slides()?;
        let g = match v.gesture {
            Gesture::Mini { de, moved, .. } => Some(Gesture::Mini { de, a: v.grid_gap(x, y), moved: moved || !still }),
            Gesture::Section { i, moved, .. } => Some(Gesture::Section { i, a: v.grid_section_gap(y), moved: moved || !still }),
            _ => None,
        };
        if let Some(g) = g {
            v.gesture = g;
            // Near the edges, the grid scrolls.
            let r = v.extra.grid;
            if y < r.area[1] + 20. {
                v.extra.grid.scroll_off -= 12.;
            } else if y > r.area[1] + r.area[3] - 20. {
                v.extra.grid.scroll_off += 12.;
            }
            return Some((true, Cursor::Hand));
        }
        Some((false, Cursor::Arrow))
    }
    pub(super) fn mode_wheel(&mut self, dx: f64, dy: f64) -> Option<()> {
        if self.slides_mode()? == Mode::Master {
            self.master_wheel(dx, dy);
            return Some(());
        }
        if self.outline_wheel(dy).is_some() {
            return Some(());
        }
        let v = self.slides()?;
        v.extra.grid.scroll_off = (v.extra.grid.scroll_off + dy as f32).max(0.);
        Some(())
    }
    pub(super) fn mode_key(&mut self, k: Key, m: Mods) -> Option<bool> {
        let mode = self.slides_mode()?;
        if mode == Mode::Outline {
            return Some(false);
        }
        if mode == Mode::Master {
            return self.master_key(k);
        }
        if self.slides_by_key(k, m) {
            return Some(true);
        }
        let v = self.slides()?;
        let (n, i) = (v.num(), v.current);
        if matches!(k, Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End) {
            v.extra.picked.clear();
        }
        let go_to = match k {
            Key::Left => Some(v.open_from(i, true)),
            Key::Right => Some(v.open_from(i, false)),
            Key::Up => Some(v.row_from(i, false)),
            Key::Down => Some(v.row_from(i, true)),
            Key::Home => Some(0),
            Key::End => Some(n.saturating_sub(1)),
            _ => None,
        };
        if let Some(j) = go_to {
            let j = j.min(n.saturating_sub(1));
            if let Err(e) = v.go_to(j) {
                self.notify(e);
            }
            self.slides()?.current_in_grid();
            return Some(true);
        }
        match k {
            Key::Esc | Key::Enter => v.extra.mode = Mode::Normal,
            Key::Delete | Key::Backspace => {
                self.impress_op(Op::DeleteSlide);
            }
            _ => return Some(false),
        }
        Some(true)
    }
    /// Right click in the sorter: the slide's menu.
    pub(super) fn mode_menu(&mut self, x: f32, y: f32) -> Option<()> {
        let mode = self.slides_mode()?;
        if mode == Mode::Outline {
            self.outline_context(x, y);
            return Some(());
        }
        if mode == Mode::Master {
            // On the canvas, the normal menu; in the panel, that of the masters.
            self.slides().filter(|v| inside(v.position.panel, x, y))?;
            self.press_master(x, y);
            self.menu_pos = (x, y);
            // At the pointer, and not at the button that has the same menu.
            let v = self.master_choices();
            self.open_menu(x, y, v);
            return Some(());
        }
        let v = self.slides()?;
        if let Some(o) = Self::section_options(v, x, y) {
            self.menu_pos = (x, y);
            self.open_menu(x, y, o);
            return Some(());
        }
        let Some(i) = v.grid_thumb_at(x, y) else {
            self.open_menu(x, y, App::empty_panel_menu(false));
            return Some(());
        };
        if !v.picked().contains(&i) {
            v.extra.picked.clear();
            let _ = v.go_to(i);
        }
        let hidden = v.picked().iter().all(|j| v.hidden(*j));
        let o = vec![
            op("Diapositiva nueva", "Ctrl+M", Action::Impress(Op::NewSlideMenu)),
            op("Duplicar", "Ctrl+D", Action::Impress(Op::Duplicate)),
            op("Eliminar", "Supr", Action::Impress(Op::DeleteSlide)),
            op(if hidden { "Mostrar" } else { "Ocultar" }, "", Action::Impress(Op::Hide)),
            op("Cortar", "Ctrl+X", Action::Cut),
            op("Copiar", "Ctrl+C", Action::Copy),
            op("Pegar", "Ctrl+V", Action::Paste),
            rule(),
            op("Diseño…", "", Action::Impress(Op::LayoutMenu)),
            op("Transición…", "", Action::Impress(Op::TransitionMenu)),
            op("Presentar desde aquí", "Mayús+F5", Action::PresentHere),
        ];
        self.menu_pos = (x, y);
        self.open_menu(x, y, o);
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    fn click(b: &mut Bench, p: (f32, f32), m: Mods) {
        b.app.move_to(p.0, p.1);
        b.app.press(p.0, p.1, m, 1);
        b.app.release(p.0, p.1);
        b.paint();
    }

    #[test]
    fn several_slides_are_picked_dragged_hidden_and_duplicated() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        for _ in 0..4 {
            b.app.key(Key::Char('m'), Mods { ctrl: true, ..Mods::default() }, Some("m"));
        }
        let vers: Vec<u64> = (0..5).map(|i| b.app.slides().unwrap().show(i)).collect();
        b.app.make(Action::Impress(Op::Mode(1)));
        b.paint();
        let r = b.app.slides().unwrap().extra.grid;
        let center = |i: usize| (r.x0 + (i % r.n) as f32 * r.cw + r.cw / 2., r.y0 + (i / r.n) as f32 * r.rh + r.th / 2.);
        let ctrl = Mods { ctrl: true, ..Mods::default() };
        let shift = Mods { shift: true, ..Mods::default() };
        // Shift picks a range from the last click; Ctrl adds or takes one.
        click(&mut b, center(1), Mods::default());
        click(&mut b, center(3), shift);
        assert_eq!(b.app.slides().unwrap().picked(), vec![1, 2, 3]);
        click(&mut b, center(2), ctrl);
        assert_eq!(b.app.slides().unwrap().picked(), vec![1, 3]);
        click(&mut b, center(4), ctrl);
        click(&mut b, center(4), ctrl);
        assert_eq!(b.app.slides().unwrap().picked(), vec![1, 3]);
        // Both dragged to the front, in their order.
        let to = (r.x0 + 2., center(0).1);
        b.app.move_to(center(3).0, center(3).1);
        b.app.press(center(3).0, center(3).1, Mods::default(), 1);
        for k in 1..=4 {
            let t = k as f32 / 4.;
            b.app.move_to(center(3).0 + (to.0 - center(3).0) * t, center(3).1 + (to.1 - center(3).1) * t);
            b.paint();
        }
        b.app.release(to.0, to.1);
        b.paint();
        let v = b.app.slides().unwrap();
        assert_eq!((0..5).map(|i| v.show(i)).collect::<Vec<_>>(), [vers[1], vers[3], vers[0], vers[2], vers[4]]);
        assert_eq!((v.picked(), v.current), (vec![0, 1], 1));
        // Hidden together, greyed and left out of the show; then duplicated together.
        b.app.make(Action::Impress(Op::Hide));
        let v = b.app.slides().unwrap();
        assert!(v.hidden(0) && v.hidden(1) && !v.hidden(2));
        b.paint();
        b.app.make(Action::Impress(Op::Duplicate));
        let v = b.app.slides().unwrap();
        assert_eq!((v.num(), v.picked()), (7, vec![1, 3]));
        assert!(v.hidden(1) && v.hidden(3));
        // A plain click on one picked slide, without dragging, leaves only it.
        click(&mut b, center(3), Mods::default());
        assert_eq!(b.app.slides().unwrap().picked(), vec![3]);
        // Saved both ways, the hidden ones stay hidden.
        let bytes = b.app.tabs[b.app.current].bytes().unwrap();
        let mut e = presentation::edit::Editor::new(bytes.clone()).unwrap();
        assert_eq!((0..7).map(|i| e.hidden(i)).collect::<Vec<_>>(), [true, true, true, true, false, false, false]);
        let odp = odf::slides::from_pptx(&bytes).unwrap();
        let mut e = presentation::edit::Editor::new(odf::slides::to_pptx(&odp.bytes).unwrap().bytes).unwrap();
        assert_eq!((0..7).map(|i| e.hidden(i)).collect::<Vec<_>>(), [true, true, true, true, false, false, false]);
        // Deleted together; one undo brings them back.
        b.app.make(Action::Impress(Op::Mode(1)));
        click(&mut b, center(0), Mods::default());
        click(&mut b, center(2), ctrl);
        b.app.make(Action::Impress(Op::DeleteSlide));
        assert_eq!(b.app.slides().unwrap().num(), 5);
        // Back in the normal view, the panel shows the slide in view.
        for _ in 0..30 {
            b.app.make(Action::Impress(Op::Duplicate));
        }
        b.app.slides().unwrap().current = 0;
        b.app.make(Action::Impress(Op::Mode(0)));
        b.paint();
        assert_eq!(b.app.slides().unwrap().scroll_off, 0.);
        // After going to another one with the keys, only that one is.
        b.app.slides().unwrap().extra.picked = vec![0, 1];
        b.app.slides().unwrap().go_to(0).unwrap();
        b.key(Key::PageDown, false);
        assert_eq!(b.app.slides().unwrap().picked(), [1]);
    }
    /// What the slides that were read say of their place and of how many there are, before any was changed.
    #[test]
    fn a_slide_in_another_place_says_its_number() {
        use presentation::edit::{BodyPos, Editor, TextField};
        let d = testdir::TempDir::new("numbers-moved");
        let mut e = Editor::blank();
        for i in 0..3 {
            if i > 0 {
                e.new_slide(Some(i - 1), 0).unwrap();
            }
            let t = e.insert_text_box(i, [10., 10., 300., 40.]).unwrap();
            let (b, p) = e.write(i, t, 0, BodyPos::default(), BodyPos::default(), "N", &[]).unwrap();
            let (b, p) = e.insert_field(i, t, b, p, p, TextField::Number, &[]).unwrap();
            let (b, p) = e.write(i, t, b, p, p, "T", &[]).unwrap();
            e.insert_field(i, t, b, p, p, TextField::Count, &[]).unwrap();
        }
        let f = d.join("a.pptx");
        std::fs::write(&f, e.bytes().unwrap()).unwrap();
        let mut b = Bench::new();
        b.app.open(f);
        b.wait();
        b.paint();
        let said = |b: &mut Bench| {
            let v = b.app.slides().unwrap();
            v.every(false, &mut Fonts::default()).iter().filter_map(|p| p.text().split_whitespace().find(|w| w.starts_with('N')).map(String::from)).collect::<Vec<_>>()
        };
        assert_eq!(said(&mut b), ["N1T3", "N2T3", "N3T3"]);
        b.app.make(Action::Impress(Op::New(3)));
        assert_eq!(said(&mut b), ["N1T4", "N3T4", "N4T4"]);
        b.app.make(Action::Undo);
        assert_eq!(said(&mut b), ["N1T3", "N2T3", "N3T3"]);
        b.app.slides().unwrap().go_to(2).unwrap();
        b.app.make(super::super::deck::deck(super::super::deck::DeckCmd::MoveTo(true)));
        assert_eq!(said(&mut b), ["N1T3", "N2T3", "N3T3"]);
    }
}
