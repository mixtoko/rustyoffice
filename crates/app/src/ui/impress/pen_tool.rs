//! Drawing by hand on a slide or a page: a pencil, and a marker that over a text leaves its letters
//! highlighted, as over a paper, and anywhere else a see-through line. They stay in the hand until Esc.
use ooxml::light_sort::LightSort as _;
use presentation::edit::InkStroke;
use super::at_hand::{at_hand, AtHand};
use super::*;

/// Colours, for the two of them.
pub(in crate::ui) const COLORS: [(&str, u32); 8] = [("Negro", 0x000000), ("Rojo", 0xE03131), ("Azul", 0x1C6DD0), ("Verde", 0x2F9E44), ("Amarillo", 0xFFFF00), ("Verde claro", 0x92FF60), ("Rosa", 0xFFA0E0), ("Naranja", 0xFFC000)];
/// Thickness, in points.
pub(in crate::ui) const PENCIL: f32 = 2.;
pub(in crate::ui) const MARKER: f32 = 14.;
/// What is seen through a line of the marker.
pub(in crate::ui) const OPACITY: f32 = 0.4;

/// The one in the hand, and the colour of each.
#[derive(Clone, Copy, Debug)]
pub(in crate::ui) struct Pens {
    pub marker: Option<bool>,
    colors: [u8; 2],
}
impl Default for Pens {
    fn default() -> Pens {
        Pens { marker: None, colors: [0, 4] }
    }
}
impl Pens {
    fn color(&self) -> u32 {
        COLORS[self.colors[self.marker.unwrap_or(false) as usize] as usize % COLORS.len()].1
    }
}

/// A stretch of a text: its shape, its body and from where to where.
type Stretch = (u32, u32, BodyPos, BodyPos);

impl SlidesView {
    /// The height at which the line of text there is, if there is one or the point is by its edge.
    fn line_at(&self, (x, y): (f32, f32)) -> Option<f32> {
        let far = |h: &presentation::Checkpoint| (h.y - y).max(y - h.y - h.h).max(0.);
        let in_text = |t: &presentation::TextView| {
            let line = |h: &&presentation::Checkpoint| far(h) <= 2. && !h.log.trim().is_empty();
            let near = t.checkpoints.iter().filter(line).min_by(|a, b| far(a).total_cmp(&far(b)))?;
            let ends = t.checkpoints.iter().filter(line).fold((f32::MAX, f32::MIN), |m, h| (m.0.min(h.x), m.1.max(h.x + h.shape.width * h.size)));
            (x >= ends.0 - 8. && x <= ends.1 + 8.).then(|| (far(near), if far(near) > 0. { near.y + near.h / 2. } else { y }))
        };
        self.shapes().iter().filter(|f| f.text_rotation() == 0.).filter_map(|f| in_text(f.text.as_ref()?)).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }
    fn written_at(&self, p: (f32, f32)) -> bool {
        self.line_at(p).is_some()
    }
    /// What the marker goes over from one point to the other: of the texts under it, from the letter where it
    /// starts to the one where it ends.
    fn under_marker(&self, from: (f32, f32), until: (f32, f32)) -> Vec<Stretch> {
        // A line is rarely drawn straight: within half a line of text it is the same one.
        let (a, b) = if (from.1 - until.1).abs() < MARKER * 0.8 {
            // Drawn along the edge of a line it is that line, not the gap between two.
            let y = self.line_at(from).unwrap_or(from.1);
            ((from.0.min(until.0), y), (from.0.max(until.0), y))
        } else if from.1 < until.1 {
            (from, until)
        } else {
            (until, from)
        };
        let (left, right) = (a.0.min(b.0), a.0.max(b.0));
        let mut v = vec![];
        for f in self.shapes().iter().filter(|f| f.text_rotation() == 0.) {
            let Some(t) = &f.text else { continue };
            let lines = t.checkpoints.iter().filter(|h| !h.log.is_empty() && h.y + h.h >= a.1 && h.y <= b.1);
            let Some((top, bottom, x0, x1)) = lines.fold(None, |m: Option<(f32, f32, f32, f32)>, h| {
                let w = h.x + h.shape.width * h.size;
                Some(m.map_or((h.y, h.y + h.h, h.x, w), |m| (m.0.min(h.y), m.1.max(h.y + h.h), m.2.min(h.x), m.3.max(w))))
            }) else { continue };
            if x1 < left || x0 > right {
                continue;
            }
            // A text between the first line and the last goes whole.
            let begin = if top <= a.1 { a } else { (f32::MIN, top + 0.1) };
            let end = if bottom >= b.1 { b } else { (f32::MAX, bottom - 0.1) };
            let (p, q) = (text_moves::pos_at(t, begin), text_moves::pos_at(t, end));
            if p < q {
                v.push((f.id, t.body, p, q));
            }
        }
        v
    }
    /// The line while it is being drawn, as it will be.
    pub(super) fn pen_layer(&self, o: &mut Vec<Command>) {
        let (Some(marker), Gesture::Freehand { points }) = (self.extra.pens.marker, &self.gesture) else { return };
        let (Some(first), Some(last)) = (points.first(), points.last()) else { return };
        let s = self.position;
        let at = |p: (f32, f32)| (s.ox + p.0 * s.k, s.oy + p.1 * s.k);
        let color = self.extra.pens.color();
        if marker && self.written_at(*first) {
            for (id, body, p, q) in self.under_marker(*first, *last) {
                let Some(t) = self.tv_of(id, body) else { continue };
                for [x, y, w, h] in text_moves::marks(t, p, q) {
                    let (x, y) = at((x, y));
                    o.push(Command::Overlay { x, y, w: w * s.k, h: h * s.k, color, alpha: OPACITY });
                }
            }
            return;
        }
        let (width, alpha) = if marker { (MARKER, OPACITY) } else { (PENCIL, 1.) };
        o.push(Command::Figure(Box::new(render::Figure { contours: vec![(points.iter().map(|p| at(*p)).collect(), false)], fill: None, stroke: Some(render::Stroke { color, thickness: width * s.k, alpha, dash: render::Dash::Solid, cap: render::LineCap::Round, join: render::LineJoin::Round }) })));
    }
}

impl App {
    /// Takes the pencil or the marker, or leaves it if it was the one in the hand.
    pub(super) fn hold_pen(&mut self, marker: bool) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let Some(v) = self.slides() else { return };
        v.leave_text();
        v.sel.clear();
        v.extra.place = None;
        if let Some(d) = &mut v.drawing {
            d.herr = Default::default();
        }
        let now = Some(marker).filter(|m| v.extra.pens.marker != Some(*m));
        v.extra.pens.marker = now;
        match now {
            Some(true) => self.notify("Arrastra sobre el texto para resaltarlo, o en cualquier otro sitio. Esc lo deja"),
            Some(false) => self.notify("Arrastra para dibujar. Esc lo deja"),
            None => self.tabs[self.current].note = None,
        }
    }
    pub(super) fn pen_colors(&mut self, (x, y): (f32, f32)) {
        let Some(v) = self.slides() else { return };
        let pens = v.extra.pens;
        let now = pens.colors[pens.marker.unwrap_or(false) as usize] as usize;
        let v = COLORS.iter().enumerate().map(|(k, c)| op(format!("{}{}", if k == now { "✓ " } else { bar::NO_MARK }, crate::lang::tr(c.0)), "", at_hand(AtHand::PenColor(k as u8)))).collect();
        self.open_menu(x, y, v);
    }
    pub(super) fn pen_color(&mut self, k: u8) {
        let Some(v) = self.slides() else { return };
        let which = v.extra.pens.marker.unwrap_or(false);
        v.extra.pens.colors[which as usize] = k.min(COLORS.len() as u8 - 1);
        if v.extra.pens.marker.is_none() {
            self.hold_pen(which);
        }
    }
    /// The mouse was released.
    pub(super) fn finish_stroke(&mut self, points: &[(f32, f32)]) {
        let Some(v) = self.slides() else { return };
        let (Some(marker), Some(first), Some(last)) = (v.extra.pens.marker, points.first(), points.last()) else { return };
        let color = v.extra.pens.color();
        if marker && v.written_at(*first) {
            let v = v.under_marker(*first, *last);
            return self.highlight(&v, color);
        }
        if marker && points.len() < 2 {
            return;
        }
        let k = v.position.k.max(0.01);
        let mut points = stroke::simplify(points, 0.6 / k);
        // The marker draws straight what is meant to be so.
        let (low, high) = points.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
        if marker && high - low < MARKER * 0.6 && (first.0 - last.0).abs() > MARKER {
            let y = (low + high) / 2.;
            points = vec![(first.0, y), (last.0, y)];
        }
        let ink = InkStroke { points, color, width: if marker { MARKER } else { PENCIL }, opacity: if marker { OPACITY } else { 1. } };
        self.with_slides(|v, _| {
            let i = v.current;
            v.editor.as_mut().ok_or("no se puede editar")?.insert_ink(&[(i, vec![ink])])
        });
    }
    /// Highlights those letters, or takes it away if they all had it.
    fn highlight(&mut self, over: &[Stretch], color: u32) {
        let Some(v) = self.slides().filter(|_| !over.is_empty()) else { return };
        let all = over.iter().all(|(id, body, p, q)| {
            let Some(t) = v.tv_of(*id, *body) else { return false };
            t.checkpoints.iter().filter(|h| (h.para, h.end) > (p.p, p.i) && (h.para, h.begin) < (q.p, q.i)).all(|h| h.letter.fill == Some(color))
        });
        let format = [TextFormat::Highlight(Some(color).filter(|_| !all))];
        let mut ids: Vec<u32> = over.iter().map(|x| x.0).collect();
        ids.light_sort();
        ids.dedup();
        self.with_slides(|v, f| {
            let i = v.current;
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            e.at_once(|e| over.iter().try_for_each(|(id, body, p, q)| e.format_values(i, *id, *body, *p, *q, &format).map(drop)))?;
            v.relayout_all(&ids, f);
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    fn drag(b: &mut Bench, path: &[(f32, f32)]) {
        let s = b.app.slides().unwrap().position;
        let at = |q: (f32, f32)| (s.ox + q.0 * s.k, s.oy + q.1 * s.k);
        let (x, y) = at(path[0]);
        b.app.move_to(x, y);
        b.app.press(x, y, Mods::default(), 1);
        for p in path {
            let (x, y) = at(*p);
            b.app.move_to(x, y);
        }
        b.paint();
        let (x, y) = at(*path.last().unwrap());
        b.app.release(x, y);
        b.paint();
    }
    fn deck() -> (Bench, u32) {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        b.app.with_slides(|v, f| {
            let e = v.editor.as_mut().unwrap();
            let id = e.insert_text_box(0, [100., 400., 300., 30.])?;
            v.ensure(f);
            let body = v.shape(id).unwrap().text.as_ref().unwrap().body;
            let e = v.editor.as_mut().unwrap();
            e.write(0, id, body, BodyPos::default(), BodyPos::default(), "one two three", &[])?;
            v.sel = vec![id];
            Ok(())
        });
        b.paint();
        let id = b.app.slides().unwrap().sel[0];
        (b, id)
    }
    fn marked(b: &mut Bench, id: u32) -> String {
        let v = b.app.slides().unwrap();
        let t = v.shape(id).unwrap().text.clone().unwrap();
        t.checkpoints.iter().filter(|h| h.letter.fill.is_some()).map(|h| h.log.clone()).collect()
    }

    #[test]
    fn the_marker_highlights_the_letters_it_goes_over() {
        let (mut b, id) = deck();
        let t = b.app.slides().unwrap().shape(id).unwrap().text.clone().unwrap();
        let h = &t.checkpoints[0];
        let (y, w) = (h.y + h.h / 2., t.checkpoints.iter().map(|h| h.shape.width * h.size).sum::<f32>());
        let n = b.app.slides().unwrap().shapes().len();
        b.app.make(at_hand(AtHand::Pen(1)));
        assert_eq!(b.app.at_hand_state(AtHand::Pen(1)).0, Some(true));
        // Back to front, and not quite straight.
        drag(&mut b, &[(h.x + w + 3., y + 2.), (h.x + w / 2., y - 3.), (h.x - 2., y)]);
        assert_eq!(marked(&mut b, id), "one two three");
        assert_eq!(b.app.slides().unwrap().shapes().len(), n, "no line is added");
        // Again takes it away, and both are one step.
        drag(&mut b, &[(h.x - 2., y), (h.x + w + 3., y)]);
        assert_eq!(marked(&mut b, id), "");
        b.app.make(Action::Undo);
        assert_eq!(marked(&mut b, id), "one two three");
        b.app.make(Action::Undo);
        assert_eq!(marked(&mut b, id), "");
        // Drawn just under the letters, as when underlining, it is that line too.
        let under = h.y + h.h + 1.5;
        drag(&mut b, &[(h.x - 2., under), (h.x + w + 3., under)]);
        assert_eq!(marked(&mut b, id), "one two three");
    }
    #[test]
    fn lines_where_there_is_no_text() {
        let (mut b, _) = deck();
        let n = b.app.slides().unwrap().shapes().len();
        b.app.make(at_hand(AtHand::Pen(1)));
        drag(&mut b, &[(20., 20.), (50., 22.), (90., 19.)]);
        b.app.make(at_hand(AtHand::Pen(0)));
        b.app.make(at_hand(AtHand::PenColor(1)));
        drag(&mut b, &[(20., 60.), (50., 90.), (90., 60.)]);
        let v = b.app.slides().unwrap();
        let s = v.shapes();
        assert_eq!(s.len(), n + 2, "the pencil stays in the hand");
        assert!(s[n].bbox[3] < 1.5, "straight: {:?}", s[n].bbox);
        assert!(s[n + 1].bbox[3] > 25.);
        assert!(b.app.drawing_key(Key::Esc) && b.app.slides().unwrap().tool().is_none());
    }
}
