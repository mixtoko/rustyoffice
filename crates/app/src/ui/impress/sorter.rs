//! Slide sorter: every slide as a thumbnail, to reorder by dragging. The master view, which
//! edits on the normal canvas, has its own module (`master`).
use ooxml::light_sort::LightSort as _;
use super::more::Mode;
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
    pub area: Rect,
}
const CELL_WIDTH: f32 = 250.;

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
        let r = &mut self.extra.grid;
        if ty < r.area[1] {
            r.scroll_off -= r.area[1] - ty + 14.;
        } else if ty + r.rh > r.area[1] + r.area[3] {
            r.scroll_off += ty + r.rh - r.area[1] - r.area[3];
        }
    }
    /// The keys are for the slides: in the sorter, or in the panel after a click there.
    pub(super) fn on_slides(&self) -> bool {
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
        let n = ((w - 20.) / CELL_WIDTH).floor().max(1.) as usize;
        let cw = (w - 20.) / n as f32;
        let tw = (cw - 36.).max(20.);
        let th = tw * ratio;
        let rh = th + 40.;
        let rows = self.num().div_ceil(n);
        let r = &mut self.extra.grid;
        r.scroll_off = r.scroll_off.min((rows as f32 * rh + 20. - h).max(0.)).max(0.);
        (r.x0, r.y0, r.cw, r.rh, r.tw, r.th, r.n, r.area) = (x + 10., y + 14., cw, rh, tw, th, n, area);
    }
    /// Top left corner of a slide's thumbnail.
    fn thumb_pos(&self, i: usize) -> (f32, f32) {
        let r = &self.extra.grid;
        let (f, c) = (i / r.n.max(1), i % r.n.max(1));
        (r.x0 + c as f32 * r.cw + (r.cw - r.tw) / 2., r.y0 + f as f32 * r.rh - r.scroll_off)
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
        let first = ((r.scroll_off - 14.) / r.rh).floor().max(0.) as usize * r.n;
        let mut views = vec![];
        for i in first..n {
            let (tx, ty) = self.thumb_pos(i);
            if ty > y + h {
                break;
            }
            let show = self.show(i);
            views.push(show);
            let (num_x, num_y) = (tx + r.tw / 2., ty + r.th + 20.);
            let [tx, ty, tw, th] = page_sizes::within([tx, ty, r.tw, r.th], self.size_of(i));
            let (wp, hp) = ((tw * e).round() as usize, (th * e).round() as usize);
            if !self.thumbnails.contains_key(&show) {
                if let Some(p) = self.page(i, f) {
                    self.thumbnails.insert(show, Map::from_page(&p, wp, hp, 0xFFFFFF, painter));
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
        if let Gesture::Mini { a, moved: true, .. } = self.gesture {
            let (tx, ty) = if a < n { self.thumb_pos(a) } else { self.thumb_pos(n - 1) };
            let x = if a < n { tx - (r.cw - r.tw) / 4. - 1.5 } else { tx + r.tw + (r.cw - r.tw) / 4. - 1.5 };
            o.push(Command::Rect { x, y: ty - 4., w: 3., h: r.th + 8., color: t.accent });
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
        let f = ((y - r.y0 + r.scroll_off) / r.rh).floor();
        let c = ((x - r.x0) / r.cw).floor();
        if f < 0. || c < 0. || c as usize >= r.n {
            return None;
        }
        let i = f as usize * r.n + c as usize;
        let (tx, ty) = self.thumb_pos(i);
        (i < self.num() && x >= tx - 4. && x <= tx + r.tw + 4. && y >= ty - 4. && y <= ty + r.th + 4.).then_some(i)
    }
    /// Gap between thumbnails nearest to the mouse, to drop one.
    fn grid_gap(&self, x: f32, y: f32) -> usize {
        let r = &self.extra.grid;
        let f = ((y - r.y0 + r.scroll_off) / r.rh).floor().max(0.) as usize;
        let c = ((x - r.x0) / r.cw + 0.5).floor().clamp(0., r.n as f32) as usize;
        (f * r.n + c).min(self.num())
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
        let row = if sorter { v.extra.grid.n.max(1) } else { 1 };
        let (i, last) = (v.current, v.num().saturating_sub(1));
        let to = match k {
            Key::Left => i.saturating_sub(1),
            Key::Right => i + 1,
            Key::Up => i.saturating_sub(row),
            Key::Down => i + row,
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
            return self.outline_click(x, y);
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
        }
        Some(())
    }
    pub(super) fn mode_drag(&mut self, x: f32, y: f32) -> Option<(bool, Cursor)> {
        self.slides_mode().filter(|m| *m == Mode::Sorter)?;
        let still = (x - self.pressed.0).abs() < 4. && (y - self.pressed.1).abs() < 4.;
        let v = self.slides()?;
        if let Gesture::Mini { de, moved, .. } = v.gesture {
            let a = v.grid_gap(x, y);
            v.gesture = Gesture::Mini { de, a, moved: moved || !still };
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
        let (n, i, c) = (v.num(), v.current, v.extra.grid.n.max(1));
        if matches!(k, Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End) {
            v.extra.picked.clear();
        }
        let go_to = match k {
            Key::Left => Some(i.saturating_sub(1)),
            Key::Right => Some(i + 1),
            Key::Up => Some(i.saturating_sub(c)),
            Key::Down => Some(i + c),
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
            return Some(());
        }
        if mode == Mode::Master {
            // On the canvas, the normal menu; in the panel, that of the masters.
            self.slides().filter(|v| inside(v.position.panel, x, y))?;
            self.press_master(x, y);
            self.menu_pos = (x, y);
            self.object_op(OpO::Deck(super::deck::DeckCmd::MasterMenu));
            return Some(());
        }
        let v = self.slides()?;
        let Some(i) = v.grid_thumb_at(x, y) else { return Some(()) };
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
            op("Copiar", "Ctrl+C", Action::Copy),
            op("Pegar", "Ctrl+V", Action::Paste),
            rule(),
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
}
