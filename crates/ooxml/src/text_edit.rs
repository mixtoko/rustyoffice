//! Text of the shapes of slides and sheets: typing, deleting, splitting and formatting on top of the
//! original XML. The work is done on a copy of the `txBody`, which is then put back in its place.
use crate::{letter_fx, math_run};
use crate::odf_lines::{stamp, tall, OdfLines};
use crate::tree::{insert, Tree, Elem, Child};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Underline {
    Simple,
    Double,
    Points,
    Dashed,
    Thick,
    Wave,
    /// Under the words, and not under the spaces.
    Words,
}
impl Underline {
    /// From the names DrawingML uses in slides; the ones without a match look like the closest.
    pub fn from_drawing(s: &str) -> Option<Underline> {
        Some(match s {
            "none" => return None,
            "dbl" | "wavyDbl" => Underline::Double,
            "words" => Underline::Words,
            "heavy" => Underline::Thick,
            "dotted" | "dottedHeavy" => Underline::Points,
            s if s.starts_with("dash") || s.starts_with("dot") => Underline::Dashed,
            s if s.starts_with("wavy") => Underline::Wave,
            _ => Underline::Simple,
        })
    }
    pub fn drawing_name(self) -> &'static str {
        match self {
            Underline::Simple => "sng",
            Underline::Double => "dbl",
            Underline::Points => "dotted",
            Underline::Dashed => "dash",
            Underline::Thick => "heavy",
            Underline::Wave => "wavy",
            Underline::Words => "words",
        }
    }
}
/// A paragraph measurement: a part of the letter size (1 is a single line) or points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spacing {
    Lines(f32),
    Points(f32),
}

/// Position in the text of a shape: paragraph and byte of its logical text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BodyPos {
    pub p: usize,
    pub i: usize,
}
#[derive(Clone, Debug, PartialEq)]
pub enum TextFormat {
    Bold(bool),
    Italic(bool),
    Underline(bool),
    Strike(bool),
    /// A kind of underline and its colour (`None`, that of the text).
    UnderlineKind(Option<Underline>, Option<u32>),
    DoubleStrike,
    /// Takes away the format of its own; links stay.
    Clear,
    /// 0 as written, 1 capitals, 2 small capitals.
    Caps(u8),
    /// Points added after each letter.
    Spacing(f32),
    /// Colour behind the letters.
    Highlight(Option<u32>),
    /// Per cent the letters are raised (superscript, 30) or lowered (subscript, -25); 0, neither.
    Baseline(i8),
    Size(f32),
    /// The next size or, with a negative one, the one before: each letter from its own, or from the one given if it does not say it.
    Grow(i32, f32),
    Font(String),
    Color(Option<u32>),
    /// A tag as `es-ES`; empty, that of the document, and `zxx`, none: it is not checked.
    Language(String),
    /// Only the outline of the letters, with their colour for when they do not say it.
    Outline(bool, u32),
    Shadow(bool),
    /// A line over them and its colour (`None`, that of the text).
    Overline(letter_fx::Overline),
    /// In per cent, and the same colour.
    Opacity(u8, u32),
    /// A link: the attribute (`r:id` with the slide's prefix) and the relationship id;
    /// `None` removes it.
    Link(Option<(String, String, String, Option<String>)>),
}
#[derive(Clone, Debug, PartialEq)]
pub enum ParaFormat {
    /// 0 left, 1 centre, 2 right, 3 justified.
    Align(u8),
    Level(i32),
    /// 0 none, 1 bullet, 2 number.
    Bullet(u8),
    /// A bullet with that sign.
    Sign(char),
    /// A kind of number (one of `NUMBERS`) and the first one.
    Number(&'static str, u32),
    /// Between lines, before and after; `None` leaves it as it is.
    Spacing { line: Option<Spacing>, before: Option<Spacing>, after: Option<Spacing> },
    /// Left margin and what the first line adds to it, in points.
    Indent { left: Option<f32>, first: Option<f32> },
    /// Right margin, in points.
    Right(f32),
    /// The colour of the bullet or number (`None` inside: that of the text) and how large it is, beside the text.
    SignLook { color: Option<Option<u32>>, size: Option<f32> },
    /// The tab stops, in points, with `STOP_KINDS`: none are the usual ones.
    Tabs(std::sync::Arc<[(f32, u8)]>),
    /// Right to left (`rtl="1"`), or left to right.
    /// With the side it is aligned to from then on (0 left, 2 right; others stay as they are).
    Direction(bool, u8),
}
/// Bullet signs offered.
pub const SIGNS: [char; 8] = ['•', '–', '○', '▪', '►', '✓', '★', '◆'];
/// How the text goes at a tab stop: at its right, around it, at its left or by its decimal point.
pub const STOP_KINDS: [&str; 4] = ["l", "ctr", "r", "dec"];
/// Most tab stops of a paragraph, as in PowerPoint.
pub const MAX_STOPS: usize = 32;
/// The other kinds of number of a file that are known here.
const MORE_NUMBERS: [&str; 7] = ["arabicPlain", "alphaLcPeriod", "alphaLcParenBoth", "alphaUcParenR", "alphaUcParenBoth", "romanLcParenR", "romanUcParenR"];
/// A kind of number of a file, for `ParaFormat::Number`.
pub fn number_kind(s: &str) -> Option<&'static str> {
    NUMBERS.iter().map(|n| n.1).chain(MORE_NUMBERS).find(|k| *k == s)
}
/// Kinds of number offered: an example and how the file names it.
pub const NUMBERS: [(&str, &str); 7] = [("1. 2. 3.", "arabicPeriod"), ("1) 2) 3)", "arabicParenR"), ("(1) (2) (3)", "arabicParenBoth"), ("a) b) c)", "alphaLcParenR"), ("A. B. C.", "alphaUcPeriod"), ("i. ii. iii.", "romanLcPeriod"), ("I. II. III.", "romanUcPeriod")];

pub const RPR_ORDER: &[&str] = &["ln", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "effectLst", "effectDag", "highlight", "uLnTx", "uLn", "uFillTx", "uFill", "latin", "ea", "cs", "sym", "hlinkClick", "hlinkMouseOver", "rtl", "extLst"];
pub const PPR_ORDER: &[&str] = &["lnSpc", "spcBef", "spcAft", "buClrTx", "buClr", "buSzTx", "buSzPct", "buSzPts", "buFontTx", "buFont", "buNone", "buAutoNum", "buChar", "buBlip", "tabLst", "defRPr", "extLst"];
/// Attributes and children of the run properties that are format.
pub const LETTER_ATTRS: [&str; 9] = ["b", "i", "u", "strike", "sz", "baseline", "cap", "spc", "kern"];
pub const LETTER_PARTS: [&str; 13] = ["ln", "noFill", "solidFill", "gradFill", "pattFill", "effectLst", "highlight", "uLn", "uFill", "latin", "ea", "cs", "sym"];
const FILLS: [&str; 6] = ["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"];
const BULLETS: [&str; 6] = ["buNone", "buAutoNum", "buChar", "buBlip", "buFont", "buFontTx"];

/// Length of a paragraph child in the logical text.
pub fn child_len(e: &Elem) -> usize {
    match e.local() {
        "r" | "fld" => e.child("t").map_or(0, |t| t.text().len()),
        "br" => 1,
        _ => math_run::of_elem(e).is_some() as usize,
    }
}
pub fn logical(p: &Elem) -> String {
    let mut s = String::new();
    for e in p.elems() {
        match e.local() {
            "r" | "fld" => s.push_str(&e.child("t").map_or(String::new(), |t| t.text())),
            "br" => s.push('\n'),
            _ => s.extend(math_run::of_elem(e).map(|_| math_run::MARK)),
        }
    }
    s
}
fn paragraphs(tx: &Elem) -> Vec<usize> {
    tx.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(e) if e.is("p"))).map(|x| x.0).collect()
}
pub fn para_count(tx: &Elem) -> usize {
    paragraphs(tx).len()
}
fn para(tx: &Elem, p: usize) -> Option<&Elem> {
    tx.elems().filter(|e| e.is("p")).nth(p)
}
fn para_mut(tx: &mut Elem, p: usize) -> Option<&mut Elem> {
    tx.elems_mut().filter(|e| e.is("p")).nth(p)
}
/// The link at `pos` (the run it is in, or the one it ends): its `hlinkClick` and the
/// stretch of the paragraph the same link covers.
pub fn link_at(tx: &Elem, pos: BodyPos) -> Option<(Elem, BodyPos, BodyPos)> {
    let p = para(tx, pos.p)?;
    // `r:id` (by its local name: hlinkClick has no other `id`).
    let link = |k: usize| elem(p, k)?.child("rPr")?.child("hlinkClick");
    let id = |k: usize| link(k).map(|h| (h.attr("id"), h.attr("action")));
    let t: Vec<(usize, usize, usize)> = runs(p).into_iter().filter(|(_, a, b)| a < b).collect();
    let j = t.iter().position(|(_, a, b)| *a <= pos.i && pos.i <= *b && (pos.i < *b || *a < pos.i))?;
    let r = id(t[j].0)?;
    let mut a = j;
    while a > 0 && id(t[a - 1].0).as_ref() == Some(&r) {
        a -= 1;
    }
    let mut b = j;
    while b + 1 < t.len() && id(t[b + 1].0).as_ref() == Some(&r) {
        b += 1;
    }
    Some((link(t[j].0)?.clone(), BodyPos { p: pos.p, i: t[a].1 }, BodyPos { p: pos.p, i: t[b].2 }))
}
pub fn len(tx: &Elem, p: usize) -> usize {
    para(tx, p).map_or(0, |p| p.elems().map(child_len).sum())
}
/// The length of each paragraph.
pub fn lengths(tx: &Elem) -> impl Iterator<Item = usize> + '_ {
    tx.elems().filter(|e| e.is("p")).map(|p| p.elems().map(child_len).sum())
}
/// DrawingML prefix inside the body.
pub fn pre(tx: &Elem) -> String {
    tx.elems().find(|e| e.is("p") || e.is("bodyPr")).map_or("a".into(), |e| e.prefix().to_string())
}
fn name(pre: &str, l: &str) -> String {
    if pre.is_empty() { l.into() } else { format!("{pre}:{l}") }
}
/// The byte `i` of a text, or that of the letter it falls inside; at most its length.
pub fn whole(s: &str, i: usize) -> usize {
    let mut i = i.min(s.len());
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}
/// The place in the text, or the letter it falls inside.
fn between(tx: &Elem, at: BodyPos) -> BodyPos {
    match para(tx, at.p) {
        Some(p) => BodyPos { p: at.p, i: whole(&logical(p), at.i) },
        None => at,
    }
}
/// The two places in order, each one between two letters.
fn ordered(tx: &Elem, a: BodyPos, b: BodyPos) -> (BodyPos, BodyPos) {
    let (a, b) = (between(tx, a), between(tx, b));
    if a <= b { (a, b) } else { (b, a) }
}
/// Child and start of each element of the paragraph.
fn runs(p: &Elem) -> Vec<(usize, usize, usize)> {
    let mut v = vec![];
    let mut a = 0;
    for (k, h) in p.children.iter().enumerate() {
        if let Child::E(e) = h {
            let n = child_len(e);
            v.push((k, a, a + n));
            a += n;
        }
    }
    v
}
fn is_run(e: &Elem) -> bool {
    matches!(e.local(), "r" | "br" | "fld") || math_run::of_elem(e).is_some()
}
fn elem(p: &Elem, k: usize) -> Option<&Elem> {
    match p.children.get(k) {
        Some(Child::E(e)) => Some(e),
        _ => None,
    }
}
fn elem_mut(p: &mut Elem, k: usize) -> Option<&mut Elem> {
    match p.children.get_mut(k) {
        Some(Child::E(e)) => Some(e),
        _ => None,
    }
}
/// Place for a new run: before `endParaRPr` and whatever goes at the end.
fn end_of(p: &Elem) -> usize {
    p.children.iter().position(|h| matches!(h, Child::E(e) if e.is("endParaRPr") || e.is("extLst"))).unwrap_or(p.children.len())
}
fn set_t(r: &mut Elem, s: &str) {
    if let Some(t) = r.child_mut("t") {
        t.set_text(s);
    }
}
/// Format of a run made from the end-of-paragraph one.
fn end_rpr_of(a: &mut Tree, p: &Elem, pre: &str) -> Elem {
    match p.child("endParaRPr") {
        Some(e) => {
            let mut c = a.copy(e);
            c.name = name(pre, "rPr").into();
            c.remove_attr("dirty");
            c
        }
        None => {
            let mut c = a.new(&name(pre, "rPr"));
            c.set_attr("lang", &crate::text_language());
            c
        }
    }
}
fn chunk(a: &mut Tree, pre: &str, rpr: Elem, s: &str) -> Elem {
    let mut r = a.new(&name(pre, "r"));
    let mut t = a.new(&name(pre, "t"));
    t.set_text(s);
    r.children.push(Child::E(rpr));
    r.children.push(Child::E(t));
    r
}
/// Splits a text run at byte `k`; the second part ends up at `i + 1`.
fn split_run(a: &mut Tree, p: &mut Elem, i: usize, k: usize) {
    let Some(r) = elem(p, i).filter(|r| r.is("r")) else { return };
    let t = r.child("t").map_or(String::new(), |t| t.text());
    let k = whole(&t, k);
    if k == 0 || k >= t.len() {
        return;
    }
    let mut b = a.copy(r);
    set_t(&mut b, &t[k..]);
    if let Some(r) = elem_mut(p, i) {
        set_t(r, &t[..k]);
    }
    p.children.insert(i + 1, Child::E(b));
}
/// Makes sure there is a boundary between runs at `i` and returns the child that starts there.
fn isolate(a: &mut Tree, p: &mut Elem, i: usize) -> usize {
    for (k, s, e) in runs(p) {
        if s < i && i < e && elem(p, k).is_some_and(|x| x.is("r")) {
            split_run(a, p, k, i - s);
            return k + 1;
        }
        if s >= i && elem(p, k).is_some_and(is_run) {
            return k;
        }
    }
    end_of(p)
}

/// The look of what goes next to a link, but not in it.
fn unlink(rpr: &mut Elem) {
    let linked = rpr.child("hlinkClick").is_some();
    rpr.remove("hlinkClick");
    rpr.remove("hlinkMouseOver");
    // Some programs also write how a link is seen: that is not of the text after it.
    let its = |c: &Elem| match (c.local(), c.attr("val")) {
        ("schemeClr", Some(v)) => matches!(v.as_str(), "hlink" | "folHlink"),
        ("srgbClr", Some(v)) => matches!(v.to_uppercase().as_str(), "0563C1" | "0000FF" | "000080" | "467886"),
        _ => false,
    };
    if linked && rpr.child("solidFill").is_some_and(|f| f.elems().any(its)) {
        rpr.remove("solidFill");
        rpr.remove_attr("u");
    }
}
/// Whether what is put at a place, between two letters or at an end of the paragraph, is in a link: in
/// the middle of one it is, and next to it, as after its last letter, it is not.
fn in_link(p: &Elem, i: usize) -> bool {
    let to = |(k, ..): (usize, usize, usize)| elem(p, k)?.child("rPr")?.child("hlinkClick").map(|h| (h.attr("id"), h.attr("action")));
    let v = runs(p);
    let left = v.iter().rev().find(|(_, s, e)| *s < i && i <= *e);
    let right = v.iter().find(|(_, s, e)| *s <= i && i < *e);
    match (left, right) {
        (Some(l), Some(r)) => to(*l).is_some_and(|l| to(*r) == Some(l)),
        _ => false,
    }
}

/// Whether a link ends at a place.
pub fn ends_link(tx: &Elem, pos: BodyPos) -> bool {
    let Some(p) = para(tx, pos.p) else { return false };
    let left = runs(p).into_iter().rev().find(|(_, s, e)| *s < pos.i && pos.i <= *e);
    left.and_then(|(k, ..)| elem(p, k)?.child("rPr")?.child("hlinkClick")).is_some() && !in_link(p, pos.i)
}
/// Goes on with a link that is being written over: `s` goes in it, with its last letter.
pub fn write_in_link(a: &mut Tree, tx: &mut Elem, pos: BodyPos, s: &str, pre: &str) -> BodyPos {
    let last = para(tx, pos.p).and_then(|p| logical(p).get(..pos.i)?.chars().next_back());
    match last {
        Some(c) => replace(a, tx, BodyPos { i: pos.i - c.len_utf8(), ..pos }, pos, &format!("{c}{s}"), &[], pre),
        None => write(a, tx, pos, s, &[], pre),
    }
}
fn insert_at(a: &mut Tree, p: &mut Elem, i: usize, s: &str, format: &[TextFormat], pre: &str) {
    if s.is_empty() {
        return;
    }
    let ts = runs(p);
    let linked = in_link(p, i);
    if format.is_empty() {
        // Typing goes into the run that ends here or, failing that, the one that starts here; but not into
        // a link that does.
        let takes = |k: usize| elem(p, k).is_some_and(|x| x.is("r") && (linked || x.child("rPr").is_none_or(|r| r.child("hlinkClick").is_none())));
        let before = ts.iter().find(|(k, a0, e)| *a0 < i && i <= *e && takes(*k));
        let after = ts.iter().find(|(k, a0, _)| *a0 == i && takes(*k));
        if let Some(&(k, a0, _)) = before.or(after) {
            let r = elem_mut(p, k).expect("trozo");
            let mut t = r.child("t").map_or(String::new(), |t| t.text());
            let j = whole(&t, i - a0);
            t.insert_str(j, s);
            if r.child("t").is_none() {
                let n = a.new(&name(pre, "t"));
                r.children.push(Child::E(n));
            }
            set_t(r, &t);
            return;
        }
    }
    // New run, with the format of the neighbouring one or of the paragraph end.
    let neighbor = ts.iter().rev().find(|(k, a0, _)| *a0 < i && elem(p, *k).is_some_and(|x| x.is("r") || x.is("fld"))).or_else(|| ts.iter().find(|(k, _, _)| elem(p, *k).is_some_and(|x| x.is("r") || x.is("fld")))).map(|x| x.0);
    let mut rpr = match neighbor.and_then(|k| elem(p, k)).and_then(|r| r.child("rPr")) {
        Some(r) => a.copy(r),
        None => end_rpr_of(a, p, pre),
    };
    if !linked {
        unlink(&mut rpr);
    }
    for f in format {
        apply(a, &mut rpr, f, pre);
    }
    let n = chunk(a, pre, rpr, s);
    let k = isolate(a, p, i);
    p.children.insert(k, Child::E(n));
}

/// A field (`kind` and identifier) at a position, showing `s`. Returns where it ends.
pub fn write_field(a: &mut Tree, tx: &mut Elem, at: BodyPos, s: &str, (kind, id): (&str, &str), format: &[TextFormat], pre: &str) -> BodyPos {
    let Some(p) = para_mut(tx, at.p) else { return at };
    let i = whole(&logical(p), at.i);
    let linked = in_link(p, i);
    let k = isolate(a, p, i);
    let neighbor = p.children[..k].iter().rev().chain(&p.children[k..]).find_map(|h| match h {
        Child::E(e) if e.is("r") || e.is("fld") => e.child("rPr"),
        _ => None,
    });
    let mut rpr = match neighbor {
        Some(r) => a.copy(r),
        None => end_rpr_of(a, p, pre),
    };
    if !linked {
        unlink(&mut rpr);
    }
    for f in format {
        apply(a, &mut rpr, f, pre);
    }
    let mut f = chunk(a, pre, rpr, s);
    f.name = name(pre, "fld").into();
    f.set_attr("id", id);
    f.set_attr("type", kind);
    p.children.insert(k, Child::E(f));
    BodyPos { p: at.p, i: i + s.len() }
}

/// Puts at a place what is not letters: what `make` gives for the look of those next to it.
pub fn write_object(a: &mut Tree, tx: &mut Elem, at: BodyPos, pre: &str, make: impl FnOnce(&mut Tree, Elem) -> Elem) -> BodyPos {
    let Some(p) = para_mut(tx, at.p) else { return at };
    let i = whole(&logical(p), at.i);
    let linked = in_link(p, i);
    let k = isolate(a, p, i);
    let near = p.children[..k].iter().rev().chain(&p.children[k..]).find_map(|h| match h {
        Child::E(e) if e.is("r") || e.is("fld") => e.child("rPr"),
        _ => None,
    });
    let mut look = match near {
        Some(r) => a.copy(r),
        None => end_rpr_of(a, p, pre),
    };
    if !linked {
        unlink(&mut look);
    }
    let e = make(a, look);
    let n = child_len(&e);
    p.children.insert(k, Child::E(e));
    BodyPos { p: at.p, i: i + n }
}

/// Deletes `a..b` from a paragraph. If it is left with no text, the format moves to the paragraph end.
fn delete_in(ar: &mut Tree, p: &mut Elem, a: usize, b: usize, pre: &str) {
    if a >= b {
        return;
    }
    let mut remove = vec![];
    let mut last = None;
    for (k, s, e) in runs(p) {
        if e <= a || s >= b || s == e {
            continue;
        }
        let Some(x) = elem_mut(p, k) else { continue };
        match x.local() {
            "r" => {
                let t = x.child("t").map_or(String::new(), |t| t.text());
                let (i, j) = (whole(&t, a.max(s) - s), whole(&t, b.min(e) - s));
                let n = format!("{}{}", &t[..i], &t[j..]);
                if n.is_empty() {
                    last = x.child("rPr").cloned();
                    remove.push(k);
                } else {
                    set_t(x, &n);
                }
            }
            _ if a <= s && e <= b => remove.push(k),
            _ => {}
        }
    }
    for k in remove.into_iter().rev() {
        p.children.remove(k);
    }
    if !p.elems().any(is_run) {
        if let Some(r) = last {
            p.remove("endParaRPr");
            let mut c = ar.copy(&r);
            c.name = name(pre, "endParaRPr").into();
            unlink(&mut c);
            let k = p.children.iter().position(|h| matches!(h, Child::E(e) if e.is("extLst"))).unwrap_or(p.children.len());
            p.children.insert(k, Child::E(c));
        }
    }
}

/// Applies a character format to some run properties.
pub fn apply(a: &mut Tree, rpr: &mut Elem, f: &TextFormat, pre: &str) {
    let is_true = |b: bool| if b { "1" } else { "0" };
    match f {
        TextFormat::Bold(b) => rpr.set_attr("b", is_true(*b)),
        TextFormat::Italic(b) => rpr.set_attr("i", is_true(*b)),
        TextFormat::Underline(b) => rpr.set_attr("u", if *b { "sng" } else { "none" }),
        TextFormat::Strike(b) => rpr.set_attr("strike", if *b { "sngStrike" } else { "noStrike" }),
        TextFormat::Clear => {
            for k in LETTER_ATTRS {
                rpr.remove_attr(k);
            }
            for k in LETTER_PARTS {
                rpr.remove(k);
            }
            letter_fx::set_overline(a, rpr, None, pre);
        }
        TextFormat::Outline(on, c) => letter_fx::set_outline(a, rpr, *on, *c, pre),
        TextFormat::Shadow(on) => letter_fx::set_shadow(a, rpr, *on, pre),
        TextFormat::Overline(l) => letter_fx::set_overline(a, rpr, *l, pre),
        TextFormat::Opacity(v, c) => letter_fx::set_opacity(a, rpr, *v, *c, pre),
        TextFormat::DoubleStrike => rpr.set_attr("strike", "dblStrike"),
        TextFormat::UnderlineKind(u, c) => {
            rpr.set_attr("u", u.map_or("none", |u| u.drawing_name()));
            for k in ["uLnTx", "uLn", "uFillTx", "uFill"] {
                rpr.remove(k);
            }
            if let (Some(_), Some(c)) = (u, c) {
                let mut f = a.new(&name(pre, "uFill"));
                f.children.push(Child::E(solid(a, pre, *c)));
                insert(rpr, f, RPR_ORDER);
            }
        }
        TextFormat::Caps(n) => rpr.set_attr("cap", ["none", "all", "small"][*n as usize % 3]),
        TextFormat::Spacing(p) => rpr.set_attr("spc", &((p.clamp(-200., 200.) * 100.).round() as i64).to_string()),
        TextFormat::Highlight(c) => {
            rpr.remove("highlight");
            if let Some(c) = c {
                let mut h = solid(a, pre, *c);
                h.name = name(pre, "highlight").into();
                insert(rpr, h, RPR_ORDER);
            }
        }
        TextFormat::Language(l) => {
            rpr.remove_attr("noProof");
            match l.as_str() {
                "" => {
                    rpr.remove_attr("lang");
                    rpr.remove_attr("altLang");
                }
                "zxx" => rpr.set_attr("noProof", "1"),
                l => rpr.set_attr("lang", l),
            }
        }
        TextFormat::Baseline(0) => rpr.remove_attr("baseline"),
        TextFormat::Baseline(b) => rpr.set_attr("baseline", &(*b as i32 * 1000).to_string()),
        TextFormat::Size(t) => rpr.set_attr("sz", &((t.clamp(1., 4000.) * 100.).round() as i64).to_string()),
        TextFormat::Grow(d, usual) => {
            let now = rpr.attr("sz").and_then(|s| s.parse::<f32>().ok()).map_or(*usual, |s| s / 100.);
            apply(a, rpr, &TextFormat::Size(crate::letter_sizes::step(now, *d)), pre);
        }
        TextFormat::Font(n) => {
            rpr.remove("latin");
            let mut l = a.new(&name(pre, "latin"));
            l.set_attr("typeface", crate::typeface(n));
            insert(rpr, l, RPR_ORDER);
        }
        TextFormat::Link(e) => {
            // Led somewhere else, it still shows its text under the pointer.
            let tip = rpr.child("hlinkClick").and_then(|h| h.attr("tooltip"));
            let more = rpr.child("hlinkClick").and_then(|h| h.child("extLst")).cloned();
            rpr.remove("hlinkClick");
            if let Some((attr, id, action, new_tip)) = e {
                let tip = new_tip.clone().or(tip).filter(|t| !t.is_empty());
                let mut h = a.new(&name(pre, "hlinkClick"));
                if let Some(t) = tip {
                    h.set_attr("tooltip", &t);
                }
                h.set_attr(attr, id);
                if !action.is_empty() {
                    h.set_attr("action", action);
                }
                h.children.extend(more.map(Child::E));
                insert(rpr, h, RPR_ORDER);
            }
        }
        TextFormat::Color(c) => {
            let alpha = c.and_then(|_| letter_fx::alpha_of(rpr));
            if !letter_fx::hollow_color(a, rpr, *c, pre) {
                for k in FILLS {
                    rpr.remove(k);
                }
                if let Some(c) = c {
                    let s = solid(a, pre, *c);
                    insert(rpr, s, RPR_ORDER);
                }
            }
            if let Some(e) = alpha {
                letter_fx::put_alpha(rpr, e);
            }
            if let Some(h) = rpr.child_mut("hlinkClick") {
                link_colour(a, h, pre, c.is_some());
            }
        }
    }
}
/// Says whether the text of a link has its own colour, instead of that of the theme for links.
fn link_colour(a: &mut Tree, h: &mut Elem, pre: &str, own: bool) {
    let its = |c: &Child| matches!(c, Child::E(e) if e.child("hlinkClr").is_some());
    if let Some(l) = h.child_mut("extLst") {
        l.children.retain(|c| !its(c));
    }
    if own {
        let l = a.from_text(&crate::link::keeps_colour(pre));
        match h.child_mut("extLst") {
            Some(old) => old.children.extend(l.children),
            None => h.children.push(Child::E(l)),
        }
    } else if h.child("extLst").is_some_and(|l| l.elems().next().is_none()) {
        h.remove("extLst");
    }
}
fn color_elem(a: &mut Tree, pre: &str, c: u32) -> Elem {
    a.from_text(&crate::theme::picked::dml(&name(pre, ""), c, ""))
}
pub fn solid(a: &mut Tree, pre: &str, c: u32) -> Elem {
    let mut s = a.new(&name(pre, "solidFill"));
    s.children.push(Child::E(color_elem(a, pre, c)));
    s
}

/// Change to a text body. Returns where the cursor ends up.
pub fn with_body<T>(a: &mut Tree, body: u32, f: impl FnOnce(&mut Tree, &mut Elem, &str) -> T) -> Option<T> {
    let path = a.root.path(body)?;
    with_body_at(a, &path, f)
}
/// The same in a shape: a body just made is not where its number says, and only the shape is gone over.
pub fn with_body_of<T>(a: &mut Tree, shape: u32, body: u32, f: impl FnOnce(&mut Tree, &mut Elem, &str) -> T) -> Option<T> {
    let within = a.root.path(shape).and_then(|mut p| {
        p.extend(a.root.at_path(&p)?.path(body)?);
        Some(p)
    });
    match within {
        Some(p) => with_body_at(a, &p, f),
        None => with_body(a, body, f),
    }
}
/// The extension of a paragraph where ODF says what its lines are.
fn odf_ext(ppr: &Elem) -> Option<&Elem> {
    ppr.child("extLst")?.elems().find(|e| e.attr("uri").as_deref() == Some("urn:rustyoffice:odf"))?.child("odf")
}
fn line_stamp(ppr: &Elem) -> Option<String> {
    let l = ppr.child("lnSpc")?.elems().next()?;
    Some(stamp(l.local(), &l.attr("val")?))
}
pub fn odf_lines(ppr: &Elem) -> Option<OdfLines> {
    let o = odf_ext(ppr)?;
    OdfLines::of(|k| o.attr(k), line_stamp(ppr).as_deref())
}
/// Its `lnSpc` has been changed on purpose with what the extension says.
pub fn stamp_lines(ppr: &mut Elem) {
    let Some(now) = line_stamp(ppr) else { return };
    let o = ppr.child_mut("extLst").and_then(|l| l.elems_mut().find(|e| e.attr("uri").as_deref() == Some("urn:rustyoffice:odf"))).and_then(|e| e.child_mut("odf"));
    if let Some(o) = o {
        o.set_attr("with", &now);
    }
}
/// What PowerPoint has in the place of a least height or of what is added depends on the letters, which may
/// have changed: an exact height under them would put the lines one over another.
fn lines_follow(p: &mut Elem) {
    let Some(own) = p.child("pPr").and_then(odf_lines) else { return };
    let (mut line, mut unknown) = (0f32, false);
    let mut see = |r: Option<&Elem>| match r.and_then(|r| Some((r.attr("sz")?.parse::<f32>().ok()?, r))) {
        Some((v, r)) => line = line.max(tall(v / 100., r.child("latin").and_then(|l| l.attr("typeface")).as_deref())),
        None => unknown = true,
    };
    let mut any = false;
    for r in p.elems().filter(|e| is_run(e) && !e.is("br")) {
        any = true;
        see(r.child("rPr"));
    }
    if !any {
        see(p.child("endParaRPr"));
    }
    // Some letters have the size of their level: what is known of the others is enough only if they do not fit.
    if unknown && !matches!(own, OdfLines::Least(v) if line >= v) {
        return;
    }
    let (kind, val) = own.closest(line);
    let Some(ppr) = p.child_mut("pPr") else { return };
    if line_stamp(ppr) == Some(stamp(kind, &val.to_string())) {
        return;
    }
    if let Some(e) = ppr.child_mut("lnSpc").and_then(|l| l.elems_mut().next()) {
        e.name = match e.name.split_once(':') {
            Some((pre, _)) => format!("{pre}:{kind}"),
            None => kind.to_string(),
        }
        .into();
        e.set_attr("val", &val.to_string());
    }
    stamp_lines(ppr);
}
/// Changes to all the texts of a shape that is out of its tree, as those of the cells of a table.
pub fn with_bodies(a: &mut Tree, shape: &mut Elem, f: &mut dyn FnMut(&mut Tree, &mut Elem, &str)) {
    shape.walk_mut(&mut |tx| {
        if tx.is("txBody") {
            let pre = pre(tx);
            f(a, tx, &pre);
            tx.elems_mut().filter(|p| p.is("p")).for_each(lines_follow);
        }
    });
}
/// Nothing but the body changes: it stays where it was.
fn with_body_at<T>(a: &mut Tree, path: &[usize], f: impl FnOnce(&mut Tree, &mut Elem, &str) -> T) -> Option<T> {
    let mut tx = a.root.at_path(path)?.clone();
    let (id, pre) = (tx.id, pre(&tx));
    let r = f(a, &mut tx, &pre);
    tx.elems_mut().filter(|p| p.is("p")).for_each(lines_follow);
    let there = a.root.at_path(path).is_some_and(|e| e.id == id);
    *(if there { a.root.at_path_mut(path) } else { a.root.find_mut(id) })? = tx;
    Some(r)
}

/// Line breaks in a paragraph, at some places of its text in order, without going over it for each one.
fn break_lines(a: &mut Tree, p: &mut Elem, places: &[usize], pre: &str) {
    let empty = !p.elems().any(is_run);
    let end = if empty { Some(end_rpr_of(a, p, pre)) } else { None };
    let (mut at, mut left) = (0, places);
    let put = |a: &mut Tree, v: &mut Vec<Child>, look: Option<&Elem>| {
        let mut b = a.new(&name(pre, "br"));
        b.children.extend(look.map(|r| Child::E(a.copy(r))));
        v.push(Child::E(b));
    };
    let old = std::mem::take(&mut p.children);
    let mut look = end;
    for h in old {
        let Child::E(e) = h else {
            p.children.push(h);
            continue;
        };
        let (n, last) = (child_len(&e), e.is("endParaRPr"));
        if n > 0 || last {
            while left.first().is_some_and(|c| *c <= at) {
                put(a, &mut p.children, look.as_ref().or(e.child("rPr")));
                left = &left[1..];
            }
        }
        if is_run(&e) {
            look = e.child("rPr").cloned();
        }
        let inside = left.iter().take_while(|c| **c < at + n).count();
        if inside > 0 && e.is("r") {
            let t = e.child("t").map_or(String::new(), |t| t.text());
            let mut done = 0;
            for c in &left[..inside] {
                let c = whole(&t, c - at);
                if done < c {
                    let mut r = a.copy(&e);
                    set_t(&mut r, &t[done..c]);
                    p.children.push(Child::E(r));
                }
                put(a, &mut p.children, look.as_ref());
                done = c;
            }
            let mut r = e;
            set_t(&mut r, &t[done..]);
            p.children.push(Child::E(r));
            left = &left[inside..];
        } else {
            p.children.push(Child::E(e));
        }
        at += n;
    }
    for _ in left {
        put(a, &mut p.children, look.as_ref());
    }
}
/// Writes at a place. A vertical tab is a line break.
pub fn write(a: &mut Tree, tx: &mut Elem, pos: BodyPos, s: &str, format: &[TextFormat], pre: &str) -> BodyPos {
    let s = s.replace("\r\n", "\n").replace(['\r', '\u{2029}'], "\n");
    let mut pos = between(tx, pos);
    for (k, line) in s.split('\n').enumerate() {
        if k > 0 {
            pos = split(a, tx, pos, pre);
        }
        let line: String = line.chars().filter(|c| matches!(c, '\t' | '\u{b}') || !c.is_control()).collect();
        let Some(p) = para_mut(tx, pos.p) else { break };
        let mut p2 = p.clone();
        if line.contains('\u{b}') {
            insert_at(a, &mut p2, pos.i, &line.replace('\u{b}', ""), format, pre);
            let places: Vec<usize> = line.match_indices('\u{b}').enumerate().map(|(k, x)| pos.i + x.0 - k).collect();
            break_lines(a, &mut p2, &places, pre);
        } else {
            insert_at(a, &mut p2, pos.i, &line, format, pre);
        }
        *para_mut(tx, pos.p).expect("párrafo") = p2;
        pos.i += line.len();
    }
    pos
}

/// The usual: what is replaced has a single format, and so does the new text. Its run is not split,
/// or thousands of changes in a paragraph would leave it in as many pieces.
fn replace_in_run(tx: &mut Elem, from: BodyPos, until: BodyPos, s: &str) -> Option<BodyPos> {
    if from == until || s.contains(['\n', '\r', '\u{2029}', '\u{b}']) {
        return None;
    }
    let s: String = s.chars().filter(|c| *c == '\t' || !c.is_control()).collect();
    if s.is_empty() {
        return None;
    }
    let p = para_mut(tx, from.p)?;
    let (k, start, _) = runs(p).into_iter().find(|(_, a, b)| *a <= from.i && until.i <= *b)?;
    let r = elem_mut(p, k).filter(|r| r.is("r"))?;
    let mut t = r.child("t")?.text();
    let at = from.i - start..until.i - start;
    t.get(at.clone())?;
    t.replace_range(at, &s);
    set_t(r, &t);
    Some(BodyPos { p: from.p, i: from.i + s.len() })
}
/// Writes over a range: the new text looks like the first letter it replaces.
pub fn replace(a: &mut Tree, tx: &mut Elem, from: BodyPos, until: BodyPos, s: &str, format: &[TextFormat], pre: &str) -> BodyPos {
    let (from, until) = ordered(tx, from, until);
    if format.is_empty() && from.p == until.p {
        if let Some(end) = replace_in_run(tx, from, until, s) {
            return end;
        }
    }
    let look = para(tx, from.p).and_then(|p| {
        let k = runs(p).into_iter().find(|(_, a, b)| *a <= from.i && from.i < *b)?.0;
        elem(p, k)?.child("rPr").cloned()
    });
    let at = delete(a, tx, from, until, pre);
    let end = write(a, tx, at, s, format, pre);
    if let Some(look) = look {
        format_with(a, tx, at, end, pre, &mut |a, r| {
            let n = std::mem::take(&mut r.name);
            *r = a.copy(&look);
            r.name = n;
            format.iter().for_each(|f| apply(a, r, f, pre));
        });
    }
    end
}
/// Changes the pieces found in a text, given from the last to the first so that the places of the others
/// stay valid, and gives them a look; with `keep`, only the look.
pub fn replace_found<'a>(a: &mut Tree, tx: &mut Elem, found: impl IntoIterator<Item = (BodyPos, BodyPos, &'a str)>, keep: bool, format: &[TextFormat], pre: &str) {
    for (from, until, by) in found {
        let end = match (keep, from == until) {
            (true, _) => until,
            (_, true) => write(a, tx, from, by, &[], pre),
            _ => replace(a, tx, from, until, by, &[], pre),
        };
        if from != end {
            format.iter().for_each(|f| format_value(a, tx, from, end, f, pre));
        }
    }
}
/// What a paragraph says, and the parts of it that a program works out, as the number of the page.
pub struct Said {
    pub text: String,
    pub worked_out: Vec<(usize, usize)>,
}
/// The paragraphs of a text that has been read, each with its `logical` text.
pub fn said(tx: &xml::Node) -> impl Iterator<Item = Said> + '_ {
    tx.all_items("p").map(said_of)
}
/// The same of one of them.
pub fn said_of(p: &xml::Node) -> Said {
    let mut s = Said { text: String::new(), worked_out: vec![] };
    for e in &p.children {
        if e.is("br") {
            s.text.push('\n');
        } else if math_run::of_node(e).is_some() {
            s.text.push(math_run::MARK);
        } else if e.is("r") || e.is("fld") {
            let from = s.text.len();
            s.text.push_str(e.child("t").map_or("", |t| &t.text));
            if e.is("fld") {
                s.worked_out.push((from, s.text.len()));
            }
        }
    }
    s
}
/// The paragraphs of a range with only what is chosen of each one, and the prefix of their names.
pub fn chosen(tx: &Elem, from: BodyPos, until: BodyPos) -> (Vec<Elem>, String) {
    let (from, until) = ordered(tx, from, until);
    let v = tx.elems().filter(|e| e.is("p")).enumerate().skip(from.p).take(until.p + 1 - from.p).map(|(k, p)| {
        let (a, b) = (if k == from.p { from.i } else { 0 }, if k == until.p { until.i } else { usize::MAX });
        let mut at = 0;
        let mut p = p.clone();
        p.children.retain_mut(|h| {
            let Child::E(e) = h else { return false };
            if !is_run(e) {
                return e.is("pPr") || e.is("endParaRPr");
            }
            let (s, n) = (at, child_len(e));
            at += n;
            if s >= a && s + n <= b {
                return n > 0;
            }
            if s >= b || s + n <= a || !e.is("r") {
                return false;
            }
            let t = e.child("t").map_or(String::new(), |t| t.text());
            let (i, j) = (whole(&t, a.saturating_sub(s)), whole(&t, b - s));
            set_t(e, &t[i..j.max(i)]);
            i < j
        });
        p
    });
    (v.collect(), pre(tx))
}
/// Puts paragraphs over a range. The first one goes on with the one it falls in, unless that is
/// empty or there are more, put at its start; the rest bring their own format, but for a last one
/// without letters.
pub fn paste(a: &mut Tree, tx: &mut Elem, from: BodyPos, until: BodyPos, v: Vec<Elem>, pre: &str) -> BodyPos {
    let mut pos = delete(a, tx, from, until, pre);
    let before = pos.i == 0 && v.len() > 1;
    let lone = len(tx, pos.p) == 0 || before;
    // Whole paragraphs put before one leave it as it was.
    let own = (before && v.last().is_some_and(|p| child_len_total(p) == 0)).then(|| para(tx, pos.p).and_then(|p| p.child("pPr")).cloned());
    for (k, new) in v.into_iter().enumerate() {
        if k > 0 {
            pos = split(a, tx, pos, pre);
        }
        let Some(p) = para_mut(tx, pos.p) else { break };
        let mut p2 = p.clone();
        let n = child_len_total(&new);
        let (mut runs, mut ppr, mut end) = (vec![], None, None);
        for h in new.children {
            match h {
                Child::E(e) if e.is("pPr") => ppr = Some(e),
                Child::E(e) if e.is("endParaRPr") => end = Some(e),
                Child::E(e) if is_run(&e) => runs.push(Child::E(e)),
                _ => {}
            }
        }
        if n > 0 && (k > 0 || lone) {
            p2.remove("pPr");
            if let Some(e) = ppr {
                p2.children.insert(0, Child::E(e));
            }
        }
        let i = isolate(a, &mut p2, pos.i);
        p2.children.splice(i..i, runs);
        // The one of a new paragraph was that of the letters before it.
        if n > 0 && (k > 0 || lone) && child_len_total(&p2) == n {
            p2.remove("endParaRPr");
            if let Some(e) = end {
                let i = end_of(&p2);
                p2.children.insert(i, Child::E(e));
            }
        }
        *para_mut(tx, pos.p).expect("párrafo") = p2;
        pos.i += n;
    }
    if let (Some(own), Some(p)) = (own, para_mut(tx, pos.p)) {
        p.remove("pPr");
        if let Some(e) = own {
            p.children.insert(0, Child::E(e));
        }
    }
    pos
}
pub fn delete(a: &mut Tree, tx: &mut Elem, from: BodyPos, until: BodyPos, pre: &str) -> BodyPos {
    let (from, until) = ordered(tx, from, until);
    if from.p == until.p {
        if let Some(p) = para_mut(tx, from.p) {
            let mut p2 = p.clone();
            delete_in(a, &mut p2, from.i, until.i, pre);
            *para_mut(tx, from.p).expect("párrafo") = p2;
        }
        return from;
    }
    let idx = paragraphs(tx);
    let (Some(&kd), Some(&kh)) = (idx.get(from.p), idx.get(until.p)) else { return from };
    let Some(Child::E(mut last)) = tx.children.get(kh).cloned() else { return from };
    delete_in(a, &mut last, 0, until.i, pre);
    let Some(Child::E(mut first)) = tx.children.get(kd).cloned() else { return from };
    let n = child_len_total(&first);
    delete_in(a, &mut first, from.i, n, pre);
    // What is left of the last one moves to the first one.
    let (rest, kept): (Vec<Child>, Vec<Child>) = std::mem::take(&mut last.children).into_iter().partition(|h| matches!(h, Child::E(e) if is_run(e)));
    if from.i == 0 && !rest.is_empty() {
        // Nothing stays of the first one: the last one is still itself, with its level.
        last.children = kept;
        let k = end_of(&last);
        last.children.splice(k..k, rest);
        first = last;
    } else if !rest.is_empty() {
        let k = end_of(&first);
        first.children.splice(k..k, rest);
    }
    tx.children[kd] = Child::E(first);
    let remove: Vec<usize> = idx[from.p + 1..=until.p].to_vec();
    for k in remove.into_iter().rev() {
        tx.children.remove(k);
    }
    from
}
fn child_len_total(p: &Elem) -> usize {
    p.elems().map(child_len).sum()
}

/// A line break within the paragraph. Returns the position after it.
pub fn line_break(a: &mut Tree, tx: &mut Elem, pos: BodyPos, pre: &str) -> BodyPos {
    let pos = between(tx, pos);
    let Some(p) = para_mut(tx, pos.p) else { return pos };
    let i = pos.i.min(p.elems().map(child_len).sum());
    let before = runs(p).iter().rev().find(|(k, a0, _)| *a0 < i && elem(p, *k).is_some_and(|x| x.is("r"))).and_then(|(k, ..)| elem(p, *k)?.child("rPr").cloned());
    let mut b = a.new(&name(pre, "br"));
    let mut rpr = match before {
        Some(r) => a.copy(&r),
        None => end_rpr_of(a, p, pre),
    };
    if !in_link(p, i) {
        unlink(&mut rpr);
    }
    b.children.push(Child::E(rpr));
    let k = isolate(a, p, i);
    p.children.insert(k, Child::E(b));
    BodyPos { p: pos.p, i: i + 1 }
}
pub fn split(a: &mut Tree, tx: &mut Elem, pos: BodyPos, pre: &str) -> BodyPos {
    let pos = between(tx, pos);
    let idx = paragraphs(tx);
    let Some(&k) = idx.get(pos.p) else { return pos };
    let Some(Child::E(mut p)) = tx.children.get(k).cloned() else { return pos };
    let total = child_len_total(&p);
    let i = pos.i.min(total);
    let cut = isolate(a, &mut p, i);
    let mut new = a.new(&p.name);
    if let Some(ppr) = p.child("pPr") {
        let c = a.copy(ppr);
        new.children.push(Child::E(c));
    }
    let end = end_of(&p).max(cut);
    let moved: Vec<Child> = p.children.drain(cut..end).filter(|h| matches!(h, Child::E(e) if is_run(e))).collect();
    new.children.extend(moved);
    // The new paragraph keeps the font of the end of the previous one.
    let last = p.elems().filter(|e| e.is("r")).last().and_then(|r| r.child("rPr")).cloned();
    let end_rpr = match (last, p.child("endParaRPr")) {
        (Some(r), _) if !new.elems().any(is_run) => {
            let mut c = a.copy(&r);
            c.name = name(pre, "endParaRPr").into();
            // A link ends with its text.
            unlink(&mut c);
            Some(c)
        }
        (_, Some(e)) => Some(a.copy(e)),
        _ => None,
    };
    if let Some(e) = end_rpr {
        new.children.push(Child::E(e));
    }
    if !p.elems().any(is_run) && p.child("endParaRPr").is_none() {
        if let Some(r) = new.elems().find(|e| e.is("r")).and_then(|r| r.child("rPr")).cloned() {
            let mut c = a.copy(&r);
            c.name = name(pre, "endParaRPr").into();
            unlink(&mut c);
            let f = end_of(&p);
            p.children.insert(f, Child::E(c));
        }
    }
    tx.children[k] = Child::E(p);
    tx.children.insert(k + 1, Child::E(new));
    BodyPos { p: pos.p + 1, i: 0 }
}

/// Character format on a range. Without a range, it only counts in an empty paragraph.
pub fn format_value(a: &mut Tree, tx: &mut Elem, from: BodyPos, until: BodyPos, f: &TextFormat, pre: &str) {
    format_with(a, tx, from, until, pre, &mut |a, r| apply(a, r, f, pre));
}
/// A paragraph that comes from another program.
#[derive(Clone, Debug, Default)]
pub struct NewParagraph {
    /// Its letters: what each piece says, its look and the web page it leads to. A `\n` is a line break.
    pub pieces: Vec<(String, Vec<TextFormat>, Option<String>)>,
    /// Each change with the level and the list that it has then.
    pub changes: Vec<(ParaFormat, (usize, u8))>,
}
/// Writes them over a range, going over the text once however many there are. `link` says how a link to a
/// web page is there, if there can be one. Returns where they end.
#[allow(clippy::too_many_arguments)]
pub fn write_paragraphs(a: &mut Tree, tx: &mut Elem, from: BodyPos, until: BodyPos, v: &[NewParagraph], link: &mut dyn FnMut(&str) -> Option<TextFormat>, format: &[TextFormat], pre: &str) -> BodyPos {
    let clean = |s: &str| s.replace(['\r', '\u{2029}'], " ").replace('\n', "\u{b}").chars().filter(|c| matches!(c, '\t' | '\u{b}') || !c.is_control()).collect::<String>();
    let lines: Vec<Vec<String>> = v.iter().map(|p| p.pieces.iter().map(|x| clean(&x.0)).collect()).collect();
    let text = lines.iter().map(|l| l.concat()).collect::<Vec<_>>().join("\n");
    let (from, until) = ordered(tx, from, until);
    let end = if from != until { replace(a, tx, from, until, &text, format, pre) } else { write(a, tx, from, &text, format, pre) };
    let mut found = vec![];
    for (k, (line, para)) in lines.iter().zip(v).enumerate() {
        let mut at = if k == 0 { from.i } else { 0 };
        for (s, (_, looks, to)) in line.iter().zip(&para.pieces) {
            let (a, b) = (at, at + s.len());
            at = b;
            let mut looks = looks.clone();
            looks.extend(to.as_ref().filter(|l| a < b && crate::is_safe_link(l)).and_then(|l| link(l)));
            found.push((BodyPos { p: from.p + k, i: a }, BodyPos { p: from.p + k, i: b }, looks));
        }
    }
    format_pieces(a, tx, &found, pre);
    for (k, para) in v.iter().enumerate() {
        for (f, now) in &para.changes {
            paragraphs_with(a, tx, from.p + k, from.p + k, f.clone(), &[*now], pre);
        }
    }
    end
}
/// What a stretch of a paragraph says itself of its letters, and not what it inherits.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OwnLook {
    pub begin: usize,
    pub end: usize,
    pub size: Option<f32>,
    pub font: bool,
    pub color: bool,
    pub highlight: bool,
}
/// Of each paragraph, whether it says how it is aligned and what its letters say.
pub fn own_looks(tx: &Elem) -> Vec<(bool, Vec<OwnLook>)> {
    let of = |p: &Elem| {
        let v = runs(p).into_iter().filter(|(_, a, b)| a < b).filter_map(|(k, begin, end)| {
            let r = elem(p, k)?.child("rPr")?;
            let font = r.child("latin").and_then(|l| l.attr("typeface")).is_some_and(|t| !t.starts_with('+'));
            let size = r.attr("sz").and_then(|s| s.parse::<f32>().ok()).map(|s| s / 100.).filter(|s| (1. ..=409.).contains(s));
            Some(OwnLook { begin, end, size, font, color: r.child("solidFill").is_some(), highlight: r.child("highlight").is_some() })
        });
        (p.child("pPr").is_some_and(|q| q.attr("algn").is_some()), v.collect())
    };
    tx.elems().filter(|e| e.is("p")).map(of).collect()
}
/// Changes the case of the letters between two places, each one with its format. Returns where
/// they end now. `case` gives how a stretch of a text is then.
pub fn letter_case(tx: &mut Elem, from: BodyPos, until: BodyPos, case: &dyn Fn(&str, usize, usize) -> String) -> BodyPos {
    let mut end = until;
    for pi in from.p..=until.p {
        let Some(p) = para_mut(tx, pi) else { break };
        let t = logical(p);
        let (d, h) = (if pi == from.p { whole(&t, from.i) } else { 0 }, if pi == until.p { whole(&t, until.i) } else { t.len() });
        let mut grown = 0isize;
        for (k, a, b) in runs(p) {
            let (x, y) = (d.max(a), h.min(b));
            let Some(r) = elem_mut(p, k).filter(|r| r.is("r") && x < y) else { continue };
            let s = format!("{}{}{}", &t[a..x], case(&t, x, y), &t[y..b]);
            grown += s.len() as isize - (b - a) as isize;
            set_t(r, &s);
        }
        if pi == until.p {
            end.i = h.saturating_add_signed(grown);
        }
    }
    end
}
/// The run properties at a place: of the letter before it, or else the first ones.
pub fn letters_at(tx: &Elem, pos: BodyPos) -> Option<&Elem> {
    let p = para(tx, pos.p)?;
    let v = runs(p);
    let k = v.iter().find(|(_, a, b)| *a < pos.i && pos.i <= *b).or_else(|| v.iter().find(|(_, a, b)| a < b));
    k.and_then(|x| elem(p, x.0)?.child("rPr")).or_else(|| p.child("endParaRPr"))
}
/// The look of what is written at a place: that of the letter before it, but for its link if that ends there.
pub fn look_of_new(tx: &Elem, pos: BodyPos) -> Option<Elem> {
    let mut look = letters_at(tx, pos)?.clone();
    if !para(tx, pos.p).is_some_and(|p| in_link(p, pos.i)) {
        unlink(&mut look);
    }
    Some(look)
}
/// The same with any change of the run properties.
pub fn format_with(a: &mut Tree, tx: &mut Elem, from: BodyPos, until: BodyPos, pre: &str, f: &mut dyn FnMut(&mut Tree, &mut Elem)) {
    let (from, until) = ordered(tx, from, until);
    for pi in from.p..=until.p {
        let Some(p) = para_mut(tx, pi) else { break };
        let mut p2 = p.clone();
        let n = child_len_total(&p2);
        let i0 = if pi == from.p { from.i.min(n) } else { 0 };
        let i1 = if pi == until.p { until.i.min(n) } else { n };
        if i0 < i1 {
            isolate(a, &mut p2, i1);
            isolate(a, &mut p2, i0);
            let inside: Vec<usize> = runs(&p2).into_iter().filter(|(_, s, e)| *s >= i0 && *e <= i1 && e > s).map(|t| t.0).collect();
            for k in inside {
                let Some(x) = elem_mut(&mut p2, k) else { continue };
                if math_run::of_elem(x).is_some() {
                    math_run::dress(a, x, f);
                    continue;
                }
                if !(x.is("r") || x.is("fld")) {
                    continue;
                }
                if x.child("rPr").is_none() {
                    let r = a.new(&name(pre, "rPr"));
                    x.children.insert(0, Child::E(r));
                }
                let mut r = x.child("rPr").cloned().expect("rPr");
                f(a, &mut r);
                *x.child_mut("rPr").expect("rPr") = r;
            }
        }
        // The same for what is typed at the end.
        if i1 == n && (i0 < i1 || n == 0) {
            if p2.child("endParaRPr").is_none() {
                let mut e = a.new(&name(pre, "endParaRPr"));
                e.set_attr("lang", &crate::text_language());
                let k = end_of(&p2);
                p2.children.insert(k, Child::E(e));
            }
            let mut r = p2.child("endParaRPr").cloned().expect("fin");
            f(a, &mut r);
            *p2.child_mut("endParaRPr").expect("fin") = r;
        }
        *para_mut(tx, pi).expect("párrafo") = p2;
    }
}

/// Gives their looks to several pieces of a text, in order and one after another, going over each
/// paragraph once: a page has thousands.
pub fn format_pieces(a: &mut Tree, tx: &mut Elem, pieces: &[(BodyPos, BodyPos, Vec<TextFormat>)], pre: &str) {
    let mut rest = pieces;
    for (n, p) in tx.elems_mut().filter(|e| e.is("p")).enumerate() {
        rest = &rest[rest.iter().take_while(|x| x.1.p < n).count()..];
        let total = child_len_total(p);
        let place = |b: BodyPos| if b.p < n { 0 } else if b.p > n { total } else { b.i.min(total) };
        let here: Vec<_> = rest.iter().take_while(|x| x.0.p <= n).filter(|x| !x.2.is_empty()).map(|x| (place(x.0), place(x.1), &x.2[..])).filter(|x| x.0 < x.1 || total == 0).collect();
        if !here.is_empty() {
            format_in(a, p, &here, total, pre);
        }
    }
}
fn format_in(a: &mut Tree, p: &mut Elem, pieces: &[(usize, usize, &[TextFormat])], total: usize, pre: &str) {
    let dress = |a: &mut Tree, e: &mut Elem, tag: &str, looks: &[TextFormat]| {
        if let Some(r) = e.child_mut(tag) {
            looks.iter().for_each(|f| apply(a, r, f, pre));
        }
    };
    let (mut at, mut k) = (0, 0);
    let old = std::mem::take(&mut p.children);
    p.children.reserve(old.len() + 2 * pieces.len());
    for h in old {
        let mut e = match h {
            Child::E(e) => e,
            h => {
                p.children.push(h);
                continue;
            }
        };
        let (from, end) = (at, at + child_len(&e));
        at = end;
        while pieces.get(k).is_some_and(|x| x.1 <= from) {
            k += 1;
        }
        if let Some(x) = pieces.get(k).filter(|x| x.0 <= from && from < end && end <= x.1 && math_run::of_elem(&e).is_some()) {
            math_run::dress(a, &mut e, &mut |a, r| x.2.iter().for_each(|f| apply(a, r, f, pre)));
        }
        if from == end || !(e.is("r") || e.is("fld")) || pieces.get(k).is_none_or(|x| x.0 >= end) {
            p.children.push(Child::E(e));
            continue;
        }
        if e.child("rPr").is_none() {
            let r = a.new(&name(pre, "rPr"));
            e.children.insert(0, Child::E(r));
        }
        // A field is all of it or nothing.
        if e.is("fld") {
            if let Some(x) = pieces.get(k).filter(|x| x.0 <= from && end <= x.1) {
                dress(a, &mut e, "rPr", x.2);
            }
            p.children.push(Child::E(e));
            continue;
        }
        let t = e.child("t").map_or(String::new(), |t| t.text());
        let (mut done, mut j) = (0, k);
        // Its text cut where a piece starts or ends: what is before each one, it, and what is left.
        while done < t.len() {
            let x = pieces.get(j).filter(|x| x.0 < end);
            let start = x.map_or(t.len(), |x| whole(&t, x.0.saturating_sub(from))).max(done);
            let stop = x.map_or(t.len(), |x| whole(&t, x.1.saturating_sub(from))).max(start);
            for (a0, b0, looks) in [(done, start, &[][..]), (start, stop, x.map_or(&[][..], |x| x.2))] {
                if a0 < b0 {
                    let mut c = if a0 == 0 { e.clone() } else { a.copy(&e) };
                    if b0 - a0 < t.len() {
                        set_t(&mut c, &t[a0..b0]);
                    }
                    dress(a, &mut c, "rPr", looks);
                    p.children.push(Child::E(c));
                }
            }
            (done, j) = (stop, j + 1);
        }
    }
    // The same for what is typed at the end.
    if let Some(x) = pieces.last().filter(|x| x.1 == total) {
        if p.child("endParaRPr").is_none() {
            let mut e = a.new(&name(pre, "endParaRPr"));
            e.set_attr("lang", &crate::text_language());
            let k = end_of(p);
            p.children.insert(k, Child::E(e));
        }
        // What is typed after a link is not in it.
        let looks: Vec<TextFormat> = x.2.iter().filter(|f| !matches!(f, TextFormat::Link(_))).cloned().collect();
        dress(a, p, "endParaRPr", &looks);
    }
}

/// Format of the paragraphs of a range. `level` and `bullet` are what is shown now.
pub fn paragraphs_with(a: &mut Tree, tx: &mut Elem, from: usize, until: usize, f: ParaFormat, current: &[(usize, u8)], pre: &str) {
    for pi in from.min(until)..=until.max(from) {
        let Some(p) = para_mut(tx, pi) else { break };
        let mut p2 = p.clone();
        if p2.child("pPr").is_none() {
            let e = a.new(&name(pre, "pPr"));
            let k = p2.children.iter().position(|h| matches!(h, Child::E(_))).unwrap_or(p2.children.len());
            p2.children.insert(k, Child::E(e));
        }
        let mut ppr = p2.child("pPr").cloned().expect("pPr");
        let largest = p2.children.iter().filter_map(|c| match c {
            Child::E(r) => Some(r),
            _ => None,
        });
        let largest = largest.filter_map(|r| r.child("rPr")?.attr("sz")?.parse::<i64>().ok()).fold(2400, i64::max).min(40_000);
        let (level, has_bullet) = current.get(pi - from.min(until)).copied().unwrap_or((0, 0));
        match f.clone() {
            ParaFormat::Align(k) => ppr.set_attr("algn", ["l", "ctr", "r", "just"][k as usize % 4]),
            ParaFormat::Direction(rtl, side) => {
                ppr.set_attr("rtl", if rtl { "1" } else { "0" });
                match side {
                    0 => ppr.set_attr("algn", "l"),
                    2 => ppr.set_attr("algn", "r"),
                    _ => {}
                }
            }
            ParaFormat::Level(d) => {
                let n = (level as i32 + d).clamp(0, 8);
                if n == 0 {
                    ppr.remove_attr("lvl");
                } else {
                    ppr.set_attr("lvl", &n.to_string());
                }
                // An indent of the previous level's own no longer applies.
                if let Some(left) = ppr.attr("marL").map(|m| m.parse::<i64>().unwrap_or(0)) {
                    let left = if has_bullet > 0 { 342_900 + 457_200 * n as i64 } else { left.saturating_add(457_200 * (n as i64 - level as i64)).clamp(0, 51_206_400) };
                    ppr.set_attr("marL", &left.to_string());
                }
            }
            ParaFormat::Spacing { line, before, after } => {
                for (k, v) in [("lnSpc", line), ("spcBef", before), ("spcAft", after)] {
                    let Some(v) = v else { continue };
                    ppr.remove(k);
                    // What ODF said of its lines, which is there.
                    if k == "lnSpc" {
                        ppr.remove("extLst");
                    }
                    let mut e = a.new(&name(pre, k));
                    let (kind, val) = match v {
                        Spacing::Lines(x) => ("spcPct", (x.clamp(0., 13.2) * 100_000.).round() as i64),
                        Spacing::Points(x) => ("spcPts", (x.clamp(0., 1584.) * 100.).round() as i64),
                    };
                    let mut c = a.new(&name(pre, kind));
                    c.set_attr("val", &val.to_string());
                    e.children.push(Child::E(c));
                    insert(&mut ppr, e, PPR_ORDER);
                }
            }
            ParaFormat::Right(v) => ppr.set_attr("marR", &((v.clamp(0., 4032.) * 12_700.).round() as i64).to_string()),
            ParaFormat::SignLook { color, size } => {
                if let Some(c) = color {
                    for k in ["buClrTx", "buClr"] {
                        ppr.remove(k);
                    }
                    let mut e = a.new(&name(pre, if c.is_some() { "buClr" } else { "buClrTx" }));
                    if let Some(c) = c {
                        e.children.push(Child::E(color_elem(a, pre, c)));
                    }
                    insert(&mut ppr, e, PPR_ORDER);
                }
                if let Some(v) = size {
                    for k in ["buSzTx", "buSzPct", "buSzPts"] {
                        ppr.remove(k);
                    }
                    let mut e = a.new(&name(pre, "buSzPct"));
                    e.set_attr("val", &((v.clamp(0.25, 4.) * 100_000.).round() as i64).to_string());
                    insert(&mut ppr, e, PPR_ORDER);
                }
            }
            ParaFormat::Tabs(stops) => {
                ppr.remove("tabLst");
                // Empty, not those of its style.
                let mut e = a.new(&name(pre, "tabLst"));
                for (at, kind) in stops.iter().take(MAX_STOPS) {
                    let mut t = a.new(&name(pre, "tab"));
                    t.set_attr("pos", &((at.clamp(0., 4032.) * 12_700.).round() as i64).to_string());
                    t.set_attr("algn", STOP_KINDS[*kind as usize % 4]);
                    e.children.push(Child::E(t));
                }
                insert(&mut ppr, e, PPR_ORDER);
            }
            ParaFormat::Indent { left, first } => {
                for (k, v, low) in [("marL", left, 0.), ("indent", first, -4032.)] {
                    if let Some(v) = v {
                        ppr.set_attr(k, &((v.clamp(low, 4032.) * 12_700.).round() as i64).to_string());
                    }
                }
            }
            ParaFormat::Bullet(_) | ParaFormat::Sign(_) | ParaFormat::Number(..) => {
                let k = match f {
                    ParaFormat::Bullet(k) => k,
                    ParaFormat::Sign(_) => 1,
                    _ => 2,
                };
                // Changing the sign keeps the indents the list already had.
                let keep = has_bullet > 0 && k > 0;
                for v in BULLETS {
                    ppr.remove(v);
                }
                let new_ones: Vec<Elem> = match k {
                    0 => {
                        ppr.set_attr("marL", "0");
                        ppr.set_attr("indent", "0");
                        vec![a.new(&name(pre, "buNone"))]
                    }
                    _ => {
                        if !keep {
                            // Large letters have large signs, and more room for them.
                            let hanging = largest * 285_750 / 2_000;
                            ppr.set_attr("marL", &(hanging + 457_200 * level as i64).to_string());
                            ppr.set_attr("indent", &(-hanging).to_string());
                        }
                        if k == 2 {
                            let (kind, start) = if let ParaFormat::Number(t, n) = f { (t, n.clamp(1, 32_767)) } else { ("arabicPeriod", 1) };
                            let mut n = a.new(&name(pre, "buAutoNum"));
                            n.set_attr("type", kind);
                            if start > 1 {
                                n.set_attr("startAt", &start.to_string());
                            }
                            // In the letters of the text, not in the font of the bullets of its style.
                            vec![a.new(&name(pre, "buFontTx")), n]
                        } else {
                            let mut fu = a.new(&name(pre, "buFont"));
                            fu.set_attr("typeface", "Arial");
                            let mut c = a.new(&name(pre, "buChar"));
                            c.set_attr("char", &if let ParaFormat::Sign(s) = f { s } else { '•' }.to_string());
                            vec![fu, c]
                        }
                    }
                };
                for n in new_ones {
                    insert(&mut ppr, n, PPR_ORDER);
                }
            }
        }
        *p2.child_mut("pPr").expect("pPr") = ppr;
        *para_mut(tx, pi).expect("párrafo") = p2;
    }
}

/// The text between two positions, with line breaks between paragraphs.
pub fn text_between(tx: &Elem, from: BodyPos, until: BodyPos) -> String {
    let (from, until) = if from <= until { (from, until) } else { (until, from) };
    let mut o = String::new();
    for (k, p) in tx.elems().filter(|e| e.is("p")).enumerate().skip(from.p).take(until.p + 1 - from.p) {
        let s = logical(p);
        let a = if k == from.p { whole(&s, from.i) } else { 0 };
        let b = if k == until.p { whole(&s, until.i) } else { s.len() };
        if k > from.p {
            o.push('\n');
        }
        o.push_str(&s[a..b.max(a)]);
    }
    o
}
#[cfg(test)]
pub fn text(tx: &Elem) -> String {
    let n = para_count(tx);
    text_between(tx, BodyPos::default(), BodyPos { p: n.saturating_sub(1), i: usize::MAX })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn body(s: &str) -> Tree {
        Tree::read(format!("<p:txBody xmlns:p='p' xmlns:a='a'><a:bodyPr/><a:lstStyle/>{s}</p:txBody>").as_bytes()).unwrap()
    }
    fn xml(a: &Tree) -> String {
        let s = String::from_utf8(a.write()).unwrap();
        s[s.find("<a:lstStyle/>").unwrap() + 13..s.len() - 11].to_string()
    }
    fn in_body(a: &mut Tree, f: impl FnOnce(&mut Tree, &mut Elem, &str) -> BodyPos) -> BodyPos {
        let id = a.root.id;
        with_body(a, id, f).unwrap()
    }
    const P: &str = "<a:p><a:r><a:rPr lang='es-ES' b='1'/><a:t>Hola </a:t></a:r><a:r><a:rPr lang='es-ES'/><a:t>mundo</a:t></a:r><a:endParaRPr lang='es-ES'/></a:p>";

    #[test]
    fn a_vertical_tab_breaks_the_line() {
        let says = |a: &Tree| logical(a.root.elems().find(|e| e.is("p")).unwrap());
        for (at, text, now) in [(5, "a\u{b}\u{b}b", "Hola a\n\nbmundo"), (0, "\u{b}", "\nHola mundo"), (10, "x\u{b}", "Hola mundox\n"), (2, "\u{b}ñ\u{b}", "Ho\nñ\nla mundo")] {
            let mut a = body(P);
            let end = in_body(&mut a, |a, t, p| write(a, t, BodyPos { p: 0, i: at }, text, &[], p));
            assert_eq!((says(&a).as_str(), end.i), (now, at + text.len()));
            // They look as the letters around them.
            assert!(xml(&a).contains("<a:br><a:rPr") && xml(&a).ends_with("<a:endParaRPr lang='es-ES'/></a:p>"), "{}", xml(&a));
        }
        let mut a = body("<a:p/>");
        in_body(&mut a, |a, t, p| write(a, t, BodyPos::default(), "\u{b}", &[], p));
        assert_eq!(says(&a), "\n");
        // Many go at once: as text and as pieces.
        let mut a = body(P);
        let lines = "ab\u{b}".repeat(20_000);
        let t0 = testdir::CpuTimer::start();
        in_body(&mut a, |a, t, p| write(a, t, BodyPos::default(), &lines, &[], p));
        assert!(t0.elapsed().as_secs_f64() < 2. && says(&a).matches('\n').count() == 20_000);
    }
    #[test]
    fn what_replaces_a_text_looks_like_it() {
        let whole = "<a:p><a:r><a:rPr lang='es-ES' b='1' sz='2400'/><a:t>Hola</a:t></a:r><a:endParaRPr lang='es-ES'/></a:p>";
        let mut a = body(whole);
        in_body(&mut a, |a, t, p| replace(a, t, BodyPos { p: 0, i: 0 }, BodyPos { p: 0, i: 4 }, "Adiós\nmundo", &[], p));
        assert!(!xml(&a).contains("<a:rPr lang='es-ES'/>") && xml(&a).matches("<a:rPr lang='es-ES' b='1' sz='2400'/>").count() == 2, "{}", xml(&a));
        // The first word in bold, written again: the one after it does not count.
        let mut a = body(P);
        in_body(&mut a, |a, t, p| replace(a, t, BodyPos { p: 0, i: 5 }, BodyPos { p: 0, i: 0 }, "Eh ", &[TextFormat::Italic(true)], p));
        let x = xml(&a).replace('"', "'");
        assert!(x.contains("b='1' i='1'/><a:t>Eh </a:t>"), "{x}");
        // Deleted first and then written.
        let mut a = body(whole);
        in_body(&mut a, |a, t, p| delete(a, t, BodyPos { p: 0, i: 0 }, BodyPos { p: 0, i: 4 }, p));
        in_body(&mut a, |a, t, p| write(a, t, BodyPos::default(), "Ya", &[], p));
        assert!(xml(&a).replace('"', "'").contains("sz='2400'/><a:t>Ya</a:t>"), "{}", xml(&a));
    }
    /// In one go it is as one by one.
    #[test]
    fn many_pieces_at_once() {
        let lines = "<a:p><a:pPr lvl='1'/><a:r><a:rPr sz='900'/><a:t>uno día dos</a:t></a:r><a:br/><a:r><a:t>tres</a:t></a:r><a:fld id='x' type='slidenum'><a:rPr/><a:t>12</a:t></a:fld></a:p><a:p><a:endParaRPr sz='800'/></a:p><a:p><a:r><a:t>ñandú</a:t></a:r><a:endParaRPr sz='700'/></a:p>";
        let looks = [vec![TextFormat::Bold(true)], vec![], vec![TextFormat::Italic(true), TextFormat::Size(20.)], vec![TextFormat::Color(Some(0xFF0000))]];
        let places: Vec<BodyPos> = [0, 1, 2].iter().zip([19, 0, 7]).flat_map(|(p, n)| (0..=n).map(|i| BodyPos { p: *p, i })).collect();
        for step in 1..9 {
            for first in 0..5 {
                let cuts: Vec<BodyPos> = places.iter().copied().skip(first).step_by(step).collect();
                let v: Vec<_> = cuts.windows(2).enumerate().map(|(k, w)| (w[0], w[1], looks[(k + first) % 4].clone())).collect();
                let (mut a, mut b) = (body(lines), body(lines));
                in_body(&mut a, |a, t, p| {
                    format_pieces(a, t, &v, p);
                    BodyPos::default()
                });
                in_body(&mut b, |a, t, p| {
                    for (from, until, look) in &v {
                        look.iter().for_each(|f| format_value(a, t, *from, *until, f, p));
                    }
                    BodyPos::default()
                });
                assert_eq!(text(&a.root), text(&b.root));
                // Cut or not where nothing changes, each letter is the same.
                let seen = |t: &Tree| -> Vec<(usize, String, String)> {
                    let look = |e: Option<&Elem>| e.map_or(String::new(), |r| { let mut o = String::new(); r.write(&mut o); o }).replace("<a:rPr/>", "");
                    // An empty paragraph where one ends and another one starts is of the second.
                    t.root.elems().filter(|e| e.is("p")).enumerate().filter(|x| x.0 != 1).flat_map(|(n, p)| p.elems().flat_map(move |e| {
                        let letters = e.child("t").map_or(String::new(), |t| t.text());
                        let own = if e.is("endParaRPr") { look(Some(e)) } else { look(e.child("rPr")) };
                        letters.chars().map(|c| (n, c.to_string(), own.clone())).chain(e.is("endParaRPr").then(|| (n, String::new(), own.clone()))).collect::<Vec<_>>()
                    })).collect()
                };
                assert_eq!(seen(&a), seen(&b), "{step} {first}");
            }
        }
        let mut a = body(lines);
        in_body(&mut a, |a, t, p| {
            format_pieces(a, t, &[(places[0], places[places.len() - 1], looks[0].clone())], p);
            BodyPos::default()
        });
        let x = xml(&a);
        assert_eq!((x.matches("<a:r>").count(), x.matches("b=\"1\"").count()), (3, 7), "{x}");
    }
    /// What is next to a link is not in it, and what is in the middle is.
    #[test]
    fn a_link_ends_with_its_letters() {
        const L: &str = "<a:p><a:r><a:rPr b='1'><a:hlinkClick id='rId1'/></a:rPr><a:t>web</a:t></a:r></a:p>";
        let linked = |x: &str| -> String {
            // The text in links, and between brackets, that out of them.
            x.split("<a:r>").skip(1).map(|r| {
                let t = &r[r.find("<a:t>").unwrap() + 5..r.find("</a:t>").unwrap()];
                assert!(r.contains("b='1'") || r.contains("b=\"1\""), "{r}");
                if r.contains("hlinkClick") { t.to_string() } else { format!("[{t}]") }
            }).collect()
        };
        let at = |p: usize, i: usize| BodyPos { p, i };
        for (i, text, then) in [(3, " y", "web[ y]"), (0, "la ", "[la ]web"), (2, "x", "wexb")] {
            for look in [vec![], vec![TextFormat::Italic(true)]] {
                let mut a = body(L);
                let end = in_body(&mut a, |a, t, p| write(a, t, at(0, i), text, &look, p));
                let now = xml(&a);
                assert_eq!(linked(&now), if look.is_empty() || i != 2 { then.to_string() } else { "wexb".into() }, "{now}");
                // And so is what goes on.
                in_body(&mut a, |a, t, p| write(a, t, end, "z", &[], p));
                assert_eq!(linked(&xml(&a)).matches('[').count(), (i != 2) as usize, "{}", xml(&a));
            }
        }
        // A new line and a new paragraph at its end, and one before it.
        let mut a = body(L);
        in_body(&mut a, |a, t, p| {
            let at = line_break(a, t, at(0, 3), p);
            let at = write(a, t, at, "one", &[], p);
            let at = split(a, t, at, p);
            write(a, t, at, "two", &[], p)
        });
        assert_eq!(linked(&xml(&a)), "web[one][two]", "{}", xml(&a));
        assert_eq!(xml(&a).matches("hlinkClick").count(), 1, "{}", xml(&a));
        let mut a = body(L);
        in_body(&mut a, |a, t, p| {
            split(a, t, at(0, 0), p);
            write(a, t, at(0, 0), "up", &[], p)
        });
        assert_eq!(linked(&xml(&a)), "[up]web", "{}", xml(&a));
        // A field and an object after it; two links together are two.
        let mut a = body(L);
        in_body(&mut a, |a, t, p| write_field(a, t, at(0, 3), "7", ("slidenum", "{X}"), &[], p));
        assert_eq!(xml(&a).matches("hlinkClick").count(), 1, "{}", xml(&a));
        let two = L.replace("</a:p>", "<a:r><a:rPr b='1'><a:hlinkClick id='rId2'/></a:rPr><a:t>otra</a:t></a:r></a:p>");
        let mut a = body(&two);
        in_body(&mut a, |a, t, p| write(a, t, at(0, 3), " y ", &[], p));
        assert_eq!(linked(&xml(&a)), "web[ y ]otra");
        // In pieces of one link it is in it. What is written over one, or over its beginning, is of it.
        let mut a = body(&two.replace("rId2", "rId1"));
        in_body(&mut a, |a, t, p| write(a, t, at(0, 3), "-", &[], p));
        assert_eq!(linked(&xml(&a)), "web-otra");
        for (from, until, then) in [(0, 3, "x"), (0, 2, "xb"), (1, 3, "wx")] {
            let mut a = body(L);
            in_body(&mut a, |a, t, p| replace(a, t, at(0, from), at(0, until), "x", &[], p));
            assert_eq!(linked(&xml(&a)), then);
        }
        // Once all of it is deleted, it is no more.
        let mut a = body(L);
        in_body(&mut a, |a, t, p| {
            let at = delete(a, t, at(0, 0), at(0, 3), p);
            write(a, t, at, "new", &[], p)
        });
        assert_eq!(linked(&xml(&a)), "[new]");
        // As others write them, with the look of a link.
        let mut a = body(&L.replace("<a:hlinkClick", "<a:solidFill><a:schemeClr val='hlink'/></a:solidFill><a:hlinkClick").replace("b='1'", "b='1' u='sng'"));
        in_body(&mut a, |a, t, p| write(a, t, at(0, 3), " y", &[], p));
        assert_eq!((xml(&a).matches("sng").count(), xml(&a).matches("schemeClr").count()), (1, 1), "{}", xml(&a));
    }
    #[test]
    fn types_and_deletes() {
        let mut a = body(P);
        let r = in_body(&mut a, |a, t, p| write(a, t, BodyPos { p: 0, i: 5 }, "gran ", &[], p));
        assert_eq!(r, BodyPos { p: 0, i: 10 });
        assert_eq!(text(&a.root), "Hola gran mundo");
        // What is typed follows the run before it, in bold.
        assert!(xml(&a).contains("<a:t>Hola gran </a:t>"));
        in_body(&mut a, |a, t, p| delete(a, t, BodyPos { p: 0, i: 3 }, BodyPos { p: 0, i: 12 }, p));
        assert_eq!(text(&a.root), "Holndo");
        in_body(&mut a, |a, t, p| delete(a, t, BodyPos { p: 0, i: 0 }, BodyPos { p: 0, i: 6 }, p));
        assert_eq!(text(&a.root), "");
        assert_eq!(xml(&a), "<a:p><a:endParaRPr lang='es-ES'/></a:p>");
        in_body(&mut a, |a, t, p| write(a, t, BodyPos::default(), "Nuevo\nDos", &[TextFormat::Italic(true)], p));
        assert_eq!(text(&a.root), "Nuevo\nDos");
        assert!(xml(&a).contains("<a:rPr lang=\"es-ES\" i=\"1\"/><a:t>Nuevo</a:t>"), "{}", xml(&a));
    }
    /// Cut a whole paragraph and the next one keeps its level; put back, both are as they were.
    #[test]
    fn a_whole_paragraph_goes_and_comes_back() {
        let lines = "<a:p><a:pPr algn='ctr'/><a:r><a:rPr b='1'/><a:t>One</a:t></a:r></a:p><a:p><a:pPr lvl='2'/><a:r><a:rPr i='1'/><a:t>Two</a:t></a:r><a:endParaRPr sz='900'/></a:p><a:p><a:pPr lvl='1'/><a:r><a:t>Three</a:t></a:r></a:p>";
        let mut a = body(lines);
        let was = xml(&a);
        let (from, until) = (BodyPos::default(), BodyPos { p: 1, i: 0 });
        let v = chosen(&a.root, from, until).0;
        in_body(&mut a, |a, t, p| delete(a, t, from, until, p));
        assert_eq!(xml(&a), was[was.find("</a:p>").unwrap() + 6..]);
        in_body(&mut a, |a, t, p| paste(a, t, from, from, v, p));
        let plain = |s: String| s.replace("<a:endParaRPr sz='900'/>", "");
        assert_eq!(plain(xml(&a)), plain(was));
        // Up to the middle of the next one, which stays as it was too.
        in_body(&mut a, |a, t, p| delete(a, t, from, BodyPos { p: 1, i: 1 }, p));
        assert!(xml(&a).starts_with("<a:p><a:pPr lvl='2'/><a:r><a:rPr i='1'/><a:t>wo</a:t>"), "{}", xml(&a));
        // From inside the first one, or with nothing left of the last, it is the first one that stays.
        for (from, until) in [(BodyPos { p: 0, i: 1 }, BodyPos { p: 1, i: 1 }), (BodyPos::default(), BodyPos { p: 2, i: 5 })] {
            let mut a = body(lines);
            in_body(&mut a, |a, t, p| delete(a, t, from, until, p));
            assert!(xml(&a).starts_with("<a:p><a:pPr algn='ctr'/>"), "{}", xml(&a));
        }
    }
    #[test]
    fn splits_and_joins_paragraphs() {
        let mut a = body(&P.replace("<a:p>", "<a:p><a:pPr algn='ctr'/>"));
        let r = in_body(&mut a, |a, t, p| split(a, t, BodyPos { p: 0, i: 2 }, p));
        assert_eq!(r, BodyPos { p: 1, i: 0 });
        assert_eq!(text(&a.root), "Ho\nla mundo");
        assert_eq!(xml(&a).matches("algn='ctr'").count(), 2, "{}", xml(&a));
        in_body(&mut a, |a, t, p| split(a, t, BodyPos { p: 1, i: 8 }, p));
        assert_eq!(text(&a.root), "Ho\nla mundo\n");
        let r = in_body(&mut a, |a, t, p| delete(a, t, BodyPos { p: 0, i: 2 }, BodyPos { p: 1, i: 0 }, p));
        assert_eq!((r, text(&a.root)), (BodyPos { p: 0, i: 2 }, "Hola mundo\n".into()));
        in_body(&mut a, |a, t, p| delete(a, t, BodyPos { p: 0, i: 1 }, BodyPos { p: 1, i: 0 }, p));
        assert_eq!(text(&a.root), "H");
        assert_eq!(para_count(&a.root), 1);
    }
    #[test]
    fn the_language_of_a_stretch() {
        let mut a = body(P);
        let mut to = |l: &str| {
            in_body(&mut a, |a, t, p| {
                format_value(a, t, BodyPos { p: 0, i: 0 }, BodyPos { p: 0, i: 10 }, &TextFormat::Language(l.into()), p);
                BodyPos::default()
            });
            xml(&a).replace('"', "'")
        };
        let x = to("en-GB");
        assert!(x.contains("lang='en-GB'") && !x.contains("<a:rPr lang='es-ES'"), "{x}");
        // Not checked, it still says which one it is.
        let x = to("zxx");
        assert!(x.contains("lang='en-GB' noProof='1'"), "{x}");
        let x = to("");
        assert!(!x.contains("noProof") && !x.contains("en-GB"), "{x}");
    }
    #[test]
    fn format_by_range() {
        let mut a = body(P);
        in_body(&mut a, |a, t, p| {
            format_value(a, t, BodyPos { p: 0, i: 2 }, BodyPos { p: 0, i: 7 }, &TextFormat::Color(Some(0xFF0000)), p);
            BodyPos::default()
        });
        assert_eq!(text(&a.root), "Hola mundo");
        let s = xml(&a);
        assert!(s.contains("<a:t>Ho</a:t>") && s.contains("<a:t>la </a:t>") && s.contains("<a:t>mu</a:t>") && s.contains("<a:t>ndo</a:t>"), "{s}");
        assert_eq!(s.matches("FF0000").count(), 2, "{s}");
        in_body(&mut a, |a, t, p| {
            format_value(a, t, BodyPos { p: 0, i: 0 }, BodyPos { p: 0, i: 10 }, &TextFormat::Size(32.), p);
            paragraphs_with(a, t, 0, 0, ParaFormat::Bullet(1), &[(0, 0)], p);
            paragraphs_with(a, t, 0, 0, ParaFormat::Align(1), &[(0, 1)], p);
            BodyPos::default()
        });
        let s = xml(&a);
        assert_eq!(s.matches("sz=\"3200\"").count(), 5, "también el final: {s}");
        assert!(s.starts_with("<a:p><a:pPr marL=\"457200\" indent=\"-457200\" algn=\"ctr\"><a:buFont typeface=\"Arial\"/><a:buChar char=\"•\"/></a:pPr>"), "{s}");
        assert_eq!(text_between(&a.root, BodyPos { p: 0, i: 3 }, BodyPos { p: 0, i: 6 }), "a m");
    }
    #[test]
    fn breaks_and_fields_count() {
        let mut a = body("<a:p><a:r><a:t>uno</a:t></a:r><a:br/><a:fld type='slidenum'><a:t>7</a:t></a:fld></a:p>");
        assert_eq!(text(&a.root), "uno\n7");
        in_body(&mut a, |a, t, p| write(a, t, BodyPos { p: 0, i: 4 }, "n.º ", &[], p));
        assert_eq!(text(&a.root), "uno\nn.º 7");
        in_body(&mut a, |a, t, p| delete(a, t, BodyPos { p: 0, i: 2 }, BodyPos { p: 0, i: 5 }, p));
        assert_eq!(text(&a.root), "un.º 7");
        let p = in_body(&mut a, |a, t, p| line_break(a, t, BodyPos { p: 0, i: 2 }, p));
        assert_eq!((text(&a.root).as_str(), p), ("un\n.º 7", BodyPos { p: 0, i: 3 }));
        in_body(&mut a, |a, t, p| write(a, t, BodyPos { p: 0, i: 3 }, "n", &[], p));
        assert_eq!(text(&a.root), "un\nn.º 7");
        // Garbage: out-of-place positions break nothing.
        in_body(&mut a, |a, t, p| line_break(a, t, BodyPos { p: 9, i: 99 }, p));
        in_body(&mut a, |a, t, p| write(a, t, BodyPos { p: 9, i: 99 }, "x", &[], p));
        in_body(&mut a, |a, t, p| delete(a, t, BodyPos { p: 0, i: 99 }, BodyPos { p: 5, i: 0 }, p));
        in_body(&mut a, |a, t, p| split(a, t, BodyPos { p: 0, i: 999 }, p));
    }
    /// A place inside a letter is the one before it, whatever is done there.
    #[test]
    fn places_inside_a_letter() {
        const T: &str = "aé١ß";
        type Op = fn(&mut Tree, &mut Elem, BodyPos, BodyPos, &str) -> BodyPos;
        let ops: [Op; 6] = [
            |a, t, x, _, p| write(a, t, x, "ñ", &[], p),
            |a, t, x, y, p| replace(a, t, x, y, "ñ", &[TextFormat::Bold(true)], p),
            |a, t, x, y, p| delete(a, t, x, y, p),
            |a, t, x, _, p| line_break(a, t, x, p),
            |a, t, x, _, p| split(a, t, x, p),
            |a, t, x, y, p| {
                format_value(a, t, x, y, &TextFormat::Italic(true), p);
                letter_case(t, x, y, &|t, a, b| t[a..b].to_uppercase())
            },
        ];
        for (n, op) in ops.iter().enumerate() {
            for (x, y) in (0..=T.len() + 1).flat_map(|x| (0..=T.len() + 1).map(move |y| (x, y))) {
                let done = |x: usize, y: usize| {
                    let mut a = body(P);
                    in_body(&mut a, |a, t, p| {
                        let end = BodyPos { p: 0, i: usize::MAX };
                        replace(a, t, BodyPos::default(), end, T, &[], p)
                    });
                    let r = in_body(&mut a, |a, t, p| op(a, t, BodyPos { p: 0, i: x }, BodyPos { p: 0, i: y }, p));
                    (r, text(&a.root))
                };
                let (r, s) = done(x, y);
                assert_eq!((r, s.clone()), done(whole(T, x), whole(T, y)), "{n}: {x}..{y}");
                assert!(s.split('\n').nth(r.p).is_some_and(|s| s.is_char_boundary(r.i)) || n == 3, "{n}: {x}..{y}");
            }
        }
    }
}
