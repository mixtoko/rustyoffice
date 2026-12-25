//! The formula as a tree. It closely follows OMML, which is what Word stores; MathML and
//! LibreOffice Math syntax are translated to and from this.
use std::hash::{DefaultHasher, Hash, Hasher};

/// Sequence of elements: what goes in an argument (`m:e`, `m:num`, …).
pub type Row = Vec<Elem>;

/// Letter style of a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Char {
    /// Single letters italic and the rest upright, as Word does.
    #[default]
    Auto,
    Upright,
    Italic,
    Bold,
    BoldItalic,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Family {
    #[default]
    Roman,
    Script,
    Fraktur,
    DoubleStruck,
    SansSerif,
    Fixed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Style {
    pub letter: Char,
    pub family: Family,
    /// Ordinary text inside the formula (`m:nor`, `"texto"`).
    pub normal: bool,
}
impl Style {
    pub const UPRIGHT: Style = Style { letter: Char::Upright, family: Family::Roman, normal: false };
    pub const TEXT: Style = Style { letter: Char::Upright, family: Family::Roman, normal: true };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum FracKind {
    #[default]
    Bar,
    /// a⁄b with the numerator at the top left.
    Skewed,
    /// a/b inline.
    Linear,
    /// One above the other, without a bar (binomials).
    NoBar,
}
/// Where the limits of a sum or integral go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Limits {
    /// Above and below in display formulas, to the side in inline ones.
    #[default]
    Below,
    Side,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Elem {
    Text(String, Style),
    Frac { num: Row, den: Row, kind: FracKind },
    /// Subscript and superscript on the right.
    Indices { base: Row, sub: Option<Row>, sup: Option<Row> },
    /// Subscript and superscript on the left.
    Previous { base: Row, sub: Row, sup: Row },
    Root { degree: Option<Row>, base: Row },
    /// Sum, product, integral…: the operator, its limits and what it spans.
    Nary { op: char, sub: Option<Row>, sup: Option<Row>, base: Row, limits: Limits, grows: bool },
    /// Parentheses and the like. Empty string: no delimiter on that side.
    Delim { opener: String, closes: String, sep: String, parts: Vec<Row>, grows: bool },
    Matrix(Vec<Vec<Row>>),
    /// Equations stacked one above the other, aligned at the `&`.
    Equations(Vec<Row>),
    Function { name: Row, arg: Row },
    Accent { chr: char, base: Row },
    /// Bar above or below.
    Bar { top: bool, base: Row },
    /// Brace or symbol that stretches across the width of the base (`m:groupChr`).
    Brace { chr: char, top: bool, base: Row },
    /// Something small centred below or above (`lim` with `n→∞`).
    Limit { base: Row, lim: Row, bottom: bool },
    Rect { base: Row, border: bool },
    /// Takes up its space but is not visible.
    Phantom(Row),
}

/// An equation of the document.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Equation {
    pub root: Row,
    /// Display formula (large), not set inside a line of text.
    pub block: bool,
    /// Its own size in half points, if the document sets one.
    pub half_points: Option<u16>,
}
impl Equation {
    pub fn fresh(root: Row, block: bool) -> Equation {
        Equation { root, block, half_points: None }
    }
    /// Digest of the content: two equal equations give the same value.
    pub fn key(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.hash(&mut h);
        h.finish()
    }
    /// Plain text, for copying and searching.
    pub fn text(&self) -> String {
        let mut s = String::new();
        text_of(&self.root, &mut s);
        s
    }
    /// The same in one line. One that says nothing, or that is not understood, is a box: nobody takes it for
    /// not being there.
    pub fn said(&self) -> String {
        let s = self.text().replace(|c: char| c.is_control(), " ");
        if s.trim().is_empty() { "□".into() } else { s }
    }
}

fn text_of(f: &Row, s: &mut String) {
    for e in f {
        match e {
            Elem::Text(t, _) => s.push_str(t),
            Elem::Frac { num, den, .. } => {
                s.push('(');
                text_of(num, s);
                s.push_str(")/(");
                text_of(den, s);
                s.push(')');
            }
            Elem::Indices { base, sub, sup } => {
                text_of(base, s);
                if let Some(x) = sub {
                    s.push('_');
                    text_of(x, s);
                }
                if let Some(x) = sup {
                    s.push('^');
                    text_of(x, s);
                }
            }
            Elem::Previous { base, sub, sup } => {
                text_of(sub, s);
                text_of(sup, s);
                text_of(base, s);
            }
            Elem::Root { degree, base } => {
                s.push('√');
                if let Some(g) = degree {
                    text_of(g, s);
                }
                s.push('(');
                text_of(base, s);
                s.push(')');
            }
            Elem::Nary { op, sub, sup, base, .. } => {
                s.push(*op);
                sub.iter().for_each(|x| text_of(x, s));
                sup.iter().for_each(|x| text_of(x, s));
                s.push(' ');
                text_of(base, s);
            }
            Elem::Delim { opener, closes, sep, parts, .. } => {
                s.push_str(opener);
                for (i, p) in parts.iter().enumerate() {
                    if i > 0 {
                        s.push_str(sep);
                    }
                    text_of(p, s);
                }
                s.push_str(closes);
            }
            Elem::Matrix(m) => {
                for (i, f) in m.iter().enumerate() {
                    if i > 0 {
                        s.push_str("; ");
                    }
                    for (j, c) in f.iter().enumerate() {
                        if j > 0 {
                            s.push(' ');
                        }
                        text_of(c, s);
                    }
                }
            }
            Elem::Equations(v) => {
                for (i, f) in v.iter().enumerate() {
                    if i > 0 {
                        s.push('\n');
                    }
                    text_of(f, s);
                }
            }
            Elem::Function { name, arg } => {
                text_of(name, s);
                s.push(' ');
                text_of(arg, s);
            }
            Elem::Accent { base, .. } | Elem::Bar { base, .. } | Elem::Brace { base, .. } | Elem::Rect { base, .. } | Elem::Phantom(base) => text_of(base, s),
            Elem::Limit { base, lim, .. } => {
                text_of(base, s);
                s.push('_');
                text_of(lim, s);
            }
        }
    }
}

/// Merges consecutive texts with the same style.
pub fn compact(f: &mut Row) {
    let mut v: Row = Vec::with_capacity(f.len());
    for mut e in f.drain(..) {
        children_mut(&mut e, &mut compact);
        match (v.last_mut(), &e) {
            (Some(Elem::Text(a, ea)), Elem::Text(b, eb)) if ea == eb => a.push_str(b),
            (_, Elem::Text(t, _)) if t.is_empty() => {}
            _ => v.push(e),
        }
    }
    *f = v;
}

/// Applies `g` to each child row of an element.
pub fn children_mut(e: &mut Elem, g: &mut dyn FnMut(&mut Row)) {
    match e {
        Elem::Text(..) => {}
        Elem::Frac { num, den, .. } => {
            g(num);
            g(den);
        }
        Elem::Indices { base, sub, sup } => {
            g(base);
            sub.iter_mut().for_each(&mut *g);
            sup.iter_mut().for_each(g);
        }
        Elem::Previous { base, sub, sup } => {
            g(base);
            g(sub);
            g(sup);
        }
        Elem::Root { degree, base } => {
            degree.iter_mut().for_each(&mut *g);
            g(base);
        }
        Elem::Nary { sub, sup, base, .. } => {
            sub.iter_mut().for_each(&mut *g);
            sup.iter_mut().for_each(&mut *g);
            g(base);
        }
        Elem::Delim { parts, .. } => parts.iter_mut().for_each(g),
        Elem::Matrix(m) => m.iter_mut().flatten().for_each(g),
        Elem::Equations(v) => v.iter_mut().for_each(g),
        Elem::Function { name, arg } => {
            g(name);
            g(arg);
        }
        Elem::Accent { base, .. } | Elem::Bar { base, .. } | Elem::Brace { base, .. } | Elem::Rect { base, .. } | Elem::Phantom(base) => g(base),
        Elem::Limit { base, lim, .. } => {
            g(base);
            g(lim);
        }
    }
}
