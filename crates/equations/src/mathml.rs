//! MathML, as ODF formulas store it (`Object N/content.xml`). If it carries the LibreOffice
//! Math annotation, that is used, since it is what the author wrote.
use crate::letras::{es_nario, Clase};
use crate::modelo::*;
use crate::sintaxis;
use ooxml::arbol::escapar;
use ooxml::xml::Nodo;
use std::fmt::Write;

pub const ESPACIO_MATHML: &str = "http://www.w3.org/1998/Math/MathML";
const MAX_PROF: usize = 48;

/// Reads the `content.xml` of a formula (or any XML with a `math` inside).
pub fn leer_xml(b: &[u8]) -> Option<Ecuacion> {
    let n = Nodo::leer(b).ok()?;
    let m = if n.es("math") { Some(&n) } else { n.buscar("math") }?;
    Some(leer(m))
}

/// Reads a `math` element.
pub fn leer(n: &Nodo) -> Ecuacion {
    let bloque = n.atr("display") == Some("block");
    let mut anotacion = None;
    n.recorrer(&mut |x| {
        if anotacion.is_none() && x.es("annotation") && x.atr("encoding").is_some_and(|e| e.starts_with("StarMath")) {
            anotacion = Some(x.texto.clone());
        }
    });
    let raiz = match anotacion {
        Some(a) => sintaxis::leer(&a),
        None => {
            let mut l = Lec { prof: 0 };
            let mut f = l.fila(&n.hijos);
            compactar(&mut f);
            f
        }
    };
    Ecuacion::nueva(raiz, bloque)
}

struct Lec {
    prof: usize,
}

/// MathML accents (spacing characters) and their combining form.
const ACENTOS: &[(char, char)] = &[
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

fn estilo_de(v: Option<&str>, unica: bool) -> Estilo {
    let (letra, familia) = match v.unwrap_or("") {
        "normal" => (Letra::Recta, Familia::Romana),
        "bold" => (Letra::Negrita, Familia::Romana),
        "italic" => (Letra::Cursiva, Familia::Romana),
        "bold-italic" => (Letra::NegritaCursiva, Familia::Romana),
        "double-struck" => (Letra::Auto, Familia::DobleTrazo),
        "script" => (Letra::Auto, Familia::Caligrafica),
        "bold-script" => (Letra::Negrita, Familia::Caligrafica),
        "fraktur" => (Letra::Auto, Familia::Fraktur),
        "bold-fraktur" => (Letra::Negrita, Familia::Fraktur),
        "sans-serif" => (Letra::Recta, Familia::Palo),
        "bold-sans-serif" => (Letra::Negrita, Familia::Palo),
        "sans-serif-italic" => (Letra::Cursiva, Familia::Palo),
        "sans-serif-bold-italic" => (Letra::NegritaCursiva, Familia::Palo),
        "monospace" => (Letra::Recta, Familia::Fija),
        // Without a variant, a one-letter `mi` is italic and a longer one upright.
        _ => (if unica { Letra::Auto } else { Letra::Recta }, Familia::Romana),
    };
    sintaxis::normal(Estilo { letra, familia, normal: false })
}

fn texto_de(n: &Nodo) -> String {
    let mut s = n.texto.clone();
    for h in &n.hijos {
        if h.es("mglyph") {
            s.extend(h.atr("alt"));
        } else {
            s.push_str(&texto_de(h));
        }
    }
    s.trim().to_string()
}
fn op_de(n: &Nodo) -> Option<char> {
    let n = if n.es("mrow") && n.hijos.len() == 1 { &n.hijos[0] } else { n };
    if !n.es("mo") {
        return None;
    }
    let t = texto_de(n);
    let mut c = t.chars();
    let x = c.next()?;
    c.next().is_none().then_some(x)
}

impl Lec {
    fn uno(&mut self, n: &Nodo) -> Fila {
        let mut v = vec![];
        self.prof += 1;
        if self.prof <= MAX_PROF {
            self.elem(n, &mut v, None);
        }
        self.prof -= 1;
        v
    }
    fn hijo(&mut self, n: &Nodo, i: usize) -> Fila {
        n.hijos.get(i).map(|h| self.uno(h)).unwrap_or_default()
    }
    /// A sequence: this is where parentheses, functions and operators are joined with their body.
    fn fila(&mut self, hs: &[Nodo]) -> Fila {
        let mut v = vec![];
        self.prof += 1;
        if self.prof > MAX_PROF {
            self.prof -= 1;
            return v;
        }
        let hs: Vec<&Nodo> = hs.iter().filter(|h| !h.es("annotation") && !h.es("annotation-xml") && !(h.es("mo") && texto_de(h) == "\u{2061}")).collect();
        // Parentheses that open and close the whole sequence.
        let fence = |n: &Nodo, abre: bool| {
            op_de(n).filter(|c| {
                let k = crate::letras::clase(*c);
                n.atr("fence") == Some("true") || if abre { k == Clase::Abre || *c == '|' || *c == '‖' } else { k == Clase::Cierra && *c != '!' || *c == '|' || *c == '‖' }
            })
        };
        if hs.len() >= 2 {
            if let (Some(a), Some(z)) = (fence(hs[0], true), fence(hs[hs.len() - 1], false)) {
                let crece = hs[0].atr("stretchy") != Some("false");
                let mut partes = vec![vec![]];
                for h in &hs[1..hs.len() - 1] {
                    if op_de(h) == Some('|') && h.atr("fence") != Some("true") && a != '|' {
                        partes.push(vec![]);
                        continue;
                    }
                    let mut x = vec![];
                    self.elem(h, &mut x, None);
                    if let Some(p) = partes.last_mut() {
                        p.extend(x);
                    }
                }
                v.push(Elem::Delim { abre: a.to_string(), cierra: z.to_string(), sep: "|".into(), partes, crece });
                self.prof -= 1;
                return v;
            }
        }
        let mut i = 0;
        while i < hs.len() {
            let h = hs[i];
            let sig = hs.get(i + 1).copied();
            let usa = self.elem(h, &mut v, sig);
            i += 1 + usa as usize;
        }
        self.prof -= 1;
        v
    }
    /// Returns whether it also consumed the next one.
    fn elem(&mut self, n: &Nodo, v: &mut Fila, sig: Option<&Nodo>) -> bool {
        let cuerpo = |s: &mut Self| sig.map(|x| s.uno(x)).unwrap_or_default();
        match &*n.nombre {
            "mi" => {
                let t = texto_de(n);
                let unica = t.chars().count() == 1;
                if !unica && (sintaxis::FUNCIONES.contains(&t.as_str()) || t == "lim") && sig.is_some() {
                    let a = cuerpo(self);
                    v.push(Elem::Funcion { nombre: vec![Elem::Texto(t, Estilo::RECTO)], arg: a });
                    return true;
                }
                if !t.is_empty() {
                    v.push(Elem::Texto(t, estilo_de(n.atr("mathvariant"), unica)));
                }
            }
            "mn" | "mo" => {
                let t = texto_de(n);
                if let Some(c) = op_de(n).filter(|c| es_nario(*c)) {
                    let base = cuerpo(self);
                    v.push(Elem::Nario { op: c, sub: None, sup: None, base, limites: Limites::Lado, crece: false });
                    return sig.is_some();
                }
                if !t.is_empty() {
                    let e = n.atr("mathvariant").map_or(Estilo::default(), |m| estilo_de(Some(m), false));
                    v.push(Elem::Texto(t, e));
                }
            }
            "mtext" | "ms" => {
                let t = texto_de(n);
                if !t.is_empty() {
                    v.push(Elem::Texto(t, Estilo::TEXTO));
                }
            }
            "mspace" => v.push(Elem::Texto(" ".into(), Estilo::default())),
            "math" | "mrow" | "mstyle" | "mpadded" | "merror" | "semantics" => {
                if n.es("semantics") {
                    if let Some(h) = n.hijos.first() {
                        v.extend(self.uno(h));
                    }
                } else {
                    v.extend(self.fila(&n.hijos));
                }
            }
            "maction" => {
                if let Some(h) = n.hijos.first() {
                    v.extend(self.uno(h));
                }
            }
            "mfrac" => {
                let tipo = if n.atr("bevelled") == Some("true") {
                    TipoFrac::Sesgada
                } else if n.atr("linethickness").is_some_and(|g| g.trim_start_matches(['0', '.']).chars().next().is_none_or(|c| !c.is_ascii_digit())) {
                    TipoFrac::SinBarra
                } else {
                    TipoFrac::Barra
                };
                v.push(Elem::Frac { num: self.hijo(n, 0), den: self.hijo(n, 1), tipo });
            }
            "msqrt" => v.push(Elem::Raiz { grado: None, base: self.fila(&n.hijos) }),
            "mroot" => v.push(Elem::Raiz { grado: Some(self.hijo(n, 1)), base: self.hijo(n, 0) }),
            "msub" | "msup" | "msubsup" => {
                let (sub, sup) = match &*n.nombre {
                    "msub" => (Some(self.hijo(n, 1)), None),
                    "msup" => (None, Some(self.hijo(n, 1))),
                    _ => (Some(self.hijo(n, 1)), Some(self.hijo(n, 2))),
                };
                if let Some(op) = n.hijos.first().and_then(op_de).filter(|c| es_nario(*c)) {
                    let base = cuerpo(self);
                    v.push(Elem::Nario { op, sub, sup, base, limites: Limites::Lado, crece: false });
                    return sig.is_some();
                }
                v.push(Elem::Indices { base: self.hijo(n, 0), sub, sup });
            }
            "munder" | "mover" | "munderover" => {
                let (abajo, arriba) = match &*n.nombre {
                    "munder" => (Some(1), None),
                    "mover" => (None, Some(1)),
                    _ => (Some(1), Some(2)),
                };
                if let Some(op) = n.hijos.first().and_then(op_de).filter(|c| es_nario(*c)) {
                    let sub = abajo.map(|i| self.hijo(n, i));
                    let sup = arriba.map(|i| self.hijo(n, i));
                    let base = cuerpo(self);
                    v.push(Elem::Nario { op, sub, sup, base, limites: Limites::Debajo, crece: false });
                    return sig.is_some();
                }
                let base = self.hijo(n, 0);
                if let (Some(i), None) | (None, Some(i)) = (abajo, arriba) {
                    let marca = n.hijos.get(i).and_then(op_de);
                    let encima = arriba.is_some();
                    match marca {
                        Some('‾' | '¯' | '_' | '\u{332}') if !encima || marca != Some('¯') || n.atr("accent") != Some("true") => {
                            v.push(Elem::Barra { arriba: encima, base });
                            return false;
                        }
                        Some(c @ ('⏞' | '⏟' | '⏜' | '⏝' | '⎴' | '⎵')) => {
                            v.push(Elem::Llave { chr: c, arriba: encima, base });
                            return false;
                        }
                        Some(c) if encima => {
                            if let Some((_, k)) = ACENTOS.iter().find(|x| x.0 == c || x.1 == c) {
                                v.push(Elem::Acento { chr: *k, base });
                                return false;
                            }
                        }
                        _ => {}
                    }
                    // What is under `lim` goes with it, and the function takes what follows.
                    let lim = self.hijo(n, i);
                    let es_lim = matches!(base.as_slice(), [Elem::Texto(t, _)] if t == "lim" || t == "lim inf" || t == "lim sup");
                    let l = Elem::Limite { base, lim, abajo: !encima };
                    if es_lim && sig.is_some() {
                        let a = cuerpo(self);
                        v.push(Elem::Funcion { nombre: vec![l], arg: a });
                        return true;
                    }
                    v.push(l);
                } else {
                    let lim = self.hijo(n, 1);
                    let alto = self.hijo(n, 2);
                    v.push(Elem::Limite { base: vec![Elem::Limite { base, lim, abajo: true }], lim: alto, abajo: false });
                }
            }
            "mmultiscripts" => {
                let base = self.hijo(n, 0);
                let k = n.hijos.iter().position(|h| h.es("mprescripts"));
                let par = |s: &mut Self, i: usize| n.hijos.get(i).filter(|h| !h.es("none") && !h.es("mprescripts")).map(|h| s.uno(h));
                let (sub, sup) = (par(self, 1), par(self, 2));
                let mut r = base;
                if let Some(k) = k {
                    r = vec![Elem::Previos { base: r, sub: par(self, k + 1).unwrap_or_default(), sup: par(self, k + 2).unwrap_or_default() }];
                }
                if sub.is_some() || sup.is_some() {
                    r = vec![Elem::Indices { base: r, sub, sup }];
                }
                v.extend(r);
            }
            "mtable" => {
                let filas: Vec<Vec<Fila>> = n
                    .hijos
                    .iter()
                    .filter(|r| r.es("mtr") || r.es("mlabeledtr"))
                    .map(|r| r.hijos.iter().filter(|c| c.es("mtd")).map(|c| self.fila(&c.hijos)).collect())
                    .collect();
                if filas.iter().all(|f| f.len() <= 1) && filas.len() > 1 {
                    v.push(Elem::Ecuaciones(filas.into_iter().map(|f| f.into_iter().next().unwrap_or_default()).collect()));
                } else {
                    v.push(Elem::Matriz(filas));
                }
            }
            "menclose" => {
                let b = self.fila(&n.hijos);
                match n.atr("notation").unwrap_or("longdiv") {
                    "box" | "roundedbox" => v.push(Elem::Caja { base: b, borde: true }),
                    "top" => v.push(Elem::Barra { arriba: true, base: b }),
                    "bottom" => v.push(Elem::Barra { arriba: false, base: b }),
                    _ => v.extend(b),
                }
            }
            "mphantom" => v.push(Elem::Fantasma(self.fila(&n.hijos))),
            "mfenced" => {
                let abre = n.atr("open").unwrap_or("(").to_string();
                let cierra = n.atr("close").unwrap_or(")").to_string();
                let partes = n.hijos.iter().map(|h| self.uno(h)).collect();
                v.push(Elem::Delim { abre, cierra, sep: n.atr("separators").unwrap_or(",").chars().next().unwrap_or(',').to_string(), partes, crece: true });
            }
            _ => {}
        }
        false
    }
}

// ---------- Writing ----------

/// The formula as a complete MathML document, with the LibreOffice Math annotation.
pub fn escribir(e: &Ecuacion) -> String {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = write!(s, "<math xmlns=\"{ESPACIO_MATHML}\" display=\"{}\"><semantics><mrow>", if e.bloque { "block" } else { "inline" });
    fila(&e.raiz, &mut s);
    let _ = write!(s, "</mrow><annotation encoding=\"StarMath 5.0\">{}</annotation></semantics></math>", escapar(&sintaxis::escribir(&e.raiz)));
    s
}

fn fila(f: &Fila, s: &mut String) {
    for e in f {
        elem(e, s);
    }
}
fn grupo(f: &Fila, s: &mut String) {
    s.push_str("<mrow>");
    fila(f, s);
    s.push_str("</mrow>");
}
fn mo(c: &str, s: &mut String) {
    let _ = write!(s, "<mo>{}</mo>", escapar(c));
}
fn variante(e: Estilo, letra: bool) -> Option<&'static str> {
    use Familia::*;
    use Letra::*;
    let cursiva = matches!(e.letra, Cursiva | NegritaCursiva) || e.letra == Auto && letra;
    let negrita = matches!(e.letra, Negrita | NegritaCursiva);
    Some(match (e.familia, negrita, cursiva) {
        (Romana, false, true) if letra => return None,
        (Romana, false, false) if !letra => return None,
        (Romana, false, false) => "normal",
        (Romana, false, true) => "italic",
        (Romana, true, false) => "bold",
        (Romana, true, true) => "bold-italic",
        (DobleTrazo, ..) => "double-struck",
        (Caligrafica, false, _) => "script",
        (Caligrafica, true, _) => "bold-script",
        (Fraktur, false, _) => "fraktur",
        (Fraktur, true, _) => "bold-fraktur",
        (Palo, false, false) => "sans-serif",
        (Palo, true, false) => "bold-sans-serif",
        (Palo, false, true) => "sans-serif-italic",
        (Palo, true, true) => "sans-serif-bold-italic",
        (Fija, ..) => "monospace",
    })
}
fn texto(t: &str, e: Estilo, s: &mut String) {
    if e.normal {
        let _ = write!(s, "<mtext>{}</mtext>", escapar(t));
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
            let v = variante(e, false).map(|v| format!(" mathvariant=\"{v}\"")).unwrap_or_default();
            let _ = write!(s, "<mn{v}>{n}</mn>");
        } else if c.is_alphabetic() {
            // One letter per `mi`: that way each one gets the italic it should have.
            let v = variante(e, true).map(|v| format!(" mathvariant=\"{v}\"")).unwrap_or_default();
            let _ = write!(s, "<mi{v}>{}</mi>", escapar(&c.to_string()));
        } else if c == ' ' {
            s.push_str("<mspace width=\"0.5em\"/>");
        } else {
            mo(&c.to_string(), s);
        }
    }
}
fn elem(e: &Elem, s: &mut String) {
    match e {
        Elem::Texto(t, est) => texto(t, *est, s),
        Elem::Frac { num, den, tipo } => {
            if *tipo == TipoFrac::Lineal {
                grupo(num, s);
                mo("/", s);
                grupo(den, s);
                return;
            }
            let a = match tipo {
                TipoFrac::Sesgada => " bevelled=\"true\"",
                TipoFrac::SinBarra => " linethickness=\"0\"",
                _ => "",
            };
            let _ = write!(s, "<mfrac{a}>");
            grupo(num, s);
            grupo(den, s);
            s.push_str("</mfrac>");
        }
        Elem::Indices { base, sub, sup } => {
            let k = match (sub, sup) {
                (Some(_), Some(_)) => "msubsup",
                (Some(_), None) => "msub",
                (None, Some(_)) => "msup",
                (None, None) => return grupo(base, s),
            };
            let _ = write!(s, "<{k}>");
            grupo(base, s);
            sub.iter().for_each(|x| grupo(x, s));
            sup.iter().for_each(|x| grupo(x, s));
            let _ = write!(s, "</{k}>");
        }
        Elem::Previos { base, sub, sup } => {
            s.push_str("<mmultiscripts>");
            grupo(base, s);
            s.push_str("<none/><none/><mprescripts/>");
            grupo(sub, s);
            grupo(sup, s);
            s.push_str("</mmultiscripts>");
        }
        Elem::Raiz { grado: None, base } => {
            s.push_str("<msqrt>");
            fila(base, s);
            s.push_str("</msqrt>");
        }
        Elem::Raiz { grado: Some(g), base } => {
            s.push_str("<mroot>");
            grupo(base, s);
            grupo(g, s);
            s.push_str("</mroot>");
        }
        Elem::Nario { op, sub, sup, base, limites, .. } => {
            let debajo = *limites == Limites::Debajo;
            let k = match (sub, sup, debajo) {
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
            let _ = write!(s, "<mo largeop=\"true\" stretchy=\"false\">{}</mo>", escapar(&op.to_string()));
            sub.iter().for_each(|x| grupo(x, s));
            sup.iter().for_each(|x| grupo(x, s));
            if !k.is_empty() {
                let _ = write!(s, "</{k}>");
            }
            grupo(base, s);
            s.push_str("</mrow>");
        }
        Elem::Delim { abre, cierra, sep, partes, crece } => {
            s.push_str("<mrow>");
            let st = if *crece { "true" } else { "false" };
            if !abre.is_empty() {
                let _ = write!(s, "<mo fence=\"true\" form=\"prefix\" stretchy=\"{st}\">{}</mo>", escapar(abre));
            }
            for (i, p) in partes.iter().enumerate() {
                if i > 0 {
                    let _ = write!(s, "<mo stretchy=\"{st}\">{}</mo>", escapar(sep));
                }
                grupo(p, s);
            }
            if !cierra.is_empty() {
                let _ = write!(s, "<mo fence=\"true\" form=\"postfix\" stretchy=\"{st}\">{}</mo>", escapar(cierra));
            }
            s.push_str("</mrow>");
        }
        Elem::Matriz(m) => {
            s.push_str("<mtable>");
            for f in m {
                s.push_str("<mtr>");
                for c in f {
                    s.push_str("<mtd>");
                    fila(c, s);
                    s.push_str("</mtd>");
                }
                s.push_str("</mtr>");
            }
            s.push_str("</mtable>");
        }
        Elem::Ecuaciones(v) => {
            s.push_str("<mtable columnalign=\"left\">");
            for f in v {
                s.push_str("<mtr><mtd>");
                fila(f, s);
                s.push_str("</mtd></mtr>");
            }
            s.push_str("</mtable>");
        }
        Elem::Funcion { nombre, arg } => {
            s.push_str("<mrow>");
            match nombre.as_slice() {
                [Elem::Texto(t, _)] => {
                    let _ = write!(s, "<mi>{}</mi>", escapar(t));
                }
                _ => grupo(nombre, s),
            }
            s.push_str("<mo>\u{2061}</mo>");
            grupo(arg, s);
            s.push_str("</mrow>");
        }
        Elem::Acento { chr, base } => {
            let c = ACENTOS.iter().find(|x| x.1 == *chr).map_or(*chr, |x| x.0);
            s.push_str("<mover accent=\"true\">");
            grupo(base, s);
            mo(&c.to_string(), s);
            s.push_str("</mover>");
        }
        Elem::Barra { arriba, base } => {
            let k = if *arriba { "mover" } else { "munder" };
            let _ = write!(s, "<{k}>");
            grupo(base, s);
            mo(if *arriba { "‾" } else { "_" }, s);
            let _ = write!(s, "</{k}>");
        }
        Elem::Llave { chr, arriba, base } => {
            let k = if *arriba { "mover" } else { "munder" };
            let _ = write!(s, "<{k}>");
            grupo(base, s);
            mo(&chr.to_string(), s);
            let _ = write!(s, "</{k}>");
        }
        Elem::Limite { base, lim, abajo } => {
            let k = if *abajo { "munder" } else { "mover" };
            let _ = write!(s, "<{k}>");
            grupo(base, s);
            grupo(lim, s);
            let _ = write!(s, "</{k}>");
        }
        Elem::Caja { base, borde } => {
            if *borde {
                s.push_str("<menclose notation=\"box\">");
                fila(base, s);
                s.push_str("</menclose>");
            } else {
                grupo(base, s);
            }
        }
        Elem::Fantasma(base) => {
            s.push_str("<mphantom>");
            fila(base, s);
            s.push_str("</mphantom>");
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn quitar_anotacion(s: &str) -> String {
        let a = s.find("<annotation").unwrap();
        let b = s.find("</annotation>").unwrap() + "</annotation>".len();
        format!("{}{}", &s[..a], &s[b..])
    }
    #[test]
    fn con_anotacion_de_libreoffice() {
        let x = r#"<math xmlns="http://www.w3.org/1998/Math/MathML" display="block"><semantics><mrow><mi>x</mi></mrow><annotation encoding="StarMath 5.0">{a} over {b}</annotation></semantics></math>"#;
        let e = leer_xml(x.as_bytes()).unwrap();
        assert!(e.bloque);
        assert!(matches!(e.raiz[0], Elem::Frac { .. }));
    }
    #[test]
    fn presentacion_sin_anotacion() {
        let x = r#"<math xmlns="http://www.w3.org/1998/Math/MathML"><mrow><munderover><mo>∑</mo><mrow><mi>i</mi><mo>=</mo><mn>1</mn></mrow><mi>n</mi></munderover><msup><mi>i</mi><mn>2</mn></msup><mo>+</mo><mi>sin</mi><mo>&#x2061;</mo><mi>x</mi><mo>+</mo><mrow><mo fence="true">(</mo><mfrac><mi>a</mi><mi>b</mi></mfrac><mo fence="true">)</mo></mrow></mrow></math>"#;
        let e = leer_xml(x.as_bytes()).unwrap();
        let Elem::Nario { op: '∑', sub: Some(_), sup: Some(_), base, limites: Limites::Debajo, .. } = &e.raiz[0] else { panic!("{:?}", e.raiz) };
        assert!(matches!(base[0], Elem::Indices { .. }));
        assert!(matches!(e.raiz[2], Elem::Funcion { .. }), "{:?}", e.raiz);
        assert!(matches!(e.raiz.last(), Some(Elem::Delim { .. })), "{:?}", e.raiz);
    }
    #[test]
    fn ida_y_vuelta() {
        let muestras = [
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
        for m in muestras {
            let e = Ecuacion::nueva(sintaxis::leer(m), false);
            let x = escribir(&e);
            // With the annotation it comes out as is, and without it, from the MathML.
            assert_eq!(leer_xml(x.as_bytes()).unwrap().raiz, e.raiz, "{m}");
            let mut sin = leer_xml(quitar_anotacion(&x).as_bytes()).unwrap().raiz;
            let mut esperado = e.raiz.clone();
            sintaxis::normalizar(&mut sin);
            sintaxis::normalizar(&mut esperado);
            assert_eq!(sin, esperado, "{m}\n{x}");
        }
    }
    #[test]
    fn roto_sin_panico() {
        for x in ["<math/>", "<math><mfrac/><msubsup/><mroot/><munderover><mo>∑</mo></munderover><mtable><mtr/></mtable><mmultiscripts/></math>", "<x/>"] {
            let _ = leer_xml(x.as_bytes());
        }
    }
}
