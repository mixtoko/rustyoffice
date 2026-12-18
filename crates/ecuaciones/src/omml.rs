//! Office Math (OMML), lo que Word guarda en `m:oMath` y `m:oMathPara`.
use crate::modelo::*;
use ooxml::arbol::escapar;
use ooxml::xml::Nodo;
use std::fmt::Write;

pub const ESPACIO_M: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
const MAX_PROF: usize = 48;
/// Más que esto no es una fórmula de verdad: se corta para no tardar.
const MAX_ELEMENTOS: usize = 20_000;

struct Lec {
    prof: usize,
    cuenta: usize,
}

/// Lee una `m:oMath` (o cualquier contenedor de contenido matemático).
pub fn leer(n: &Nodo) -> Ecuacion {
    let mut l = Lec { prof: 0, cuenta: 0 };
    let mut raiz = l.fila(n);
    compactar(&mut raiz);
    let mut e = Ecuacion::nueva(raiz, false);
    // El tamaño de letra de la primera tirada con tamaño propio.
    let mut tam = None;
    n.recorrer(&mut |x| {
        if tam.is_none() && x.es("sz") {
            tam = x.num::<u16>("val").filter(|v| (2..=3276).contains(v));
        }
    });
    e.medios_puntos = tam;
    e
}

/// Cada hijo de una `m:oMath`, con lo que vale por separado. Sirve para conservar lo que no cambia.
pub fn piezas(n: &Nodo) -> Vec<Fila> {
    let mut l = Lec { prof: 0, cuenta: 0 };
    n.hijos
        .iter()
        .map(|h| {
            let mut v = vec![];
            l.elem(h, &mut v);
            v
        })
        .collect()
}

fn val<'a>(pr: Option<&'a Nodo>, k: &str) -> Option<&'a str> {
    pr?.hijo(k).map(|x| x.atr("val").unwrap_or(""))
}
fn activo(pr: Option<&Nodo>, k: &str) -> Option<bool> {
    pr?.hijo(k).map(|x| x.activo())
}
fn caracter(pr: Option<&Nodo>, k: &str, defecto: char) -> char {
    match val(pr, k) {
        Some(v) => v.chars().next().unwrap_or(defecto),
        None => defecto,
    }
}

impl Lec {
    fn fila(&mut self, n: &Nodo) -> Fila {
        let mut v = vec![];
        self.prof += 1;
        if self.prof <= MAX_PROF {
            for h in &n.hijos {
                self.elem(h, &mut v);
            }
        }
        self.prof -= 1;
        v
    }
    fn arg(&mut self, n: &Nodo, k: &str) -> Fila {
        n.hijo(k).map(|x| self.fila(x)).unwrap_or_default()
    }
    fn elem(&mut self, x: &Nodo, v: &mut Fila) {
        self.cuenta += 1;
        if self.cuenta > MAX_ELEMENTOS {
            return;
        }
        let pr = x.hijos.iter().find(|h| h.nombre.ends_with("Pr") && !h.es("rPr") && !h.es("ctrlPr"));
        let e = match &*x.nombre {
            "r" => return self.tirada(x, v),
            "oMath" | "oMathPara" | "e" | "sdt" | "sdtContent" | "ins" | "smartTag" | "customXml" | "moveTo" => {
                self.prof += 1;
                if self.prof <= MAX_PROF {
                    for h in &x.hijos {
                        self.elem(h, v);
                    }
                }
                self.prof -= 1;
                return;
            }
            "f" => {
                let tipo = match val(pr, "type") {
                    Some("skw") => TipoFrac::Sesgada,
                    Some("lin") => TipoFrac::Lineal,
                    Some("noBar") => TipoFrac::SinBarra,
                    _ => TipoFrac::Barra,
                };
                Elem::Frac { num: self.arg(x, "num"), den: self.arg(x, "den"), tipo }
            }
            "sSub" => Elem::Indices { base: self.arg(x, "e"), sub: Some(self.arg(x, "sub")), sup: None },
            "sSup" => Elem::Indices { base: self.arg(x, "e"), sub: None, sup: Some(self.arg(x, "sup")) },
            "sSubSup" => Elem::Indices { base: self.arg(x, "e"), sub: Some(self.arg(x, "sub")), sup: Some(self.arg(x, "sup")) },
            "sPre" => Elem::Previos { base: self.arg(x, "e"), sub: self.arg(x, "sub"), sup: self.arg(x, "sup") },
            "rad" => {
                let oculto = activo(pr, "degHide").unwrap_or(false);
                let g = self.arg(x, "deg");
                Elem::Raiz { grado: (!oculto && !g.is_empty()).then_some(g), base: self.arg(x, "e") }
            }
            "nary" => {
                let op = caracter(pr, "chr", '∫');
                let limites = match val(pr, "limLoc") {
                    Some("subSup") => Limites::Lado,
                    Some("undOvr") => Limites::Debajo,
                    _ if crate::letras::es_integral(op) => Limites::Lado,
                    _ => Limites::Debajo,
                };
                let sub = (!activo(pr, "subHide").unwrap_or(false)).then(|| self.arg(x, "sub"));
                let sup = (!activo(pr, "supHide").unwrap_or(false)).then(|| self.arg(x, "sup"));
                Elem::Nario {
                    op,
                    sub: sub.filter(|s| !s.is_empty()),
                    sup: sup.filter(|s| !s.is_empty()),
                    base: self.arg(x, "e"),
                    limites,
                    crece: activo(pr, "grow").unwrap_or(false),
                }
            }
            "d" => {
                let lado = |k: &str, d: &str| val(pr, k).map(str::to_string).unwrap_or_else(|| d.to_string());
                let partes = x.todos("e").map(|e| self.fila(e)).collect();
                Elem::Delim { abre: lado("begChr", "("), cierra: lado("endChr", ")"), sep: lado("sepChr", "|"), partes, crece: activo(pr, "grow").unwrap_or(true) }
            }
            "m" => {
                let filas: Vec<Vec<Fila>> = x.todos("mr").map(|r| r.todos("e").map(|e| self.fila(e)).collect()).collect();
                Elem::Matriz(filas)
            }
            "eqArr" => Elem::Ecuaciones(x.todos("e").map(|e| self.fila(e)).collect()),
            "func" => Elem::Funcion { nombre: self.arg(x, "fName"), arg: self.arg(x, "e") },
            "acc" => Elem::Acento { chr: caracter(pr, "chr", '\u{302}'), base: self.arg(x, "e") },
            "bar" => Elem::Barra { arriba: val(pr, "pos") == Some("top"), base: self.arg(x, "e") },
            "groupChr" => {
                let arriba = val(pr, "pos") == Some("top");
                Elem::Llave { chr: caracter(pr, "chr", '⏟'), arriba, base: self.arg(x, "e") }
            }
            "limLow" => Elem::Limite { base: self.arg(x, "e"), lim: self.arg(x, "lim"), abajo: true },
            "limUpp" => Elem::Limite { base: self.arg(x, "e"), lim: self.arg(x, "lim"), abajo: false },
            "box" => Elem::Caja { base: self.arg(x, "e"), borde: false },
            "borderBox" => Elem::Caja { base: self.arg(x, "e"), borde: true },
            "phant" => {
                let b = self.arg(x, "e");
                if activo(pr, "show").unwrap_or(true) {
                    v.extend(b);
                    return;
                }
                Elem::Fantasma(b)
            }
            "fldSimple" | "hyperlink" => {
                for h in &x.hijos {
                    self.elem(h, v);
                }
                return;
            }
            _ => return,
        };
        v.push(e);
    }
    /// `m:r` o `w:r`: texto con su estilo.
    fn tirada(&mut self, x: &Nodo, v: &mut Fila) {
        let pr = x.hijo("rPr").filter(|p| p.hijos.iter().any(|h| matches!(&*h.nombre, "sty" | "scr" | "nor" | "lit" | "brk" | "aln")));
        let mut e = Estilo::default();
        if let Some(pr) = pr {
            e.letra = match val(Some(pr), "sty") {
                Some("p") => Letra::Recta,
                Some("b") => Letra::Negrita,
                Some("i") => Letra::Cursiva,
                Some("bi") => Letra::NegritaCursiva,
                _ => Letra::Auto,
            };
            e.familia = match val(Some(pr), "scr") {
                Some("script") => Familia::Caligrafica,
                Some("fraktur") => Familia::Fraktur,
                Some("double-struck") => Familia::DobleTrazo,
                Some("sans-serif") => Familia::Palo,
                Some("monospace") => Familia::Fija,
                _ => Familia::Romana,
            };
            e.normal = activo(Some(pr), "nor").unwrap_or(false);
            if e.normal && e.letra == Letra::Auto {
                e.letra = Letra::Recta;
            }
        }
        let mut t = String::new();
        for h in &x.hijos {
            match &*h.nombre {
                "t" | "delText" => t.push_str(&h.texto),
                "tab" => t.push(' '),
                "sym" => t.extend(h.atr("char").and_then(|c| u32::from_str_radix(c, 16).ok()).and_then(char::from_u32).filter(|c| !matches!(*c as u32, 0xF000..=0xF0FF))),
                _ => {}
            }
        }
        // Function names without a style of their own are upright, as LibreOffice and Word show them.
        if e.letra == Letra::Auto && !e.normal && crate::sintaxis::es_funcion(&t) {
            e.letra = Letra::Recta;
        }
        if !t.is_empty() {
            v.push(Elem::Texto(t, e));
        }
    }
}

// ---------- Escribir ----------

/// La ecuación como `m:oMath`, con su espacio de nombres; en `m:oMathPara` si es de párrafo.
pub fn escribir(e: &Ecuacion) -> String {
    let mut s = String::new();
    if e.bloque {
        let _ = write!(s, "<m:oMathPara xmlns:m=\"{ESPACIO_M}\"><m:oMath>");
    } else {
        let _ = write!(s, "<m:oMath xmlns:m=\"{ESPACIO_M}\">");
    }
    fila(&e.raiz, e.medios_puntos, &mut s);
    s.push_str(if e.bloque { "</m:oMath></m:oMathPara>" } else { "</m:oMath>" });
    s
}
/// Solo el contenido, para meterlo dentro de una `m:oMath` que ya existe.
pub fn escribir_fila(f: &Fila, medios_puntos: Option<u16>) -> String {
    let mut s = String::new();
    fila(f, medios_puntos, &mut s);
    s
}

fn fila(f: &Fila, tam: Option<u16>, s: &mut String) {
    for e in f {
        elem(e, tam, s);
    }
}
fn arg(k: &str, f: &Fila, tam: Option<u16>, s: &mut String) {
    if f.is_empty() {
        let _ = write!(s, "<m:{k}/>");
        return;
    }
    let _ = write!(s, "<m:{k}>");
    fila(f, tam, s);
    let _ = write!(s, "</m:{k}>");
}
fn chr(k: &str, c: &str) -> String {
    format!("<m:{k} m:val=\"{}\"/>", escapar(c))
}

fn elem(e: &Elem, tam: Option<u16>, s: &mut String) {
    let a = |k: &str, f: &Fila, s: &mut String| arg(k, f, tam, s);
    match e {
        Elem::Texto(t, est) => {
            s.push_str("<m:r>");
            let mut pr = String::new();
            let sty = match est.letra {
                Letra::Auto => None,
                Letra::Recta => Some("p"),
                Letra::Cursiva => Some("i"),
                Letra::Negrita => Some("b"),
                Letra::NegritaCursiva => Some("bi"),
            };
            let scr = match est.familia {
                Familia::Romana => None,
                Familia::Caligrafica => Some("script"),
                Familia::Fraktur => Some("fraktur"),
                Familia::DobleTrazo => Some("double-struck"),
                Familia::Palo => Some("sans-serif"),
                Familia::Fija => Some("monospace"),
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
            let tam = tam.map(|t| format!("<w:sz w:val=\"{t}\"/><w:szCs w:val=\"{t}\"/>")).unwrap_or_default();
            let _ = write!(s, "<w:rPr><w:rFonts w:ascii=\"Cambria Math\" w:hAnsi=\"Cambria Math\"/>{tam}</w:rPr>");
            let esp = if t.starts_with(' ') || t.ends_with(' ') { " xml:space=\"preserve\"" } else { "" };
            let _ = write!(s, "<m:t{esp}>{}</m:t></m:r>", escapar(t));
        }
        Elem::Frac { num, den, tipo } => {
            s.push_str("<m:f>");
            let t = match tipo {
                TipoFrac::Barra => None,
                TipoFrac::Sesgada => Some("skw"),
                TipoFrac::Lineal => Some("lin"),
                TipoFrac::SinBarra => Some("noBar"),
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
                (None, None) => return fila(base, tam, s),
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
        Elem::Previos { base, sub, sup } => {
            s.push_str("<m:sPre>");
            a("sub", sub, s);
            a("sup", sup, s);
            a("e", base, s);
            s.push_str("</m:sPre>");
        }
        Elem::Raiz { grado, base } => {
            s.push_str("<m:rad>");
            match grado {
                None => s.push_str("<m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/>"),
                Some(g) => a("deg", g, s),
            }
            a("e", base, s);
            s.push_str("</m:rad>");
        }
        Elem::Nario { op, sub, sup, base, limites, crece } => {
            s.push_str("<m:nary><m:naryPr>");
            s.push_str(&chr("chr", &op.to_string()));
            let _ = write!(s, "<m:limLoc m:val=\"{}\"/>", if *limites == Limites::Debajo { "undOvr" } else { "subSup" });
            if *crece {
                s.push_str("<m:grow m:val=\"1\"/>");
            }
            if sub.is_none() {
                s.push_str("<m:subHide m:val=\"1\"/>");
            }
            if sup.is_none() {
                s.push_str("<m:supHide m:val=\"1\"/>");
            }
            s.push_str("</m:naryPr>");
            let vacia = Fila::new();
            a("sub", sub.as_ref().unwrap_or(&vacia), s);
            a("sup", sup.as_ref().unwrap_or(&vacia), s);
            a("e", base, s);
            s.push_str("</m:nary>");
        }
        Elem::Delim { abre, cierra, sep, partes, crece } => {
            s.push_str("<m:d>");
            let mut pr = String::new();
            if abre != "(" {
                pr.push_str(&chr("begChr", abre));
            }
            if sep != "|" {
                pr.push_str(&chr("sepChr", sep));
            }
            if cierra != ")" {
                pr.push_str(&chr("endChr", cierra));
            }
            if !crece {
                pr.push_str("<m:grow m:val=\"0\"/>");
            }
            if !pr.is_empty() {
                let _ = write!(s, "<m:dPr>{pr}</m:dPr>");
            }
            if partes.is_empty() {
                s.push_str("<m:e/>");
            }
            for p in partes {
                a("e", p, s);
            }
            s.push_str("</m:d>");
        }
        Elem::Matriz(m) => {
            let cols = m.iter().map(Vec::len).max().unwrap_or(1).max(1);
            let _ = write!(s, "<m:m><m:mPr><m:mcs><m:mc><m:mcPr><m:count m:val=\"{cols}\"/><m:mcJc m:val=\"center\"/></m:mcPr></m:mc></m:mcs></m:mPr>");
            for f in m {
                s.push_str("<m:mr>");
                for k in 0..cols {
                    a("e", f.get(k).unwrap_or(&Fila::new()), s);
                }
                s.push_str("</m:mr>");
            }
            s.push_str("</m:m>");
        }
        Elem::Ecuaciones(v) => {
            s.push_str("<m:eqArr>");
            for f in v {
                a("e", f, s);
            }
            s.push_str("</m:eqArr>");
        }
        Elem::Funcion { nombre, arg } => {
            s.push_str("<m:func>");
            a("fName", nombre, s);
            a("e", arg, s);
            s.push_str("</m:func>");
        }
        Elem::Acento { chr: c, base } => {
            let _ = write!(s, "<m:acc><m:accPr>{}</m:accPr>", chr("chr", &c.to_string()));
            a("e", base, s);
            s.push_str("</m:acc>");
        }
        Elem::Barra { arriba, base } => {
            let _ = write!(s, "<m:bar><m:barPr><m:pos m:val=\"{}\"/></m:barPr>", if *arriba { "top" } else { "bot" });
            a("e", base, s);
            s.push_str("</m:bar>");
        }
        Elem::Llave { chr: c, arriba, base } => {
            let pos = if *arriba { "<m:pos m:val=\"top\"/><m:vertJc m:val=\"bot\"/>" } else { "" };
            let _ = write!(s, "<m:groupChr><m:groupChrPr>{}{pos}</m:groupChrPr>", chr("chr", &c.to_string()));
            a("e", base, s);
            s.push_str("</m:groupChr>");
        }
        Elem::Limite { base, lim, abajo } => {
            let k = if *abajo { "limLow" } else { "limUpp" };
            let _ = write!(s, "<m:{k}>");
            a("e", base, s);
            a("lim", lim, s);
            let _ = write!(s, "</m:{k}>");
        }
        Elem::Caja { base, borde } => {
            let k = if *borde { "borderBox" } else { "box" };
            let _ = write!(s, "<m:{k}>");
            a("e", base, s);
            let _ = write!(s, "</m:{k}>");
        }
        Elem::Fantasma(base) => {
            s.push_str("<m:phant><m:phantPr><m:show m:val=\"0\"/></m:phantPr>");
            a("e", base, s);
            s.push_str("</m:phant>");
        }
    }
}

/// Lee OMML escrito a mano, sin la `m:oMath` de fuera.
#[cfg(test)]
pub(crate) fn pruebas_omml(xml: &str) -> Ecuacion {
    let x = format!("<m:oMath xmlns:m=\"{ESPACIO_M}\" xmlns:w=\"w\">{xml}</m:oMath>");
    leer(&Nodo::leer(x.as_bytes()).unwrap())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use pruebas_omml as de;
    fn t(s: &str) -> Elem {
        Elem::Texto(s.into(), Estilo::default())
    }

    #[test]
    fn fraccion_e_indices() {
        let e = de("<m:f><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:sSup><m:e><m:r><m:t>b</m:t></m:r></m:e><m:sup><m:r><m:t>2</m:t></m:r></m:sup></m:sSup></m:den></m:f>");
        assert_eq!(e.raiz, vec![Elem::Frac { num: vec![t("a")], den: vec![Elem::Indices { base: vec![t("b")], sub: None, sup: Some(vec![t("2")]) }], tipo: TipoFrac::Barra }]);
    }
    #[test]
    fn nario_delim_y_valores_por_defecto() {
        let e = de("<m:nary><m:naryPr><m:chr m:val=\"∑\"/><m:supHide m:val=\"1\"/></m:naryPr><m:sub><m:r><m:t>i</m:t></m:r></m:sub><m:sup/><m:e><m:d><m:dPr><m:begChr m:val=\"[\"/><m:endChr m:val=\"\"/></m:dPr><m:e><m:r><m:t>x</m:t></m:r></m:e></m:d></m:e></m:nary><m:nary><m:e/></m:nary>");
        let Elem::Nario { op, sub, sup, base, limites, .. } = &e.raiz[0] else { panic!() };
        assert_eq!((*op, sub.is_some(), sup.is_none(), *limites), ('∑', true, true, Limites::Debajo));
        assert_eq!(base, &vec![Elem::Delim { abre: "[".into(), cierra: "".into(), sep: "|".into(), partes: vec![vec![t("x")]], crece: true }]);
        let Elem::Nario { op, limites, .. } = &e.raiz[1] else { panic!() };
        assert_eq!((*op, *limites), ('∫', Limites::Lado));
    }
    #[test]
    fn estilos_y_tamano() {
        let e = de("<m:r><m:rPr><m:scr m:val=\"double-struck\"/><m:sty m:val=\"p\"/></m:rPr><w:rPr><w:sz w:val=\"28\"/></w:rPr><m:t>R</m:t></m:r><m:r><m:rPr><m:nor/></m:rPr><m:t> si </m:t></m:r>");
        assert_eq!(e.raiz[0], Elem::Texto("R".into(), Estilo { letra: Letra::Recta, familia: Familia::DobleTrazo, normal: false }));
        assert_eq!(e.raiz[1], Elem::Texto(" si ".into(), Estilo::TEXTO));
        assert_eq!(e.medios_puntos, Some(28));
    }
    #[test]
    fn ida_y_vuelta() {
        let muestras = [
            "<m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/><m:e><m:r><m:t>x</m:t></m:r></m:e></m:rad>",
            "<m:rad><m:deg><m:r><m:t>3</m:t></m:r></m:deg><m:e><m:r><m:t>y</m:t></m:r></m:e></m:rad>",
            "<m:m><m:mr><m:e><m:r><m:t>1</m:t></m:r></m:e><m:e><m:r><m:t>0</m:t></m:r></m:e></m:mr><m:mr><m:e/><m:e><m:r><m:t>1</m:t></m:r></m:e></m:mr></m:m>",
            "<m:func><m:fName><m:r><m:rPr><m:sty m:val=\"p\"/></m:rPr><m:t>sin</m:t></m:r></m:fName><m:e><m:r><m:t>x</m:t></m:r></m:e></m:func>",
            "<m:acc><m:accPr><m:chr m:val=\"⃗\"/></m:accPr><m:e><m:r><m:t>v</m:t></m:r></m:e></m:acc><m:bar><m:barPr><m:pos m:val=\"top\"/></m:barPr><m:e><m:r><m:t>z</m:t></m:r></m:e></m:bar>",
            "<m:limLow><m:e><m:r><m:t>lim</m:t></m:r></m:e><m:lim><m:r><m:t>n→∞</m:t></m:r></m:lim></m:limLow><m:groupChr><m:e><m:r><m:t>a+b</m:t></m:r></m:e></m:groupChr>",
            "<m:eqArr><m:e><m:r><m:t>x&amp;=1</m:t></m:r></m:e><m:e><m:r><m:t>y&amp;=2</m:t></m:r></m:e></m:eqArr><m:sPre><m:sub><m:r><m:t>a</m:t></m:r></m:sub><m:sup/><m:e><m:r><m:t>X</m:t></m:r></m:e></m:sPre>",
            "<m:borderBox><m:e><m:r><m:t>E</m:t></m:r></m:e></m:borderBox><m:phant><m:phantPr><m:show m:val=\"0\"/></m:phantPr><m:e><m:r><m:t>q</m:t></m:r></m:e></m:phant><m:f><m:fPr><m:type m:val=\"skw\"/></m:fPr><m:num/><m:den/></m:f>",
        ];
        for m in muestras {
            let e = de(m);
            let x = escribir(&e);
            let e2 = leer(&Nodo::leer(x.as_bytes()).unwrap());
            assert_eq!(e.raiz, e2.raiz, "{m}\n{x}");
        }
    }
    #[test]
    fn basura_sin_panico() {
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

/// Which old pieces (from `piezas`) can be kept exactly as written: for each element of
/// `nueva`, the index of an old piece that says the same, in order, or `None` to write it anew.
pub fn conservar(viejas: &[Fila], nueva: &Fila) -> Vec<Option<usize>> {
    let norm = |f: &Fila| {
        let mut f = f.clone();
        crate::sintaxis::normalizar(&mut f);
        f
    };
    let viejas: Vec<Fila> = viejas.iter().map(norm).collect();
    let mut desde = 0;
    nueva
        .iter()
        .map(|e| {
            let e = norm(&vec![e.clone()]);
            let k = (desde..viejas.len()).find(|k| !viejas[*k].is_empty() && viejas[*k] == e)?;
            desde = k + 1;
            Some(k)
        })
        .collect()
}

#[cfg(test)]
mod conservar_pruebas {
    use super::*;
    #[test]
    fn se_queda_lo_que_no_cambia() {
        let x = format!("<m:oMath xmlns:m=\"{ESPACIO_M}\"><m:f><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:r><m:t>b</m:t></m:r></m:den></m:f><m:r><m:t>+</m:t></m:r><m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/><m:e><m:r><m:t>x</m:t></m:r></m:e></m:rad></m:oMath>");
        let n = Nodo::leer(x.as_bytes()).unwrap();
        let v = piezas(&n);
        let nueva = crate::sintaxis::leer("{a} over {b} - sqrt{x}");
        assert_eq!(conservar(&v, &nueva), vec![Some(0), None, Some(2)]);
    }
}
