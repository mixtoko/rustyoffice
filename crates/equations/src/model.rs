//! The formula as a tree. It closely follows OMML, which is what Word stores; MathML and
//! LibreOffice Math syntax are translated to and from this.
use std::hash::{DefaultHasher, Hash, Hasher};

/// Sequence of elements: what goes in an argument (`m:e`, `m:num`, …).
pub type Fila = Vec<Elem>;

/// Letter style of a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Letra {
    /// Single letters italic and the rest upright, as Word does.
    #[default]
    Auto,
    Recta,
    Cursiva,
    Negrita,
    NegritaCursiva,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Familia {
    #[default]
    Romana,
    Caligrafica,
    Fraktur,
    DobleTrazo,
    Palo,
    Fija,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Estilo {
    pub letra: Letra,
    pub familia: Familia,
    /// Ordinary text inside the formula (`m:nor`, `"texto"`).
    pub normal: bool,
}
impl Estilo {
    pub const RECTO: Estilo = Estilo { letra: Letra::Recta, familia: Familia::Romana, normal: false };
    pub const TEXTO: Estilo = Estilo { letra: Letra::Recta, familia: Familia::Romana, normal: true };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum TipoFrac {
    #[default]
    Barra,
    /// a⁄b with the numerator at the top left.
    Sesgada,
    /// a/b inline.
    Lineal,
    /// One above the other, without a bar (binomials).
    SinBarra,
}
/// Where the limits of a sum or integral go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Limites {
    /// Above and below in display formulas, to the side in inline ones.
    #[default]
    Debajo,
    Lado,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Elem {
    Texto(String, Estilo),
    Frac { num: Fila, den: Fila, tipo: TipoFrac },
    /// Subscript and superscript on the right.
    Indices { base: Fila, sub: Option<Fila>, sup: Option<Fila> },
    /// Subscript and superscript on the left.
    Previos { base: Fila, sub: Fila, sup: Fila },
    Raiz { grado: Option<Fila>, base: Fila },
    /// Sum, product, integral…: the operator, its limits and what it spans.
    Nario { op: char, sub: Option<Fila>, sup: Option<Fila>, base: Fila, limites: Limites, crece: bool },
    /// Parentheses and the like. Empty string: no delimiter on that side.
    Delim { abre: String, cierra: String, sep: String, partes: Vec<Fila>, crece: bool },
    Matriz(Vec<Vec<Fila>>),
    /// Equations stacked one above the other, aligned at the `&`.
    Ecuaciones(Vec<Fila>),
    Funcion { nombre: Fila, arg: Fila },
    Acento { chr: char, base: Fila },
    /// Bar above or below.
    Barra { arriba: bool, base: Fila },
    /// Brace or symbol that stretches across the width of the base (`m:groupChr`).
    Llave { chr: char, arriba: bool, base: Fila },
    /// Something small centred below or above (`lim` with `n→∞`).
    Limite { base: Fila, lim: Fila, abajo: bool },
    Caja { base: Fila, borde: bool },
    /// Takes up its space but is not visible.
    Fantasma(Fila),
}

/// An equation of the document.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Ecuacion {
    pub raiz: Fila,
    /// Display formula (large), not set inside a line of text.
    pub bloque: bool,
    /// Its own size in half points, if the document sets one.
    pub medios_puntos: Option<u16>,
}
impl Ecuacion {
    pub fn nueva(raiz: Fila, bloque: bool) -> Ecuacion {
        Ecuacion { raiz, bloque, medios_puntos: None }
    }
    /// Digest of the content: two equal equations give the same value.
    pub fn clave(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.hash(&mut h);
        h.finish()
    }
    /// Plain text, for copying and searching.
    pub fn texto(&self) -> String {
        let mut s = String::new();
        texto_de(&self.raiz, &mut s);
        s
    }
}

fn texto_de(f: &Fila, s: &mut String) {
    for e in f {
        match e {
            Elem::Texto(t, _) => s.push_str(t),
            Elem::Frac { num, den, .. } => {
                s.push('(');
                texto_de(num, s);
                s.push_str(")/(");
                texto_de(den, s);
                s.push(')');
            }
            Elem::Indices { base, sub, sup } => {
                texto_de(base, s);
                if let Some(x) = sub {
                    s.push('_');
                    texto_de(x, s);
                }
                if let Some(x) = sup {
                    s.push('^');
                    texto_de(x, s);
                }
            }
            Elem::Previos { base, sub, sup } => {
                texto_de(sub, s);
                texto_de(sup, s);
                texto_de(base, s);
            }
            Elem::Raiz { grado, base } => {
                s.push('√');
                if let Some(g) = grado {
                    texto_de(g, s);
                }
                s.push('(');
                texto_de(base, s);
                s.push(')');
            }
            Elem::Nario { op, sub, sup, base, .. } => {
                s.push(*op);
                sub.iter().for_each(|x| texto_de(x, s));
                sup.iter().for_each(|x| texto_de(x, s));
                s.push(' ');
                texto_de(base, s);
            }
            Elem::Delim { abre, cierra, sep, partes, .. } => {
                s.push_str(abre);
                for (i, p) in partes.iter().enumerate() {
                    if i > 0 {
                        s.push_str(sep);
                    }
                    texto_de(p, s);
                }
                s.push_str(cierra);
            }
            Elem::Matriz(m) => {
                for (i, f) in m.iter().enumerate() {
                    if i > 0 {
                        s.push_str("; ");
                    }
                    for (j, c) in f.iter().enumerate() {
                        if j > 0 {
                            s.push(' ');
                        }
                        texto_de(c, s);
                    }
                }
            }
            Elem::Ecuaciones(v) => {
                for (i, f) in v.iter().enumerate() {
                    if i > 0 {
                        s.push('\n');
                    }
                    texto_de(f, s);
                }
            }
            Elem::Funcion { nombre, arg } => {
                texto_de(nombre, s);
                s.push(' ');
                texto_de(arg, s);
            }
            Elem::Acento { base, .. } | Elem::Barra { base, .. } | Elem::Llave { base, .. } | Elem::Caja { base, .. } | Elem::Fantasma(base) => texto_de(base, s),
            Elem::Limite { base, lim, .. } => {
                texto_de(base, s);
                s.push('_');
                texto_de(lim, s);
            }
        }
    }
}

/// Merges consecutive texts with the same style.
pub fn compactar(f: &mut Fila) {
    let mut v: Fila = Vec::with_capacity(f.len());
    for mut e in f.drain(..) {
        hijos_mut(&mut e, &mut compactar);
        match (v.last_mut(), &e) {
            (Some(Elem::Texto(a, ea)), Elem::Texto(b, eb)) if ea == eb => a.push_str(b),
            (_, Elem::Texto(t, _)) if t.is_empty() => {}
            _ => v.push(e),
        }
    }
    *f = v;
}

/// Applies `g` to each child row of an element.
pub fn hijos_mut(e: &mut Elem, g: &mut dyn FnMut(&mut Fila)) {
    match e {
        Elem::Texto(..) => {}
        Elem::Frac { num, den, .. } => {
            g(num);
            g(den);
        }
        Elem::Indices { base, sub, sup } => {
            g(base);
            sub.iter_mut().for_each(&mut *g);
            sup.iter_mut().for_each(g);
        }
        Elem::Previos { base, sub, sup } => {
            g(base);
            g(sub);
            g(sup);
        }
        Elem::Raiz { grado, base } => {
            grado.iter_mut().for_each(&mut *g);
            g(base);
        }
        Elem::Nario { sub, sup, base, .. } => {
            sub.iter_mut().for_each(&mut *g);
            sup.iter_mut().for_each(&mut *g);
            g(base);
        }
        Elem::Delim { partes, .. } => partes.iter_mut().for_each(g),
        Elem::Matriz(m) => m.iter_mut().flatten().for_each(g),
        Elem::Ecuaciones(v) => v.iter_mut().for_each(g),
        Elem::Funcion { nombre, arg } => {
            g(nombre);
            g(arg);
        }
        Elem::Acento { base, .. } | Elem::Barra { base, .. } | Elem::Llave { base, .. } | Elem::Caja { base, .. } | Elem::Fantasma(base) => g(base),
        Elem::Limite { base, lim, .. } => {
            g(base);
            g(lim);
        }
    }
}
