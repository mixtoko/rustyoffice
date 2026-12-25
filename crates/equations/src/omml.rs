//! Office Math (OMML), what Word stores in `m:oMath` and `m:oMathPara`.
use crate::model::*;
use ooxml::tree::escape;
use ooxml::xml::Node;
use std::fmt::Write;

pub const SPACE_M: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
const MAX_DEPTH: usize = 48;
/// Anything bigger is not a real formula: it is cut short so it does not take long.
const MAX_ITEMS: usize = 20_000;

struct DocReader {
    depth: usize,
    count: usize,
}

/// Reads an `m:oMath` (or any container of math content).
pub fn read(n: &Node) -> Equation {
    let mut l = DocReader { depth: 0, count: 0 };
    let mut root = l.row(n);
    compact(&mut root);
    let mut e = Equation::fresh(root, false);
    // The text size of the first run with a size of its own.
    let mut size = None;
    n.walk(&mut |x| {
        if size.is_none() && x.is("sz") {
            size = x.num::<u16>("val").filter(|v| (2..=3276).contains(v));
        }
    });
    e.half_points = size;
    e
}

/// Each child of an `m:oMath`, with what it means on its own. Used to keep what does not change.
pub fn pieces(n: &Node) -> Vec<Row> {
    let mut l = DocReader { depth: 0, count: 0 };
    n.children
        .iter()
        .map(|h| {
            let mut v = vec![];
            l.elem(h, &mut v);
            v
        })
        .collect()
}

fn val<'a>(pr: Option<&'a Node>, k: &str) -> Option<&'a str> {
    pr?.child(k).map(|x| x.attr("val").unwrap_or(""))
}
fn active(pr: Option<&Node>, k: &str) -> Option<bool> {
    pr?.child(k).map(|x| x.active())
}
fn character(pr: Option<&Node>, k: &str, default: char) -> char {
    match val(pr, k) {
        Some(v) => v.chars().next().unwrap_or(default),
        None => default,
    }
}

impl DocReader {
    fn row(&mut self, n: &Node) -> Row {
        let mut v = vec![];
        self.depth += 1;
        if self.depth <= MAX_DEPTH {
            for h in &n.children {
                self.elem(h, &mut v);
            }
        }
        self.depth -= 1;
        v
    }
    fn arg(&mut self, n: &Node, k: &str) -> Row {
        n.child(k).map(|x| self.row(x)).unwrap_or_default()
    }
    fn elem(&mut self, x: &Node, v: &mut Row) {
        self.count += 1;
        if self.count > MAX_ITEMS {
            return;
        }
        let pr = x.children.iter().find(|h| h.name.ends_with("Pr") && !h.is("rPr") && !h.is("ctrlPr"));
        let e = match &*x.name {
            "r" => return self.run(x, v),
            "oMath" | "oMathPara" | "e" | "sdt" | "sdtContent" | "ins" | "smartTag" | "customXml" | "moveTo" => {
                self.depth += 1;
                if self.depth <= MAX_DEPTH {
                    for h in &x.children {
                        self.elem(h, v);
                    }
                }
                self.depth -= 1;
                return;
            }
            "f" => {
                let kind = match val(pr, "type") {
                    Some("skw") => FracKind::Skewed,
                    Some("lin") => FracKind::Linear,
                    Some("noBar") => FracKind::NoBar,
                    _ => FracKind::Bar,
                };
                Elem::Frac { num: self.arg(x, "num"), den: self.arg(x, "den"), kind }
            }
            "sSub" => Elem::Indices { base: self.arg(x, "e"), sub: Some(self.arg(x, "sub")), sup: None },
            "sSup" => Elem::Indices { base: self.arg(x, "e"), sub: None, sup: Some(self.arg(x, "sup")) },
            "sSubSup" => Elem::Indices { base: self.arg(x, "e"), sub: Some(self.arg(x, "sub")), sup: Some(self.arg(x, "sup")) },
            "sPre" => Elem::Previous { base: self.arg(x, "e"), sub: self.arg(x, "sub"), sup: self.arg(x, "sup") },
            "rad" => {
                let hidden = active(pr, "degHide").unwrap_or(false);
                let g = self.arg(x, "deg");
                Elem::Root { degree: (!hidden && !g.is_empty()).then_some(g), base: self.arg(x, "e") }
            }
            "nary" => {
                let op = character(pr, "chr", '∫');
                let limits = match val(pr, "limLoc") {
                    Some("subSup") => Limits::Side,
                    Some("undOvr") => Limits::Below,
                    _ if crate::letters::is_integral(op) => Limits::Side,
                    _ => Limits::Below,
                };
                let sub = (!active(pr, "subHide").unwrap_or(false)).then(|| self.arg(x, "sub"));
                let sup = (!active(pr, "supHide").unwrap_or(false)).then(|| self.arg(x, "sup"));
                Elem::Nary {
                    op,
                    sub: sub.filter(|s| !s.is_empty()),
                    sup: sup.filter(|s| !s.is_empty()),
                    base: self.arg(x, "e"),
                    limits,
                    grows: active(pr, "grow").unwrap_or(false),
                }
            }
            "d" => {
                let side = |k: &str, d: &str| val(pr, k).map(str::to_string).unwrap_or_else(|| d.to_string());
                let parts = x.all_items("e").map(|e| self.row(e)).collect();
                Elem::Delim { opener: side("begChr", "("), closes: side("endChr", ")"), sep: side("sepChr", "|"), parts, grows: active(pr, "grow").unwrap_or(true) }
            }
            "m" => {
                let rows: Vec<Vec<Row>> = x.all_items("mr").map(|r| r.all_items("e").map(|e| self.row(e)).collect()).collect();
                Elem::Matrix(rows)
            }
            "eqArr" => Elem::Equations(x.all_items("e").map(|e| self.row(e)).collect()),
            "func" => Elem::Function { name: self.arg(x, "fName"), arg: self.arg(x, "e") },
            "acc" => Elem::Accent { chr: character(pr, "chr", '\u{302}'), base: self.arg(x, "e") },
            "bar" => Elem::Bar { top: val(pr, "pos") == Some("top"), base: self.arg(x, "e") },
            "groupChr" => {
                let top = val(pr, "pos") == Some("top");
                Elem::Brace { chr: character(pr, "chr", '⏟'), top, base: self.arg(x, "e") }
            }
            "limLow" => Elem::Limit { base: self.arg(x, "e"), lim: self.arg(x, "lim"), bottom: true },
            "limUpp" => Elem::Limit { base: self.arg(x, "e"), lim: self.arg(x, "lim"), bottom: false },
            "box" => Elem::Rect { base: self.arg(x, "e"), border: false },
            "borderBox" => Elem::Rect { base: self.arg(x, "e"), border: true },
            "phant" => {
                let b = self.arg(x, "e");
                if active(pr, "show").unwrap_or(true) {
                    v.extend(b);
                    return;
                }
                Elem::Phantom(b)
            }
            "fldSimple" | "hyperlink" => {
                for h in &x.children {
                    self.elem(h, v);
                }
                return;
            }
            _ => return,
        };
        v.push(e);
    }
    /// `m:r` or `w:r`: text with its style.
    fn run(&mut self, x: &Node, v: &mut Row) {
        let pr = x.child("rPr").filter(|p| p.children.iter().any(|h| matches!(&*h.name, "sty" | "scr" | "nor" | "lit" | "brk" | "aln")));
        let mut e = Style::default();
        if let Some(pr) = pr {
            e.letter = match val(Some(pr), "sty") {
                Some("p") => Char::Upright,
                Some("b") => Char::Bold,
                Some("i") => Char::Italic,
                Some("bi") => Char::BoldItalic,
                _ => Char::Auto,
            };
            e.family = match val(Some(pr), "scr") {
                Some("script") => Family::Script,
                Some("fraktur") => Family::Fraktur,
                Some("double-struck") => Family::DoubleStruck,
                Some("sans-serif") => Family::SansSerif,
                Some("monospace") => Family::Fixed,
                _ => Family::Roman,
            };
            e.normal = active(Some(pr), "nor").unwrap_or(false);
            if e.normal && e.letter == Char::Auto {
                e.letter = Char::Upright;
            }
        }
        let mut t = String::new();
        for h in &x.children {
            match &*h.name {
                "t" | "delText" => t.push_str(&h.text),
                "tab" => t.push(' '),
                "sym" => t.extend(h.attr("char").and_then(|c| u32::from_str_radix(c, 16).ok()).and_then(char::from_u32).filter(|c| !matches!(*c as u32, 0xF000..=0xF0FF))),
                _ => {}
            }
        }
        // Function names without a style of their own are upright, as LibreOffice and Word show them.
        if e.letter == Char::Auto && !e.normal && crate::syntax::is_function(&t) {
            e.letter = Char::Upright;
        }
        if !t.is_empty() {
            v.push(Elem::Text(t, e));
        }
    }
}

// ---------- Writing ----------

/// The equation of an `a14:m`. Several, one under another, are the lines of a single one.
pub fn read_all(m: &Node) -> Equation {
    let display = m.child("oMathPara");
    let mut all: Vec<Equation> = display.unwrap_or(m).all_items("oMath").map(read).collect();
    let mut e = match all.len() {
        0 | 1 => all.pop().unwrap_or_else(|| Equation::fresh(vec![], false)),
        _ => Equation::fresh(vec![Elem::Equations(all.into_iter().map(|e| e.root).collect())], false),
    };
    (e.block, e.half_points) = (display.is_some(), None);
    e
}

/// The equation as `m:oMath`, with its namespace; inside `m:oMathPara` if it is a display one.
pub fn write(e: &Equation) -> String {
    let mut s = String::new();
    if e.block {
        let _ = write!(s, "<m:oMathPara xmlns:m=\"{SPACE_M}\"><m:oMath>");
    } else {
        let _ = write!(s, "<m:oMath xmlns:m=\"{SPACE_M}\">");
    }
    row(&e.root, &word_look(e.half_points), &mut s);
    s.push_str(if e.block { "</m:oMath></m:oMathPara>" } else { "</m:oMath>" });
    s
}
/// Only the content, to put inside an `m:oMath` that already exists.
pub fn write_row(f: &Row, half_points: Option<u16>) -> String {
    write_with(f, &word_look(half_points))
}
/// How the letters of a run of Word look: its font, and the size if the equation has one of its own.
fn word_look(half_points: Option<u16>) -> impl Fn(Style) -> String {
    let size = half_points.map(|t| format!("<w:sz w:val=\"{t}\"/><w:szCs w:val=\"{t}\"/>")).unwrap_or_default();
    move |_| format!("<w:rPr><w:rFonts w:ascii=\"Cambria Math\" w:hAnsi=\"Cambria Math\"/>{size}</w:rPr>")
}
/// The content, with the properties that `look` gives to the letters of each run: each kind of document has its own.
pub fn write_with(f: &Row, look: Look) -> String {
    let mut s = String::new();
    row(f, look, &mut s);
    s
}
type Look<'a> = &'a dyn Fn(Style) -> String;

fn row(f: &Row, look: Look, s: &mut String) {
    for e in f {
        elem(e, look, s);
    }
}
fn arg(k: &str, f: &Row, look: Look, s: &mut String) {
    if f.is_empty() {
        let _ = write!(s, "<m:{k}/>");
        return;
    }
    let _ = write!(s, "<m:{k}>");
    row(f, look, s);
    let _ = write!(s, "</m:{k}>");
}
fn chr(k: &str, c: &str) -> String {
    format!("<m:{k} m:val=\"{}\"/>", escape(c))
}

fn elem(e: &Elem, look: Look, s: &mut String) {
    let a = |k: &str, f: &Row, s: &mut String| arg(k, f, look, s);
    match e {
        Elem::Text(t, est) => {
            s.push_str("<m:r>");
            let mut pr = String::new();
            let sty = match est.letter {
                Char::Auto => None,
                Char::Upright => Some("p"),
                Char::Italic => Some("i"),
                Char::Bold => Some("b"),
                Char::BoldItalic => Some("bi"),
            };
            let scr = match est.family {
                Family::Roman => None,
                Family::Script => Some("script"),
                Family::Fraktur => Some("fraktur"),
                Family::DoubleStruck => Some("double-struck"),
                Family::SansSerif => Some("sans-serif"),
                Family::Fixed => Some("monospace"),
            };
            if est.normal {
                pr.push_str("<m:nor/>");
            }
            if let Some(v) = scr {
                let _ = write!(pr, "<m:scr m:val=\"{v}\"/>");
            }
            if let Some(v) = sty.filter(|v| !(est.normal && *v == "p")) {
                let _ = write!(pr, "<m:sty m:val=\"{v}\"/>");
            }
            if !pr.is_empty() {
                let _ = write!(s, "<m:rPr>{pr}</m:rPr>");
            }
            s.push_str(&look(*est));
            let spacing = if t.starts_with(' ') || t.ends_with(' ') { " xml:space=\"preserve\"" } else { "" };
            let _ = write!(s, "<m:t{spacing}>{}</m:t></m:r>", escape(t));
        }
        Elem::Frac { num, den, kind } => {
            s.push_str("<m:f>");
            let t = match kind {
                FracKind::Bar => None,
                FracKind::Skewed => Some("skw"),
                FracKind::Linear => Some("lin"),
                FracKind::NoBar => Some("noBar"),
            };
            if let Some(t) = t {
                let _ = write!(s, "<m:fPr><m:type m:val=\"{t}\"/></m:fPr>");
            }
            a("num", num, s);
            a("den", den, s);
            s.push_str("</m:f>");
        }
        Elem::Indices { base, sub, sup } => {
            let k = match (sub, sup) {
                (Some(_), Some(_)) => "sSubSup",
                (Some(_), None) => "sSub",
                (None, Some(_)) => "sSup",
                (None, None) => return row(base, look, s),
            };
            let _ = write!(s, "<m:{k}>");
            a("e", base, s);
            if let Some(x) = sub {
                a("sub", x, s);
            }
            if let Some(x) = sup {
                a("sup", x, s);
            }
            let _ = write!(s, "</m:{k}>");
        }
        Elem::Previous { base, sub, sup } => {
            s.push_str("<m:sPre>");
            a("sub", sub, s);
            a("sup", sup, s);
            a("e", base, s);
            s.push_str("</m:sPre>");
        }
        Elem::Root { degree, base } => {
            s.push_str("<m:rad>");
            match degree {
                None => s.push_str("<m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/>"),
                Some(g) => a("deg", g, s),
            }
            a("e", base, s);
            s.push_str("</m:rad>");
        }
        Elem::Nary { op, sub, sup, base, limits, grows } => {
            s.push_str("<m:nary><m:naryPr>");
            s.push_str(&chr("chr", &op.to_string()));
            let _ = write!(s, "<m:limLoc m:val=\"{}\"/>", if *limits == Limits::Below { "undOvr" } else { "subSup" });
            if *grows {
                s.push_str("<m:grow m:val=\"1\"/>");
            }
            if sub.is_none() {
                s.push_str("<m:subHide m:val=\"1\"/>");
            }
            if sup.is_none() {
                s.push_str("<m:supHide m:val=\"1\"/>");
            }
            s.push_str("</m:naryPr>");
            let is_blank = Row::new();
            a("sub", sub.as_ref().unwrap_or(&is_blank), s);
            a("sup", sup.as_ref().unwrap_or(&is_blank), s);
            a("e", base, s);
            s.push_str("</m:nary>");
        }
        Elem::Delim { opener, closes, sep, parts, grows } => {
            s.push_str("<m:d>");
            let mut pr = String::new();
            if opener != "(" {
                pr.push_str(&chr("begChr", opener));
            }
            if sep != "|" {
                pr.push_str(&chr("sepChr", sep));
            }
            if closes != ")" {
                pr.push_str(&chr("endChr", closes));
            }
            if !grows {
                pr.push_str("<m:grow m:val=\"0\"/>");
            }
            if !pr.is_empty() {
                let _ = write!(s, "<m:dPr>{pr}</m:dPr>");
            }
            if parts.is_empty() {
                s.push_str("<m:e/>");
            }
            for p in parts {
                a("e", p, s);
            }
            s.push_str("</m:d>");
        }
        Elem::Matrix(m) => {
            let cols = m.iter().map(Vec::len).max().unwrap_or(1).max(1);
            let _ = write!(s, "<m:m><m:mPr><m:mcs><m:mc><m:mcPr><m:count m:val=\"{cols}\"/><m:mcJc m:val=\"center\"/></m:mcPr></m:mc></m:mcs></m:mPr>");
            for f in m {
                s.push_str("<m:mr>");
                for k in 0..cols {
                    a("e", f.get(k).unwrap_or(&Row::new()), s);
                }
                s.push_str("</m:mr>");
            }
            s.push_str("</m:m>");
        }
        Elem::Equations(v) => {
            s.push_str("<m:eqArr>");
            for f in v {
                a("e", f, s);
            }
            s.push_str("</m:eqArr>");
        }
        Elem::Function { name, arg } => {
            s.push_str("<m:func>");
            a("fName", name, s);
            a("e", arg, s);
            s.push_str("</m:func>");
        }
        Elem::Accent { chr: c, base } => {
            let _ = write!(s, "<m:acc><m:accPr>{}</m:accPr>", chr("chr", &c.to_string()));
            a("e", base, s);
            s.push_str("</m:acc>");
        }
        Elem::Bar { top, base } => {
            let _ = write!(s, "<m:bar><m:barPr><m:pos m:val=\"{}\"/></m:barPr>", if *top { "top" } else { "bot" });
            a("e", base, s);
            s.push_str("</m:bar>");
        }
        Elem::Brace { chr: c, top, base } => {
            let pos = if *top { "<m:pos m:val=\"top\"/><m:vertJc m:val=\"bot\"/>" } else { "" };
            let _ = write!(s, "<m:groupChr><m:groupChrPr>{}{pos}</m:groupChrPr>", chr("chr", &c.to_string()));
            a("e", base, s);
            s.push_str("</m:groupChr>");
        }
        Elem::Limit { base, lim, bottom } => {
            let k = if *bottom { "limLow" } else { "limUpp" };
            let _ = write!(s, "<m:{k}>");
            a("e", base, s);
            a("lim", lim, s);
            let _ = write!(s, "</m:{k}>");
        }
        Elem::Rect { base, border } => {
            let k = if *border { "borderBox" } else { "box" };
            let _ = write!(s, "<m:{k}>");
            a("e", base, s);
            let _ = write!(s, "</m:{k}>");
        }
        Elem::Phantom(base) => {
            s.push_str("<m:phant><m:phantPr><m:show m:val=\"0\"/></m:phantPr>");
            a("e", base, s);
            s.push_str("</m:phant>");
        }
    }
}

/// Reads hand-written OMML, without the outer `m:oMath`.
#[cfg(test)]
pub(crate) fn omml_tests(xml: &str) -> Equation {
    let x = format!("<m:oMath xmlns:m=\"{SPACE_M}\" xmlns:w=\"w\">{xml}</m:oMath>");
    read(&Node::read(x.as_bytes()).unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    use omml_tests as de;
    fn t(s: &str) -> Elem {
        Elem::Text(s.into(), Style::default())
    }

    #[test]
    fn fraction_and_scripts() {
        let e = de("<m:f><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:sSup><m:e><m:r><m:t>b</m:t></m:r></m:e><m:sup><m:r><m:t>2</m:t></m:r></m:sup></m:sSup></m:den></m:f>");
        assert_eq!(e.root, vec![Elem::Frac { num: vec![t("a")], den: vec![Elem::Indices { base: vec![t("b")], sub: None, sup: Some(vec![t("2")]) }], kind: FracKind::Bar }]);
    }
    #[test]
    fn nary_delim_and_defaults() {
        let e = de("<m:nary><m:naryPr><m:chr m:val=\"∑\"/><m:supHide m:val=\"1\"/></m:naryPr><m:sub><m:r><m:t>i</m:t></m:r></m:sub><m:sup/><m:e><m:d><m:dPr><m:begChr m:val=\"[\"/><m:endChr m:val=\"\"/></m:dPr><m:e><m:r><m:t>x</m:t></m:r></m:e></m:d></m:e></m:nary><m:nary><m:e/></m:nary>");
        let Elem::Nary { op, sub, sup, base, limits, .. } = &e.root[0] else { panic!() };
        assert_eq!((*op, sub.is_some(), sup.is_none(), *limits), ('∑', true, true, Limits::Below));
        assert_eq!(base, &vec![Elem::Delim { opener: "[".into(), closes: "".into(), sep: "|".into(), parts: vec![vec![t("x")]], grows: true }]);
        let Elem::Nary { op, limits, .. } = &e.root[1] else { panic!() };
        assert_eq!((*op, *limits), ('∫', Limits::Side));
    }
    #[test]
    fn styles_and_size() {
        let e = de("<m:r><m:rPr><m:scr m:val=\"double-struck\"/><m:sty m:val=\"p\"/></m:rPr><w:rPr><w:sz w:val=\"28\"/></w:rPr><m:t>R</m:t></m:r><m:r><m:rPr><m:nor/></m:rPr><m:t> si </m:t></m:r>");
        assert_eq!(e.root[0], Elem::Text("R".into(), Style { letter: Char::Upright, family: Family::DoubleStruck, normal: false }));
        assert_eq!(e.root[1], Elem::Text(" si ".into(), Style::TEXT));
        assert_eq!(e.half_points, Some(28));
    }
    #[test]
    fn round_trip() {
        let samples = [
            "<m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/><m:e><m:r><m:t>x</m:t></m:r></m:e></m:rad>",
            "<m:rad><m:deg><m:r><m:t>3</m:t></m:r></m:deg><m:e><m:r><m:t>y</m:t></m:r></m:e></m:rad>",
            "<m:m><m:mr><m:e><m:r><m:t>1</m:t></m:r></m:e><m:e><m:r><m:t>0</m:t></m:r></m:e></m:mr><m:mr><m:e/><m:e><m:r><m:t>1</m:t></m:r></m:e></m:mr></m:m>",
            "<m:func><m:fName><m:r><m:rPr><m:sty m:val=\"p\"/></m:rPr><m:t>sin</m:t></m:r></m:fName><m:e><m:r><m:t>x</m:t></m:r></m:e></m:func>",
            "<m:acc><m:accPr><m:chr m:val=\"⃗\"/></m:accPr><m:e><m:r><m:t>v</m:t></m:r></m:e></m:acc><m:bar><m:barPr><m:pos m:val=\"top\"/></m:barPr><m:e><m:r><m:t>z</m:t></m:r></m:e></m:bar>",
            "<m:limLow><m:e><m:r><m:t>lim</m:t></m:r></m:e><m:lim><m:r><m:t>n→∞</m:t></m:r></m:lim></m:limLow><m:groupChr><m:e><m:r><m:t>a+b</m:t></m:r></m:e></m:groupChr>",
            "<m:eqArr><m:e><m:r><m:t>x&amp;=1</m:t></m:r></m:e><m:e><m:r><m:t>y&amp;=2</m:t></m:r></m:e></m:eqArr><m:sPre><m:sub><m:r><m:t>a</m:t></m:r></m:sub><m:sup/><m:e><m:r><m:t>X</m:t></m:r></m:e></m:sPre>",
            "<m:borderBox><m:e><m:r><m:t>E</m:t></m:r></m:e></m:borderBox><m:phant><m:phantPr><m:show m:val=\"0\"/></m:phantPr><m:e><m:r><m:t>q</m:t></m:r></m:e></m:phant><m:f><m:fPr><m:type m:val=\"skw\"/></m:fPr><m:num/><m:den/></m:f>",
        ];
        for m in samples {
            let e = de(m);
            let x = write(&e);
            let e2 = read(&Node::read(x.as_bytes()).unwrap());
            assert_eq!(e.root, e2.root, "{m}\n{x}");
        }
    }
    #[test]
    fn garbage_without_panic() {
        let mut s = String::new();
        for _ in 0..120 {
            s.push_str("<m:f><m:num>");
        }
        for _ in 0..120 {
            s.push_str("</m:num></m:f>");
        }
        let _ = de(&s);
        let _ = de("<m:nary><m:naryPr><m:chr/></m:naryPr></m:nary><m:d/><m:m><m:mr/></m:m><m:sSub/>");
    }
}

/// Which old pieces (from `pieces`) can be kept exactly as written: for each element of
/// `fresh`, the index of an old piece that says the same, in order, or `None` to write it anew.
pub fn preserve(old: &[Row], fresh: &Row) -> Vec<Option<usize>> {
    let norm = |f: &Row| {
        let mut f = f.clone();
        crate::syntax::normalize(&mut f);
        f
    };
    let old: Vec<Row> = old.iter().map(norm).collect();
    let mut from = 0;
    fresh
        .iter()
        .map(|e| {
            let e = norm(&vec![e.clone()]);
            let k = (from..old.len()).find(|k| !old[*k].is_empty() && old[*k] == e)?;
            from = k + 1;
            Some(k)
        })
        .collect()
}

#[cfg(test)]
mod preserve_tests {
    use super::*;
    #[test]
    fn unchanged_parts_stay() {
        let x = format!("<m:oMath xmlns:m=\"{SPACE_M}\"><m:f><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:r><m:t>b</m:t></m:r></m:den></m:f><m:r><m:t>+</m:t></m:r><m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/><m:e><m:r><m:t>x</m:t></m:r></m:e></m:rad></m:oMath>");
        let n = Node::read(x.as_bytes()).unwrap();
        let v = pieces(&n);
        let fresh = crate::syntax::read("{a} over {b} - sqrt{x}");
        assert_eq!(preserve(&v, &fresh), vec![Some(0), None, Some(2)]);
    }
}
