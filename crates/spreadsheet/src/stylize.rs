//! Creates new styles in `styles.xml` from the existing ones.
use crate::estilos::{AlinH, AlinV, Trazo};
use crate::volcar::insertar;
use ooxml::arbol::{Arbol, Elem, Hijo};
use ooxml::{Error, Paquete};

pub mod cell_styles;

#[derive(Clone, Debug, PartialEq)]
pub enum Estilizar {
    Negrita(bool),
    Cursiva(bool),
    Subrayado(bool),
    Tachado(bool),
    Tam(f32),
    Fuente(String),
    /// Without a color, the automatic one.
    Color(Option<u32>),
    Relleno(Option<u32>),
    AlinH(AlinH),
    AlinV(AlinV),
    Ajustar(bool),
    /// Code in English.
    Formato(String),
    Decimales(i32),
    /// Left, right, top and bottom: set, remove or leave.
    Bordes([Option<bool>; 4]),
    /// A side with its line style and its color, or no border.
    Borde(LadoBorde, Option<(Trazo, u32)>),
    Sangria(u32),
    /// Degrees from -90 to 90, or 255 for stacked text.
    Giro(i16),
    Reducir(bool),
    /// 1 superscript, -1 subscript.
    Posicion(i8),
    /// Locked when the sheet is protected.
    Bloqueada(bool),
    OcultarFormula(bool),
    Limpiar,
    /// The named style at that position of `cellStyleXfs`, instead of the whole format.
    NamedStyle(u16),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LadoBorde {
    Izq,
    Der,
    Arr,
    Aba,
    DiagBaja,
    DiagSube,
}
/// Name of the line style in the XML.
pub(crate) fn nombre_trazo(t: Trazo) -> &'static str {
    match t {
        Trazo::Fino => "thin",
        Trazo::Medio => "medium",
        Trazo::Grueso => "thick",
        Trazo::Doble => "double",
        Trazo::Puntos => "dotted",
        Trazo::Rayas => "dashed",
    }
}

#[derive(Clone)]
pub(crate) struct Hojas {
    pub parte: String,
    pub arbol: Arbol,
    pub cambiado: bool,
}
const ORDEN: &[&str] = &["numFmts", "fonts", "fills", "borders", "cellStyleXfs", "cellXfs", "cellStyles", "dxfs", "tableStyles", "colors", "extLst"];
const LADOS: &[&str] = &["start", "left", "end", "right", "top", "bottom", "diagonal", "vertical", "horizontal"];
const FUENTE: &[&str] = &["b", "i", "strike", "condense", "extend", "outline", "shadow", "u", "vertAlign", "sz", "color", "name", "family", "charset", "scheme"];

impl Hojas {
    pub fn abrir(q: &mut Paquete, libro: &str) -> Result<Hojas, Error> {
        let rels = q.relaciones(libro);
        let parte = rels.values().find(|r| r.tipo == "styles").map(|r| r.destino.clone());
        let parte = match parte {
            Some(p) => p,
            None => {
                let b = crate::nuevo::plantilla("a").parte("xl/styles.xml")?;
                crate::estructura::anadir_parte(q, libro, "xl/styles.xml", b, "styles", "application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml")?;
                "xl/styles.xml".into()
            }
        };
        let mut arbol = Arbol::leer(&q.parte(&parte)?)?;
        let pre = arbol.raiz.prefijo().to_string();
        let pre = if pre.is_empty() { pre } else { pre + ":" };
        // With the minimal lists always present.
        for (n, x) in [
            ("fonts", "<@font><@sz val=\"11\"/><@name val=\"Calibri\"/></@font>"),
            ("fills", "<@fill><@patternFill patternType=\"none\"/></@fill><@fill><@patternFill patternType=\"gray125\"/></@fill>"),
            ("borders", "<@border><@left/><@right/><@top/><@bottom/><@diagonal/></@border>"),
            ("cellXfs", "<@xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/>"),
        ] {
            if arbol.raiz.hijo(n).is_none_or(|e| e.elems().next().is_none()) {
                arbol.raiz.quitar(n);
                let e = arbol.de_texto(&format!("<@{n}>{x}</@{n}>").replace('@', &pre));
                insertar(&mut arbol.raiz, e, ORDEN);
            }
        }
        Ok(Hojas { parte, arbol, cambiado: false })
    }
    fn pre(&self) -> String {
        let p = self.arbol.raiz.prefijo();
        if p.is_empty() { String::new() } else { format!("{p}:") }
    }
    fn elem(&self, lista: &str, i: usize) -> Option<Elem> {
        self.arbol.raiz.hijo(lista)?.elems().nth(i).cloned()
    }
    /// Adds the element if there is no equal one. Returns its position.
    fn meter(&mut self, lista: &str, e: Elem) -> Result<usize, String> {
        let t = |e: &Elem| {
            let mut s = String::new();
            e.escribir(&mut s);
            s
        };
        let nuevo = t(&e);
        let l = self.arbol.raiz.hijo_mut(lista).ok_or("estilos dañados")?;
        if let Some(i) = l.elems().position(|x| t(x) == nuevo) {
            return Ok(i);
        }
        let n = l.elems().count();
        if n >= 64_000 {
            return Err("El libro ya tiene demasiados formatos distintos".into());
        }
        l.hijos.push(Hijo::E(e));
        l.poner_atr("count", &(n + 1).to_string());
        self.cambiado = true;
        Ok(n)
    }
    /// Differential format for a conditional rule. Returns its number.
    pub fn dxf(&mut self, f: &crate::reglas::Formato) -> Result<usize, String> {
        let pre = self.pre();
        if self.arbol.raiz.hijo("dxfs").is_none() {
            let mut e = self.arbol.nuevo(&format!("{pre}dxfs"));
            e.poner_atr("count", "0");
            insertar(&mut self.arbol.raiz, e, ORDEN);
        }
        let mut fuente = String::new();
        for (si, n) in [(f.negrita, "b"), (f.cursiva, "i"), (f.tachado, "strike")] {
            if si {
                fuente += &format!("<{pre}{n}/>");
            }
        }
        if f.subrayado {
            fuente += &format!("<{pre}u/>");
        }
        if let Some(c) = f.color {
            fuente += &format!("<{pre}color rgb=\"FF{:06X}\"/>", c & 0xFFFFFF);
        }
        let mut x = String::new();
        if !fuente.is_empty() {
            x += &format!("<{pre}font>{fuente}</{pre}font>");
        }
        if let Some(c) = f.relleno {
            x += &format!("<{pre}fill><{pre}patternFill><{pre}bgColor rgb=\"FF{:06X}\"/></{pre}patternFill></{pre}fill>", c & 0xFFFFFF);
        }
        let e = self.arbol.de_texto(&format!("<{pre}dxf>{x}</{pre}dxf>"));
        self.meter("dxfs", e)
    }
    fn codigo(&self, id: u32) -> String {
        let propio = self.arbol.raiz.hijo("numFmts").and_then(|l| l.elems().find(|f| f.atr("numFmtId").and_then(|i| i.parse().ok()) == Some(id)).and_then(|f| f.atr("formatCode")));
        propio.unwrap_or_else(|| ooxml::formato::integrado(id).unwrap_or("General").into())
    }
    fn id_formato(&mut self, c: &str) -> Result<u32, String> {
        // The built-in ones that do not depend on the language.
        if let Some(i) = [0, 1, 2, 3, 4, 9, 10, 11, 14, 16, 17, 20, 21, 22, 49].into_iter().find(|i| ooxml::formato::integrado(*i) == Some(c)) {
            return Ok(i);
        }
        // The system short date as the locale writes it is that same built-in.
        if let Some(i) = [14, 22].into_iter().find(|i| ooxml::formato::Formato::integrado(*i).codigo_local() == c) {
            return Ok(i);
        }
        let pre = self.pre();
        if self.arbol.raiz.hijo("numFmts").is_none() {
            let e = self.arbol.nuevo(&format!("{pre}numFmts"));
            insertar(&mut self.arbol.raiz, e, ORDEN);
        }
        let l = self.arbol.raiz.hijo("numFmts").ok_or("estilos dañados")?;
        let id = |f: &Elem| f.atr("numFmtId").and_then(|i| i.parse::<u32>().ok()).unwrap_or(0);
        if let Some(f) = l.elems().find(|f| f.atr("formatCode").as_deref() == Some(c)) {
            return Ok(id(f));
        }
        let n = l.elems().map(id).max().unwrap_or(0).max(163) + 1;
        let mut e = self.arbol.nuevo(&format!("{pre}numFmt"));
        e.poner_atr("numFmtId", &n.to_string());
        e.poner_atr("formatCode", c);
        self.meter("numFmts", e)?;
        Ok(n)
    }
    /// Style like `base` but with that change.
    pub fn derivar(&mut self, base: u16, que: &Estilizar) -> Result<u16, String> {
        let pre = self.pre();
        let mut x = self.elem("cellXfs", base as usize).or_else(|| self.elem("cellXfs", 0)).ok_or("estilos dañados")?;
        let num = |x: &Elem, k: &str| x.atr(k).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
        use Estilizar::*;
        match que {
            Limpiar => return Ok(0),
            NamedStyle(k) => return self.named_xf(*k).map(|i| i as u16),
            Negrita(_) | Cursiva(_) | Subrayado(_) | Tachado(_) | Tam(_) | Fuente(_) | Color(_) | Posicion(_) => {
                let mut f = self.elem("fonts", num(&x, "fontId")).or_else(|| self.elem("fonts", 0)).ok_or("estilos dañados")?;
                let mut marca = |n: &str, si: bool, v: Option<(&str, String)>| {
                    f.quitar(n);
                    if si {
                        let mut e = self.arbol.nuevo(&format!("{pre}{n}"));
                        if let Some((k, v)) = v {
                            e.poner_atr(k, &v);
                        }
                        insertar(&mut f, e, FUENTE);
                    }
                };
                match que {
                    Negrita(b) => marca("b", *b, None),
                    Cursiva(b) => marca("i", *b, None),
                    Subrayado(b) => marca("u", *b, None),
                    Tachado(b) => marca("strike", *b, None),
                    Tam(t) => marca("sz", true, Some(("val", t.clamp(1., 409.).to_string()))),
                    Fuente(n) => {
                        marca("name", true, Some(("val", n.clone())));
                        marca("scheme", false, None);
                        marca("family", false, None);
                        marca("charset", false, None);
                    }
                    Color(c) => marca("color", c.is_some(), c.map(|c| ("rgb", format!("FF{c:06X}")))),
                    Posicion(p) => marca("vertAlign", *p != 0, Some(("val", if *p > 0 { "superscript" } else { "subscript" }.into()))),
                    _ => {}
                }
                let i = self.meter("fonts", f)?;
                x.poner_atr("fontId", &i.to_string());
                x.poner_atr("applyFont", "1");
            }
            Relleno(c) => {
                let i = match c {
                    None => 0,
                    Some(c) => {
                        let e = self.arbol.de_texto(&format!("<{pre}fill><{pre}patternFill patternType=\"solid\"><{pre}fgColor rgb=\"FF{c:06X}\"/><{pre}bgColor indexed=\"64\"/></{pre}patternFill></{pre}fill>"));
                        self.meter("fills", e)?
                    }
                };
                x.poner_atr("fillId", &i.to_string());
                x.poner_atr("applyFill", "1");
            }
            Bordes(l) => {
                let mut b = self.elem("borders", num(&x, "borderId")).or_else(|| self.elem("borders", 0)).ok_or("estilos dañados")?;
                for (n, v) in ["left", "right", "top", "bottom"].iter().zip(l) {
                    let Some(v) = v else { continue };
                    b.quitar(n);
                    let e = if *v { format!("<{pre}{n} style=\"thin\"><{pre}color auto=\"1\"/></{pre}{n}>") } else { format!("<{pre}{n}/>") };
                    let e = self.arbol.de_texto(&e);
                    insertar(&mut b, e, LADOS);
                }
                let i = self.meter("borders", b)?;
                x.poner_atr("borderId", &i.to_string());
                x.poner_atr("applyBorder", "1");
            }
            Borde(lado, t) => {
                let mut b = self.elem("borders", num(&x, "borderId")).or_else(|| self.elem("borders", 0)).ok_or("estilos dañados")?;
                let (n, diag) = match lado {
                    LadoBorde::Izq => ("left", None),
                    LadoBorde::Der => ("right", None),
                    LadoBorde::Arr => ("top", None),
                    LadoBorde::Aba => ("bottom", None),
                    LadoBorde::DiagBaja => ("diagonal", Some("diagonalDown")),
                    LadoBorde::DiagSube => ("diagonal", Some("diagonalUp")),
                };
                // Both diagonals share the line style: removing one does not delete the other.
                let otra = diag.map(|d| if d == "diagonalDown" { "diagonalUp" } else { "diagonalDown" });
                let queda = otra.is_some_and(|o| matches!(b.atr(o).as_deref(), Some("1" | "true")));
                if let Some(d) = diag {
                    if t.is_some() { b.poner_atr(d, "1") } else { b.quitar_atr(d) }
                }
                if t.is_some() || !queda {
                    b.quitar(n);
                    let e = match t {
                        Some((k, c)) => format!("<{pre}{n} style=\"{}\"><{pre}color rgb=\"FF{c:06X}\"/></{pre}{n}>", nombre_trazo(*k)),
                        None => format!("<{pre}{n}/>"),
                    };
                    let e = self.arbol.de_texto(&e);
                    insertar(&mut b, e, LADOS);
                }
                let i = self.meter("borders", b)?;
                x.poner_atr("borderId", &i.to_string());
                x.poner_atr("applyBorder", "1");
            }
            Bloqueada(_) | OcultarFormula(_) => {
                if x.hijo("protection").is_none() {
                    let e = self.arbol.nuevo(&format!("{pre}protection"));
                    x.hijos.push(Hijo::E(e));
                }
                let p = x.hijo_mut("protection").ok_or("estilos dañados")?;
                match que {
                    Bloqueada(b) => p.poner_atr("locked", if *b { "1" } else { "0" }),
                    OcultarFormula(b) => p.poner_atr("hidden", if *b { "1" } else { "0" }),
                    _ => {}
                }
                x.poner_atr("applyProtection", "1");
            }
            Formato(_) | Decimales(_) => {
                let c = match que {
                    Formato(c) => c.clone(),
                    Decimales(d) => con_decimales(&self.codigo(num(&x, "numFmtId") as u32), *d),
                    _ => return Ok(base),
                };
                let i = self.id_formato(&c)?;
                x.poner_atr("numFmtId", &i.to_string());
                x.poner_atr("applyNumberFormat", "1");
            }
            AlinH(_) | AlinV(_) | Ajustar(_) | Sangria(_) | Giro(_) | Reducir(_) => {
                if x.hijo("alignment").is_none() {
                    let e = self.arbol.nuevo(&format!("{pre}alignment"));
                    x.hijos.insert(0, Hijo::E(e));
                }
                let a = x.hijo_mut("alignment").ok_or("estilos dañados")?;
                match que {
                    AlinH(h) => {
                        let v = match h {
                            crate::estilos::AlinH::Izquierda => "left",
                            crate::estilos::AlinH::Centro => "center",
                            crate::estilos::AlinH::Derecha => "right",
                            crate::estilos::AlinH::Justificar => "justify",
                            crate::estilos::AlinH::Rellenar => "fill",
                            crate::estilos::AlinH::CentroSeleccion => "centerContinuous",
                            _ => "general",
                        };
                        a.poner_atr("horizontal", v);
                        // Indent only applies on one side.
                        if !matches!(h, crate::estilos::AlinH::Izquierda | crate::estilos::AlinH::Derecha) {
                            a.quitar_atr("indent");
                        }
                    }
                    Sangria(n) => {
                        if *n == 0 {
                            a.quitar_atr("indent");
                        } else {
                            a.poner_atr("indent", &(*n).min(250).to_string());
                            if !matches!(a.atr("horizontal").as_deref(), Some("left" | "right" | "distributed")) {
                                a.poner_atr("horizontal", "left");
                            }
                        }
                    }
                    Giro(g) => {
                        let v = match *g {
                            255 => 255,
                            g if g < 0 => 90 - g.max(-90),
                            g => g.min(90),
                        };
                        if v == 0 { a.quitar_atr("textRotation") } else { a.poner_atr("textRotation", &v.to_string()) }
                    }
                    Reducir(b) => if *b { a.poner_atr("shrinkToFit", "1") } else { a.quitar_atr("shrinkToFit") },
                    AlinV(v) => a.poner_atr("vertical", match v {
                        crate::estilos::AlinV::Arriba => "top",
                        crate::estilos::AlinV::Centro => "center",
                        crate::estilos::AlinV::Abajo => "bottom",
                    }),
                    Ajustar(b) => a.poner_atr("wrapText", if *b { "1" } else { "0" }),
                    _ => {}
                }
                x.poner_atr("applyAlignment", "1");
            }
        }
        self.meter("cellXfs", x).map(|i| i as u16)
    }
}

/// One decimal more or less in every section of the format.
pub(crate) fn con_decimales(c: &str, d: i32) -> String {
    if c.eq_ignore_ascii_case("general") {
        return if d > 0 { "0.0".into() } else { "0".into() };
    }
    let v: Vec<char> = c.chars().collect();
    let mut o: Vec<char> = vec![];
    let (mut i, mut q, mut cor) = (0, false, false);
    let cifra = |c: Option<&char>| matches!(c, Some('0' | '#' | '?'));
    while i < v.len() {
        let x = v[i];
        if x == '\\' && !q {
            o.extend(v[i..(i + 2).min(v.len())].iter());
            i += 2;
            continue;
        }
        q ^= x == '"';
        cor = (cor || x == '[') && x != ']';
        o.push(x);
        i += 1;
        if q || cor || !cifra(Some(&x)) {
            continue;
        }
        // End of the integer part.
        while cifra(v.get(i)) || v.get(i) == Some(&',') && cifra(v.get(i + 1)) {
            o.push(v[i]);
            i += 1;
        }
        let punto = v.get(i) == Some(&'.');
        let mut dec = vec![];
        if punto {
            i += 1;
            while cifra(v.get(i)) {
                dec.push(v[i]);
                i += 1;
            }
        }
        if d > 0 && dec.len() < 15 {
            dec.push('0');
        } else if d < 0 {
            dec.pop();
        }
        if !dec.is_empty() {
            o.push('.');
            o.extend(dec);
        }
        // The rest of the section is not decimals: exponents and fractions.
        while i < v.len() && (q || v[i] != ';') {
            q ^= v[i] == '"';
            o.push(v[i]);
            i += 1;
        }
    }
    o.into_iter().collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::edicion::Editor;
    use crate::{Libro, Rango};
    use ooxml::Paquete;

    fn abrir(b: &[u8]) -> (Libro, Editor) {
        let l = Libro::de_paquete(&mut Paquete::de_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap();
        (l, Editor::nuevo(b.to_vec(), false).unwrap())
    }
    #[test]
    fn bordes_giro_sangria_y_proteccion() {
        let b = crate::nuevo::plantilla("Hoja1").escribir().unwrap();
        let (mut l, mut e) = abrir(&b);
        let r = Rango::leer("B2:C3").unwrap();
        let v = vec![
            Estilizar::Borde(LadoBorde::Izq, Some((Trazo::Medio, 0xFF0000))),
            Estilizar::Borde(LadoBorde::DiagBaja, Some((Trazo::Rayas, 0x0000FF))),
            Estilizar::AlinH(AlinH::Derecha),
            Estilizar::Sangria(2),
            Estilizar::Giro(-45),
            Estilizar::Reducir(true),
            Estilizar::Posicion(1),
            Estilizar::Bloqueada(false),
            Estilizar::OcultarFormula(true),
            Estilizar::AlinH(AlinH::CentroSeleccion),
        ];
        e.estilo(&mut l, 0, r, &|_, _| v.clone()).unwrap();
        let mira = |l: &Libro| {
            let h = &l.hojas[0];
            let s = l.estilos.estilo(h.estilo(1, 1));
            let b = l.estilos.borde(s);
            (b.izq, b.diag, b.diag_baja, b.diag_sube, s.h, s.sangria, s.giro, s.reducir, l.estilos.fuente(s).posicion, s.libre, s.oculta)
        };
        let antes = mira(&l);
        assert_eq!(antes.0, Some((Trazo::Medio, 0xFF0000)));
        assert_eq!(antes.1, Some((Trazo::Rayas, 0x0000FF)));
        assert_eq!((antes.2, antes.3, antes.4, antes.5, antes.6, antes.7, antes.8, antes.9, antes.10), (true, false, AlinH::CentroSeleccion, 0, -45, true, 1, true, true));
        // Removing one diagonal leaves the other.
        e.estilo(&mut l, 0, r, &|_, _| vec![Estilizar::Borde(LadoBorde::DiagSube, Some((Trazo::Fino, 0))), Estilizar::Borde(LadoBorde::DiagBaja, None)]).unwrap();
        let d = mira(&l);
        assert_eq!((d.2, d.3, d.1.map(|x| x.0)), (false, true, Some(Trazo::Fino)));
        let g = abrir(&e.bytes(&l).unwrap()).0;
        assert_eq!(format!("{:?}", mira(&g)), format!("{:?}", mira(&l)));
    }
}
