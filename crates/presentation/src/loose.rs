//! The text of a shape that is not in a slide, such as those over the cells of a sheet: it is laid
//! out here as in a slide, with the letters, the paragraphs and the margins that its XML says.
use crate::text::{own_turn, Inheritance};
use crate::{level_box, text_box, Batch, Cache, Engine, Look, Slide, TextPos, TextView};
use ooxml::theme::{Color, Theme};
use ooxml::xml::Node;
use ooxml::{Package, Relationship};
use layout::PageLink;
use render::{geometry, Command, Fonts};
use std::sync::Arc;

pub struct LooseText<'a> {
    /// Its `txBody`.
    pub body: &'a Node,
    /// Where its links lead, by the number they have in it.
    pub links: &'a [(String, Arc<str>)],
    /// Its `prstGeom` or `custGeom`, for the part of it where the text goes.
    pub geometry: Option<&'a Node>,
    /// What the style of the shape says of its letters: their colour, and if they are those of the headings.
    pub color: Option<Color>,
    pub major: bool,
    /// Size in points of the letters that do not say it.
    pub size: f32,
    pub theme: &'a Theme,
    /// Colour underneath.
    pub background: Color,
    /// Clockwise, in degrees.
    pub rotation: f32,
    /// Its text stays level when it turns, or is upside down because it was turned over.
    pub upright: bool,
    pub over: bool,
    /// Turned over sideways: the letters are the same, on the other side.
    pub across: bool,
}

impl LooseText<'_> {
    /// Its text drawn in a shape that goes from 0, 0 to that width and that height, in points, and its links.
    pub fn draw(&self, size: (f32, f32), fonts: &mut Fonts) -> (Vec<Command>, Vec<PageLink>) {
        let l = self.lay(size, fonts, false);
        (l.commands, l.links)
    }
    /// The same to write in it, with the places of its letters.
    pub fn laid(&self, size: (f32, f32), fonts: &mut Fonts) -> Laid {
        self.lay(size, fonts, true)
    }
    fn lay(&self, (w, h): (f32, f32), fonts: &mut Fonts, edit: bool) -> Laid {
        let mut package = Package::new(&[]);
        let mut cache = Cache::default();
        let mut m = Engine::with_cache(&mut package, fonts, &mut cache, edit);
        let latin = if self.major { "+mj-lt" } else { "+mn-lt" };
        let usual = format!("<lstStyle><defPPr><defRPr sz='{}'><latin typeface='{latin}'/></defRPr></defPPr></lstStyle>", (self.size * 100.).round() as i64);
        let usual = Node::read(usual.as_bytes()).unwrap_or_default();
        let own = self.body.child("lstStyle");
        let lists: Vec<&Node> = own.into_iter().chain([&usual]).collect();
        let inherits = Inheritance { lists, bodies: self.body.child("bodyPr").into_iter().collect(), color: self.color.map(|c| (own.is_some() as usize, c)), bold: None, over: false };
        let rels = Arc::new(self.links.iter().map(|(id, to)| (id.clone(), Relationship { kind: "hyperlink".into(), target: to.to_string(), external: true })).collect());
        let mut s = Slide {
            m: &mut m,
            theme: self.theme.clone(),
            styles: None,
            master: None,
            layout: None,
            rels,
            number: 1,
            background: self.background,
            shapes: vec![],
            last: None,
            look: Look::default(),
            group_fill: None,
            page_fill: None,
            cells: vec![],
        };
        let whole = [0., 0., w, h];
        let place = match self.geometry.filter(|g| g.is("custGeom")).and_then(|g| geometry::custom_text_area(g, w, h)) {
            Some([l, t, r, b]) => [l, t, r - l, b - t],
            None => text_box(self.geometry, whole),
        };
        // `over` turns it all, which takes it to the other side as well.
        let place = if self.across != self.over { [w - place[0] - place[2], place[1], place[2], place[3]] } else { place };
        let upright = self.upright && self.rotation != 0.;
        let place = if upright { level_box(place, TextPos { w, h, rotation: self.rotation, ..Default::default() }) } else { place };
        let mut o = Batch::default();
        s.text(self.body, &inherits, place, &mut o, true);
        let turn = if upright { 0. } else { self.rotation } + if self.over { 180. } else { 0. };
        if turn != 0. {
            o.rotate(w / 2., h / 2., turn);
        }
        let own = own_turn(&inherits.bodies);
        let view = TextView { bbox: place, checkpoints: o.checkpoints, paragraphs: o.pars, ..Default::default() };
        Laid { commands: o.cmds, links: o.links, view, turns: [(own, (place[0] + place[2] / 2., place[1] + place[3] / 2.)), (turn, (w / 2., h / 2.))] }
    }
}
/// A text laid out in its shape.
pub struct Laid {
    pub commands: Vec<Command>,
    /// As they are seen.
    pub links: Vec<PageLink>,
    /// Before turning it.
    pub view: TextView,
    /// The degrees it is turned and around where: in its shape, and with it.
    turns: [(f32, (f32, f32)); 2],
}
fn turned(p: (f32, f32), degrees: f32, c: (f32, f32)) -> (f32, f32) {
    if degrees == 0. {
        return p;
    }
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (dx, dy) = (p.0 - c.0, p.1 - c.1);
    (c.0 + dx * cos - dy * sin, c.1 + dx * sin + dy * cos)
}
impl Laid {
    /// Where a point of `view` is seen.
    pub fn turned(&self, p: (f32, f32)) -> (f32, f32) {
        self.turns.iter().fold(p, |p, t| turned(p, t.0, t.1))
    }
    /// The point of `view` that is seen at that one.
    pub fn unturned(&self, p: (f32, f32)) -> (f32, f32) {
        self.turns.iter().rev().fold(p, |p, t| turned(p, -t.0, t.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(body: &str, rotation: f32) -> Vec<Command> {
        let n = Node::read(format!("<xdr:txBody>{body}</xdr:txBody>").as_bytes()).unwrap();
        let t = LooseText { body: &n, links: &[], geometry: None, color: Some(0x123456), major: false, size: 11., theme: &Theme::default(), background: 0xFFFFFF, rotation, upright: false, over: false, across: false };
        t.draw((200., 60.), &mut Fonts::default()).0
    }
    fn letters(v: &[Command]) -> Vec<(String, f32, u32, f32)> {
        v.iter().filter_map(|c| if let Command::Text { shape, size, color, x, .. } = c { Some((shape.text.trim().to_string(), *size, *color, *x)) } else { None }).collect()
    }

    #[test]
    fn each_run_and_each_paragraph_has_its_own_look() {
        let v = draw(
            "<a:bodyPr lIns='0' rIns='0'/><a:lstStyle/><a:p><a:r><a:rPr sz='2000' u='sng'><a:solidFill><a:srgbClr val='FF0000'/></a:solidFill></a:rPr><a:t>Big</a:t></a:r><a:r><a:t> usual</a:t></a:r></a:p><a:p><a:pPr algn='r'/><a:r><a:rPr strike='sngStrike'/><a:t>End</a:t></a:r></a:p>",
            0.,
        );
        let l = letters(&v);
        let find = |s: &str| l.iter().find(|x| x.0 == s).unwrap_or_else(|| panic!("{l:?}")).clone();
        assert_eq!((find("Big").1, find("Big").2, find("Big").3), (20., 0xFF0000, 0.));
        assert_eq!((find("usual").1, find("usual").2), (11., 0x123456));
        assert!(find("End").3 > 150.);
        assert_eq!(v.iter().filter(|c| matches!(c, Command::Line { .. })).count(), 2);
    }
    /// The text of a right triangle is on the side where it is wide, also turned over.
    #[test]
    fn on_the_side_of_its_shape() {
        let n = Node::read(b"<a:txBody><a:bodyPr lIns='0' tIns='0' rIns='0' bIns='0'/><a:p><a:r><a:t>Ab</a:t></a:r></a:p></a:txBody>").unwrap();
        let g = Node::read(b"<a:prstGeom prst='rtTriangle'><a:avLst/></a:prstGeom>").unwrap();
        let at = |across, over| {
            let t = LooseText { body: &n, links: &[], geometry: Some(&g), color: None, major: false, size: 11., theme: &Theme::default(), background: 0xFFFFFF, rotation: 0., upright: false, over, across };
            letters(&t.draw((120., 120.), &mut Fonts::default()).0)[0].3
        };
        assert!((at(false, false) - 10.).abs() < 1. && (at(true, false) - 50.).abs() < 1., "{} {}", at(false, false), at(true, false));
        // Upside down it begins at the right of the same place.
        assert!((at(false, true) - 70.).abs() < 1. && (at(true, true) - 110.).abs() < 1., "{} {}", at(false, true), at(true, true));
    }
    #[test]
    fn turned_with_its_lines() {
        let body = "<a:bodyPr/><a:p><a:r><a:rPr u='sng'/><a:t>Down</a:t></a:r></a:p>";
        let v = draw(body, 90.);
        assert!(v.iter().any(|c| matches!(c, Command::Text { rotation, .. } if *rotation == 270.)));
        assert!(v.iter().any(|c| matches!(c, Command::Line { x0, x1, y0, y1, .. } if (x0 - x1).abs() < 0.01 && y1 > y0)));
    }
    #[test]
    fn broken_bodies() {
        for b in ["", "<a:p/>", "<a:bodyPr numCol='99999' lIns='1e99' vert='x' rot='nan'/><a:p><a:pPr marL='-1e30' lvl='77'/><a:r/></a:p>", "<a:bodyPr><a:normAutofit fontScale='0'/></a:bodyPr><a:p><a:r><a:rPr sz='-5'/><a:t>x</a:t></a:r></a:p>"] {
            draw(b, 33.);
        }
        let t = LooseText { body: &Node::default(), links: &[], geometry: None, color: None, major: true, size: 11., theme: &Theme::default(), background: 0, rotation: 0., upright: true, over: true, across: true };
        t.draw((0., 0.), &mut Fonts::default());
    }
}
