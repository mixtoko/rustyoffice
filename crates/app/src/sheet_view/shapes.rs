//! Shapes over the sheet, with their outline and their text.
use super::*;
use render::geometry::{self, GeomPath};
use render::{Figure, Paint};
use ooxml::theme::Theme as OfficeTheme;
use presentation::loose::LooseText;
use super::shape_links::{self, SeenLink};
use super::spelling::SheetMisspellings;
use super::writing::own_words;
use crate::ui::text_moves;
use crate::word_view::spelling::wavy;
use ooxml::text_edit::BodyPos;
use spreadsheet::shapes::{Outline, Shape, Warp, Written};

pub(super) const PT: f32 = 96. / 72.;

pub fn outline(s: &Shape, w: f32, h: f32) -> Vec<GeomPath> {
    match &s.outline {
        Outline::Custom(n) => geometry::custom(n, w, h),
        Outline::Preset(n, v) => {
            let adjust = |k: &str| v.iter().find(|x| x.0 == k).map(|x| x.1);
            geometry::preset(n, &adjust, w, h).or_else(|| geometry::preset("rect", &|_| None, w, h)).unwrap_or_default()
        }
    }
}
/// The head of an arrow whose tip is `b`, coming from `a`.
fn head(a: (f32, f32), b: (f32, f32), size: f32) -> Vec<(f32, f32)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let n = dx.hypot(dy).max(0.01);
    let (ux, uy) = (dx / n * size, dy / n * size);
    vec![b, (b.0 - ux - uy * 0.5, b.1 - uy + ux * 0.5), (b.0 - ux + uy * 0.5, b.1 - uy - ux * 0.5)]
}

/// The text of a shape bent along its path.
fn bent(s: &Shape, k: &Warp, [x, y, w, h]: Rect, z: f32, f: &mut Fonts, o: &mut Vec<Command>) {
    use render::fontwork::{warp, Contours, Options, Run, MAX_CHARS, MAX_LINES};
    let (turn, lying) = s.letters();
    let (bw, bh) = if lying { (h, w) } else { (w, h) };
    let face = f.find(k.font.as_deref().unwrap_or("Carlito"), s.bold, s.italic);
    let lines: Vec<Vec<Run>> = s.text.split('\n').take(MAX_LINES).map(|t| t.char_indices().nth(MAX_CHARS).map_or(t, |x| &t[..x.0])).map(|t| vec![Run { shape: f.shape_text(&face, t), size: s.size * PT * z, style: 0 }]).collect();
    let align = [0., 0.5, 1.][s.across as usize];
    let Some(r) = warp(f, &k.preset, &k.adjust, bw, bh, &lines, Options { align, ..Default::default() }) else { return };
    let (sin, cos) = turn.to_radians().sin_cos();
    let at = |c: &Contours, (mx, my): (f32, f32)| -> Vec<(Vec<(f32, f32)>, bool)> {
        let place = |p: &(f32, f32)| {
            let (dx, dy) = (p.0 - bw / 2., p.1 - bh / 2.);
            (x + w / 2. + dx * cos - dy * sin + mx, y + h / 2. + dx * sin + dy * cos + my)
        };
        c.iter().map(|(v, closed)| (v.iter().map(place).collect(), *closed)).collect()
    };
    if let Some(q) = k.shadow {
        o.extend(r.letters.iter().map(|l| Command::Figure(Figure { contours: at(&l.1, (q.offset.0 * z, q.offset.1 * z)), fill: Some(Paint::Solid(q.color, q.alpha)), stroke: None }.into())));
    }
    let fill = k.fill.map(|(a, b)| {
        if a == b {
            return Paint::Solid(a, 1.);
        }
        let end = |d: f32| (x + w / 2. - d * sin, y + h / 2. + d * cos);
        Paint::Linear { a: end(-bh / 2.), b: end(bh / 2.), stops: vec![(0., a, 1.), (1., b, 1.)] }
    });
    let stroke = k.outline.map(|(color, t)| render::Stroke { thickness: (t * z).max(0.5), color, alpha: 1., dash: Dash::Solid, cap: Default::default(), join: Default::default() });
    if fill.is_some() || stroke.is_some() {
        o.extend(r.letters.iter().map(|l| Command::Figure(Figure { contours: at(&l.1, (0., 0.)), fill: fill.clone(), stroke }.into())));
    }
}

/// `spell`: to underline the words that are not in the dictionary, of a shape in that place.
#[allow(clippy::too_many_arguments)]
pub fn draw(s: &Shape, whole: Rect, z: f32, letters: &mut Letters, spell: Checked, theme: &OfficeTheme, f: &mut Fonts, o: &mut Vec<Command>) {
    let [x, y, w, h] = whole;
    let (cx, cy) = (w / 2., h / 2.);
    let (sin, cos) = s.rotation.to_radians().sin_cos();
    let place = |(mut px, mut py): (f32, f32)| {
        if s.flip.0 {
            px = w - px;
        }
        if s.flip.1 {
            py = h - py;
        }
        let (dx, dy) = (px - cx, py - cy);
        (x + cx + dx * cos - dy * sin, y + cy + dx * sin + dy * cos)
    };
    let thickness = (s.width * z).max(0.5);
    let dressed = letters.dressed(s, whole, z, theme, o);
    for p in if dressed { vec![] } else { outline(s, w, h) } {
        let shade = GeomPath { contours: vec![], curves: vec![], ..p };
        let contours: Vec<(Vec<(f32, f32)>, bool)> = p.contours.into_iter().map(|(v, closed)| (v.into_iter().map(place).collect(), closed)).collect();
        if let Some(c) = s.border.filter(|_| s.line) {
            if let Some((v, _)) = contours.first().filter(|c| c.0.len() > 1) {
                let size = (thickness * 4.).max(7. * z);
                let n = v.len();
                for (_, a, b) in [(s.heads.0, v[1], v[0]), (s.heads.1, v[n - 2], v[n - 1])].into_iter().filter(|h| h.0) {
                    o.push(Command::Polygon { points: head(a, b, size), color: c });
                }
            }
        }
        o.push(Command::Figure(
            Figure {
                contours,
                fill: s.fill.filter(|_| p.fill && !s.line).map(|c| Paint::Solid(shade.tint(c), 1.)),
                stroke: s.border.filter(|_| p.line).map(|color| render::Stroke { thickness, color, alpha: 1., dash: Dash::Solid, cap: Default::default(), join: s.join }),
            }
            .into(),
        ));
    }
    if s.text.is_empty() || s.line {
        return;
    }
    if let Some(w) = s.warp.as_ref().filter(|w| render::fontwork::is_warp(&w.preset)) {
        return bent(s, w, whole, z, f, o);
    }
    letters.draw(s, whole, z, spell, theme, f, o);
}

/// The text of a shape, to lay it out; `outline` is its `outline_node`.
pub(super) fn loose<'a>(s: &Shape, written: &'a Written, outline: Option<&'a ooxml::xml::Node>, theme: &'a OfficeTheme) -> LooseText<'a> {
    LooseText {
        body: &written.body,
        links: &written.links,
        geometry: outline,
        color: written.color,
        major: written.major,
        size: 11.,
        theme,
        background: s.background().unwrap_or(0xFFFFFF),
        rotation: s.rotation,
        upright: s.upright,
        over: s.flip.1,
        across: s.flip.0,
    }
}

fn is_cut(w: &Written) -> bool {
    w.body.child("bodyPr").and_then(|b| b.attr("vertOverflow")).is_some_and(|v| v == "clip" || v == "ellipsis")
}
/// Whether a shape has a text that goes on out of it when it does not fit.
pub(super) fn may_come_out(s: &Shape) -> bool {
    !s.text.is_empty() && !s.line && !s.warp.as_ref().is_some_and(|w| render::fontwork::is_warp(&w.preset)) && s.written.as_ref().is_some_and(|w| !is_cut(w))
}
/// The letters of a shape of that size, in points from its corner.
pub(super) fn letters_at(s: &Shape, size: (f32, f32), theme: &OfficeTheme, f: &mut Fonts) -> Option<Vec<Command>> {
    let written = s.text_written()?;
    Some(loose(s, &written, s.outline_node().as_deref(), theme).draw(size, f).0)
}

/// Most texts of shapes that are kept drawn.
const MAX_KEPT: usize = 2000;
/// What the text of a shape depends on: the text as it is in the file, its size and how it lies.
#[derive(PartialEq)]
struct Key {
    size: (f32, f32),
    rotation: f32,
    over: bool,
    across: bool,
    fill: Option<u32>,
}
/// Who checks the words of a shape, and where it is.
pub type Checked<'a> = Option<(&'a SheetMisspellings, InShape)>;
/// A word that is not in the dictionary: where it is, and the corners of its lines, in points.
struct Wrong {
    a: BodyPos,
    b: BodyPos,
    word: String,
    boxes: Vec<[(f32, f32); 4]>,
}
struct Kept {
    /// So that nothing else takes its place in memory.
    _text: Arc<Written>,
    key: Key,
    drawn: Vec<Command>,
    links: Vec<layout::PageLink>,
    /// With the version of the checker that said so; nothing if it has not been checked.
    wrong: Option<(u64, Vec<Wrong>)>,
}
struct Dressed {
    /// So that nothing else takes its place in memory.
    _look: Arc<ooxml::xml::Node>,
    key: ((f32, f32), f32, (bool, bool)),
    drawn: Vec<Command>,
}
/// The texts of the shapes already laid out, in points from the corner of their shape.
#[derive(Default)]
pub struct Letters {
    kept: HashMap<usize, Kept>,
    /// The shapes with more than a colour and a line, drawn in the same way.
    dressed: HashMap<usize, Dressed>,
    /// The links in view.
    pub links: Vec<SeenLink>,
}
/// The words of a text that are not in the dictionary. It is laid out again only if there is one.
fn wrong_words(spell: &SheetMisspellings, s: &Shape, w: &Written, size: (f32, f32), theme: &OfficeTheme, f: &mut Fonts) -> (u64, Vec<Wrong>) {
    let mut v = vec![];
    for (p, said) in ooxml::text_edit::said(&w.body).enumerate() {
        let Some(m) = spell.marks(&said.text) else { continue };
        v.extend(own_words(&m, &said).filter_map(|(a, b)| Some(Wrong { a: BodyPos { p, i: a }, b: BodyPos { p, i: b }, word: said.text.get(a..b)?.to_string(), boxes: vec![] })));
    }
    // What had no time, or no dictionary yet, is looked at again.
    let mut version = if spell.unfinished() { u64::MAX } else { spell.version() };
    if !v.is_empty() {
        if spell.is_late() {
            return (u64::MAX, vec![]);
        }
        let laid = loose(s, w, s.outline_node().as_deref(), theme).laid(size, f);
        for x in &mut v {
            x.boxes = text_moves::marks(&laid.view, x.a, x.b).into_iter().map(|[x, y, w, h]| [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].map(|p| laid.turned(p))).collect();
        }
        if spell.unfinished() {
            version = u64::MAX;
        }
    }
    (version, v)
}
/// Whether a point is in a box that may be turned.
pub fn in_corners(c: &[(f32, f32); 4], (x, y): (f32, f32)) -> bool {
    let part = |to: (f32, f32)| {
        let (ux, uy) = (to.0 - c[0].0, to.1 - c[0].1);
        ((x - c[0].0) * ux + (y - c[0].1) * uy) / (ux * ux + uy * uy).max(0.01)
    };
    (0. ..=1.).contains(&part(c[1])) && (0. ..=1.).contains(&part(c[3]))
}
impl Letters {
    pub fn clear(&mut self) {
        self.kept.clear();
        self.dressed.clear();
    }
    /// Draws a shape that has a gradient, dashes, a shadow or something seen through it. Whether it was one.
    fn dressed(&mut self, s: &Shape, [x, y, w, h]: Rect, z: f32, theme: &OfficeTheme, o: &mut Vec<Command>) -> bool {
        let Some(sp) = &s.look else { return false };
        let k = z * PT;
        let round = |v: f32| (v / k * 64.).round() / 64.;
        let key = ((round(w), round(h)), s.rotation, s.flip);
        let at = Arc::as_ptr(sp) as usize;
        if self.dressed.get(&at).is_none_or(|d| d.key != key) {
            let mut a = document::art::alone(sp, theme, (s.fill, s.border), s.picture.clone(), s.width / PT, s.join != ooxml::shapes::LineJoin::SHARP);
            a.flip = s.flip;
            if s.line {
                a.fill = None;
            }
            if let Some(l) = &mut a.line {
                l.join = s.join;
            }
            let drawn = layout::alone(&a, s.rotation, key.0.0, key.0.1);
            if self.dressed.len() >= MAX_KEPT {
                self.dressed.clear();
            }
            self.dressed.insert(at, Dressed { _look: sp.clone(), key, drawn });
        }
        o.extend(self.dressed.get(&at).into_iter().flat_map(|d| &d.drawn).map(|c| {
            let mut c = c.clone();
            grow(&mut c, k);
            render::translate(&mut c, x, y);
            c
        }));
        true
    }
    #[allow(clippy::too_many_arguments)]
    fn draw(&mut self, s: &Shape, [x, y, w, h]: Rect, z: f32, spell: Checked, theme: &OfficeTheme, f: &mut Fonts, o: &mut Vec<Command>) {
        let Some(written) = s.text_written() else { return };
        let k = z * PT;
        // The same at any zoom, and wherever it is scrolled to.
        let round = |v: f32| (v / k * 64.).round() / 64.;
        let key = Key { size: (round(w), round(h)), rotation: s.rotation, over: s.flip.1, across: s.flip.0, fill: s.background() };
        let at = Arc::as_ptr(&written) as usize;
        if self.kept.get(&at).is_none_or(|x| x.key != key) {
            let (v, links) = loose(s, &written, s.outline_node().as_deref(), theme).draw(key.size, f);
            if self.kept.len() >= MAX_KEPT {
                self.kept.clear();
            }
            self.kept.insert(at, Kept { _text: written.clone(), key, drawn: v, links, wrong: None });
        }
        let Some(kept) = self.kept.get_mut(&at) else { return };
        if let Some((spell, _)) = spell.filter(|x| kept.wrong.as_ref().is_none_or(|w| w.0 != x.0.version())) {
            kept.wrong = Some(wrong_words(spell, s, &written, kept.key.size, theme, f));
        }
        let v = &kept.drawn;
        let cut = is_cut(&written);
        if cut {
            // The clip cannot be turned: it is the box around.
            let (sin, cos) = s.rotation.to_radians().sin_cos();
            let (bw, bh) = (w * cos.abs() + h * sin.abs(), w * sin.abs() + h * cos.abs());
            o.push(Command::Clip { x: x + (w - bw) / 2., y: y + (h - bh) / 2., w: bw, h: bh });
        }
        o.extend(v.iter().map(|c| {
            let mut c = c.clone();
            grow(&mut c, k);
            render::translate(&mut c, x, y);
            c
        }));
        if let Some((spell, at)) = spell {
            self.links.extend(kept.links.iter().map(|l| shape_links::seen(l, &written, (x, y), k)));
            for m in kept.wrong.iter().flat_map(|w| &w.1) {
                for b in &m.boxes {
                    let c = b.map(|p| (x + p.0 * k, y + p.1 * k));
                    let (across, down) = ((c[1].0 - c[0].0, c[1].1 - c[0].1), (c[3].0 - c[0].0, c[3].1 - c[0].1));
                    let (long, tall) = (across.0.hypot(across.1), down.0.hypot(down.1));
                    if let Command::Polygon { mut points, color } = wavy(0., long, tall * 0.92, 1.) {
                        for p in &mut points {
                            let (a, d) = (p.0 / long.max(0.01), p.1 / tall.max(0.01));
                            *p = (c[0].0 + across.0 * a + down.0 * d, c[0].1 + across.1 * a + down.1 * d);
                        }
                        o.push(Command::Polygon { points, color });
                    }
                    spell.seen_in_shapes.borrow_mut().push((c, InShape { a: m.a, b: m.b, ..at }, m.word.clone()));
                }
            }
        }
        if cut {
            o.push(Command::EndClip);
        }
    }
}
/// Makes a command that many times as big, from the origin.
pub(super) fn grow(c: &mut Command, k: f32) {
    match c {
        Command::Rect { x, y, w, h, .. } | Command::Overlay { x, y, w, h, .. } | Command::Image { x, y, w, h, .. } | Command::Clip { x, y, w, h } => [x, y, w, h].into_iter().for_each(|v| *v *= k),
        Command::Text { x, y, size, .. } => [x, y, size].into_iter().for_each(|v| *v *= k),
        Command::Line { x0, y0, x1, y1, thickness, .. } => [x0, y0, x1, y1, thickness].into_iter().for_each(|v| *v *= k),
        Command::Polygon { points, .. } => points.iter_mut().for_each(|p| *p = (p.0 * k, p.1 * k)),
        Command::Figure(g) => {
            g.transform(&|p| (p.0 * k, p.1 * k));
            if let Some(s) = &mut g.stroke {
                s.thickness *= k;
            }
        }
        Command::EndClip | Command::ScreenOnly(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bent_letters_fill_their_shape() {
        let mut f = Fonts::default();
        let mut b = |rotation: f32| {
            let s = Shape { text: "Fontwork".into(), fill: None, border: None, rotation, warp: Some(Warp::new("textPlain")), ..Shape::new("rect") };
            let mut o = vec![];
            draw(&s, [100., 100., 200., 40.], 1., &mut Letters::default(), None, &OfficeTheme::default(), &mut f, &mut o);
            assert!(!o.iter().any(|q| matches!(q, Command::Text { .. })));
            let (mut a, mut z) = ((f32::MAX, f32::MAX), (0f32, 0f32));
            for q in &o {
                if let Command::Figure(g) = q {
                    for p in g.contours.iter().flat_map(|c| &c.0).filter(|_| g.fill.is_some()) {
                        (a, z) = ((a.0.min(p.0), a.1.min(p.1)), (z.0.max(p.0), z.1.max(p.1)));
                    }
                }
            }
            [a.0, a.1, z.0, z.1].map(|v| v.round() as i32)
        };
        let near = |a: [i32; 4], b: [i32; 4]| a.iter().zip(&b).all(|(a, b)| (a - b).abs() <= 4);
        let (level, up) = (b(0.), b(90.));
        assert!(near(level, [100, 100, 300, 140]), "{level:?}");
        assert!(near(up, [180, 20, 220, 220]), "{up:?}");
    }
    /// What is seen through a shape, its gradient and its dashes are drawn, at any zoom and turned.
    #[test]
    fn dressed_shapes() {
        let xml = "<xdr:sp xmlns:xdr=\"x\" xmlns:a=\"a\"><xdr:spPr><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>FILL<a:ln w=\"25400\"><a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill><a:prstDash val=\"dash\"/></a:ln></xdr:spPr></xdr:sp>";
        let read = |fill: &str| Shape::read(&ooxml::xml::Node::read(xml.replace("FILL", fill).as_bytes()).unwrap(), &OfficeTheme::default());
        let mut f = Fonts::default();
        let mut letters = Letters::default();
        let mut figures = |s: &Shape, z: f32| {
            let mut o = vec![];
            draw(s, [100., 100., 200., 40.], z, &mut letters, None, &OfficeTheme::default(), &mut f, &mut o);
            o.into_iter().filter_map(|c| if let Command::Figure(g) = c { Some(*g) } else { None }).collect::<Vec<_>>()
        };
        let clear = read("<a:solidFill><a:srgbClr val=\"0000FF\"><a:alpha val=\"30000\"/></a:srgbClr></a:solidFill>");
        for z in [1., 2.] {
            let v = figures(&clear, z);
            assert!(matches!(v[0].fill, Some(Paint::Solid(0xFF, a)) if (a - 0.3).abs() < 0.01), "{:?}", v[0]);
            let p = v[0].contours[0].0.iter().fold((f32::MIN, f32::MIN), |m, p| (m.0.max(p.0), m.1.max(p.1)));
            assert!((p.0 - 300.).abs() < 0.1 && (p.1 - 140.).abs() < 0.1, "{p:?}");
            let line = v[1].stroke.unwrap();
            assert!(line.dash != Dash::Solid && (line.thickness - 2. * PT * z).abs() < 0.01, "{line:?}");
        }
        let two = "<a:gradFill><a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"FF0000\"/></a:gs><a:gs pos=\"100000\"><a:srgbClr val=\"0000FF\"/></a:gs></a:gsLst><a:lin ang=\"0\"/></a:gradFill>";
        assert!(matches!(&figures(&read(two), 1.)[0].fill, Some(Paint::Linear { a, b, .. }) if (a.0 - 100.).abs() < 0.1 && (b.0 - 300.).abs() < 0.1));
        // A plain one is as it was.
        assert!(matches!(figures(&Shape::new("rect"), 1.)[0].fill, Some(Paint::Solid(_, a)) if a == 1.));
    }
    #[test]
    fn letters_turn_with_their_shape() {
        let mut f = Fonts::default();
        let mut text = |s: &Shape| {
            let mut o = vec![];
            draw(s, [100., 100., 200., 40.], 1., &mut Letters::default(), None, &OfficeTheme::default(), &mut f, &mut o);
            o.iter().find_map(|q| if let Command::Text { x, y, rotation, .. } = q { Some((*x, *y, *rotation)) } else { None }).unwrap()
        };
        let mut s = Shape { text: "Turned".into(), ..Shape::new("rect") };
        let (x, y, r) = text(&s);
        assert!(r == 0. && x > 100. && y > 100. && y < 140.);
        // Upside down they start at the other side of the middle.
        s.rotation = 180.;
        let u = text(&s);
        assert!((u.0 + x - 400.).abs() < 0.1 && (u.1 + y - 240.).abs() < 0.1 && u.2 == 180., "{u:?}");
        // To the right, they go down.
        s.rotation = 90.;
        let t = text(&s);
        assert!(t.2 == 270. && (t.1 - 120. - (x - 200.)).abs() < 0.1, "{t:?}");
        s.upright = true;
        assert_eq!(text(&s).2, 0.);
        (s.rotation, s.upright, s.turn) = (0., false, 270.);
        assert_eq!(text(&s).2, 90.);
    }
}
