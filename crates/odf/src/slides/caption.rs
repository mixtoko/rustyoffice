//! The oldest captions of ODF: a box, and a line that LibreOffice traces to the point that it is about.
//! Here they are the callouts of OOXML that look the same; what the line is made from goes along, and
//! is written back while the callout is still the one it gives.
use super::dom::El;
use super::extras::{CAPTION, FRAME, TIPS};
use super::model::*;
use super::read_odp::length;
use super::write_odp::cm;
use std::fmt::Write;

const TYPES: [&str; 3] = ["straight-line", "angled-line", "angled-connector-line"];
const SIDES: [&str; 3] = ["horizontal", "vertical", "auto"];
/// No line is longer than this many times the box.
const FAR: f64 = 20.;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Caption {
    /// Which of `TYPES` and of `SIDES`.
    kind: usize,
    side: usize,
    /// Where on that side: hundredths of a percent of it, or a length.
    share: bool,
    escape: Emu,
    /// Between the box and its line.
    gap: Emu,
    /// The bend is halfway, or `reach` from the box.
    fit: bool,
    reach: Emu,
    radius: Emu,
}
impl Caption {
    fn read<'a>(prop: impl Fn(&str) -> Option<&'a str>, e: &El) -> Caption {
        let one = |k: &str, of: &[&str], usual: usize| prop(k).and_then(|v| of.iter().position(|t| *t == v)).unwrap_or(usual);
        let long = |v: Option<&str>| v.and_then(length).unwrap_or(0).clamp(-MOST, MOST);
        let escape = prop("draw:caption-escape").unwrap_or("50%");
        let share = escape.trim().strip_suffix('%').map(|v| v.trim().parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(50.));
        Caption {
            kind: one("draw:caption-type", &TYPES, 2),
            side: one("draw:caption-escape-direction", &SIDES, 0),
            share: share.is_some(),
            escape: share.map_or_else(|| long(Some(escape)), |v| (v.clamp(-1000., 1000.) * 100.).round() as Emu),
            gap: long(prop("draw:caption-gap")),
            fit: prop("draw:caption-fit-line-length") != Some("false"),
            reach: long(prop("draw:caption-line-length")),
            radius: long(e.attr("draw:corner-radius")).max(0),
        }
    }
    fn written(&self) -> String {
        format!("{} {} {} {} {} {} {} {}", self.kind, self.side, self.share as u8, self.escape, self.gap, self.fit as u8, self.reach, self.radius)
    }
    fn parse(v: &str) -> Option<Caption> {
        let v: Vec<Emu> = v.split(' ').map(|v| v.parse().ok().filter(|v: &Emu| v.abs() <= MOST)).collect::<Option<_>>()?;
        let [kind @ 0..=2, side @ 0..=2, share, escape, gap, fit, reach, radius] = v[..] else { return None };
        Some(Caption { kind: kind as usize, side: side as usize, share: share != 0, escape, gap, fit: fit != 0, reach, radius: radius.max(0) })
    }
    /// The callout that a box of this size has, with its line to `tip`, from its corner.
    fn callout(&self, (w, h): (f64, f64), tip: (f64, f64)) -> Kind {
        let at = |side: f64| if self.share { side * self.escape as f64 / 10_000. } else { self.escape as f64 };
        let gap = self.gap as f64;
        // Which side it leaves from, and from where. A straight line runs along the edge it is said to leave.
        let across = (if tip.0 + gap < w + gap - tip.0 { -gap } else { w + gap }, at(h));
        let along = (at(w), if tip.1 + gap < h + gap - tip.1 { -gap } else { h + gap });
        let far = |p: (f64, f64)| (p.0 - tip.0).powi(2) + (p.1 - tip.1).powi(2);
        let sideways = match self.side {
            2 => (far(along) < far(across)) == (self.kind == 0),
            s => (s == 0) != (self.kind == 0),
        };
        let from = if sideways { across } else { along };
        let bend = |tip: f64, from: f64, side: f64| {
            if self.fit {
                (tip + from) / 2.
            } else if from > side / 2. {
                from + self.reach as f64
            } else {
                from - self.reach as f64
            }
        };
        let mut line = vec![from];
        let tip = match (self.kind, sideways) {
            (0, true) => (from.0, tip.1),
            (0, false) => (tip.0, from.1),
            _ => tip,
        };
        if self.kind == 2 {
            line.push(if sideways { (bend(tip.0, from.0, w), from.1) } else { (from.0, bend(tip.1, from.1, h)) });
        }
        line.push(tip);
        let part = |v: f64, side: f64| ((v / side).clamp(-FAR, FAR) * 100_000.).round() as i64;
        let aj = line.iter().flat_map(|p| [part(p.1, h), part(p.0, w)]).enumerate().map(|(i, v)| (format!("adj{}", i + 1), v)).collect();
        Kind::Geom { prst: format!("borderCallout{}", line.len() - 1), aj }
    }
}
const MOST: Emu = 25_400_000;

fn size(f: &Shape) -> (f64, f64) {
    (f.bbox.w.max(1) as f64, f.bbox.h.max(1) as f64)
}
/// The other way round: in ODF the line starts at the tip, and here at the box.
fn turn_line(f: &mut Shape) {
    if let Some(l) = &mut f.line {
        std::mem::swap(&mut l.begin, &mut l.end);
        l.heads.swap(0, 1);
    }
    if let Some((_, v)) = f.extras.iter_mut().find(|e| e.0 == TIPS) {
        if let [line, a, b] = v.split(';').collect::<Vec<_>>()[..] {
            *v = format!("{line};{b};{a}");
        }
    }
}
/// Makes `f` the caption that `e` is, if it says where it points.
pub(super) fn from_odf<'a>(f: &mut Shape, e: &El, prop: impl Fn(&str) -> Option<&'a str>) {
    let tip = |k: &str| e.attr(k).and_then(length).map(|v| v as f64);
    let (Some(x), Some(y)) = (tip("draw:caption-point-x"), tip("draw:caption-point-y")) else { return };
    let c = Caption::read(prop, e);
    f.kind = c.callout(size(f), (x, y));
    f.extras.push((CAPTION.into(), c.written()));
    turn_line(f);
}
/// The attributes of the element, if `f` is still the caption that was read.
pub(super) fn to_odf(f: &Shape) -> Option<String> {
    let c = Caption::parse(super::extras::get(&f.extras, CAPTION)?)?;
    let Kind::Geom { prst, aj } = &f.kind else { return None };
    let (y, x) = match &aj[..] {
        [.., y, x] => (y.1 as f64 / 100_000., x.1 as f64 / 100_000.),
        _ => return None,
    };
    let (w, h) = size(f);
    let same = matches!(c.callout((w, h), (x * w, y * h)), Kind::Geom { prst: p, aj: a } if p == *prst && a.len() == aj.len() && a.iter().zip(aj).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 200));
    let text = f.text.as_ref().is_some_and(|t| t.turn != 0. || t.upright || t.warp.is_some());
    if !same || text || f.bbox.rot != 0. || f.bbox.fh || f.bbox.fv {
        return None;
    }
    let mut o = format!(" draw:caption-point-x=\"{}\" draw:caption-point-y=\"{}\"", cm((x * w).round() as Emu), cm((y * h).round() as Emu));
    if c.radius > 0 {
        let _ = write!(o, " draw:corner-radius=\"{}\"", cm(c.radius));
    }
    Some(o)
}
/// What goes in its style, whose arrowheads are turned round.
pub(super) fn style(g: &mut String, f: &Shape) {
    let Some(c) = super::extras::get(&f.extras, CAPTION).and_then(Caption::parse) else { return };
    *g = g.replace("draw:marker-start", "\0").replace("draw:marker-end", "draw:marker-start").replace('\0', "draw:marker-end");
    // As high as its text, unless it said something else, and never less than it was.
    if g.contains(" fo:min-height=") && !super::extras::get(&f.extras, FRAME).is_some_and(|v| v.contains("auto-grow-height")) {
        super::letters::put(g, "draw:auto-grow-height", "true");
    }
    let _ = write!(g, " draw:caption-type=\"{}\" draw:caption-escape-direction=\"{}\"", TYPES[c.kind], SIDES[c.side]);
    let _ = if c.share { write!(g, " draw:caption-escape=\"{}%\"", c.escape as f64 / 100.) } else { write!(g, " draw:caption-escape=\"{}\"", cm(c.escape)) };
    let _ = write!(g, " draw:caption-gap=\"{}\" draw:caption-fit-line-length=\"{}\" draw:caption-line-length=\"{}\"", cm(c.gap), c.fit, cm(c.reach));
}
