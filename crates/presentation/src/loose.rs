//! The text of a shape that is not in a slide, such as those over the cells of a sheet: it is laid
//! out here as in a slide, with the letters, the paragraphs and the margins that its XML says.
use crate::text::Inheritance;
use crate::{level_box, text_box, Batch, Cache, Engine, Look, Slide, TextPos};
use ooxml::theme::{Color, Theme};
use ooxml::xml::Node;
use ooxml::Package;
use render::{geometry, Command, Fonts};
use std::sync::Arc;

pub struct LooseText<'a> {
    /// Its `txBody`.
    pub body: &'a Node,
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
}

impl LooseText<'_> {
    /// Its text drawn in a shape that goes from 0, 0 to that width and that height, in points.
    pub fn draw(&self, (w, h): (f32, f32), fonts: &mut Fonts) -> Vec<Command> {
        let mut package = Package::new(&[]);
        let mut cache = Cache::default();
        let mut m = Engine::with_cache(&mut package, fonts, &mut cache, false);
        let latin = if self.major { "+mj-lt" } else { "+mn-lt" };
        let usual = format!("<lstStyle><defPPr><defRPr sz='{}'><latin typeface='{latin}'/></defRPr></defPPr></lstStyle>", (self.size * 100.).round() as i64);
        let usual = Node::read(usual.as_bytes()).unwrap_or_default();
        let own = self.body.child("lstStyle");
        let lists: Vec<&Node> = own.into_iter().chain([&usual]).collect();
        let inherits = Inheritance { lists, bodies: self.body.child("bodyPr").into_iter().collect(), color: self.color.map(|c| (own.is_some() as usize, c)), bold: None };
        let mut s = Slide {
            m: &mut m,
            theme: self.theme.clone(),
            styles: None,
            master: None,
            layout: None,
            rels: Arc::default(),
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
        let upright = self.upright && self.rotation != 0.;
        let place = if upright { level_box(place, TextPos { w, h, rotation: self.rotation, ..Default::default() }) } else { place };
        let mut o = Batch::default();
        s.text(self.body, &inherits, place, &mut o, true);
        let turn = if upright { 0. } else { self.rotation } + if self.over { 180. } else { 0. };
        if turn != 0. {
            o.rotate(w / 2., h / 2., turn);
        }
        o.cmds
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(body: &str, rotation: f32) -> Vec<Command> {
        let n = Node::read(format!("<xdr:txBody>{body}</xdr:txBody>").as_bytes()).unwrap();
        let t = LooseText { body: &n, geometry: None, color: Some(0x123456), major: false, size: 11., theme: &Theme::default(), background: 0xFFFFFF, rotation, upright: false, over: false };
        t.draw((200., 60.), &mut Fonts::default())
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
        let t = LooseText { body: &Node::default(), geometry: None, color: None, major: true, size: 11., theme: &Theme::default(), background: 0, rotation: 0., upright: true, over: true };
        t.draw((0., 0.), &mut Fonts::default());
    }
}
