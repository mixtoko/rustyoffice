//! Fontwork shapes while editing: plain text while typing in them, and the yellow handles that
//! change how their text is bent. Preset shapes with adjust values have the same handles.
use super::*;
use render::{adjust, fontwork};

/// Colour of the adjust handles, as in LibreOffice.
const YELLOW: u32 = 0xFFD320;

/// A point of the box of a shape, with its flips, in slide points; also the way back, but for the
/// corner of the box.
fn flipped(f: &ShapeView, p: (f32, f32)) -> (f32, f32) {
    let [x, y, w, h] = f.bbox;
    (x + if f.flip.0 { w - p.0 } else { p.0 }, y + if f.flip.1 { h - p.1 } else { p.1 })
}

impl SlidesView {
    /// The fontwork shape being typed in, or one that stretches its text, is drawn as plain text; the rest stay bent. Only the
    /// shapes that change are drawn again.
    pub(super) fn sync_fontwork(&mut self, f: &mut Fonts) {
        let want = self.text.as_ref().map(|t| t.shape).filter(|id| self.shape(*id).is_some_and(|s| s.fontwork.is_some() || s.stretched));
        let Some(e) = &mut self.editor else { return };
        let had = e.flat();
        if had == want {
            return;
        }
        e.set_flat(want);
        let i = self.current;
        let current = self.sheet.as_ref().is_some_and(|h| h.i == i && h.show == e.version(i));
        if current {
            for id in [had, want].into_iter().flatten() {
                self.relayout(id, f);
            }
        } else {
            self.sheet = None;
        }
    }
    /// The selected fontwork shape and its handles, in slide points.
    fn warp_handles(&self) -> Option<(&ShapeView, Vec<(f32, f32)>)> {
        if self.sel.len() != 1 || self.text.is_some() || self.editor.is_none() {
            return None;
        }
        let f = self.shape(self.sel[0])?;
        if self.editing_points() || self.extra.crop == Some(f.id) {
            return None;
        }
        Some((f, match (&f.fontwork, &f.adjust) {
            (Some((p, adj)), _) => {
                let [x, y, w, h] = f.bbox;
                fontwork::handles(p, adj, w, h).into_iter().map(|d| (x + d.pos.0, y + d.pos.1)).collect()
            }
            (None, Some(a)) => adjust::handles(&a.0, &a.1, f.bbox[2], f.bbox[3]).into_iter().map(|p| flipped(f, p)).collect(),
            _ => return None,
        }))
    }
    /// Taking an adjust handle of a fontwork shape, at a point of the screen.
    pub(super) fn warp_grip(&self, x: f32, y: f32) -> Option<Gesture> {
        let (f, v) = self.warp_handles()?;
        let k = v.iter().position(|p| {
            let s = self.to_screen(Some(f), *p);
            (s.0 - x).abs() <= 6. && (s.1 - y).abs() <= 6.
        })?;
        Some(Gesture::Warp { id: f.id, k: k as u8, to: v[k] })
    }
    pub(super) fn warp_drag(&mut self, sx: f32, sy: f32) {
        let Gesture::Warp { id, k, .. } = self.gesture else { return };
        let Some(f) = self.shape(id) else { return };
        let to = if f.rotation != 0. { paint::rotate((sx, sy), f, -f.rotation) } else { (sx, sy) };
        self.gesture = Gesture::Warp { id, k, to };
    }
    /// The warp a handle dragged to `to` gives.
    fn warp_dragged(&self, id: u32, k: u8, to: (f32, f32)) -> Option<(String, Vec<(String, f64)>)> {
        let f = self.shape(id)?;
        let [x, y, w, h] = f.bbox;
        let Some((p, adj)) = f.fontwork.as_ref() else {
            let (p, adj) = &**f.adjust.as_ref()?;
            let (ox, oy) = flipped(f, (to.0 - x, to.1 - y));
            return Some((p.clone(), adjust::drag(p, adj, w, h, k as usize, (ox - x, oy - y))));
        };
        let mut now = adj.clone();
        for (n, v) in fontwork::drag(p, adj, w, h, k as usize, (to.0 - x, to.1 - y)) {
            match now.iter_mut().find(|a| a.0 == n) {
                Some(a) => a.1 = v,
                None => now.push((n, v)),
            }
        }
        Some((p.clone(), now))
    }
    /// The yellow handles, and while one is dragged, the paths the text will follow.
    pub(super) fn warp_marks(&self, o: &mut Vec<Command>) {
        let diamond = |o: &mut Vec<Command>, (x, y): (f32, f32)| {
            o.push(Command::Polygon { points: vec![(x, y - 6.), (x + 6., y), (x, y + 6.), (x - 6., y)], color: 0x5C4800 });
            o.push(Command::Polygon { points: vec![(x, y - 4.5), (x + 4.5, y), (x, y + 4.5), (x - 4.5, y)], color: YELLOW });
        };
        if let Gesture::Warp { id, k, to } = self.gesture {
            let (Some(f), Some((p, adj))) = (self.shape(id), self.warp_dragged(id, k, to)) else { return };
            let [x, y, w, h] = f.bbox;
            if f.fontwork.is_none() {
                let value = |n: &str| adj.iter().find(|a| a.0 == n).map(|a| a.1 as f32);
                for (c, closed) in render::geometry::preset(&p, &value, w, h).unwrap_or_default().iter().flat_map(|g| &g.contours) {
                    let mut s: Vec<(f32, f32)> = c.iter().map(|q| self.to_screen(Some(f), flipped(f, *q))).collect();
                    if *closed {
                        s.extend(s.first().copied());
                    }
                    for l in s.windows(2) {
                        o.push(Command::Line { x0: l[0].0, y0: l[0].1, x1: l[1].0, y1: l[1].1, thickness: 1.2, color: 0x2A6099, dash: render::Dash::Solid });
                    }
                }
                if let Some(d) = adjust::handles(&p, &adj, w, h).get(k as usize) {
                    diamond(o, self.to_screen(Some(f), flipped(f, *d)));
                }
                return;
            }
            for path in fontwork::guide_paths(&p, &adj, w, h).unwrap_or_default() {
                let s: Vec<(f32, f32)> = path.iter().map(|q| self.to_screen(Some(f), (x + q.0, y + q.1))).collect();
                for l in s.windows(2) {
                    o.push(Command::Line { x0: l[0].0, y0: l[0].1, x1: l[1].0, y1: l[1].1, thickness: 1.2, color: 0x2A6099, dash: render::Dash::Dashed });
                }
            }
            if let Some(d) = fontwork::handles(&p, &adj, w, h).get(k as usize) {
                diamond(o, self.to_screen(Some(f), (x + d.pos.0, y + d.pos.1)));
            }
            return;
        }
        if !matches!(self.gesture, Gesture::Nothing) {
            return;
        }
        let Some((f, v)) = self.warp_handles() else { return };
        for p in v {
            diamond(o, self.to_screen(Some(f), p));
        }
    }
}

impl App {
    pub(super) fn warp_release(&mut self, id: u32, k: u8, to: (f32, f32)) {
        let Some(v) = self.slides() else { return };
        let Some((p, adj)) = v.warp_dragged(id, k, to) else { return };
        let Some(f) = v.shape(id) else { return };
        if f.fontwork.is_none() {
            // Taken and left where it was: nothing to undo.
            if f.adjust.as_ref().is_some_and(|a| adjust::complete(&a.0, &a.1) == adj) {
                return;
            }
            self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_adjust(v.current, id, &adj));
            return;
        }
        if f.fontwork.as_ref().is_some_and(|w| w.1 == adj) {
            return;
        }
        self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_warp(v.current, id, Some(&p), &adj));
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    fn fontwork_bench() -> (Bench, u32) {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        let id = b.app.with_slides(|v, _| {
            let i = v.current;
            let id = v.editor.as_mut().unwrap().insert_fontwork(i, &fontwork::GALLERY[1], "Arco", [100., 100., 300., 150.])?;
            v.sel = vec![id];
            Ok(id)
        });
        b.paint();
        (b, id.unwrap())
    }
    #[test]
    fn typing_shows_it_plain_and_leaving_bends_it_again() {
        let (mut b, id) = fontwork_bench();
        let figures = |b: &mut Bench| b.app.slides().unwrap().sheet.as_ref().map_or(0, |h| h.page.commands.iter().filter(|c| matches!(c, Command::Figure(_))).count());
        assert!(figures(&mut b) >= 4);
        let v = b.app.slides().unwrap();
        v.write_to(id, None, BodyPos::default());
        b.paint();
        assert_eq!(b.app.slides().unwrap().editor.as_ref().unwrap().flat(), Some(id));
        assert_eq!(figures(&mut b), 0);
        b.app.key(Key::Char('s'), Mods::default(), Some("s"));
        b.paint();
        // The show, the thumbnail and what is printed have it bent all the while.
        let app = &mut b.app;
        let Some(View::Slides(v)) = app.tabs.get_mut(app.current).map(|t| &mut t.view) else { panic!() };
        let shown = |v: &mut SlidesView, f: &mut Fonts| v.page(0, f).unwrap().commands.iter().filter(|c| matches!(c, Command::Figure(_))).count();
        assert!(shown(v, &mut app.fonts) >= 5);
        assert_eq!(v.editor.as_ref().unwrap().flat(), Some(id));
        b.app.slides().unwrap().leave_text();
        b.paint();
        let v = b.app.slides().unwrap();
        assert_eq!(v.editor.as_ref().unwrap().flat(), None);
        assert!(figures(&mut b) >= 5);
    }
    #[test]
    fn its_handle_changes_the_warp() {
        let (mut b, id) = fontwork_bench();
        let v = b.app.slides().unwrap();
        let (_, hs) = v.warp_handles().unwrap();
        let s = v.to_screen(v.shape(id), hs[0]);
        assert!(matches!(v.warp_grip(s.0, s.1), Some(Gesture::Warp { k: 0, .. })));
        let before = v.shape(id).and_then(|f| f.fontwork.clone()).unwrap();
        v.gesture = v.warp_grip(s.0, s.1).unwrap();
        // Down and to the left: the arch opens less.
        v.warp_drag(120., 250.);
        let mut o = vec![];
        v.warp_marks(&mut o);
        assert!(o.iter().any(|c| matches!(c, Command::Line { .. })));
        let Gesture::Warp { id, k, to } = std::mem::take(&mut v.gesture) else { panic!() };
        b.app.warp_release(id, k, to);
        b.paint();
        let after = b.app.slides().unwrap().shape(id).and_then(|f| f.fontwork.clone()).unwrap();
        assert_eq!(after.0, "textArchUp");
        assert_ne!(after.1, before.1);
        assert!(b.app.tabs[0].is_modified());
    }
}
