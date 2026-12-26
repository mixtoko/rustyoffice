//! Insert > shape or text box in RustyImpress: it is drawn with the mouse where it goes, as in
//! PowerPoint; a click leaves one of a usual size and Enter puts it in the middle.
use super::extra::OpX;
use super::more::Mode;
use super::stroke::Herr;
use super::*;

/// The text box, among the numbers of `SHAPES`.
pub(in crate::ui) const TEXT_BOX: u8 = u8::MAX;

/// The menu's order to draw a shape.
pub(super) fn draw(k: u8) -> Action {
    Action::Impress(Op::Extra(OpX::Place(k)))
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::ui) enum Shape {
    /// Of the menu: its place in `SHAPES`, or `TEXT_BOX`.
    Basic(u8),
    /// Of the library: group and place in it.
    Library(u8, u8),
    /// An area to redact.
    Mark,
}
impl Shape {
    /// The drawing tool that shows it while it is being drawn.
    pub(super) fn tool(self) -> Herr {
        if self == Shape::Mark {
            return Herr::Rect;
        }
        let Shape::Basic(k) = self else { return Herr::Shape };
        match SHAPES.get(k as usize).map(|s| s.1) {
            None => Herr::Text,
            Some("line") => Herr::Line,
            Some("straightConnector1") => Herr::Arrow,
            Some("ellipse") => Herr::Ellipse,
            Some(_) => Herr::Shape,
        }
    }
    fn centred(self) -> Op {
        match self {
            Shape::Basic(k) if k != TEXT_BOX => Op::Shape(k),
            _ => Op::TextBox,
        }
    }
}

impl App {
    /// The next drag on the slide draws this shape.
    pub(super) fn start_placing(&mut self, k: Shape) -> Option<WindowCommand> {
        if self.outside_master(k.centred()) {
            return None;
        }
        if let Err(e) = self.prepare_slides() {
            self.notify(e);
            return None;
        }
        let v = self.slides()?;
        if !matches!(v.extra.mode, Mode::Normal | Mode::Master) {
            self.put_centred(k);
            return None;
        }
        v.leave_text();
        v.sel.clear();
        v.extra.pens.marker = None;
        v.extra.place = Some(k);
        self.notify("Arrastra en la diapositiva para dibujarla, o pulsa Intro para ponerla en el centro");
        None
    }
    fn put_centred(&mut self, k: Shape) {
        match k {
            Shape::Basic(_) => drop(self.impress_op(k.centred())),
            Shape::Library(g, k) => self.insert_library_shape(g, k),
            Shape::Mark => {}
        }
    }
    /// Enter puts it in the middle and Esc drops it. Says whether the key was used.
    pub(super) fn placing_key(&mut self, k: Key) -> bool {
        if !matches!(k, Key::Enter | Key::Esc) {
            return false;
        }
        let Some(shape) = self.slides().and_then(|v| v.extra.place.take()) else { return false };
        self.slides().expect("slides").gesture = Gesture::Nothing;
        self.tabs[self.current].note = None;
        if k == Key::Enter {
            self.put_centred(shape);
        }
        true
    }
    /// The mouse was released: the shape goes from one point to the other.
    pub(super) fn place_shape(&mut self, k: Shape, from: (f32, f32), until: (f32, f32)) {
        self.tabs[self.current].note = None;
        if k == Shape::Mark {
            return self.place_mark(from, until);
        }
        let Some(v) = self.slides() else { return };
        let herr = k.tool();
        let short = (until.0 - from.0).hypot(until.1 - from.1) * v.position.k.max(0.01) < 4.;
        let (from, until) = match herr {
            _ if !short => v.created(from, until),
            Herr::Line | Herr::Arrow => (from, (from.0 + 100., from.1)),
            Herr::Text => (from, (from.0 + 200., from.1 + 30.)),
            _ => (from, (from.0 + 100., from.1 + 70.)),
        };
        let bbox = [from.0.min(until.0), from.1.min(until.1), (until.0 - from.0).abs().max(1.), (until.1 - from.1).abs().max(1.)];
        let (mut a, mut b, mut joins) = (from, until, [None, None]);
        if herr == Herr::Arrow {
            // Stuck to the shapes it starts and ends at.
            if let Some((u, q)) = v.union_at(from, None) {
                (joins[0], a) = (Some(u), q);
            }
            if let Some((u, q)) = v.union_at(until, None).filter(|x| Some(x.0.shape) != joins[0].map(|u| u.shape)) {
                (joins[1], b) = (Some(u), q);
            }
        }
        self.with_slides(|v, f| {
            let i = v.current;
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let id = match herr {
                Herr::Text => e.insert_text_box(i, bbox)?,
                Herr::Line => e.insert_line(i, a, b, ["none", "none"], joins)?,
                Herr::Arrow => e.insert_line(i, a, b, ["none", "triangle"], joins)?,
                _ => match k {
                    Shape::Basic(k) => e.insert_shape(i, k as usize, bbox)?,
                    Shape::Library(g, k) => {
                        let (name, geometry) = super::stroke::draw_shapes::entry(g, k).ok_or("no se puede editar")?;
                        e.insert_geometry(i, crate::lang::tr(name), geometry, bbox)?
                    }
                    Shape::Mark => return Ok(()),
                },
            };
            v.sel = vec![id];
            if herr == Herr::Text {
                v.ensure(f);
                // The body of the new box is known when it is drawn.
                let body = v.shape(id).and_then(|s| s.text.as_ref()).map_or(0, |t| t.body);
                v.text = Some(InText { shape: id, body, cur: BodyPos::default(), anchor: BodyPos::default(), pending: vec![], x: None });
            }
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    fn deck() -> Bench {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        b.app.slides().unwrap().sel.clear();
        b
    }
    /// Drags on the slide, in its points.
    fn drag(b: &mut Bench, from: (f32, f32), until: (f32, f32)) {
        let s = b.app.slides().unwrap().position;
        let p = |q: (f32, f32)| (s.ox + q.0 * s.k, s.oy + q.1 * s.k);
        let (a, z) = (p(from), p(until));
        b.app.move_to(a.0, a.1);
        b.app.press(a.0, a.1, Mods::default(), 1);
        b.app.move_to(z.0, z.1);
        b.app.release(z.0, z.1);
        b.paint();
    }
    fn chosen(b: &mut Bench) -> [f32; 4] {
        let v = b.app.slides().unwrap();
        assert_eq!(v.sel.len(), 1);
        v.shape(v.sel[0]).unwrap().bbox
    }

    #[test]
    fn a_shape_goes_where_it_is_drawn() {
        let mut b = deck();
        b.app.make(draw(0));
        drag(&mut b, (300., 200.), (100., 80.));
        let c = chosen(&mut b);
        assert!((c[0] - 100.).abs() < 6. && (c[1] - 80.).abs() < 6. && (c[2] - 200.).abs() < 9. && (c[3] - 120.).abs() < 9., "{c:?}");
        // Only one: the next drag chooses.
        assert!(b.app.slides().unwrap().tool().is_none());
        // And one of the library.
        b.app.start_placing(Shape::Library(1, 0));
        drag(&mut b, (50., 50.), (150., 150.));
        let c = chosen(&mut b);
        assert!((c[0] - 50.).abs() < 6. && (c[2] - 100.).abs() < 9., "{c:?}");
        // Without dragging, one of a usual size there.
        b.app.make(draw(2));
        drag(&mut b, (400., 300.), (400., 300.));
        let c = chosen(&mut b);
        assert!((c[0] - 400.).abs() < 6. && c[2] == 100., "{c:?}");
    }

    /// The band of a company goes where it is drawn in its master too.
    #[test]
    fn in_a_master_it_is_drawn_too() {
        let mut b = deck();
        b.app.make(Action::Impress(Op::Mode(2)));
        b.paint();
        assert!(b.app.slides().unwrap().in_master());
        b.app.make(draw(3));
        drag(&mut b, (0., 300.), (400., 320.));
        let c = chosen(&mut b);
        assert!(c[0].abs() < 6. && (c[1] - 300.).abs() < 6. && (c[2] - 400.).abs() < 9., "{c:?}");
    }
    #[test]
    fn enter_centres_it_and_esc_drops_it() {
        let mut b = deck();
        let n = b.app.slides().unwrap().shapes().len();
        b.app.make(draw(0));
        b.key(Key::Esc, false);
        b.paint();
        assert!(b.app.slides().unwrap().tool().is_none() && b.app.slides().unwrap().shapes().len() == n);
        b.app.make(draw(0));
        b.key(Key::Enter, false);
        b.paint();
        let (w, _) = b.app.slides().unwrap().sizes();
        let c = chosen(&mut b);
        assert!((c[0] + c[2] / 2. - w / 2.).abs() < 1.);
    }

    #[test]
    fn a_text_box_is_typed_in_at_once() {
        let mut b = deck();
        b.app.make(draw(TEXT_BOX));
        drag(&mut b, (50., 40.), (300., 90.));
        b.app.key(Key::Char('h'), Mods::default(), Some("h"));
        b.paint();
        let v = b.app.slides().unwrap();
        let (t, i) = (v.text.clone().unwrap(), v.current);
        assert_eq!(v.editor.as_mut().unwrap().lines_of(i, t.body).unwrap(), ["h"]);
    }
}
