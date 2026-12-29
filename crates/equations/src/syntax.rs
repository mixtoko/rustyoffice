//! LibreOffice Math syntax (`{a} over {b}`, `sqrt{x}`, `sum from{i=1} to{n} i`…):
//! from text to tree and from tree to text. It never fails: what it does not understand stays as text.
use crate::letters::{unstyle, is_integral};
use crate::model::*;

/// Words that give a symbol.
const SIGNS: &[(&str, char)] = &[
    ("<=", '≤'),
    (">=", '≥'),
    ("<>", '≠'),
    ("<<", '≪'),
    (">>", '≫'),
    ("+-", '±'),
    ("-+", '∓'),
    ("->", '→'),
    ("le", '≤'),
    ("ge", '≥'),
    ("neq", '≠'),
    ("leslant", '⩽'),
    ("geslant", '⩾'),
    ("ll", '≪'),
    ("gg", '≫'),
    ("approx", '≈'),
    ("sim", '∼'),
    ("simeq", '≃'),
    ("cong", '≅'),
    ("equiv", '≡'),
    ("prop", '∝'),
    ("parallel", '∥'),
    ("ortho", '⊥'),
    ("divides", '∣'),
    ("ndivides", '∤'),
    ("toward", '→'),
    ("rightarrow", '→'),
    ("leftarrow", '←'),
    ("uparrow", '↑'),
    ("downarrow", '↓'),
    ("dlarrow", '⇐'),
    ("drarrow", '⇒'),
    ("dlrarrow", '⇔'),
    ("def", '≝'),
    ("in", '∈'),
    ("notin", '∉'),
    ("owns", '∋'),
    ("subset", '⊂'),
    ("subseteq", '⊆'),
    ("supset", '⊃'),
    ("supseteq", '⊇'),
    ("nsubset", '⊄'),
    ("nsubseteq", '⊈'),
    ("nsupset", '⊅'),
    ("nsupseteq", '⊉'),
    ("prec", '≺'),
    ("succ", '≻'),
    ("preccurlyeq", '≼'),
    ("succcurlyeq", '≽'),
    ("transl", '⊷'),
    ("transr", '⊶'),
    ("pm", '±'),
    ("mp", '∓'),
    ("cdot", '⋅'),
    ("times", '×'),
    ("div", '÷'),
    ("and", '∧'),
    ("&", '∧'),
    ("or", '∨'),
    ("neg", '¬'),
    ("circ", '∘'),
    ("odot", '⊙'),
    ("ominus", '⊖'),
    ("oplus", '⊕'),
    ("otimes", '⊗'),
    ("odivide", '⊘'),
    ("intersection", '∩'),
    ("union", '∪'),
    ("setminus", '∖'),
    ("bslash", '∖'),
    ("infinity", '∞'),
    ("infty", '∞'),
    ("partial", '∂'),
    ("nabla", '∇'),
    ("exists", '∃'),
    ("notexists", '∄'),
    ("forall", '∀'),
    ("emptyset", '∅'),
    ("aleph", 'ℵ'),
    ("Re", 'ℜ'),
    ("Im", 'ℑ'),
    ("wp", '℘'),
    ("hbar", 'ℏ'),
    ("lambdabar", 'ƛ'),
    ("dotsaxis", '⋯'),
    ("dotslow", '…'),
    ("dotsup", '⋰'),
    ("dotsdiag", '⋰'),
    ("dotsdown", '⋱'),
    ("dotsvert", '⋮'),
    ("setN", 'ℕ'),
    ("setZ", 'ℤ'),
    ("setQ", 'ℚ'),
    ("setR", 'ℝ'),
    ("setC", 'ℂ'),
    ("backepsilon", '∍'),
    ("degree", '°'),
    ("percent", '%'),
];
const GREEK: &[(&str, char)] = &[
    ("alpha", 'α'),
    ("beta", 'β'),
    ("gamma", 'γ'),
    ("delta", 'δ'),
    ("epsilon", 'ϵ'),
    ("varepsilon", 'ε'),
    ("zeta", 'ζ'),
    ("eta", 'η'),
    ("theta", 'θ'),
    ("vartheta", 'ϑ'),
    ("iota", 'ι'),
    ("kappa", 'κ'),
    ("lambda", 'λ'),
    ("mu", 'μ'),
    ("nu", 'ν'),
    ("xi", 'ξ'),
    ("omicron", 'ο'),
    ("pi", 'π'),
    ("varpi", 'ϖ'),
    ("rho", 'ρ'),
    ("varrho", 'ϱ'),
    ("sigma", 'σ'),
    ("varsigma", 'ς'),
    ("tau", 'τ'),
    ("upsilon", 'υ'),
    ("phi", 'ϕ'),
    ("varphi", 'φ'),
    ("chi", 'χ'),
    ("psi", 'ψ'),
    ("omega", 'ω'),
    ("ALPHA", 'Α'),
    ("BETA", 'Β'),
    ("GAMMA", 'Γ'),
    ("DELTA", 'Δ'),
    ("EPSILON", 'Ε'),
    ("ZETA", 'Ζ'),
    ("ETA", 'Η'),
    ("THETA", 'Θ'),
    ("IOTA", 'Ι'),
    ("KAPPA", 'Κ'),
    ("LAMBDA", 'Λ'),
    ("MU", 'Μ'),
    ("NU", 'Ν'),
    ("XI", 'Ξ'),
    ("OMICRON", 'Ο'),
    ("PI", 'Π'),
    ("RHO", 'Ρ'),
    ("SIGMA", 'Σ'),
    ("TAU", 'Τ'),
    ("UPSILON", 'Υ'),
    ("PHI", 'Φ'),
    ("CHI", 'Χ'),
    ("PSI", 'Ψ'),
    ("OMEGA", 'Ω'),
];
const NARY_OPS: &[(&str, char)] = &[
    ("sum", '∑'),
    ("prod", '∏'),
    ("coprod", '∐'),
    ("int", '∫'),
    ("iint", '∬'),
    ("iiint", '∭'),
    ("lint", '∮'),
    ("llint", '∯'),
    ("lllint", '∰'),
];
/// Whether a word is a function name that is set upright (LibreOffice writes them as plain runs).
pub fn is_function(t: &str) -> bool {
    FUNCTIONS.contains(&t) || matches!(t, "lim" | "max" | "min" | "det" | "sup" | "inf" | "arg" | "deg" | "gcd" | "mod" | "lim inf" | "lim sup")
}
pub const FUNCTIONS: &[&str] = &[
    "sin", "cos", "tan", "cot", "sinh", "cosh", "tanh", "coth", "arcsin", "arccos", "arctan", "arccot", "arsinh", "arcosh", "artanh", "arcoth", "ln", "log", "exp", "sen", "tg", "lg",
];
const ACCENTS: &[(&str, char)] = &[
    ("acute", '\u{301}'),
    ("grave", '\u{300}'),
    ("breve", '\u{306}'),
    ("circle", '\u{30A}'),
    ("dot", '\u{307}'),
    ("ddot", '\u{308}'),
    ("dddot", '\u{20DB}'),
    ("hat", '\u{302}'),
    ("check", '\u{30C}'),
    ("tilde", '\u{303}'),
    ("vec", '\u{20D7}'),
    ("harpoon", '\u{20D1}'),
    ("bar", '\u{305}'),
    ("widehat", '\u{302}'),
    ("widetilde", '\u{303}'),
    ("widevec", '\u{20D7}'),
    ("wideharpoon", '\u{20D1}'),
];
/// Named delimiters: the opening one and the closing one.
const DELIMS: &[(&str, &str, &str)] = &[
    ("lbrace", "rbrace", "{}"),
    ("langle", "rangle", "⟨⟩"),
    ("lceil", "rceil", "⌈⌉"),
    ("lfloor", "rfloor", "⌊⌋"),
    ("lline", "rline", "||"),
    ("ldline", "rdline", "‖‖"),
    ("ldbracket", "rdbracket", "⟦⟧"),
];

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Open,
    Close,
    /// Word, number or single symbol.
    Word(String),
    Quoted(String),
    /// Character escaped with `\`: always text.
    Literal(char),
    End,
}

fn tokens(s: &str) -> Vec<Tok> {
    let c: Vec<char> = s.chars().collect();
    let mut v = vec![];
    let mut i = 0;
    while i < c.len() {
        let x = c[i];
        if x.is_whitespace() {
            i += 1;
            continue;
        }
        // Comment up to the end of the line.
        if x == '%' && c.get(i + 1) == Some(&'%') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            continue;
        }
        match x {
            '{' => v.push(Tok::Open),
            '}' => v.push(Tok::Close),
            '"' => {
                let mut t = String::new();
                i += 1;
                while i < c.len() && c[i] != '"' {
                    if c[i] == '\\' && i + 1 < c.len() {
                        i += 1;
                    }
                    t.push(c[i]);
                    i += 1;
                }
                v.push(Tok::Quoted(t));
            }
            '\\' => {
                if let Some(y) = c.get(i + 1) {
                    v.push(Tok::Literal(*y));
                    i += 1;
                }
            }
            '%' => {
                let mut t = String::from("%");
                while i + 1 < c.len() && c[i + 1].is_alphabetic() {
                    i += 1;
                    t.push(c[i]);
                }
                v.push(Tok::Word(t));
            }
            _ if x.is_ascii_digit() || x == '.' && c.get(i + 1).is_some_and(char::is_ascii_digit) => {
                let mut t = String::new();
                while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.' && c.get(i + 1).is_some_and(char::is_ascii_digit)) {
                    t.push(c[i]);
                    i += 1;
                }
                v.push(Tok::Word(t));
                continue;
            }
            _ if x.is_alphabetic() => {
                let mut t = String::new();
                while i < c.len() && (c[i].is_alphanumeric()) {
                    t.push(c[i]);
                    i += 1;
                }
                v.push(Tok::Word(t));
                continue;
            }
            _ => {
                let two: String = c[i..(i + 2).min(c.len())].iter().collect();
                let three: String = c[i..(i + 3).min(c.len())].iter().collect();
                if three == "<?>" {
                    i += 3;
                    continue;
                }
                if matches!(two.as_str(), "<=" | ">=" | "<>" | "<<" | ">>" | "+-" | "-+" | "->" | "##") {
                    v.push(Tok::Word(two));
                    i += 2;
                    continue;
                }
                v.push(Tok::Word(x.to_string()));
            }
        }
        i += 1;
    }
    v
}

struct Reader {
    t: Vec<Tok>,
    i: usize,
    depth: usize,
}

fn text(s: impl Into<String>) -> Elem {
    Elem::Text(s.into(), Style::default())
}
fn upright(s: impl Into<String>) -> Elem {
    Elem::Text(s.into(), Style::UPRIGHT)
}

/// Sets a style on every text.
fn stylize(f: &mut Row, g: &dyn Fn(&mut Style)) {
    for e in f.iter_mut() {
        if let Elem::Text(_, est) = e {
            g(est);
            *est = normal(*est);
        } else {
            children_mut(e, &mut |x| stylize(x, g));
        }
    }
}
/// Calligraphic, fraktur and double-struck have no italic.
pub fn normal(mut e: Style) -> Style {
    if matches!(e.family, Family::Script | Family::Fraktur | Family::DoubleStruck) {
        e.letter = match e.letter {
            Char::Bold | Char::BoldItalic => Char::Bold,
            _ => Char::Auto,
        };
    }
    e
}

impl Reader {
    fn show(&self) -> &Tok {
        self.t.get(self.i).unwrap_or(&Tok::End)
    }
    fn next_is(&self, p: &str) -> bool {
        matches!(self.show(), Tok::Word(x) if x == p)
    }
    fn take(&mut self) -> Tok {
        let t = self.show().clone();
        self.i += 1;
        t
    }
    fn end_of_row(&self) -> bool {
        match self.show() {
            Tok::End | Tok::Close => true,
            Tok::Word(p) => matches!(p.as_str(), "#" | "##" | "right" | "mline" | "newline" | "from" | "to"),
            _ => false,
        }
    }
    /// Sequence up to a closing token.
    fn row(&mut self) -> Row {
        let mut v = vec![];
        while !self.end_of_row() {
            let before = self.i;
            v.extend(self.product());
            if self.i == before {
                self.i += 1;
            }
        }
        v
    }
    fn product(&mut self) -> Row {
        let mut a = self.power();
        loop {
            let Tok::Word(p) = self.show().clone() else { break };
            match p.as_str() {
                "over" | "wideslash" => {
                    self.i += 1;
                    let b = self.power();
                    let kind = if p == "over" { FracKind::Bar } else { FracKind::Skewed };
                    a = vec![Elem::Frac { num: a, den: b, kind }];
                }
                "overbrace" | "underbrace" => {
                    self.i += 1;
                    let b = self.power();
                    let top = p == "overbrace";
                    let brace = Elem::Brace { chr: if top { '⏞' } else { '⏟' }, top, base: a };
                    a = if b.is_empty() { vec![brace] } else { vec![Elem::Limit { base: vec![brace], lim: b, bottom: !top }] };
                }
                "times" | "cdot" | "div" | "*" | "/" | "and" | "&" | "circ" | "odot" | "otimes" | "odivide" | "intersection" | "setminus" | "bslash" => {
                    self.i += 1;
                    let s = SIGNS.iter().find(|x| x.0 == p).map_or(p.clone(), |x| x.1.to_string());
                    a.push(text(s));
                    a.extend(self.power());
                }
                _ => break,
            }
        }
        a
    }
    fn power(&mut self) -> Row {
        let base = self.term();
        let (mut sub, mut sup, mut lsub, mut lsup, mut csub, mut csup) = (None, None, None, None, None, None);
        loop {
            let Tok::Word(p) = self.show().clone() else { break };
            let stub = match p.as_str() {
                "^" | "sup" | "rsup" => &mut sup,
                "_" | "sub" | "rsub" => &mut sub,
                "lsub" => &mut lsub,
                "lsup" => &mut lsup,
                "csub" => &mut csub,
                "csup" => &mut csup,
                _ => break,
            };
            self.i += 1;
            *stub = Some(self.term());
        }
        let mut r = base;
        if lsub.is_some() || lsup.is_some() {
            r = vec![Elem::Previous { base: r, sub: lsub.unwrap_or_default(), sup: lsup.unwrap_or_default() }];
        }
        if sub.is_some() || sup.is_some() {
            r = vec![Elem::Indices { base: r, sub, sup }];
        }
        if let Some(c) = csub {
            r = vec![Elem::Limit { base: r, lim: c, bottom: true }];
        }
        if let Some(c) = csup {
            r = vec![Elem::Limit { base: r, lim: c, bottom: false }];
        }
        r
    }
    /// The body of an operator or function: what follows, if anything.
    fn body(&mut self) -> Row {
        if self.end_of_row() {
            return vec![];
        }
        self.power()
    }
    fn delim(&mut self) -> String {
        match self.take() {
            Tok::Word(p) => {
                if p == "none" {
                    return String::new();
                }
                if let Some(d) = DELIMS.iter().find(|d| d.0 == p || d.1 == p) {
                    let mut c = d.2.chars();
                    let a = c.next().unwrap_or('(');
                    return if d.0 == p { a } else { c.next().unwrap_or(a) }.to_string();
                }
                p
            }
            Tok::Literal(c) => c.to_string(),
            Tok::Open => "{".into(),
            Tok::Close => "}".into(),
            Tok::Quoted(s) => s,
            Tok::End => String::new(),
        }
    }
    /// Parts separated by `mline` up to the closing `end`.
    fn parts(&mut self, end: &dyn Fn(&Tok) -> bool) -> Vec<Row> {
        let mut parts = vec![vec![]];
        loop {
            let t = self.show().clone();
            if end(&t) || t == Tok::End {
                break;
            }
            if self.next_is("mline") {
                self.i += 1;
                parts.push(vec![]);
                continue;
            }
            let before = self.i;
            if self.end_of_row() {
                self.i += 1;
                continue;
            }
            let x = self.product();
            if let Some(p) = parts.last_mut() {
                p.extend(x);
            }
            if self.i == before {
                self.i += 1;
            }
        }
        parts
    }
    /// `{ a # b ## c # d }` into rows and columns.
    fn grid(&mut self) -> Vec<Vec<Row>> {
        let mut rows = vec![vec![vec![]]];
        if *self.show() != Tok::Open {
            return vec![vec![self.term()]];
        }
        self.i += 1;
        loop {
            match self.show().clone() {
                Tok::End => break,
                Tok::Close => {
                    self.i += 1;
                    break;
                }
                Tok::Word(p) if p == "#" => {
                    self.i += 1;
                    if let Some(f) = rows.last_mut() {
                        f.push(vec![]);
                    }
                }
                Tok::Word(p) if p == "##" => {
                    self.i += 1;
                    rows.push(vec![vec![]]);
                }
                _ => {
                    let before = self.i;
                    let x = if self.end_of_row() { vec![] } else { self.product() };
                    if let Some(c) = rows.last_mut().and_then(|f| f.last_mut()) {
                        c.extend(x);
                    }
                    if self.i == before {
                        self.i += 1;
                    }
                }
            }
        }
        rows
    }
    fn term(&mut self) -> Row {
        self.depth += 1;
        let r = if self.depth > 64 {
            self.i = self.t.len();
            vec![]
        } else {
            self.term_at()
        };
        self.depth -= 1;
        r
    }
    fn term_at(&mut self) -> Row {
        let p = match self.take() {
            Tok::Open => {
                let f = self.row();
                if *self.show() == Tok::Close {
                    self.i += 1;
                }
                return f;
            }
            Tok::Close | Tok::End => {
                self.i -= 1;
                return vec![];
            }
            // Where it is aligned, as `write` says it.
            Tok::Quoted(s) if s.is_empty() && matches!(self.show(), Tok::Quoted(n) if n.is_empty()) => {
                self.i += 1;
                return vec![text("&")];
            }
            Tok::Quoted(s) => return vec![Elem::Text(s, Style::TEXT)],
            Tok::Literal(c) => return vec![text(c.to_string())],
            Tok::Word(p) => p,
        };
        if let Some(g) = p.strip_prefix('%') {
            let (g, i) = match g.strip_prefix('i') {
                Some(r) if GREEK.iter().any(|x| x.0 == r) => (r, true),
                _ => (g, false),
            };
            return match GREEK.iter().find(|x| x.0 == g) {
                Some((_, c)) => vec![Elem::Text(c.to_string(), Style { letter: if i { Char::Italic } else { Char::Auto }, ..Default::default() })],
                None => vec![text(p)],
            };
        }
        if let Some((_, c)) = SIGNS.iter().find(|x| x.0 == p) {
            return vec![text(c.to_string())];
        }
        if let Some((_, op)) = NARY_OPS.iter().find(|x| x.0 == p) {
            return self.nary(*op);
        }
        if let Some((_, c)) = ACCENTS.iter().find(|x| x.0 == p) {
            return vec![Elem::Accent { chr: *c, base: self.term() }];
        }
        if let Some(d) = DELIMS.iter().find(|d| d.0 == p) {
            let mut c = d.2.chars();
            let (a, z) = (c.next().unwrap_or('('), c.next().unwrap_or(')'));
            let closing = d.1;
            let parts = self.parts(&|t| matches!(t, Tok::Word(x) if x == closing));
            if self.next_is(closing) {
                self.i += 1;
            }
            return vec![Elem::Delim { opener: a.into(), closes: z.into(), sep: "|".into(), parts, grows: false }];
        }
        if FUNCTIONS.contains(&p.as_str()) {
            return vec![Elem::Function { name: vec![upright(p)], arg: self.body() }];
        }
        match p.as_str() {
            "(" | "[" => {
                let z = if p == "(" { ")" } else { "]" };
                let parts = self.parts(&|t| matches!(t, Tok::Word(x) if x == z));
                if self.next_is(z) {
                    self.i += 1;
                }
                vec![Elem::Delim { opener: p, closes: z.into(), sep: "|".into(), parts, grows: false }]
            }
            "left" => {
                let opener = self.delim();
                let parts = self.parts(&|t| matches!(t, Tok::Word(x) if x == "right"));
                let closes = if self.next_is("right") {
                    self.i += 1;
                    self.delim()
                } else {
                    String::new()
                };
                vec![Elem::Delim { opener, closes, sep: "|".into(), parts, grows: true }]
            }
            "abs" | "norm" => {
                let d = if p == "abs" { "|" } else { "‖" };
                vec![Elem::Delim { opener: d.into(), closes: d.into(), sep: "|".into(), parts: vec![self.term()], grows: true }]
            }
            "fact" => {
                let mut f = self.term();
                f.push(upright("!"));
                f
            }
            "oper" => {
                let op = self.term();
                let c = match op.first() {
                    Some(Elem::Text(t, _)) => t.chars().next().unwrap_or('∑'),
                    _ => '∑',
                };
                self.nary(c)
            }
            "lim" | "liminf" | "limsup" => {
                let name = match p.as_str() {
                    "liminf" => "lim inf",
                    "limsup" => "lim sup",
                    _ => "lim",
                };
                let mut bottom = None;
                if self.next_is("from") || self.next_is("csub") || self.next_is("_") {
                    self.i += 1;
                    bottom = Some(self.term());
                }
                let n = match bottom {
                    Some(l) => vec![Elem::Limit { base: vec![upright(name)], lim: l, bottom: true }],
                    None => vec![upright(name)],
                };
                vec![Elem::Function { name: n, arg: self.body() }]
            }
            "func" => {
                let mut n = self.term();
                stylize(&mut n, &|e| {
                    if e.letter == Char::Auto {
                        e.letter = Char::Upright
                    }
                });
                vec![Elem::Function { name: n, arg: self.body() }]
            }
            "sqrt" => vec![Elem::Root { degree: None, base: self.term() }],
            "nroot" => {
                let g = self.term();
                vec![Elem::Root { degree: Some(g), base: self.term() }]
            }
            "binom" | "frac" => {
                let a = self.term();
                let b = self.term();
                vec![Elem::Frac { num: a, den: b, kind: if p == "binom" { FracKind::NoBar } else { FracKind::Bar } }]
            }
            "stack" => {
                let r = self.grid();
                vec![Elem::Equations(r.into_iter().flatten().collect())]
            }
            "matrix" => vec![Elem::Matrix(self.grid())],
            "overline" | "underline" => vec![Elem::Bar { top: p == "overline", base: self.term() }],
            "overstrike" => self.term(),
            "phantom" => vec![Elem::Phantom(self.term())],
            "ital" | "italic" | "nitalic" | "bold" | "nbold" => {
                let mut f = self.term();
                let p = p.clone();
                stylize(&mut f, &move |e| {
                    let (b, i) = match e.letter {
                        Char::Bold => (true, Some(false)),
                        Char::BoldItalic => (true, Some(true)),
                        Char::Italic => (false, Some(true)),
                        Char::Upright => (false, Some(false)),
                        Char::Auto => (false, None),
                    };
                    let (b, i) = match p.as_str() {
                        "bold" => (true, i),
                        "nbold" => (false, i),
                        "nitalic" => (b, Some(false)),
                        _ => (b, Some(true)),
                    };
                    e.letter = match (b, i) {
                        (false, None) => Char::Auto,
                        (false, Some(false)) => Char::Upright,
                        (false, Some(true)) => Char::Italic,
                        (true, Some(true)) => Char::BoldItalic,
                        (true, _) => Char::Bold,
                    };
                });
                f
            }
            "font" => {
                let family = match self.take() {
                    Tok::Word(x) if x == "sans" => Family::SansSerif,
                    Tok::Word(x) if x == "fixed" => Family::Fixed,
                    _ => Family::Roman,
                };
                let mut f = self.term();
                stylize(&mut f, &|e| e.family = family);
                f
            }
            "color" => {
                // The colour is not stored: it is only skipped.
                if self.next_is("rgb") {
                    self.i += 4;
                } else if self.next_is("hex") {
                    self.i += 2;
                } else {
                    self.i += 1;
                }
                self.term()
            }
            "size" => {
                self.i += 1;
                self.term()
            }
            "~" => vec![text(" ")],
            "`" => vec![text("\u{2009}")],
            "newline" | "alignl" | "alignc" | "alignr" | "nospace" => vec![],
            _ => {
                // Unicode mathematical letters: plain letter with its style.
                if p.chars().all(|c| unstyle(c).is_some()) {
                    let mut v = vec![];
                    for c in p.chars() {
                        let Some((l, b, i, f)) = unstyle(c) else { continue };
                        let letter = match (b, i) {
                            (false, false) => Char::Upright,
                            (true, false) => Char::Bold,
                            (false, true) => Char::Auto,
                            _ => Char::BoldItalic,
                        };
                        v.push(Elem::Text(l.to_string(), normal(Style { letter, family: f, normal: false })));
                    }
                    return v;
                }
                vec![text(if p == "-" { "−".into() } else { p })]
            }
        }
    }
    fn nary(&mut self, op: char) -> Row {
        let (mut sub, mut sup, mut side) = (None, None, false);
        loop {
            if self.next_is("from") || self.next_is("csub") {
                self.i += 1;
                sub = Some(self.term());
            } else if self.next_is("to") || self.next_is("csup") {
                self.i += 1;
                sup = Some(self.term());
            } else if self.next_is("_") || self.next_is("sub") {
                self.i += 1;
                side = true;
                sub = Some(self.term());
            } else if self.next_is("^") || self.next_is("sup") {
                self.i += 1;
                side = true;
                sup = Some(self.term());
            } else {
                break;
            }
        }
        // `from` and `to` put the limits where they always go; `_` and `^`, in the other place.
        let default = if is_integral(op) { Limits::Side } else { Limits::Below };
        let other = if is_integral(op) { Limits::Below } else { Limits::Side };
        let limits = if side { other } else { default };
        vec![Elem::Nary { op, sub, sup, base: self.body(), limits, grows: false }]
    }
}

/// Reads LibreOffice Math syntax. Several lines (`newline`) give stacked equations.
pub fn read(s: &str) -> Row {
    let t = tokens(s);
    let mut l = Reader { t, i: 0, depth: 0 };
    let mut lines = vec![];
    let mut current = vec![];
    loop {
        current.extend(l.row());
        match l.show() {
            Tok::End => break,
            Tok::Word(p) if p == "newline" => {
                l.i += 1;
                lines.push(std::mem::take(&mut current));
            }
            // Stray closing tokens: skipped.
            _ => l.i += 1,
        }
    }
    lines.push(current);
    lines.iter_mut().for_each(compact);
    lines.retain(|f| !f.is_empty());
    match lines.len() {
        0 => vec![],
        1 => lines.pop().unwrap_or_default(),
        _ => vec![Elem::Equations(lines)],
    }
}

// ---------- Writing ----------

fn is_simple(f: &Row) -> bool {
    match f.as_slice() {
        [Elem::Text(t, e)] => {
            !e.normal && e.letter == Char::Auto && e.family == Family::Roman && {
                let mut c = t.chars();
                let p = c.next();
                p.is_some_and(|p| (p.is_ascii_alphabetic() && t.chars().all(|c| c.is_ascii_alphanumeric())) || (p.is_ascii_digit() && t.chars().all(|c| c.is_ascii_digit() || c == '.')))
                    && !is_keyword(t)
            }
        }
        _ => false,
    }
}
fn is_keyword(t: &str) -> bool {
    SIGNS.iter().any(|x| x.0 == t)
        || NARY_OPS.iter().any(|x| x.0 == t)
        || ACCENTS.iter().any(|x| x.0 == t)
        || DELIMS.iter().any(|x| x.0 == t || x.1 == t)
        || FUNCTIONS.contains(&t)
        || matches!(
            t,
            "over" | "wideslash" | "overbrace" | "underbrace" | "sup" | "sub" | "rsup" | "rsub" | "lsup" | "lsub" | "csup" | "csub" | "from" | "to" | "left" | "right" | "none" | "mline"
                | "abs" | "norm" | "fact" | "oper" | "lim" | "liminf" | "limsup" | "func" | "sqrt" | "nroot" | "binom" | "frac" | "stack" | "matrix" | "overline" | "underline"
                | "overstrike" | "phantom" | "ital" | "italic" | "nitalic" | "bold" | "nbold" | "font" | "color" | "size" | "newline" | "alignl" | "alignc" | "alignr" | "nospace"
                | "times" | "cdot" | "div" | "and" | "or"
        )
}
fn group(f: &Row) -> String {
    if is_simple(f) {
        return write(f);
    }
    format!("{{{}}}", write(f))
}
fn delim(d: &str, opener: bool) -> String {
    match d {
        "" => "none".into(),
        "(" | ")" | "[" | "]" => d.into(),
        _ => match DELIMS.iter().find(|x| x.2.chars().nth(if opener { 0 } else { 1 }).is_some_and(|c| c.to_string() == d)) {
            Some(x) => (if opener { x.0 } else { x.1 }).into(),
            None => format!("\\{}", d.chars().next().unwrap_or('(')),
        },
    }
}

/// The mark of alignment of Word, `&`: two texts with nothing, that are not seen anywhere.
const ALIGNED: &str = "\"\" \"\"";
/// Plain text, with words for the symbols.
fn push_text(t: &str, e: Style, o: &mut Vec<String>) {
    // An upright function name is the StarMath keyword itself, not `nitalic {s i n}`.
    if e.letter == Char::Upright && e.family == Family::Roman && !e.normal && FUNCTIONS.contains(&t) {
        // LibreOffice has no keyword for the Spanish names: `func` makes them upright there too.
        o.push(if matches!(t, "sen" | "tg" | "lg") { format!("func {t}") } else { t.to_string() });
        return;
    }
    if e.normal {
        o.push(format!("\"{}\"", t.replace('\\', "\\\\").replace('"', "\\\"")));
        return;
    }
    let mut v: Vec<String> = vec![];
    let mut letters = String::new();
    let flush = |l: &mut String, v: &mut Vec<String>| {
        if !l.is_empty() {
            let w = std::mem::take(l);
            if is_keyword(&w) {
                v.extend(w.chars().map(|c| c.to_string()));
            } else {
                v.push(w);
            }
        }
    };
    let cal = matches!(e.family, Family::Script | Family::Fraktur | Family::DoubleStruck);
    let mut cs = t.chars().peekable();
    while let Some(c) = cs.next() {
        if cal && (c.is_ascii_alphanumeric() || c.is_alphabetic() && (c as u32) < 0x400) {
            flush(&mut letters, &mut v);
            v.push(crate::letters::stylize(c, e.letter, e.family).to_string());
            continue;
        }
        if c.is_ascii_alphabetic() || c.is_ascii_digit() && !letters.is_empty() {
            letters.push(c);
            continue;
        }
        flush(&mut letters, &mut v);
        if c.is_ascii_digit() || c == '.' && cs.peek().is_some_and(char::is_ascii_digit) {
            let mut n = c.to_string();
            while let Some(d) = cs.peek().copied().filter(|d| d.is_ascii_digit() || *d == '.') {
                n.push(d);
                cs.next();
            }
            v.push(n);
            continue;
        }
        if let Some((g, _)) = GREEK.iter().find(|x| x.1 == c) {
            v.push(format!("%{g}"));
            continue;
        }
        let d = match c {
            ' ' => Some("~"),
            '\u{2009}' => Some("`"),
            '+' | '-' | '=' | '<' | '>' | '/' | '*' | ',' | ';' | ':' | '!' | '|' | '\'' | '&' | '?' | '@' | '$' | '.' => None,
            '−' => Some("-"),
            '≤' => Some("<="),
            '≥' => Some(">="),
            '≠' => Some("<>"),
            '→' => Some("toward"),
            '±' => Some("+-"),
            '∓' => Some("-+"),
            '≪' => Some("<<"),
            '≫' => Some(">>"),
            _ => SIGNS.iter().find(|x| x.1 == c && x.0.chars().all(char::is_alphabetic)).map(|x| x.0),
        };
        match d {
            Some(d) => v.push(d.into()),
            None if c.is_alphanumeric() => {
                if unstyle(c).is_some() {
                    v.push(format!("\"{c}\""));
                } else {
                    v.push(c.to_string());
                }
            }
            // Where the lines of several are aligned: LibreOffice would write a sign, and has no such thing.
            None if c == '&' => v.push(ALIGNED.into()),
            None if "+-=<>/*,;:!|'?@$.".contains(c) => {
                let s = c.to_string();
                // So they do not merge into a double symbol when read back.
                if v.last().is_some_and(|u| matches!(format!("{u}{s}").as_str(), "<=" | ">=" | "<>" | "<<" | ">>" | "+-" | "-+" | "->")) {
                    v.push(format!("\\{c}"));
                } else {
                    v.push(s);
                }
            }
            None => v.push(format!("\\{c}")),
        }
    }
    flush(&mut letters, &mut v);
    let pre = match (e.letter, e.family) {
        (_, Family::Script | Family::Fraktur | Family::DoubleStruck) => "",
        (Char::Auto, _) => "",
        (Char::Upright, _) => "nitalic ",
        (Char::Italic, _) => "ital ",
        (Char::Bold, _) => "bold nitalic ",
        (Char::BoldItalic, _) => "bold ital ",
    };
    let family = match e.family {
        Family::SansSerif => "font sans ",
        Family::Fixed => "font fixed ",
        _ => "",
    };
    if pre.is_empty() && family.is_empty() {
        o.extend(v);
    } else if v.len() == 1 {
        o.push(format!("{family}{pre}{}", v[0]));
    } else {
        o.push(format!("{family}{pre}{{{}}}", v.join(" ")));
    }
}

fn elem_to(e: &Elem, o: &mut Vec<String>) {
    match e {
        Elem::Text(t, est) => push_text(t, *est, o),
        Elem::Frac { num, den, kind } => o.push(match kind {
            FracKind::Bar => format!("{} over {}", group(num), group(den)),
            FracKind::Skewed => format!("{} wideslash {}", group(num), group(den)),
            FracKind::Linear => format!("{} / {}", group(num), group(den)),
            FracKind::NoBar => format!("binom {} {}", group(num), group(den)),
        }),
        Elem::Indices { base, sub, sup } => {
            let mut s = group(base);
            if let Some(x) = sub {
                s.push('_');
                s.push_str(&group(x));
            }
            if let Some(x) = sup {
                s.push('^');
                s.push_str(&group(x));
            }
            o.push(s);
        }
        Elem::Previous { base, sub, sup } => o.push(format!("{} lsub {} lsup {}", group(base), group(sub), group(sup))),
        Elem::Root { degree: None, base } => o.push(format!("sqrt{{{}}}", write(base))),
        Elem::Root { degree: Some(g), base } => o.push(format!("nroot{{{}}}{{{}}}", write(g), write(base))),
        Elem::Nary { op, sub, sup, base, limits, .. } => {
            let mut s = match NARY_OPS.iter().find(|x| x.1 == *op) {
                Some(x) => x.0.to_string(),
                None => format!("oper \\{op}"),
            };
            let default = if is_integral(*op) { Limits::Side } else { Limits::Below };
            let (a, b) = if *limits == default { (" from", " to") } else { ("_", "^") };
            if let Some(x) = sub {
                s.push_str(a);
                s.push_str(&format!("{{{}}}", write(x)));
            }
            if let Some(x) = sup {
                s.push_str(b);
                s.push_str(&format!("{{{}}}", write(x)));
            }
            s.push(' ');
            s.push_str(&format!("{{{}}}", write(base)));
            o.push(s);
        }
        Elem::Delim { opener, closes, sep, parts, grows } => {
            let between = match sep.as_str() {
                "|" => " mline ".into(),
                "" => " ".into(),
                s => {
                    let mut v = vec![];
                    push_text(s, Style::default(), &mut v);
                    format!(" {} ", v.join(" "))
                }
            };
            let inside = parts.iter().map(write).collect::<Vec<_>>().join(&between);
            let plain = |a: &str, z: &str| (a == "(" && z == ")") || (a == "[" && z == "]");
            let name = DELIMS.iter().find(|x| x.2 == format!("{opener}{closes}"));
            if !grows && plain(opener, closes) {
                o.push(format!("{opener} {inside} {closes}"));
            } else if let (false, Some(n)) = (grows, name) {
                o.push(format!("{} {inside} {}", n.0, n.1));
            } else if *grows && parts.len() == 1 && opener == closes && (opener == "|" || opener == "‖") {
                o.push(format!("{} {{{inside}}}", if opener == "|" { "abs" } else { "norm" }));
            } else {
                o.push(format!("left {} {inside} right {}", delim(opener, true), delim(closes, false)));
            }
        }
        Elem::Matrix(m) => {
            let rows: Vec<String> = m.iter().map(|f| f.iter().map(write).collect::<Vec<_>>().join(" # ")).collect();
            o.push(format!("matrix{{{}}}", rows.join(" ## ")));
        }
        Elem::Equations(v) => o.push(format!("stack{{{}}}", v.iter().map(write).collect::<Vec<_>>().join(" # "))),
        Elem::Function { name, arg } => {
            let a = if arg.is_empty() { String::new() } else { format!(" {}", group(arg)) };
            match name.as_slice() {
                [Elem::Text(t, e)] if *e == Style::UPRIGHT && FUNCTIONS.contains(&t.as_str()) => o.push(format!("{t}{a}")),
                [Elem::Text(t, e)] if *e == Style::UPRIGHT && t == "lim" => o.push(format!("lim{a}")),
                [Elem::Limit { base, lim, bottom: true }] if matches!(base.as_slice(), [Elem::Text(t, e)] if *e == Style::UPRIGHT && t == "lim") => {
                    o.push(format!("lim from{{{}}}{a}", write(lim)))
                }
                [Elem::Text(t, e)] if *e == Style::UPRIGHT && t.chars().all(char::is_alphabetic) && !is_keyword(t) => o.push(format!("func {t}{a}")),
                _ => o.push(format!("func {{{}}}{a}", write(name))),
            }
        }
        Elem::Accent { chr, base } => {
            let width = !matches!(base.as_slice(), [Elem::Text(t, _)] if t.chars().count() == 1);
            let k = match *chr {
                '\u{304}' | '\u{305}' | '¯' => "bar",
                '^' | '\u{302}' if width => "widehat",
                '~' | '\u{303}' if width => "widetilde",
                '\u{20D7}' if width => "widevec",
                '\u{20D1}' if width => "wideharpoon",
                '^' => "hat",
                '~' => "tilde",
                c => ACCENTS.iter().find(|x| x.1 == c).map_or("hat", |x| x.0),
            };
            o.push(format!("{k} {}", group(base)));
        }
        Elem::Bar { top, base } => o.push(format!("{} {}", if *top { "overline" } else { "underline" }, group(base))),
        Elem::Brace { top, base, .. } => o.push(format!("{{{}}} {} {{}}", write(base), if *top { "overbrace" } else { "underbrace" })),
        Elem::Limit { base, lim, bottom } => match base.as_slice() {
            [Elem::Brace { top, base: b, .. }] if *top != *bottom => o.push(format!("{{{}}} {} {{{}}}", write(b), if *top { "overbrace" } else { "underbrace" }, write(lim))),
            _ => o.push(format!("{} {} {{{}}}", group(base), if *bottom { "csub" } else { "csup" }, write(lim))),
        },
        Elem::Rect { base, .. } => o.push(format!("{{{}}}", write(base))),
        Elem::Phantom(base) => o.push(format!("phantom {}", group(base))),
    }
}

/// The row in LibreOffice Math syntax.
pub fn write(f: &Row) -> String {
    let mut o = vec![];
    for e in f {
        elem_to(e, &mut o);
    }
    o.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Elem {
        text(s)
    }
    #[test]
    fn basics() {
        assert_eq!(read("{a} over {b}"), vec![Elem::Frac { num: vec![t("a")], den: vec![t("b")], kind: FracKind::Bar }]);
        assert_eq!(read("a + b over c"), vec![t("a+"), Elem::Frac { num: vec![t("b")], den: vec![t("c")], kind: FracKind::Bar }]);
        assert_eq!(read("sqrt{x}"), vec![Elem::Root { degree: None, base: vec![t("x")] }]);
        assert_eq!(read("x^2"), vec![Elem::Indices { base: vec![t("x")], sub: None, sup: Some(vec![t("2")]) }]);
        assert_eq!(read("x_i^2"), vec![Elem::Indices { base: vec![t("x")], sub: Some(vec![t("i")]), sup: Some(vec![t("2")]) }]);
        let s = read("sum from{i=1} to{n} i");
        assert_eq!(s, vec![Elem::Nary { op: '∑', sub: Some(vec![t("i=1")]), sup: Some(vec![t("n")]), base: vec![t("i")], limits: Limits::Below, grows: false }]);
        let s = read("int from a to b f(x) dx");
        let Elem::Nary { op: '∫', base, limits: Limits::Side, .. } = &s[0] else { panic!("{s:?}") };
        assert_eq!(base, &vec![t("f")]);
        assert_eq!(read("left( a right)"), vec![Elem::Delim { opener: "(".into(), closes: ")".into(), sep: "|".into(), parts: vec![vec![t("a")]], grows: true }]);
        assert_eq!(read("matrix{a # b ## c # d}"), vec![Elem::Matrix(vec![vec![vec![t("a")], vec![t("b")]], vec![vec![t("c")], vec![t("d")]]])]);
        assert_eq!(read("%alpha + %GAMMA"), vec![t("α+Γ")]);
        assert_eq!(read("a <= b"), vec![t("a≤b")]);
        assert_eq!(read("sin x"), vec![Elem::Function { name: vec![upright("sin")], arg: vec![t("x")] }]);
        assert_eq!(read("\"si \" x"), vec![Elem::Text("si ".into(), Style::TEXT), t("x")]);
        assert_eq!(read("a newline b"), vec![Elem::Equations(vec![vec![t("a")], vec![t("b")]])]);
    }
    #[test]
    fn broken_input() {
        for s in ["{", "}", "{{{", "left(", "right)", "over", "a over", "sum from", "matrix{", "matrix{a # ", "\"abc", "\\", "x^", "%", "%%", "nroot", "lim from", "color", "font", "left lbrace a right none", "<?> + <?>", "##", "a mline b", "stack{a # b"] {
            let f = read(s);
            let _ = write(&f);
        }
        let mut s = String::new();
        for _ in 0..500 {
            s.push_str("sqrt{");
        }
        let _ = read(&s);
    }
    /// LibreOffice reads a `&` as a sign, and a `mline` as a line between the parts.
    #[test]
    fn what_word_aligns_and_what_it_puts_between() {
        let rows = |a: &str, b: &str| vec![Elem::Equations(vec![vec![t(a), t("&"), t("="), t("1")], vec![t(b), t("&"), t("="), t("2")]])];
        let s = write(&rows("x", "y"));
        assert!(!s.contains('&') && s.contains("x \"\" \"\" = 1"), "{s}");
        assert!(matches!(&read(&s)[..], [Elem::Equations(v)] if v.len() == 2 && v[0] == [t("x&=1")] && v[1] == [t("y&=2")]), "{:?}", read(&s));
        // The sign of LibreOffice, that goes on being one.
        assert_eq!((read("a & b"), write(&read("a & b"))), (vec![t("a∧b")], "a and b".into()));
        let of = |sep: &str| vec![Elem::Delim { opener: "(".into(), closes: ")".into(), sep: sep.into(), parts: vec![vec![t("a")], vec![t("b")]], grows: true }];
        assert_eq!(write(&of(";")), "left ( a ; b right )");
        assert_eq!(write(&of("|")), "left ( a mline b right )");
        assert_eq!(write(&of("")), "left ( a b right )");
        for sep in [";", ",", "|", "", "→"] {
            assert!(crate::Equation::fresh(read(&write(&of(sep))), false).said().contains(sep), "{sep}");
        }
    }
    #[test]
    fn round_trip() {
        let samples = [
            "{a + b} over {c - d}",
            "x^2 + y^2 = z^2",
            "e^{i %pi} + 1 = 0",
            "sum from{k = 0} to{n} binom n k x^k",
            "int from 0 to infinity e^{-x^2} dx = sqrt{%pi} over 2",
            "lim from{n toward infinity} (1 + 1 over n)^n",
            "left lbrace matrix{a # b ## c # d} right none",
            "abs{x} <= norm{v}",
            "f(x) = sin x + cos{2 x}",
            "nroot{3}{8} = 2",
            "hat a + widehat{a b} + vec v + overline{z} + underline w",
            "{a + b} overbrace {n}",
            "x lsub 1 lsup 2",
            "bold v cdot nitalic d + ital %GAMMA",
            "setR setN \"en el texto\"",
            "stack{x + y = 1 # x - y = 3}",
            "left langle a mline b right rangle",
            "func max {a , b}",
            "sum_{i} a_i + int csub{S} f",
            "font sans A + font fixed B",
            "[0 , 1] times (a , b)",
            "a ~ b ` c",
            "x \\{ y",
        ];
        for m in samples {
            let f = read(m);
            let s = write(&f);
            let g = read(&s);
            assert_eq!(f, g, "\n{m}\n{s}");
        }
    }
    #[test]
    fn from_omml() {
        // What comes from Word must give the same formula after a round trip through the syntax.
        use crate::omml;
        let xs = [
            "<m:f><m:num><m:r><m:t>dy</m:t></m:r></m:num><m:den><m:r><m:t>dx</m:t></m:r></m:den></m:f>",
            "<m:r><m:t>f(x)=</m:t></m:r><m:sSup><m:e><m:r><m:t>x</m:t></m:r></m:e><m:sup><m:r><m:t>2</m:t></m:r></m:sup></m:sSup>",
            "<m:d><m:dPr><m:begChr m:val=\"[\"/><m:endChr m:val=\"]\"/></m:dPr><m:e><m:r><m:t>a</m:t></m:r></m:e><m:e><m:r><m:t>b</m:t></m:r></m:e></m:d>",
            "<m:r><m:rPr><m:scr m:val=\"double-struck\"/><m:sty m:val=\"p\"/></m:rPr><m:t>R</m:t></m:r><m:r><m:rPr><m:sty m:val=\"b\"/></m:rPr><m:t>v</m:t></m:r>",
            "<m:nary><m:naryPr><m:chr m:val=\"∏\"/><m:limLoc m:val=\"subSup\"/></m:naryPr><m:sub><m:r><m:t>i</m:t></m:r></m:sub><m:sup><m:r><m:t>n</m:t></m:r></m:sup><m:e><m:r><m:t>a</m:t></m:r></m:e></m:nary>",
            "<m:acc><m:e><m:r><m:t>x</m:t></m:r></m:e></m:acc><m:r><m:t>−3≥0</m:t></m:r>",
        ];
        for x in xs {
            let mut e = omml::omml_tests(x).root;
            normalize(&mut e);
            let s = write(&e);
            assert_eq!(read(&s), e, "\n{x}\n{s}");
        }
    }
}

/// Leaves the row as `read` would give it: texts merged, text symbols and styles normalised.
pub fn normalize(f: &mut Row) {
    for e in f.iter_mut() {
        if let Elem::Text(t, est) = e {
            *est = normal(*est);
            if !est.normal && t.chars().all(|c| c == ' ' || c == '\u{2009}') {
                *est = Style::default();
            }
            if !est.normal && t.contains('-') {
                *t = t.replace('-', "−");
            }
            if !est.normal && t.contains('\u{304}') {
                *t = t.replace('\u{304}', "\u{305}");
            }
        }
        if let Elem::Accent { chr, .. } = e {
            if matches!(*chr, '\u{304}' | '¯') {
                *chr = '\u{305}';
            }
        }
        children_mut(e, &mut normalize);
    }
    compact(f);
}

#[cfg(test)]
mod upright_functions {
    use super::*;
    #[test]
    fn upright_name_is_written_as_func() {
        let f = vec![Elem::Text("sin".into(), Style { letter: Char::Upright, ..Style::default() }), Elem::Text("x".into(), Style::default())];
        assert_eq!(write(&f), "sin x");
        let f = vec![Elem::Text("sen".into(), Style { letter: Char::Upright, ..Style::default() })];
        assert_eq!(write(&f), "func sen");
    }
}
