//! MathML, as ODF formulas store it (`Object N/content.xml`). If it carries the LibreOffice
//! Math annotation, that is used, since it is what the author wrote.
use crate::letters::{is_nary, Class};
use crate::model::*;
use crate::syntax;
use ooxml::tree::escape;
use ooxml::xml::Node;
use std::fmt::Write;

pub const MATHML_SPACE: &str = "http://www.w3.org/1998/Math/MathML";
const MAX_DEPTH: usize = 48;

/// Reads the `content.xml` of a formula (or any XML with a `math` inside).
pub fn read_xml(b: &[u8]) -> Option<Equation> {
    let n = Node::read(b).ok()?;
    let m = if n.is("math") { Some(&n) } else { n.find("math") }?;
    Some(read(m))
}

/// Reads a `math` element.
pub fn read(n: &Node) -> Equation {
    let block = n.attr("display") == Some("block");
    let root = match typed(n) {
        Some(a) => syntax::read(&a),
        None => {
            let mut l = DocReader { depth: 0 };
            let mut f = l.row(&n.children);
            compact(&mut f);
            f
        }
    };
    Equation::fresh(root, block)
}

/// What was typed in LibreOffice Math for a `math`, as it is there.
pub fn typed(n: &Node) -> Option<String> {
    let mut annotation = None;
    n.walk(&mut |x| {
        if annotation.is_none() && x.is("annotation") && x.attr("encoding").is_some_and(|e| e.starts_with("StarMath")) {
            annotation = Some(x.text.clone());
        }
    });
    annotation
}

struct DocReader {
    depth: usize,
}

/// MathML accents (spacing characters) and their combining form.
const ACCENTS: &[(char, char)] = &[
    ('^', '\u{302}'),
    ('ˆ', '\u{302}'),
    ('~', '\u{303}'),
    ('˜', '\u{303}'),
    ('˙', '\u{307}'),
    ('¨', '\u{308}'),
    ('→', '\u{20D7}'),
    ('⃗', '\u{20D7}'),
    ('¯', '\u{305}'),
    ('´', '\u{301}'),
    ('`', '\u{300}'),
    ('˘', '\u{306}'),
    ('ˇ', '\u{30C}'),
    ('˚', '\u{30A}'),
    ('⃛', '\u{20DB}'),
    ('⇀', '\u{20D1}'),
];

fn style_of(v: Option<&str>, single: bool) -> Style {
    let (letter, family) = match v.unwrap_or("") {
        "normal" => (Char::Upright, Family::Roman),
        "bold" => (Char::Bold, Family::Roman),
        "italic" => (Char::Italic, Family::Roman),
        "bold-italic" => (Char::BoldItalic, Family::Roman),
        "double-struck" => (Char::Auto, Family::DoubleStruck),
        "script" => (Char::Auto, Family::Script),
        "bold-script" => (Char::Bold, Family::Script),
        "fraktur" => (Char::Auto, Family::Fraktur),
        "bold-fraktur" => (Char::Bold, Family::Fraktur),
        "sans-serif" => (Char::Upright, Family::SansSerif),
        "bold-sans-serif" => (Char::Bold, Family::SansSerif),
        "sans-serif-italic" => (Char::Italic, Family::SansSerif),
        "sans-serif-bold-italic" => (Char::BoldItalic, Family::SansSerif),
        "monospace" => (Char::Upright, Family::Fixed),
        // Without a variant, a one-letter `mi` is italic and a longer one upright.
        _ => (if single { Char::Auto } else { Char::Upright }, Family::Roman),
    };
    syntax::normal(Style { letter, family, normal: false })
}

fn text_of(n: &Node) -> String {
    let mut s = n.text.clone();
    for h in &n.children {
        if h.is("mglyph") {
            s.extend(h.attr("alt"));
        } else {
            s.push_str(&text_of(h));
        }
    }
    s.trim().to_string()
}
fn op_of(n: &Node) -> Option<char> {
    let n = if n.is("mrow") && n.children.len() == 1 { &n.children[0] } else { n };
    if !n.is("mo") {
        return None;
    }
    let t = text_of(n);
    let mut c = t.chars();
    let x = c.next()?;
    c.next().is_none().then_some(x)
}

impl DocReader {
    fn one(&mut self, n: &Node) -> Row {
        let mut v = vec![];
        self.depth += 1;
        if self.depth <= MAX_DEPTH {
            self.elem(n, &mut v, None);
        }
        self.depth -= 1;
        v
    }
    fn child(&mut self, n: &Node, i: usize) -> Row {
        n.children.get(i).map(|h| self.one(h)).unwrap_or_default()
    }
    /// A sequence: this is where parentheses, functions and operators are joined with their body.
    fn row(&mut self, hs: &[Node]) -> Row {
        let mut v = vec![];
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            self.depth -= 1;
            return v;
        }
        let hs: Vec<&Node> = hs.iter().filter(|h| !h.is("annotation") && !h.is("annotation-xml") && !(h.is("mo") && text_of(h) == "\u{2061}")).collect();
        // Parentheses that open and close the whole sequence.
        let fence = |n: &Node, opener: bool| {
            op_of(n).filter(|c| {
                let k = crate::letters::class(*c);
                n.attr("fence") == Some("true") || if opener { k == Class::Open || *c == '|' || *c == '‖' } else { k == Class::Close && *c != '!' || *c == '|' || *c == '‖' }
            })
        };
        if hs.len() >= 2 {
            if let (Some(a), Some(z)) = (fence(hs[0], true), fence(hs[hs.len() - 1], false)) {
                let grows = hs[0].attr("stretchy") != Some("false");
                let mut parts = vec![vec![]];
                for h in &hs[1..hs.len() - 1] {
                    if op_of(h) == Some('|') && h.attr("fence") != Some("true") && a != '|' {
                        parts.push(vec![]);
                        continue;
                    }
                    let mut x = vec![];
                    self.elem(h, &mut x, None);
                    if let Some(p) = parts.last_mut() {
                        p.extend(x);
                    }
                }
                v.push(Elem::Delim { opener: a.to_string(), closes: z.to_string(), sep: "|".into(), parts, grows });
                self.depth -= 1;
                return v;
            }
        }
        let mut i = 0;
        while i < hs.len() {
            let h = hs[i];
            let next = hs.get(i + 1).copied();
            let uses = self.elem(h, &mut v, next);
            i += 1 + uses as usize;
        }
        self.depth -= 1;
        v
    }
    /// Returns whether it also consumed the next one.
    fn elem(&mut self, n: &Node, v: &mut Row, next: Option<&Node>) -> bool {
        let body = |s: &mut Self| next.map(|x| s.one(x)).unwrap_or_default();
        match &*n.name {
            "mi" => {
                let t = text_of(n);
                let single = t.chars().count() == 1;
                if !single && (syntax::FUNCTIONS.contains(&t.as_str()) || t == "lim") && next.is_some() {
                    let a = body(self);
                    v.push(Elem::Function { name: vec![Elem::Text(t, Style::UPRIGHT)], arg: a });
                    return true;
                }
                if !t.is_empty() {
                    v.push(Elem::Text(t, style_of(n.attr("mathvariant"), single)));
                }
            }
            "mn" | "mo" => {
                let t = text_of(n);
                if let Some(c) = op_of(n).filter(|c| is_nary(*c)) {
                    let base = body(self);
                    v.push(Elem::Nary { op: c, sub: None, sup: None, base, limits: Limits::Side, grows: false });
                    return next.is_some();
                }
                if !t.is_empty() {
                    let e = n.attr("mathvariant").map_or(Style::default(), |m| style_of(Some(m), false));
                    v.push(Elem::Text(t, e));
                }
            }
            "mtext" | "ms" => {
                let t = text_of(n);
                if !t.is_empty() {
                    v.push(Elem::Text(t, Style::TEXT));
                }
            }
            "mspace" => v.push(Elem::Text(" ".into(), Style::default())),
            "math" | "mrow" | "mstyle" | "mpadded" | "merror" | "semantics" => {
                if n.is("semantics") {
                    if let Some(h) = n.children.first() {
                        v.extend(self.one(h));
                    }
                } else {
                    v.extend(self.row(&n.children));
                }
            }
            "maction" => {
                if let Some(h) = n.children.first() {
                    v.extend(self.one(h));
                }
            }
            "mfrac" => {
                let kind = if n.attr("bevelled") == Some("true") {
                    FracKind::Skewed
                } else if n.attr("linethickness").is_some_and(|g| g.trim_start_matches(['0', '.']).chars().next().is_none_or(|c| !c.is_ascii_digit())) {
                    FracKind::NoBar
                } else {
                    FracKind::Bar
                };
                v.push(Elem::Frac { num: self.child(n, 0), den: self.child(n, 1), kind });
            }
            "msqrt" => v.push(Elem::Root { degree: None, base: self.row(&n.children) }),
            "mroot" => v.push(Elem::Root { degree: Some(self.child(n, 1)), base: self.child(n, 0) }),
            "msub" | "msup" | "msubsup" => {
                let (sub, sup) = match &*n.name {
                    "msub" => (Some(self.child(n, 1)), None),
                    "msup" => (None, Some(self.child(n, 1))),
                    _ => (Some(self.child(n, 1)), Some(self.child(n, 2))),
                };
                if let Some(op) = n.children.first().and_then(op_of).filter(|c| is_nary(*c)) {
                    let base = body(self);
                    v.push(Elem::Nary { op, sub, sup, base, limits: Limits::Side, grows: false });
                    return next.is_some();
                }
                v.push(Elem::Indices { base: self.child(n, 0), sub, sup });
            }
            "munder" | "mover" | "munderover" => {
                let (bottom, top) = match &*n.name {
                    "munder" => (Some(1), None),
                    "mover" => (None, Some(1)),
                    _ => (Some(1), Some(2)),
                };
                if let Some(op) = n.children.first().and_then(op_of).filter(|c| is_nary(*c)) {
                    let sub = bottom.map(|i| self.child(n, i));
                    let sup = top.map(|i| self.child(n, i));
                    let base = body(self);
                    v.push(Elem::Nary { op, sub, sup, base, limits: Limits::Below, grows: false });
                    return next.is_some();
                }
                let base = self.child(n, 0);
                if let (Some(i), None) | (None, Some(i)) = (bottom, top) {
                    let mark = n.children.get(i).and_then(op_of);
                    let over = top.is_some();
                    match mark {
                        Some('‾' | '¯' | '_' | '\u{332}') if !over || mark != Some('¯') || n.attr("accent") != Some("true") => {
                            v.push(Elem::Bar { top: over, base });
                            return false;
                        }
                        Some(c @ ('⏞' | '⏟' | '⏜' | '⏝' | '⎴' | '⎵')) => {
                            v.push(Elem::Brace { chr: c, top: over, base });
                            return false;
                        }
                        Some(c) if over => {
                            if let Some((_, k)) = ACCENTS.iter().find(|x| x.0 == c || x.1 == c) {
                                v.push(Elem::Accent { chr: *k, base });
                                return false;
                            }
                        }
                        _ => {}
                    }
                    // What is under `lim` goes with it, and the function takes what follows.
                    let lim = self.child(n, i);
                    let is_lim = matches!(base.as_slice(), [Elem::Text(t, _)] if t == "lim" || t == "lim inf" || t == "lim sup");
                    let l = Elem::Limit { base, lim, bottom: !over };
                    if is_lim && next.is_some() {
                        let a = body(self);
                        v.push(Elem::Function { name: vec![l], arg: a });
                        return true;
                    }
                    v.push(l);
                } else {
                    let lim = self.child(n, 1);
                    let height = self.child(n, 2);
                    v.push(Elem::Limit { base: vec![Elem::Limit { base, lim, bottom: true }], lim: height, bottom: false });
                }
            }
            "mmultiscripts" => {
                let base = self.child(n, 0);
                let k = n.children.iter().position(|h| h.is("mprescripts"));
                let para = |s: &mut Self, i: usize| n.children.get(i).filter(|h| !h.is("none") && !h.is("mprescripts")).map(|h| s.one(h));
                let (sub, sup) = (para(self, 1), para(self, 2));
                let mut r = base;
                if let Some(k) = k {
                    r = vec![Elem::Previous { base: r, sub: para(self, k + 1).unwrap_or_default(), sup: para(self, k + 2).unwrap_or_default() }];
                }
                if sub.is_some() || sup.is_some() {
                    r = vec![Elem::Indices { base: r, sub, sup }];
                }
                v.extend(r);
            }
            "mtable" => {
                let rows: Vec<Vec<Row>> = n
                    .children
                    .iter()
                    .filter(|r| r.is("mtr") || r.is("mlabeledtr"))
                    .map(|r| r.children.iter().filter(|c| c.is("mtd")).map(|c| self.row(&c.children)).collect())
                    .collect();
                if rows.iter().all(|f| f.len() <= 1) && rows.len() > 1 {
                    v.push(Elem::Equations(rows.into_iter().map(|f| f.into_iter().next().unwrap_or_default()).collect()));
                } else {
                    v.push(Elem::Matrix(rows));
                }
            }
            "menclose" => {
                let b = self.row(&n.children);
                match n.attr("notation").unwrap_or("longdiv") {
                    "box" | "roundedbox" => v.push(Elem::Rect { base: b, border: true }),
                    "top" => v.push(Elem::Bar { top: true, base: b }),
                    "bottom" => v.push(Elem::Bar { top: false, base: b }),
                    _ => v.extend(b),
                }
            }
            "mphantom" => v.push(Elem::Phantom(self.row(&n.children))),
            "mfenced" => {
                let opener = n.attr("open").unwrap_or("(").to_string();
                let closes = n.attr("close").unwrap_or(")").to_string();
                let parts = n.children.iter().map(|h| self.one(h)).collect();
                v.push(Elem::Delim { opener, closes, sep: n.attr("separators").unwrap_or(",").chars().next().unwrap_or(',').to_string(), parts, grows: true });
            }
            _ => {}
        }
        false
    }
}

// ---------- Writing ----------

/// The formula as a complete MathML document, with the LibreOffice Math annotation.
pub fn write(e: &Equation) -> String {
    write_typed(e, &syntax::write(&e.root), None)
}
/// Only the `math`, to put in a web page.
pub fn write_inside(e: &Equation) -> String {
    let s = write(e);
    s.find("<math").map_or(String::new(), |i| s[i..].into())
}
/// The same for a book: without what is typed for it, which some readers show, and with its
/// text for those that do not know the mathematics.
pub fn write_in_book(e: &Equation) -> String {
    let mut s = format!("<math xmlns=\"{MATHML_SPACE}\" display=\"{}\" alttext=\"{}\"><mrow>", if e.block { "block" } else { "inline" }, escape(&e.said()));
    row(&e.root, &mut s);
    s + "</mrow></math>"
}
/// The same with what is typed for it, and the colour of all of it.
pub fn write_typed(e: &Equation, typed: &str, color: Option<u32>) -> String {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = write!(s, "<math xmlns=\"{MATHML_SPACE}\" display=\"{}\"><semantics><mrow>", if e.block { "block" } else { "inline" });
    if let Some(c) = color {
        let _ = write!(s, "<mstyle mathcolor=\"#{c:06x}\">");
    }
    row(&e.root, &mut s);
    if color.is_some() {
        s.push_str("</mstyle>");
    }
    let _ = write!(s, "</mrow><annotation encoding=\"StarMath 5.0\">{}</annotation></semantics></math>", escape(typed));
    s
}

fn row(f: &Row, s: &mut String) {
    for e in f {
        elem(e, s);
    }
}
fn group(f: &Row, s: &mut String) {
    s.push_str("<mrow>");
    row(f, s);
    s.push_str("</mrow>");
}
fn mo(c: &str, s: &mut String) {
    let _ = write!(s, "<mo>{}</mo>", escape(c));
}
fn variant(e: Style, letter: bool) -> Option<&'static str> {
    use Family::*;
    use Char::*;
    let italic = matches!(e.letter, Italic | BoldItalic) || e.letter == Auto && letter;
    let bold = matches!(e.letter, Bold | BoldItalic);
    Some(match (e.family, bold, italic) {
        (Roman, false, true) if letter => return None,
        (Roman, false, false) if !letter => return None,
        (Roman, false, false) => "normal",
        (Roman, false, true) => "italic",
        (Roman, true, false) => "bold",
        (Roman, true, true) => "bold-italic",
        (DoubleStruck, ..) => "double-struck",
        (Script, false, _) => "script",
        (Script, true, _) => "bold-script",
        (Fraktur, false, _) => "fraktur",
        (Fraktur, true, _) => "bold-fraktur",
        (SansSerif, false, false) => "sans-serif",
        (SansSerif, true, false) => "bold-sans-serif",
        (SansSerif, false, true) => "sans-serif-italic",
        (SansSerif, true, true) => "sans-serif-bold-italic",
        (Fixed, ..) => "monospace",
    })
}
fn text(t: &str, e: Style, s: &mut String) {
    if e.normal {
        let _ = write!(s, "<mtext>{}</mtext>", escape(t));
        return;
    }
    let mut cs = t.chars().peekable();
    while let Some(c) = cs.next() {
        if c.is_ascii_digit() || c == '.' && cs.peek().is_some_and(char::is_ascii_digit) {
            let mut n = c.to_string();
            while let Some(d) = cs.peek().copied().filter(|d| d.is_ascii_digit() || *d == '.') {
                n.push(d);
                cs.next();
            }
            let v = variant(e, false).map(|v| format!(" mathvariant=\"{v}\"")).unwrap_or_default();
            let _ = write!(s, "<mn{v}>{n}</mn>");
        } else if c.is_alphabetic() {
            // One letter per `mi`: that way each one gets the italic it should have.
            let v = variant(e, true).map(|v| format!(" mathvariant=\"{v}\"")).unwrap_or_default();
            let _ = write!(s, "<mi{v}>{}</mi>", escape(&c.to_string()));
        } else if c == '&' {
            // Where the lines are aligned, which is not a sign.
        } else if c == ' ' {
            s.push_str("<mspace width=\"0.5em\"/>");
        } else {
            mo(&c.to_string(), s);
        }
    }
}
fn elem(e: &Elem, s: &mut String) {
    match e {
        Elem::Text(t, est) => text(t, *est, s),
        Elem::Frac { num, den, kind } => {
            if *kind == FracKind::Linear {
                group(num, s);
                mo("/", s);
                group(den, s);
                return;
            }
            let a = match kind {
                FracKind::Skewed => " bevelled=\"true\"",
                FracKind::NoBar => " linethickness=\"0\"",
                _ => "",
            };
            let _ = write!(s, "<mfrac{a}>");
            group(num, s);
            group(den, s);
            s.push_str("</mfrac>");
        }
        Elem::Indices { base, sub, sup } => {
            let k = match (sub, sup) {
                (Some(_), Some(_)) => "msubsup",
                (Some(_), None) => "msub",
                (None, Some(_)) => "msup",
                (None, None) => return group(base, s),
            };
            let _ = write!(s, "<{k}>");
            group(base, s);
            sub.iter().for_each(|x| group(x, s));
            sup.iter().for_each(|x| group(x, s));
            let _ = write!(s, "</{k}>");
        }
        Elem::Previous { base, sub, sup } => {
            s.push_str("<mmultiscripts>");
            group(base, s);
            s.push_str("<none/><none/><mprescripts/>");
            group(sub, s);
            group(sup, s);
            s.push_str("</mmultiscripts>");
        }
        Elem::Root { degree: None, base } => {
            s.push_str("<msqrt>");
            row(base, s);
            s.push_str("</msqrt>");
        }
        Elem::Root { degree: Some(g), base } => {
            s.push_str("<mroot>");
            group(base, s);
            group(g, s);
            s.push_str("</mroot>");
        }
        Elem::Nary { op, sub, sup, base, limits, .. } => {
            let below = *limits == Limits::Below;
            let k = match (sub, sup, below) {
                (Some(_), Some(_), true) => "munderover",
                (Some(_), None, true) => "munder",
                (None, Some(_), true) => "mover",
                (Some(_), Some(_), false) => "msubsup",
                (Some(_), None, false) => "msub",
                (None, Some(_), false) => "msup",
                (None, None, _) => "",
            };
            s.push_str("<mrow>");
            if !k.is_empty() {
                let _ = write!(s, "<{k}>");
            }
            let _ = write!(s, "<mo largeop=\"true\" stretchy=\"false\">{}</mo>", escape(&op.to_string()));
            sub.iter().for_each(|x| group(x, s));
            sup.iter().for_each(|x| group(x, s));
            if !k.is_empty() {
                let _ = write!(s, "</{k}>");
            }
            group(base, s);
            s.push_str("</mrow>");
        }
        Elem::Delim { opener, closes, sep, parts, grows } => {
            s.push_str("<mrow>");
            let st = if *grows { "true" } else { "false" };
            if !opener.is_empty() {
                let _ = write!(s, "<mo fence=\"true\" form=\"prefix\" stretchy=\"{st}\">{}</mo>", escape(opener));
            }
            for (i, p) in parts.iter().enumerate() {
                if i > 0 {
                    let _ = write!(s, "<mo stretchy=\"{st}\">{}</mo>", escape(sep));
                }
                group(p, s);
            }
            if !closes.is_empty() {
                let _ = write!(s, "<mo fence=\"true\" form=\"postfix\" stretchy=\"{st}\">{}</mo>", escape(closes));
            }
            s.push_str("</mrow>");
        }
        Elem::Matrix(m) => {
            s.push_str("<mtable>");
            for f in m {
                s.push_str("<mtr>");
                for c in f {
                    s.push_str("<mtd>");
                    row(c, s);
                    s.push_str("</mtd>");
                }
                s.push_str("</mtr>");
            }
            s.push_str("</mtable>");
        }
        Elem::Equations(v) => {
            s.push_str("<mtable columnalign=\"left\">");
            for f in v {
                s.push_str("<mtr><mtd>");
                row(f, s);
                s.push_str("</mtd></mtr>");
            }
            s.push_str("</mtable>");
        }
        Elem::Function { name, arg } => {
            s.push_str("<mrow>");
            match name.as_slice() {
                [Elem::Text(t, _)] => {
                    let _ = write!(s, "<mi>{}</mi>", escape(t));
                }
                _ => group(name, s),
            }
            s.push_str("<mo>\u{2061}</mo>");
            group(arg, s);
            s.push_str("</mrow>");
        }
        Elem::Accent { chr, base } => {
            let c = ACCENTS.iter().find(|x| x.1 == *chr).map_or(*chr, |x| x.0);
            s.push_str("<mover accent=\"true\">");
            group(base, s);
            mo(&c.to_string(), s);
            s.push_str("</mover>");
        }
        Elem::Bar { top, base } => {
            let k = if *top { "mover" } else { "munder" };
            let _ = write!(s, "<{k}>");
            group(base, s);
            mo(if *top { "‾" } else { "_" }, s);
            let _ = write!(s, "</{k}>");
        }
        Elem::Brace { chr, top, base } => {
            let k = if *top { "mover" } else { "munder" };
            let _ = write!(s, "<{k}>");
            group(base, s);
            mo(&chr.to_string(), s);
            let _ = write!(s, "</{k}>");
        }
        Elem::Limit { base, lim, bottom } => {
            let k = if *bottom { "munder" } else { "mover" };
            let _ = write!(s, "<{k}>");
            group(base, s);
            group(lim, s);
            let _ = write!(s, "</{k}>");
        }
        Elem::Rect { base, border } => {
            if *border {
                s.push_str("<menclose notation=\"box\">");
                row(base, s);
                s.push_str("</menclose>");
            } else {
                group(base, s);
            }
        }
        Elem::Phantom(base) => {
            s.push_str("<mphantom>");
            row(base, s);
            s.push_str("</mphantom>");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip_annotation(s: &str) -> String {
        let a = s.find("<annotation").unwrap();
        let b = s.find("</annotation>").unwrap() + "</annotation>".len();
        format!("{}{}", &s[..a], &s[b..])
    }
    #[test]
    fn with_libreoffice_annotation() {
        let x = r#"<math xmlns="http://www.w3.org/1998/Math/MathML" display="block"><semantics><mrow><mi>x</mi></mrow><annotation encoding="StarMath 5.0">{a} over {b}</annotation></semantics></math>"#;
        let e = read_xml(x.as_bytes()).unwrap();
        assert!(e.block);
        assert!(matches!(e.root[0], Elem::Frac { .. }));
    }
    #[test]
    fn presentation_without_annotation() {
        let x = r#"<math xmlns="http://www.w3.org/1998/Math/MathML"><mrow><munderover><mo>∑</mo><mrow><mi>i</mi><mo>=</mo><mn>1</mn></mrow><mi>n</mi></munderover><msup><mi>i</mi><mn>2</mn></msup><mo>+</mo><mi>sin</mi><mo>&#x2061;</mo><mi>x</mi><mo>+</mo><mrow><mo fence="true">(</mo><mfrac><mi>a</mi><mi>b</mi></mfrac><mo fence="true">)</mo></mrow></mrow></math>"#;
        let e = read_xml(x.as_bytes()).unwrap();
        let Elem::Nary { op: '∑', sub: Some(_), sup: Some(_), base, limits: Limits::Below, .. } = &e.root[0] else { panic!("{:?}", e.root) };
        assert!(matches!(base[0], Elem::Indices { .. }));
        assert!(matches!(e.root[2], Elem::Function { .. }), "{:?}", e.root);
        assert!(matches!(e.root.last(), Some(Elem::Delim { .. })), "{:?}", e.root);
    }
    #[test]
    fn round_trip() {
        let samples = [
            "{a + b} over {c - d}",
            "x^2 + y^2 = z^2",
            "sum from{k = 0} to{n} {binom n k x^k}",
            "int from 0 to 1 {f}",
            "sqrt{x} + nroot{3}{y}",
            "left( matrix{a # b ## c # d} right)",
            "hat a + overline{z} + underline w",
            "bold v + nitalic d + setR",
            "\"si\" x lsub 1 lsup 2",
            "stack{x = 1 # y = 2}",
        ];
        for m in samples {
            let e = Equation::fresh(syntax::read(m), false);
            let x = write(&e);
            // With the annotation it comes out as is, and without it, from the MathML.
            assert_eq!(read_xml(x.as_bytes()).unwrap().root, e.root, "{m}");
            let mut sin = read_xml(strip_annotation(&x).as_bytes()).unwrap().root;
            let mut expected = e.root.clone();
            syntax::normalize(&mut sin);
            syntax::normalize(&mut expected);
            assert_eq!(sin, expected, "{m}\n{x}");
        }
    }
    #[test]
    fn broken_without_panic() {
        for x in ["<math/>", "<math><mfrac/><msubsup/><mroot/><munderover><mo>∑</mo></munderover><mtable><mtr/></mtable><mmultiscripts/></math>", "<x/>"] {
            let _ = read_xml(x.as_bytes());
        }
    }
}
