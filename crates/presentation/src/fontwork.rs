//! Fontwork shapes: text bent along a text warp (`a:prstTxWarp` in the text's `bodyPr`), painted
//! with the fill, outline and shadow of its runs.
use crate::along::Curved;
use crate::shadow::Shadow;
use crate::{Batch, Slide};
use ooxml::xml::Node;
use render::fontwork::{self, Options, Run};
use render::geometry::GeomPath;
use render::{Color, Command, Figure, Paint, Shape, Stroke};
use std::sync::Arc;

/// A piece of a fontwork line: shaped, with its size and colour, from paragraph `para` and the
/// child `run` of that paragraph.
pub(crate) struct Piece {
    pub shape: Arc<Shape>,
    pub size: f32,
    pub color: Color,
    pub para: usize,
    pub run: u32,
}

/// Preset and adjust values of a text warp.
pub type Warp = (String, Vec<(String, f64)>);

/// The warp of a `prstTxWarp` element, if it bends the text.
pub fn read(w: &Node) -> Option<Warp> {
    let prst = w.attr("prst").filter(|p| fontwork::is_warp(p))?;
    let adj = w
        .child("avLst")
        .into_iter()
        .flat_map(|l| l.all_items("gd"))
        .take(8)
        .filter_map(|g| {
            let v = g.attr("fmla")?.strip_prefix("val ")?.trim().parse::<f64>().ok().filter(|v| v.is_finite())?;
            Some((g.attr("name")?.to_string(), v))
        })
        .collect();
    Some((prst.to_string(), adj))
}
/// The warp of the first of these `bodyPr` that says one.
pub(crate) fn of_bodies(bodies: &[&Node]) -> Option<Warp> {
    bodies.iter().find_map(|b| b.child("prstTxWarp")).and_then(read)
}
/// The warp of a shape of the tree (`p:sp`).
pub fn of_shape(s: &Node) -> Option<Warp> {
    s.path(&["txBody", "bodyPr", "prstTxWarp"]).and_then(read)
}

/// Whether LibreOffice stretches the text of this shape to fill it, which goes along with the shape as it
/// was in ODF (`odf::slides::frame`), and the text still fits itself.
pub(crate) fn is_stretched(s: &Node) -> bool {
    let body = s.path(&["txBody", "bodyPr"]).filter(|b| b.child("normAutofit").is_some() && matches!(b.attr("vert"), None | Some("horz")));
    body.is_some()
        && crate::layers::odf_ext(s).and_then(|e| e.attr("frame")).is_some_and(|v| v.split(';').any(|v| matches!(v, "draw:fit-to-size=true" | "draw:fit-to-size=all")))
        // All of it, or as it is.
        && s.child("txBody").is_some_and(|t| t.all_items("p").count() <= fontwork::MAX_LINES && t.all_items("p").flat_map(|p| p.children.iter()).filter_map(|r| r.child("t")).map(|t| t.text.len()).sum::<usize>() < fontwork::MAX_CHARS)
}

/// How the letters of one run are painted.
#[derive(Clone)]
struct Look {
    fill: Option<Paint>,
    stroke: Option<Stroke>,
    shadow: Option<Shadow>,
}

impl Slide<'_, '_> {
    /// Draws the text of `tx` bent by `warp` in the box `[x, y, w, h]`. `shadow` is the shape's,
    /// for letters without one of their own when the shape has no fill or line.
    /// With `curved`, along those paths instead. `says`: what LibreOffice does and the warp does not say.
    pub(crate) fn fontwork(&mut self, tx: &Node, h: &crate::text::Inheritance, warp: &Warp, [x, y, w, hh]: [f32; 4], shadow: Option<Shadow>, curved: Option<(&Curved, Option<Stroke>)>, says: &str, o: &mut Batch) {
        let told = |v: &str| says.split(';').any(|p| p == v);
        let (lines, align) = self.fontwork_lines(tx, h);
        let whole = (told("scale=shape") || told("scale=path")).then(|| told("scale=path"));
        let align = match whole {
            Some(_) if told("side=center") => 0.5,
            Some(_) if told("side=right") => 1.,
            Some(_) => 0.,
            None => align,
        };
        let paragraphs: Vec<&Node> = tx.all_items("p").collect();
        let rels = self.rels.clone();
        let mut keys: Vec<(usize, u32, Color)> = vec![];
        let mut looks: Vec<Look> = vec![];
        let mut runs: Vec<Vec<Run>> = vec![];
        for l in &lines {
            let mut v = vec![];
            for p in l {
                let k = (p.para, p.run, p.color);
                let style = match keys.iter().position(|q| *q == k) {
                    Some(i) => i,
                    None => {
                        let rpr = paragraphs.get(p.para).and_then(|q| q.children.get(p.run as usize)).and_then(|r| r.child("rPr").or_else(|| r.is("endParaRPr").then_some(r)));
                        let fill = match rpr.and_then(|r| self.fill(r, None, [x, y, w, hh], &rels)) {
                            Some(f) => f,
                            None => Some(Paint::Solid(p.color, 1.)),
                        };
                        let stroke = rpr.and_then(|r| r.child("ln")).and_then(|l| self.stroke(&[l], None));
                        let own = rpr.filter(|r| r.child("effectLst").is_some()).and_then(|r| self.shadow(&[r], &Node::default(), 0.));
                        keys.push(k);
                        looks.push(Look { fill, stroke, shadow: own.or(shadow) });
                        keys.len() - 1
                    }
                };
                v.push(Run { shape: p.shape.clone(), size: p.size, style: style as u16 });
            }
            runs.push(v);
        }
        let begin = o.cmds.len();
        let along = curved.map(|c| Arc::new(fontwork::along(self.m.fonts, &c.0.paths, &runs, c.0.how)));
        let (x, y) = if along.is_some() { (0., 0.) } else { (x, y) };
        let Some(bent) = along.or_else(|| fontwork::warp(self.m.fonts, &warp.0, &warp.1, w, hh, &runs, Options { align, same_heights: told("same=true"), whole })) else { return };
        let moved = |c: &fontwork::Contours| -> Vec<(Vec<(f32, f32)>, bool)> { c.iter().map(|(v, closed)| (v.iter().map(|p| (p.0 + x, p.1 + y)).collect(), *closed)).collect() };
        // Shadows first, all of them under every letter.
        for (k, look) in looks.iter().enumerate() {
            let Some(s) = look.shadow else { continue };
            let v: Vec<GeomPath> = bent.letters.iter().filter(|l| l.0 as usize == k).map(|l| GeomPath { contours: moved(&l.1), fill: true, line: true, curves: vec![], shade: 0. }).collect();
            if !v.is_empty() {
                s.draw(&v, look.fill.is_some(), look.stroke, 0., &mut self.m.effects, &mut o.cmds);
            }
        }
        if let Some((c, _)) = curved {
            for (_, letter) in bent.letters.iter().filter(|l| l.0 == fontwork::CAST) {
                o.cmds.push(Command::Figure(Box::new(Figure { contours: letter.clone(), fill: Some(Paint::Solid(c.shadow.0, c.shadow.1)), stroke: None })));
            }
        }
        for (k, letter) in &bent.letters {
            let Some(look) = looks.get(*k as usize) else { continue };
            if look.fill.is_none() && look.stroke.is_none() {
                continue;
            }
            o.cmds.push(Command::Figure(Box::new(Figure { contours: moved(letter), fill: look.fill.clone(), stroke: curved.and_then(|c| c.1).or(look.stroke) })));
        }
        // Found by search and read aloud, though not where each letter is.
        let n = lines.len().max(1) as f32;
        let [x, y, _, hh] = if curved.is_some() { crate::figures_box(&o.cmds[begin..]).unwrap_or([x, y, w, hh]) } else { [x, y, w, hh] };
        for (i, l) in lines.iter().enumerate() {
            let mut px = x;
            for (j, p) in l.iter().enumerate() {
                let following = if j + 1 < l.len() { layout::After::Nothing } else { layout::After::Paragraph };
                let wd = p.shape.width * p.size;
                o.texts.push(layout::PageText { x: px, y: y + hh * i as f32 / n, w: wd, h: hh / n, size: p.size, shape: p.shape.clone(), following, source: layout::SourcePos { lang: document::lang::NO_PROOFING, ..Default::default() }, turn: 0, angle: layout::Angle::NONE });
                px += wd;
            }
        }
    }
}
