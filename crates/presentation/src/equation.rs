//! The equations in the text of a shape (`a14:m`): what they say and how they are laid out in a line.
use document::equations::{self, omml, Drawn, Elem, Equation, Row};
use ooxml::math_run;
use ooxml::text_edit::{self, BodyPos};
use ooxml::tree::Elem as XmlElem;
use ooxml::xml::Node;
use render::fonts::Glyph;
use render::{Face, Fonts, Shape};
use std::sync::Arc;

/// An equation in a line, with what it is for the cursor.
pub(crate) struct Placed {
    pub drawn: Arc<Drawn>,
    /// What it says in a line of plain text.
    pub said: String,
    pub begin: usize,
    pub end: usize,
}
impl Placed {
    /// What takes its place among the letters: a single one, as wide as it is, that says all it says.
    pub fn letter(&self, face: &Arc<Face>, size: f32) -> Arc<Shape> {
        let width = self.drawn.width / size.max(0.01);
        Arc::new(Shape { text: self.said.as_str().into(), faces: vec![face.clone()], glyphs: vec![Glyph { id: 0, x: 0., y: 0., advance: width, byte: 0, face: 0 }], width, rtl: false, look: Default::default() })
    }
    /// How far its line goes over and under the base: at least what letters of that size do.
    pub fn height(&self, size: f32) -> (f32, f32) {
        (self.drawn.height.max(size * 0.8), self.drawn.depth.max(size * 0.25))
    }
}

/// The equation of an `a14:m`. Several, one under another, are the lines of a single one.
pub fn read(m: &Node) -> Equation {
    let display = m.child("oMathPara");
    let mut all: Vec<Equation> = display.unwrap_or(m).all_items("oMath").map(omml::read).collect();
    let mut e = match all.len() {
        0 | 1 => all.pop().unwrap_or_else(|| Equation::fresh(vec![], false)),
        _ => Equation::fresh(vec![Elem::Equations(all.into_iter().map(|e| e.root).collect())], false),
    };
    (e.block, e.half_points) = (display.is_some(), None);
    e
}
/// What it says, in one line.
pub fn said(e: &Equation) -> String {
    e.said()
}
/// A paragraph with what its equations say, and where each of them is.
#[derive(Default)]
pub(crate) struct Told {
    pub text: String,
    /// Where each begins and ends here, and its place in the logical text.
    equations: Vec<(usize, usize, usize)>,
}
impl Told {
    pub fn of(p: &XmlElem) -> Told {
        let mut o = Told { text: text_edit::logical(p), equations: vec![] };
        if !o.text.contains(math_run::MARK) {
            return o;
        }
        let logical = std::mem::take(&mut o.text);
        let mut at = 0;
        for r in p.elems() {
            let next = at + text_edit::child_len(r);
            if let Some(m) = math_run::of_elem(r) {
                let begin = o.text.len();
                o.text += &said(&read(&m.to_node()));
                o.equations.push((begin, o.text.len(), at));
            } else {
                o.text += logical.get(at..next).unwrap_or_default();
            }
            at = next;
        }
        o
    }
    /// A range of what is told in the logical text, and whether some of it is of an equation: then
    /// it takes the whole of it.
    pub fn place(&self, a: usize, b: usize) -> (usize, usize, bool) {
        let mut touched = false;
        let n = math_run::MARK.len_utf8();
        let mut one = |x: usize, end: bool| {
            let k = self.equations.partition_point(|e| e.1 <= x);
            // How much longer what is before is told.
            let before = k.checked_sub(1).map_or(0, |k| self.equations[k].1 as isize - (self.equations[k].2 + n) as isize);
            match self.equations.get(k) {
                Some(e) if x > e.0 => {
                    touched = true;
                    e.2 + if end { n } else { 0 }
                }
                _ => (x as isize - before) as usize,
            }
        };
        let (from, until) = (one(a, false), one(b, true));
        touched |= self.equations.iter().any(|e| a < e.1 && e.0 < b);
        (from, until, touched)
    }
}
impl Told {
    /// Those that are whole between two places of what is told: their place in the logical text and what they say.
    pub fn inside(&self, a: usize, b: usize) -> impl Iterator<Item = (usize, &str)> {
        self.equations.iter().filter(move |e| a <= e.0 && e.1 <= b).take(200).map(|e| (e.2, &self.text[e.0..e.1]))
    }
    /// Where a place of the logical text is told.
    pub fn shown_at(&self, i: usize) -> usize {
        let n = math_run::MARK.len_utf8();
        self.equations.iter().take_while(|e| e.2 < i).last().map_or(i, |e| e.1 + i - (e.2 + n))
    }
}
/// A paragraph that has been read with what its equations say, and where two places of its logical text are.
pub fn told_paragraph(p: &Node, places: [usize; 2]) -> (String, [usize; 2]) {
    let logical = text_edit::said_of(p).text;
    if !logical.contains(math_run::MARK) {
        return (logical, places);
    }
    let mut all = p.children.iter().filter_map(math_run::of_node);
    let mut o = String::new();
    let mut now = places;
    for (i, c) in logical.char_indices() {
        let before = o.len();
        match c {
            math_run::MARK => o += &all.next().map(|m| said(&read(m))).unwrap_or_default(),
            c => o.push(c),
        }
        let more = o.len() - before - c.len_utf8().min(o.len() - before);
        for (n, at) in now.iter_mut().zip(places) {
            *n += if at > i { more } else { 0 };
        }
    }
    (o, now)
}
/// The text between two places, for who reads it.
pub fn told(tx: &XmlElem, from: BodyPos, until: BodyPos) -> String {
    let s = text_edit::text_between(tx, from, until);
    if !s.contains(math_run::MARK) {
        return s;
    }
    let (from, until) = if from <= until { (from, until) } else { (until, from) };
    let mut all = vec![];
    for (k, p) in tx.elems().filter(|e| e.is("p")).enumerate().skip(from.p).take(until.p + 1 - from.p) {
        let mut at = 0;
        for r in p.elems() {
            if let Some(m) = math_run::of_elem(r).filter(|_| (k > from.p || at >= from.i) && (k < until.p || at < until.i)) {
                all.push(said(&read(&m.to_node())));
            }
            at += text_edit::child_len(r);
        }
    }
    let mut all = all.into_iter();
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            math_run::MARK => o += &all.next().unwrap_or_default(),
            c => o.push(c),
        }
    }
    o
}
pub(crate) fn place(e: &Equation, size: f32, color: render::Color, begin: usize, f: &mut Fonts) -> Placed {
    Placed { drawn: equations::layout(e, size, color, f), said: said(e), begin, end: begin + math_run::MARK.len_utf8() }
}
/// How the only equation of a paragraph is aligned (0 left, 1 centre, 2 right): on its own, whatever the
/// paragraph says.
pub(crate) fn alignment(p: &Node) -> Option<u8> {
    let mut found = None;
    for r in &p.children {
        match &*r.name {
            "pPr" | "endParaRPr" => {}
            "r" if r.child("t").is_none_or(|t| t.text.trim().is_empty()) => {}
            _ => {
                let m = math_run::of_node(r)?.child("oMathPara")?;
                if found.is_some() {
                    return None;
                }
                found = Some(match m.child("oMathParaPr").and_then(|q| q.child("jc")).and_then(|j| j.attr("val")) {
                    Some("left") => 0,
                    Some("right") => 2,
                    _ => 1,
                });
            }
        }
    }
    found
}

/// The LibreOffice Math syntax of an equation, for its editor, and back.
pub fn write_syntax(e: &Equation) -> String {
    equations::syntax::write(&e.root)
}
pub fn read_syntax(s: &str) -> Row {
    equations::syntax::read(s)
}
