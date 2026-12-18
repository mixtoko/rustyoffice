//! Slide sorter: every slide as a thumbnail, to reorder by dragging. The master view, which
//! edits on the normal canvas, has its own module (`master`).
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
        let (sw, sh) = self.sizes();
        let n = ((w - 20.) / CELL_WIDTH).floor().max(1.) as usize;
        let cw = (w - 20.) / n as f32;
        let tw = (cw - 36.).max(20.);
        let th = tw * sh / sw.max(1.);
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
        let (wp, hp) = ((r.tw * e).round() as usize, (r.th * e).round() as usize);
        if self.thumbs_width != (wp, hp) {
            self.thumbnails.clear();
            self.thumbs_width = (wp, hp);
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
            if !self.thumbnails.contains_key(&show) {
                if let Some(p) = self.page(i, f) {
                    self.thumbnails.insert(show, Map::from_page(&p, wp, hp, 0xFFFFFF, painter));
                }
            }
            if i == self.current {
                l.rect((tx - 4.) * e, (ty - 4.) * e, (r.tw + 8.) * e, (r.th + 8.) * e, t.accent);
            } else {
                l.rect((tx - 1.) * e, (ty - 1.) * e, (r.tw + 2.) * e, (r.th + 2.) * e, t.line);
            }
            if let Some(m) = self.thumbnails.get(&show) {
                l.dump((tx * e).round() as i32, (ty * e).round() as i32, m.w, m.h, &m.px);
            }
            let hidden = self.hidden(i);
            if hidden {
                l.overlay(tx * e, ty * e, r.tw * e, r.th * e, t.bar, 0.55);
            }
            let num = f.shape_text(&face, &(i + 1).to_string());
            let color = if i == self.current { t.accent } else if hidden { t.muted } else { t.text };
            o.push(Command::Text { x: tx + (r.tw - num.width * 13.) / 2., y: ty + r.th + 20., size: 13., color, shape: num, rotation: 0. });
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
    fn slides_mode(&mut self) -> Option<Mode> {
        self.slides().map(|v| v.extra.mode).filter(|m| !matches!(m, Mode::Normal | Mode::NotesPage))
    }
    /// Mouse down in the sorter or master. None if the normal view should answer.
    pub(super) fn mode_click(&mut self, x: f32, y: f32, times: u32) -> Option<()> {
        let mode = self.slides_mode()?;
        if mode == Mode::Master {
            return self.press_master(x, y);
        }
        if mode == Mode::Outline {
            return self.outline_click(x, y);
        }
        let v = self.slides()?;
        if let Some(i) = v.grid_thumb_at(x, y) {
            if let Err(e) = v.go_to(i) {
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
    pub(super) fn mode_key(&mut self, k: Key) -> Option<bool> {
        let mode = self.slides_mode()?;
        if mode == Mode::Outline {
            return Some(false);
        }
        if mode == Mode::Master {
            return self.master_key(k);
        }
        let v = self.slides()?;
        let (n, i, c) = (v.num(), v.current, v.extra.grid.n.max(1));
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
            // The chosen one in view.
            let v = self.slides()?;
            let (_, ty) = v.thumb_pos(j);
            let r = v.extra.grid;
            if ty < r.area[1] {
                v.extra.grid.scroll_off -= r.area[1] - ty + 14.;
            } else if ty + r.rh > r.area[1] + r.area[3] {
                v.extra.grid.scroll_off += ty + r.rh - r.area[1] - r.area[3];
            }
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
            // On the canvas, the normal menu; in the panel, none.
            return self.slides().filter(|v| inside(v.position.panel, x, y)).map(|_| ());
        }
        let v = self.slides()?;
        let Some(i) = v.grid_thumb_at(x, y) else { return Some(()) };
        let _ = v.go_to(i);
        let hidden = v.hidden(i);
        let o = vec![
            op("Diapositiva nueva", "Ctrl+M", Action::Impress(Op::NewSlideMenu)),
            op("Duplicar", "Ctrl+D", Action::Impress(Op::Duplicate)),
            op("Eliminar", "Supr", Action::Impress(Op::DeleteSlide)),
            op(if hidden { "Mostrar" } else { "Ocultar" }, "", Action::Impress(Op::Hide)),
            rule(),
            op("Presentar desde aquí", "Mayús+F5", Action::PresentHere),
        ];
        self.menu_pos = (x, y);
        self.open_menu(x, y, o);
        Some(())
    }
}
