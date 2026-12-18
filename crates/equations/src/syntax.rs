//! LibreOffice Math syntax (`{a} over {b}`, `sqrt{x}`, `sum from{i=1} to{n} i`…):
//! from text to tree and from tree to text. It never fails: what it does not understand stays as text.
use crate::letras::{desestilizar, es_integral};
use crate::modelo::*;

/// Words that give a symbol.
const SIGNOS: &[(&str, char)] = &[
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
const GRIEGAS: &[(&str, char)] = &[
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
const NARIOS: &[(&str, char)] = &[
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
pub fn es_funcion(t: &str) -> bool {
    FUNCIONES.contains(&t) || matches!(t, "lim" | "max" | "min" | "det" | "sup" | "inf" | "arg" | "deg" | "gcd" | "mod" | "lim inf" | "lim sup")
}
pub const FUNCIONES: &[&str] = &[
    "sin", "cos", "tan", "cot", "sinh", "cosh", "tanh", "coth", "arcsin", "arccos", "arctan", "arccot", "arsinh", "arcosh", "artanh", "arcoth", "ln", "log", "exp", "sen", "tg", "lg",
];
const ACENTOS: &[(&str, char)] = &[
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
    Abre,
    Cierra,
    /// Word, number or single symbol.
    Pal(String),
    Cita(String),
    /// Character escaped with `\`: always text.
    Literal(char),
    Fin,
}

fn fichas(s: &str) -> Vec<Tok> {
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
            '{' => v.push(Tok::Abre),
            '}' => v.push(Tok::Cierra),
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
                v.push(Tok::Cita(t));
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
                v.push(Tok::Pal(t));
            }
            _ if x.is_ascii_digit() || x == '.' && c.get(i + 1).is_some_and(char::is_ascii_digit) => {
                let mut t = String::new();
                while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.' && c.get(i + 1).is_some_and(char::is_ascii_digit)) {
                    t.push(c[i]);
                    i += 1;
                }
                v.push(Tok::Pal(t));
                continue;
            }
            _ if x.is_alphabetic() => {
                let mut t = String::new();
                while i < c.len() && (c[i].is_alphanumeric()) {
                    t.push(c[i]);
                    i += 1;
                }
                v.push(Tok::Pal(t));
                continue;
            }
            _ => {
                let dos: String = c[i..(i + 2).min(c.len())].iter().collect();
                let tres: String = c[i..(i + 3).min(c.len())].iter().collect();
                if tres == "<?>" {
                    i += 3;
                    continue;
                }
                if matches!(dos.as_str(), "<=" | ">=" | "<>" | "<<" | ">>" | "+-" | "-+" | "->" | "##") {
                    v.push(Tok::Pal(dos));
                    i += 2;
                    continue;
                }
                v.push(Tok::Pal(x.to_string()));
            }
        }
        i += 1;
    }
    v
}

struct Lector {
    t: Vec<Tok>,
    i: usize,
    prof: usize,
}

fn texto(s: impl Into<String>) -> Elem {
    Elem::Texto(s.into(), Estilo::default())
}
fn recto(s: impl Into<String>) -> Elem {
    Elem::Texto(s.into(), Estilo::RECTO)
}

/// Sets a style on every text.
fn estilizar(f: &mut Fila, g: &dyn Fn(&mut Estilo)) {
    for e in f.iter_mut() {
        if let Elem::Texto(_, est) = e {
            g(est);
            *est = normal(*est);
        } else {
            hijos_mut(e, &mut |x| estilizar(x, g));
        }
    }
}
/// Calligraphic, fraktur and double-struck have no italic.
pub fn normal(mut e: Estilo) -> Estilo {
    if matches!(e.familia, Familia::Caligrafica | Familia::Fraktur | Familia::DobleTrazo) {
        e.letra = match e.letra {
            Letra::Negrita | Letra::NegritaCursiva => Letra::Negrita,
            _ => Letra::Auto,
        };
    }
    e
}

impl Lector {
    fn ver(&self) -> &Tok {
        self.t.get(self.i).unwrap_or(&Tok::Fin)
    }
    fn es(&self, p: &str) -> bool {
        matches!(self.ver(), Tok::Pal(x) if x == p)
    }
    fn tomar(&mut self) -> Tok {
        let t = self.ver().clone();
        self.i += 1;
        t
    }
    fn fin_de_fila(&self) -> bool {
        match self.ver() {
            Tok::Fin | Tok::Cierra => true,
            Tok::Pal(p) => matches!(p.as_str(), "#" | "##" | "right" | "mline" | "newline" | "from" | "to"),
            _ => false,
        }
    }
    /// Sequence up to a closing token.
    fn fila(&mut self) -> Fila {
        let mut v = vec![];
        while !self.fin_de_fila() {
            let antes = self.i;
            v.extend(self.producto());
            if self.i == antes {
                self.i += 1;
            }
        }
        v
    }
    fn producto(&mut self) -> Fila {
        let mut a = self.potencia();
        loop {
            let Tok::Pal(p) = self.ver().clone() else { break };
            match p.as_str() {
                "over" | "wideslash" => {
                    self.i += 1;
                    let b = self.potencia();
                    let tipo = if p == "over" { TipoFrac::Barra } else { TipoFrac::Sesgada };
                    a = vec![Elem::Frac { num: a, den: b, tipo }];
                }
                "overbrace" | "underbrace" => {
                    self.i += 1;
                    let b = self.potencia();
                    let arriba = p == "overbrace";
                    let llave = Elem::Llave { chr: if arriba { '⏞' } else { '⏟' }, arriba, base: a };
                    a = if b.is_empty() { vec![llave] } else { vec![Elem::Limite { base: vec![llave], lim: b, abajo: !arriba }] };
                }
                "times" | "cdot" | "div" | "*" | "/" | "and" | "circ" | "odot" | "otimes" | "odivide" | "intersection" | "setminus" | "bslash" => {
                    self.i += 1;
                    let s = SIGNOS.iter().find(|x| x.0 == p).map_or(p.clone(), |x| x.1.to_string());
                    a.push(texto(s));
                    a.extend(self.potencia());
                }
                _ => break,
            }
        }
        a
    }
    fn potencia(&mut self) -> Fila {
        let base = self.termino();
        let (mut sub, mut sup, mut lsub, mut lsup, mut csub, mut csup) = (None, None, None, None, None, None);
        loop {
            let Tok::Pal(p) = self.ver().clone() else { break };
            let hueco = match p.as_str() {
                "^" | "sup" | "rsup" => &mut sup,
                "_" | "sub" | "rsub" => &mut sub,
                "lsub" => &mut lsub,
                "lsup" => &mut lsup,
                "csub" => &mut csub,
                "csup" => &mut csup,
                _ => break,
            };
            self.i += 1;
            *hueco = Some(self.termino());
        }
        let mut r = base;
        if lsub.is_some() || lsup.is_some() {
            r = vec![Elem::Previos { base: r, sub: lsub.unwrap_or_default(), sup: lsup.unwrap_or_default() }];
        }
        if sub.is_some() || sup.is_some() {
            r = vec![Elem::Indices { base: r, sub, sup }];
        }
        if let Some(c) = csub {
            r = vec![Elem::Limite { base: r, lim: c, abajo: true }];
        }
        if let Some(c) = csup {
            r = vec![Elem::Limite { base: r, lim: c, abajo: false }];
        }
        r
    }
    /// The body of an operator or function: what follows, if anything.
    fn cuerpo(&mut self) -> Fila {
        if self.fin_de_fila() {
            return vec![];
        }
        self.potencia()
    }
    fn delim(&mut self) -> String {
        match self.tomar() {
            Tok::Pal(p) => {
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
            Tok::Abre => "{".into(),
            Tok::Cierra => "}".into(),
            Tok::Cita(s) => s,
            Tok::Fin => String::new(),
        }
    }
    /// Parts separated by `mline` up to the closing `fin`.
    fn partes(&mut self, fin: &dyn Fn(&Tok) -> bool) -> Vec<Fila> {
        let mut partes = vec![vec![]];
        loop {
            let t = self.ver().clone();
            if fin(&t) || t == Tok::Fin {
                break;
            }
            if self.es("mline") {
                self.i += 1;
                partes.push(vec![]);
                continue;
            }
            let antes = self.i;
            if self.fin_de_fila() {
                self.i += 1;
                continue;
            }
            let x = self.producto();
            if let Some(p) = partes.last_mut() {
                p.extend(x);
            }
            if self.i == antes {
                self.i += 1;
            }
        }
        partes
    }
    /// `{ a # b ## c # d }` into rows and columns.
    fn rejilla(&mut self) -> Vec<Vec<Fila>> {
        let mut filas = vec![vec![vec![]]];
        if *self.ver() != Tok::Abre {
            return vec![vec![self.termino()]];
        }
        self.i += 1;
        loop {
            match self.ver().clone() {
                Tok::Fin => break,
                Tok::Cierra => {
                    self.i += 1;
                    break;
                }
                Tok::Pal(p) if p == "#" => {
                    self.i += 1;
                    if let Some(f) = filas.last_mut() {
                        f.push(vec![]);
                    }
                }
                Tok::Pal(p) if p == "##" => {
                    self.i += 1;
                    filas.push(vec![vec![]]);
                }
                _ => {
                    let antes = self.i;
                    let x = if self.fin_de_fila() { vec![] } else { self.producto() };
                    if let Some(c) = filas.last_mut().and_then(|f| f.last_mut()) {
                        c.extend(x);
                    }
                    if self.i == antes {
                        self.i += 1;
                    }
                }
            }
        }
        filas
    }
    fn termino(&mut self) -> Fila {
        self.prof += 1;
        let r = if self.prof > 64 {
            self.i = self.t.len();
            vec![]
        } else {
            self.termino_en()
        };
        self.prof -= 1;
        r
    }
    fn termino_en(&mut self) -> Fila {
        let p = match self.tomar() {
            Tok::Abre => {
                let f = self.fila();
                if *self.ver() == Tok::Cierra {
                    self.i += 1;
                }
                return f;
            }
            Tok::Cierra | Tok::Fin => {
                self.i -= 1;
                return vec![];
            }
            Tok::Cita(s) => return vec![Elem::Texto(s, Estilo::TEXTO)],
            Tok::Literal(c) => return vec![texto(c.to_string())],
            Tok::Pal(p) => p,
        };
        if let Some(g) = p.strip_prefix('%') {
            let (g, i) = match g.strip_prefix('i') {
                Some(r) if GRIEGAS.iter().any(|x| x.0 == r) => (r, true),
                _ => (g, false),
            };
            return match GRIEGAS.iter().find(|x| x.0 == g) {
                Some((_, c)) => vec![Elem::Texto(c.to_string(), Estilo { letra: if i { Letra::Cursiva } else { Letra::Auto }, ..Default::default() })],
                None => vec![texto(p)],
            };
        }
        if let Some((_, c)) = SIGNOS.iter().find(|x| x.0 == p) {
            return vec![texto(c.to_string())];
        }
        if let Some((_, op)) = NARIOS.iter().find(|x| x.0 == p) {
            return self.nario(*op);
        }
        if let Some((_, c)) = ACENTOS.iter().find(|x| x.0 == p) {
            return vec![Elem::Acento { chr: *c, base: self.termino() }];
        }
        if let Some(d) = DELIMS.iter().find(|d| d.0 == p) {
            let mut c = d.2.chars();
            let (a, z) = (c.next().unwrap_or('('), c.next().unwrap_or(')'));
            let cierre = d.1;
            let partes = self.partes(&|t| matches!(t, Tok::Pal(x) if x == cierre));
            if self.es(cierre) {
                self.i += 1;
            }
            return vec![Elem::Delim { abre: a.into(), cierra: z.into(), sep: "|".into(), partes, crece: false }];
        }
        if FUNCIONES.contains(&p.as_str()) {
            return vec![Elem::Funcion { nombre: vec![recto(p)], arg: self.cuerpo() }];
        }
        match p.as_str() {
            "(" | "[" => {
                let z = if p == "(" { ")" } else { "]" };
                let partes = self.partes(&|t| matches!(t, Tok::Pal(x) if x == z));
                if self.es(z) {
                    self.i += 1;
                }
                vec![Elem::Delim { abre: p, cierra: z.into(), sep: "|".into(), partes, crece: false }]
            }
            "left" => {
                let abre = self.delim();
                let partes = self.partes(&|t| matches!(t, Tok::Pal(x) if x == "right"));
                let cierra = if self.es("right") {
                    self.i += 1;
                    self.delim()
                } else {
                    String::new()
                };
                vec![Elem::Delim { abre, cierra, sep: "|".into(), partes, crece: true }]
            }
            "abs" | "norm" => {
                let d = if p == "abs" { "|" } else { "‖" };
                vec![Elem::Delim { abre: d.into(), cierra: d.into(), sep: "|".into(), partes: vec![self.termino()], crece: true }]
            }
            "fact" => {
                let mut f = self.termino();
                f.push(recto("!"));
                f
            }
            "oper" => {
                let op = self.termino();
                let c = match op.first() {
                    Some(Elem::Texto(t, _)) => t.chars().next().unwrap_or('∑'),
                    _ => '∑',
                };
                self.nario(c)
            }
            "lim" | "liminf" | "limsup" => {
                let nombre = match p.as_str() {
                    "liminf" => "lim inf",
                    "limsup" => "lim sup",
                    _ => "lim",
                };
                let mut abajo = None;
                if self.es("from") || self.es("csub") || self.es("_") {
                    self.i += 1;
                    abajo = Some(self.termino());
                }
                let n = match abajo {
                    Some(l) => vec![Elem::Limite { base: vec![recto(nombre)], lim: l, abajo: true }],
                    None => vec![recto(nombre)],
                };
                vec![Elem::Funcion { nombre: n, arg: self.cuerpo() }]
            }
            "func" => {
                let mut n = self.termino();
                estilizar(&mut n, &|e| {
                    if e.letra == Letra::Auto {
                        e.letra = Letra::Recta
                    }
                });
                vec![Elem::Funcion { nombre: n, arg: self.cuerpo() }]
            }
            "sqrt" => vec![Elem::Raiz { grado: None, base: self.termino() }],
            "nroot" => {
                let g = self.termino();
                vec![Elem::Raiz { grado: Some(g), base: self.termino() }]
            }
            "binom" | "frac" => {
                let a = self.termino();
                let b = self.termino();
                vec![Elem::Frac { num: a, den: b, tipo: if p == "binom" { TipoFrac::SinBarra } else { TipoFrac::Barra } }]
            }
            "stack" => {
                let r = self.rejilla();
                vec![Elem::Ecuaciones(r.into_iter().flatten().collect())]
            }
            "matrix" => vec![Elem::Matriz(self.rejilla())],
            "overline" | "underline" => vec![Elem::Barra { arriba: p == "overline", base: self.termino() }],
            "overstrike" => self.termino(),
            "phantom" => vec![Elem::Fantasma(self.termino())],
            "ital" | "italic" | "nitalic" | "bold" | "nbold" => {
                let mut f = self.termino();
                let p = p.clone();
                estilizar(&mut f, &move |e| {
                    let (b, i) = match e.letra {
                        Letra::Negrita => (true, Some(false)),
                        Letra::NegritaCursiva => (true, Some(true)),
                        Letra::Cursiva => (false, Some(true)),
                        Letra::Recta => (false, Some(false)),
                        Letra::Auto => (false, None),
                    };
                    let (b, i) = match p.as_str() {
                        "bold" => (true, i),
                        "nbold" => (false, i),
                        "nitalic" => (b, Some(false)),
                        _ => (b, Some(true)),
                    };
                    e.letra = match (b, i) {
                        (false, None) => Letra::Auto,
                        (false, Some(false)) => Letra::Recta,
                        (false, Some(true)) => Letra::Cursiva,
                        (true, Some(true)) => Letra::NegritaCursiva,
                        (true, _) => Letra::Negrita,
                    };
                });
                f
            }
            "font" => {
                let fam = match self.tomar() {
                    Tok::Pal(x) if x == "sans" => Familia::Palo,
                    Tok::Pal(x) if x == "fixed" => Familia::Fija,
                    _ => Familia::Romana,
                };
                let mut f = self.termino();
                estilizar(&mut f, &|e| e.familia = fam);
                f
            }
            "color" => {
                // The colour is not stored: it is only skipped.
                if self.es("rgb") {
                    self.i += 4;
                } else if self.es("hex") {
                    self.i += 2;
                } else {
                    self.i += 1;
                }
                self.termino()
            }
            "size" => {
                self.i += 1;
                self.termino()
            }
            "~" => vec![texto(" ")],
            "`" => vec![texto("\u{2009}")],
            "newline" | "alignl" | "alignc" | "alignr" | "nospace" => vec![],
            _ => {
                // Unicode mathematical letters: plain letter with its style.
                if p.chars().all(|c| desestilizar(c).is_some()) {
                    let mut v = vec![];
                    for c in p.chars() {
                        let Some((l, b, i, f)) = desestilizar(c) else { continue };
                        let letra = match (b, i) {
                            (false, false) => Letra::Recta,
                            (true, false) => Letra::Negrita,
                            (false, true) => Letra::Auto,
                            _ => Letra::NegritaCursiva,
                        };
                        v.push(Elem::Texto(l.to_string(), normal(Estilo { letra, familia: f, normal: false })));
                    }
                    return v;
                }
                vec![texto(if p == "-" { "−".into() } else { p })]
            }
        }
    }
    fn nario(&mut self, op: char) -> Fila {
        let (mut sub, mut sup, mut lado) = (None, None, false);
        loop {
            if self.es("from") || self.es("csub") {
                self.i += 1;
                sub = Some(self.termino());
            } else if self.es("to") || self.es("csup") {
                self.i += 1;
                sup = Some(self.termino());
            } else if self.es("_") || self.es("sub") {
                self.i += 1;
                lado = true;
                sub = Some(self.termino());
            } else if self.es("^") || self.es("sup") {
                self.i += 1;
                lado = true;
                sup = Some(self.termino());
            } else {
                break;
            }
        }
        // `from` and `to` put the limits where they always go; `_` and `^`, in the other place.
        let defecto = if es_integral(op) { Limites::Lado } else { Limites::Debajo };
        let otro = if es_integral(op) { Limites::Debajo } else { Limites::Lado };
        let limites = if lado { otro } else { defecto };
        vec![Elem::Nario { op, sub, sup, base: self.cuerpo(), limites, crece: false }]
    }
}

/// Reads LibreOffice Math syntax. Several lines (`newline`) give stacked equations.
pub fn leer(s: &str) -> Fila {
    let t = fichas(s);
    let mut l = Lector { t, i: 0, prof: 0 };
    let mut lineas = vec![];
    let mut actual = vec![];
    loop {
        actual.extend(l.fila());
        match l.ver() {
            Tok::Fin => break,
            Tok::Pal(p) if p == "newline" => {
                l.i += 1;
                lineas.push(std::mem::take(&mut actual));
            }
            // Stray closing tokens: skipped.
            _ => l.i += 1,
        }
    }
    lineas.push(actual);
    lineas.iter_mut().for_each(compactar);
    lineas.retain(|f| !f.is_empty());
    match lineas.len() {
        0 => vec![],
        1 => lineas.pop().unwrap_or_default(),
        _ => vec![Elem::Ecuaciones(lineas)],
    }
}

// ---------- Writing ----------

fn es_simple(f: &Fila) -> bool {
    match f.as_slice() {
        [Elem::Texto(t, e)] => {
            !e.normal && e.letra == Letra::Auto && e.familia == Familia::Romana && {
                let mut c = t.chars();
                let p = c.next();
                p.is_some_and(|p| (p.is_ascii_alphabetic() && t.chars().all(|c| c.is_ascii_alphanumeric())) || (p.is_ascii_digit() && t.chars().all(|c| c.is_ascii_digit() || c == '.')))
                    && !palabra_reservada(t)
            }
        }
        _ => false,
    }
}
fn palabra_reservada(t: &str) -> bool {
    SIGNOS.iter().any(|x| x.0 == t)
        || NARIOS.iter().any(|x| x.0 == t)
        || ACENTOS.iter().any(|x| x.0 == t)
        || DELIMS.iter().any(|x| x.0 == t || x.1 == t)
        || FUNCIONES.contains(&t)
        || matches!(
            t,
            "over" | "wideslash" | "overbrace" | "underbrace" | "sup" | "sub" | "rsup" | "rsub" | "lsup" | "lsub" | "csup" | "csub" | "from" | "to" | "left" | "right" | "none" | "mline"
                | "abs" | "norm" | "fact" | "oper" | "lim" | "liminf" | "limsup" | "func" | "sqrt" | "nroot" | "binom" | "frac" | "stack" | "matrix" | "overline" | "underline"
                | "overstrike" | "phantom" | "ital" | "italic" | "nitalic" | "bold" | "nbold" | "font" | "color" | "size" | "newline" | "alignl" | "alignc" | "alignr" | "nospace"
                | "times" | "cdot" | "div" | "and" | "or"
        )
}
fn grupo(f: &Fila) -> String {
    if es_simple(f) {
        return escribir(f);
    }
    format!("{{{}}}", escribir(f))
}
fn delim(d: &str, abre: bool) -> String {
    match d {
        "" => "none".into(),
        "(" | ")" | "[" | "]" => d.into(),
        _ => match DELIMS.iter().find(|x| x.2.chars().nth(if abre { 0 } else { 1 }).is_some_and(|c| c.to_string() == d)) {
            Some(x) => (if abre { x.0 } else { x.1 }).into(),
            None => format!("\\{}", d.chars().next().unwrap_or('(')),
        },
    }
}

/// Plain text, with words for the symbols.
fn texto_a(t: &str, e: Estilo, o: &mut Vec<String>) {
    // An upright function name is the StarMath keyword itself, not `nitalic {s i n}`.
    if e.letra == Letra::Recta && e.familia == Familia::Romana && !e.normal && FUNCIONES.contains(&t) {
        // LibreOffice has no keyword for the Spanish names: `func` makes them upright there too.
        o.push(if matches!(t, "sen" | "tg" | "lg") { format!("func {t}") } else { t.to_string() });
        return;
    }
    if e.normal {
        o.push(format!("\"{}\"", t.replace('\\', "\\\\").replace('"', "\\\"")));
        return;
    }
    let mut v: Vec<String> = vec![];
    let mut letras = String::new();
    let echa = |l: &mut String, v: &mut Vec<String>| {
        if !l.is_empty() {
            let w = std::mem::take(l);
            if palabra_reservada(&w) {
                v.extend(w.chars().map(|c| c.to_string()));
            } else {
                v.push(w);
            }
        }
    };
    let cal = matches!(e.familia, Familia::Caligrafica | Familia::Fraktur | Familia::DobleTrazo);
    let mut cs = t.chars().peekable();
    while let Some(c) = cs.next() {
        if cal && (c.is_ascii_alphanumeric() || c.is_alphabetic() && (c as u32) < 0x400) {
            echa(&mut letras, &mut v);
            v.push(crate::letras::estilizar(c, e.letra, e.familia).to_string());
            continue;
        }
        if c.is_ascii_alphabetic() || c.is_ascii_digit() && !letras.is_empty() {
            letras.push(c);
            continue;
        }
        echa(&mut letras, &mut v);
        if c.is_ascii_digit() || c == '.' && cs.peek().is_some_and(char::is_ascii_digit) {
            let mut n = c.to_string();
            while let Some(d) = cs.peek().copied().filter(|d| d.is_ascii_digit() || *d == '.') {
                n.push(d);
                cs.next();
            }
            v.push(n);
            continue;
        }
        if let Some((g, _)) = GRIEGAS.iter().find(|x| x.1 == c) {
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
            _ => SIGNOS.iter().find(|x| x.1 == c && x.0.chars().all(char::is_alphabetic)).map(|x| x.0),
        };
        match d {
            Some(d) => v.push(d.into()),
            None if c.is_alphanumeric() => {
                if desestilizar(c).is_some() {
                    v.push(format!("\"{c}\""));
                } else {
                    v.push(c.to_string());
                }
            }
            None if "+-=<>/*,;:!|'&?@$.".contains(c) => {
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
    echa(&mut letras, &mut v);
    let pre = match (e.letra, e.familia) {
        (_, Familia::Caligrafica | Familia::Fraktur | Familia::DobleTrazo) => "",
        (Letra::Auto, _) => "",
        (Letra::Recta, _) => "nitalic ",
        (Letra::Cursiva, _) => "ital ",
        (Letra::Negrita, _) => "bold nitalic ",
        (Letra::NegritaCursiva, _) => "bold ital ",
    };
    let fam = match e.familia {
        Familia::Palo => "font sans ",
        Familia::Fija => "font fixed ",
        _ => "",
    };
    if pre.is_empty() && fam.is_empty() {
        o.extend(v);
    } else if v.len() == 1 {
        o.push(format!("{fam}{pre}{}", v[0]));
    } else {
        o.push(format!("{fam}{pre}{{{}}}", v.join(" ")));
    }
}

fn elem_a(e: &Elem, o: &mut Vec<String>) {
    match e {
        Elem::Texto(t, est) => texto_a(t, *est, o),
        Elem::Frac { num, den, tipo } => o.push(match tipo {
            TipoFrac::Barra => format!("{} over {}", grupo(num), grupo(den)),
            TipoFrac::Sesgada => format!("{} wideslash {}", grupo(num), grupo(den)),
            TipoFrac::Lineal => format!("{} / {}", grupo(num), grupo(den)),
            TipoFrac::SinBarra => format!("binom {} {}", grupo(num), grupo(den)),
        }),
        Elem::Indices { base, sub, sup } => {
            let mut s = grupo(base);
            if let Some(x) = sub {
                s.push('_');
                s.push_str(&grupo(x));
            }
            if let Some(x) = sup {
                s.push('^');
                s.push_str(&grupo(x));
            }
            o.push(s);
        }
        Elem::Previos { base, sub, sup } => o.push(format!("{} lsub {} lsup {}", grupo(base), grupo(sub), grupo(sup))),
        Elem::Raiz { grado: None, base } => o.push(format!("sqrt{{{}}}", escribir(base))),
        Elem::Raiz { grado: Some(g), base } => o.push(format!("nroot{{{}}}{{{}}}", escribir(g), escribir(base))),
        Elem::Nario { op, sub, sup, base, limites, .. } => {
            let mut s = match NARIOS.iter().find(|x| x.1 == *op) {
                Some(x) => x.0.to_string(),
                None => format!("oper \\{op}"),
            };
            let defecto = if es_integral(*op) { Limites::Lado } else { Limites::Debajo };
            let (a, b) = if *limites == defecto { (" from", " to") } else { ("_", "^") };
            if let Some(x) = sub {
                s.push_str(a);
                s.push_str(&format!("{{{}}}", escribir(x)));
            }
            if let Some(x) = sup {
                s.push_str(b);
                s.push_str(&format!("{{{}}}", escribir(x)));
            }
            s.push(' ');
            s.push_str(&format!("{{{}}}", escribir(base)));
            o.push(s);
        }
        Elem::Delim { abre, cierra, partes, crece, .. } => {
            let dentro = partes.iter().map(escribir).collect::<Vec<_>>().join(" mline ");
            let plano = |a: &str, z: &str| (a == "(" && z == ")") || (a == "[" && z == "]");
            let nombre = DELIMS.iter().find(|x| x.2 == format!("{abre}{cierra}"));
            if !crece && plano(abre, cierra) {
                o.push(format!("{abre} {dentro} {cierra}"));
            } else if let (false, Some(n)) = (crece, nombre) {
                o.push(format!("{} {dentro} {}", n.0, n.1));
            } else if *crece && partes.len() == 1 && abre == cierra && (abre == "|" || abre == "‖") {
                o.push(format!("{} {{{dentro}}}", if abre == "|" { "abs" } else { "norm" }));
            } else {
                o.push(format!("left {} {dentro} right {}", delim(abre, true), delim(cierra, false)));
            }
        }
        Elem::Matriz(m) => {
            let filas: Vec<String> = m.iter().map(|f| f.iter().map(escribir).collect::<Vec<_>>().join(" # ")).collect();
            o.push(format!("matrix{{{}}}", filas.join(" ## ")));
        }
        Elem::Ecuaciones(v) => o.push(format!("stack{{{}}}", v.iter().map(escribir).collect::<Vec<_>>().join(" # "))),
        Elem::Funcion { nombre, arg } => {
            let a = if arg.is_empty() { String::new() } else { format!(" {}", grupo(arg)) };
            match nombre.as_slice() {
                [Elem::Texto(t, e)] if *e == Estilo::RECTO && FUNCIONES.contains(&t.as_str()) => o.push(format!("{t}{a}")),
                [Elem::Texto(t, e)] if *e == Estilo::RECTO && t == "lim" => o.push(format!("lim{a}")),
                [Elem::Limite { base, lim, abajo: true }] if matches!(base.as_slice(), [Elem::Texto(t, e)] if *e == Estilo::RECTO && t == "lim") => {
                    o.push(format!("lim from{{{}}}{a}", escribir(lim)))
                }
                [Elem::Texto(t, e)] if *e == Estilo::RECTO && t.chars().all(char::is_alphabetic) && !palabra_reservada(t) => o.push(format!("func {t}{a}")),
                _ => o.push(format!("func {{{}}}{a}", escribir(nombre))),
            }
        }
        Elem::Acento { chr, base } => {
            let ancho = !matches!(base.as_slice(), [Elem::Texto(t, _)] if t.chars().count() == 1);
            let k = match *chr {
                '\u{304}' | '\u{305}' | '¯' => "bar",
                '^' | '\u{302}' if ancho => "widehat",
                '~' | '\u{303}' if ancho => "widetilde",
                '\u{20D7}' if ancho => "widevec",
                '\u{20D1}' if ancho => "wideharpoon",
                '^' => "hat",
                '~' => "tilde",
                c => ACENTOS.iter().find(|x| x.1 == c).map_or("hat", |x| x.0),
            };
            o.push(format!("{k} {}", grupo(base)));
        }
        Elem::Barra { arriba, base } => o.push(format!("{} {}", if *arriba { "overline" } else { "underline" }, grupo(base))),
        Elem::Llave { arriba, base, .. } => o.push(format!("{{{}}} {} {{}}", escribir(base), if *arriba { "overbrace" } else { "underbrace" })),
        Elem::Limite { base, lim, abajo } => match base.as_slice() {
            [Elem::Llave { arriba, base: b, .. }] if *arriba != *abajo => o.push(format!("{{{}}} {} {{{}}}", escribir(b), if *arriba { "overbrace" } else { "underbrace" }, escribir(lim))),
            _ => o.push(format!("{} {} {{{}}}", grupo(base), if *abajo { "csub" } else { "csup" }, escribir(lim))),
        },
        Elem::Caja { base, .. } => o.push(format!("{{{}}}", escribir(base))),
        Elem::Fantasma(base) => o.push(format!("phantom {}", grupo(base))),
    }
}

/// The row in LibreOffice Math syntax.
pub fn escribir(f: &Fila) -> String {
    let mut o = vec![];
    for e in f {
        elem_a(e, &mut o);
    }
    o.join(" ")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn t(s: &str) -> Elem {
        texto(s)
    }
    #[test]
    fn lo_basico() {
        assert_eq!(leer("{a} over {b}"), vec![Elem::Frac { num: vec![t("a")], den: vec![t("b")], tipo: TipoFrac::Barra }]);
        assert_eq!(leer("a + b over c"), vec![t("a+"), Elem::Frac { num: vec![t("b")], den: vec![t("c")], tipo: TipoFrac::Barra }]);
        assert_eq!(leer("sqrt{x}"), vec![Elem::Raiz { grado: None, base: vec![t("x")] }]);
        assert_eq!(leer("x^2"), vec![Elem::Indices { base: vec![t("x")], sub: None, sup: Some(vec![t("2")]) }]);
        assert_eq!(leer("x_i^2"), vec![Elem::Indices { base: vec![t("x")], sub: Some(vec![t("i")]), sup: Some(vec![t("2")]) }]);
        let s = leer("sum from{i=1} to{n} i");
        assert_eq!(s, vec![Elem::Nario { op: '∑', sub: Some(vec![t("i=1")]), sup: Some(vec![t("n")]), base: vec![t("i")], limites: Limites::Debajo, crece: false }]);
        let s = leer("int from a to b f(x) dx");
        let Elem::Nario { op: '∫', base, limites: Limites::Lado, .. } = &s[0] else { panic!("{s:?}") };
        assert_eq!(base, &vec![t("f")]);
        assert_eq!(leer("left( a right)"), vec![Elem::Delim { abre: "(".into(), cierra: ")".into(), sep: "|".into(), partes: vec![vec![t("a")]], crece: true }]);
        assert_eq!(leer("matrix{a # b ## c # d}"), vec![Elem::Matriz(vec![vec![vec![t("a")], vec![t("b")]], vec![vec![t("c")], vec![t("d")]]])]);
        assert_eq!(leer("%alpha + %GAMMA"), vec![t("α+Γ")]);
        assert_eq!(leer("a <= b"), vec![t("a≤b")]);
        assert_eq!(leer("sin x"), vec![Elem::Funcion { nombre: vec![recto("sin")], arg: vec![t("x")] }]);
        assert_eq!(leer("\"si \" x"), vec![Elem::Texto("si ".into(), Estilo::TEXTO), t("x")]);
        assert_eq!(leer("a newline b"), vec![Elem::Ecuaciones(vec![vec![t("a")], vec![t("b")]])]);
    }
    #[test]
    fn entradas_rotas() {
        for s in ["{", "}", "{{{", "left(", "right)", "over", "a over", "sum from", "matrix{", "matrix{a # ", "\"abc", "\\", "x^", "%", "%%", "nroot", "lim from", "color", "font", "left lbrace a right none", "<?> + <?>", "##", "a mline b", "stack{a # b"] {
            let f = leer(s);
            let _ = escribir(&f);
        }
        let mut s = String::new();
        for _ in 0..500 {
            s.push_str("sqrt{");
        }
        let _ = leer(&s);
    }
    #[test]
    fn ida_y_vuelta() {
        let muestras = [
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
        for m in muestras {
            let f = leer(m);
            let s = escribir(&f);
            let g = leer(&s);
            assert_eq!(f, g, "\n{m}\n{s}");
        }
    }
    #[test]
    fn desde_omml() {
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
            let mut e = omml::pruebas_omml(x).raiz;
            normalizar(&mut e);
            let s = escribir(&e);
            assert_eq!(leer(&s), e, "\n{x}\n{s}");
        }
    }
}

/// Leaves the row as `leer` would give it: texts merged, text symbols and styles normalised.
pub fn normalizar(f: &mut Fila) {
    for e in f.iter_mut() {
        if let Elem::Texto(t, est) = e {
            *est = normal(*est);
            if !est.normal && t.chars().all(|c| c == ' ' || c == '\u{2009}') {
                *est = Estilo::default();
            }
            if !est.normal && t.contains('-') {
                *t = t.replace('-', "−");
            }
            if !est.normal && t.contains('\u{304}') {
                *t = t.replace('\u{304}', "\u{305}");
            }
        }
        if let Elem::Acento { chr, .. } = e {
            if matches!(*chr, '\u{304}' | '¯') {
                *chr = '\u{305}';
            }
        }
        hijos_mut(e, &mut normalizar);
    }
    compactar(f);
}

#[cfg(test)]
mod funciones_rectas {
    use super::*;
    #[test]
    fn un_nombre_recto_se_escribe_como_funcion() {
        let f = vec![Elem::Texto("sin".into(), Estilo { letra: Letra::Recta, ..Estilo::default() }), Elem::Texto("x".into(), Estilo::default())];
        assert_eq!(escribir(&f), "sin x");
        let f = vec![Elem::Texto("sen".into(), Estilo { letra: Letra::Recta, ..Estilo::default() })];
        assert_eq!(escribir(&f), "func sen");
    }
}
