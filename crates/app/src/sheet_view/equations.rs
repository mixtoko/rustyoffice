//! The equations in the shapes of a sheet: which one there is at a place, putting and changing them in the text
//! that is being written, and the picture of their shape for the programs that do not know them.
use super::shapes::{self, loose, Letters, PT};
use super::writing::Writing;
use super::*;
use document::equations::{Equation, Row};
use ooxml::math_run::MARK;
use ooxml::text_edit::{self as text, BodyPos, TextFormat};
use ooxml::tree::Tree;
use presentation::edit::{change_in, equation_in, insert_in};
use spreadsheet::equations::{Painting, Picture};
use spreadsheet::shapes::{Place, Shape, Written};

/// What a box leaves around its text when it does not say it, in points.
const AROUND: (f32, f32) = (14.4, 7.2);
/// Largest side of a new box, in pixels.
const MOST: f32 = 4000.;

/// For the shapes with equations that are saved.
pub fn paint_for_others() {
    spreadsheet::equations::paint_with(painting);
}
fn painting() -> Painting {
    let (mut fonts, mut painter) = (Fonts::default(), render::Painter::default());
    Box::new(move |s, (w, h), theme| {
        let mut cmds = vec![];
        shapes::draw(s, [0., 0., w, h], 1., &mut Letters::default(), None, theme, &mut fonts, &mut cmds);
        render::for_paper(&mut cmds);
        let png = render::clear::png(&cmds, [0., 0., w, h], &mut painter)?;
        let body = &s.text_written()?.body;
        let said: Vec<String> = body.all_items("p").map(|p| presentation::equation::told_paragraph(p, [0; 2]).0).collect();
        Some(Picture { png, said: said.join("\n") })
    })
}

impl Writing {
    /// The one at a place of its text.
    pub fn equation_at(&self, at: BodyPos) -> Option<Equation> {
        equation_in(self.body(), at)
    }
    /// The only thing that is chosen or, with `alone`, that there is.
    pub fn chosen_equation(&self, alone: bool) -> Option<BodyPos> {
        let (a, b) = self.range();
        if a.p == b.p && b.i == a.i + MARK.len_utf8() {
            return self.equation_at(a).map(|_| a);
        }
        let v = presentation::equation::all_of(self.body());
        let letters: usize = text::lengths(self.body()).sum();
        v.first().filter(|_| alone && letters == MARK.len_utf8()).map(|x| x.0)
    }
    pub fn put_equation(&mut self, f: &Row) {
        let (a, b) = self.range();
        let format = std::mem::take(&mut self.pending);
        self.act(false, |t, x, p| insert_in(t, x, a, b, f, &format, p));
    }
    /// With nothing in it, it goes.
    pub fn change_equation(&mut self, at: BodyPos, f: &Row) {
        let Some(old) = self.equation_at(at) else { return };
        let after = BodyPos { i: at.i + MARK.len_utf8(), ..at };
        if f.is_empty() {
            self.act(false, |t, x, p| text::delete(t, x, at, after, p));
        } else if old.root != *f {
            self.act(false, |t, x, p| change_in(t, x, at, f, p));
        }
    }
}
/// Puts those of a text that has just been pasted: where each one goes, how many letters are there now, and its
/// look. `end` is given back where it is then.
pub(super) fn put_pasted(t: &mut Tree, x: &mut ooxml::tree::Elem, v: &[Pasted], mut end: BodyPos, p: &str) -> BodyPos {
    for (at, long, f, format) in v.iter().rev() {
        insert_in(t, x, *at, BodyPos { i: at.i + long, ..*at }, f, format, p);
        if end.p == at.p {
            end.i = (end.i + MARK.len_utf8()).saturating_sub(*long);
        }
    }
    end
}
pub type Pasted = (BodyPos, usize, Row, Vec<TextFormat>);

/// A box with nothing but an equation, its text and its size in pixels.
pub fn boxed(f: &Row, theme: &ooxml::theme::Theme, fonts: &mut Fonts) -> Option<(Shape, Tree, (f64, f64))> {
    let s = Shape { fill: None, border: None, across: Place::Middle, down: Place::Middle, ..Shape::new("rect") };
    let mut t = spreadsheet::equations::body_of(&s);
    let mut x = t.root.clone();
    let pre = text::pre(&x);
    if let Some(b) = x.child_mut("bodyPr") {
        b.set_attr("wrap", "none");
        // Where the letters are wider than here, all of it is seen.
        b.remove_attr("vertOverflow");
        b.remove_attr("horzOverflow");
    }
    let zero = BodyPos::default();
    insert_in(&mut t, &mut x, zero, zero, f, &[], &pre);
    t.root = x;
    let w = Written { body: t.root.to_node(), links: vec![], color: None, major: false };
    let v = loose(&s, &w, None, theme).laid((400., 300.), fonts).view;
    let wide = v.checkpoints.iter().map(|c| c.shape.width * c.size).fold(0., f32::max);
    let top = v.checkpoints.iter().map(|c| c.y).fold(f32::MAX, f32::min);
    let end = v.checkpoints.iter().map(|c| c.y + c.h).fold(f32::MIN, f32::max);
    if !(wide.is_finite() && (end - top).is_finite()) {
        return None;
    }
    let side = |v: f32, around: f32| f64::from(((v + around) * PT).clamp(20., MOST)).ceil();
    Some((s, t, (side(wide + 1., AROUND.0), side(end - top, AROUND.1))))
}
