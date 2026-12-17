//! Crea estilos nuevos en `styles.xml` a partir de los que hay.
use crate::estilos::{AlinH, AlinV};
use crate::volcar::insertar;
use ooxml::arbol::{Arbol, Elem, Hijo};
use ooxml::{Error, Paquete};

#[derive(Clone, Debug, PartialEq)]
pub enum Estilizar {
    Negrita(bool),
    Cursiva(bool),
    Subrayado(bool),
    Tachado(bool),
    Tam(f32),
    Fuente(String),
    /// Sin color, el automático.
    Color(Option<u32>),
    Relleno(Option<u32>),
    AlinH(AlinH),
    AlinV(AlinV),
    Ajustar(bool),
    /// Código en inglés.
    Formato(String),
    Decimales(i32),
    /// Izquierda, derecha, arriba y abajo: poner, quitar o dejar.
    Bordes([Option<bool>; 4]),
    Limpiar,
}

#[derive(Clone)]
pub(crate) struct Hojas {
    pub parte: String,
    pub arbol: Arbol,
    pub cambiado: bool,
}
const ORDEN: &[&str] = &["numFmts", "fonts", "fills", "borders", "cellStyleXfs", "cellXfs", "cellStyles", "dxfs", "tableStyles", "colors", "extLst"];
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
        // Con las listas mínimas siempre presentes.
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
    /// Añade el elemento si no hay otro igual. Devuelve su posición.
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
    fn codigo(&self, id: u32) -> String {
        let propio = self.arbol.raiz.hijo("numFmts").and_then(|l| l.elems().find(|f| f.atr("numFmtId").and_then(|i| i.parse().ok()) == Some(id)).and_then(|f| f.atr("formatCode")));
        propio.unwrap_or_else(|| ooxml::formato::integrado(id).unwrap_or("General").into())
    }
    fn id_formato(&mut self, c: &str) -> Result<u32, String> {
        // Los integrados que no dependen del idioma.
        if let Some(i) = [0, 1, 2, 3, 4, 9, 10, 11, 14, 16, 17, 20, 21, 22, 49].into_iter().find(|i| ooxml::formato::integrado(*i) == Some(c)) {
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
    /// Estilo como `base` pero con ese cambio.
    pub fn derivar(&mut self, base: u16, que: &Estilizar) -> Result<u16, String> {
        let pre = self.pre();
        let mut x = self.elem("cellXfs", base as usize).or_else(|| self.elem("cellXfs", 0)).ok_or("estilos dañados")?;
        let num = |x: &Elem, k: &str| x.atr(k).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
        use Estilizar::*;
        match que {
            Limpiar => return Ok(0),
            Negrita(_) | Cursiva(_) | Subrayado(_) | Tachado(_) | Tam(_) | Fuente(_) | Color(_) => {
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
                    insertar(&mut b, e, &["start", "left", "end", "right", "top", "bottom", "diagonal", "vertical", "horizontal"]);
                }
                let i = self.meter("borders", b)?;
                x.poner_atr("borderId", &i.to_string());
                x.poner_atr("applyBorder", "1");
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
            AlinH(_) | AlinV(_) | Ajustar(_) => {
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
                            _ => "general",
                        };
                        a.poner_atr("horizontal", v);
                        a.quitar_atr("indent");
                    }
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

/// Un decimal más o menos en todas las secciones del formato.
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
        // Fin de la parte entera.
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
        // Lo demás de la sección no son decimales: exponentes y fracciones.
        while i < v.len() && (q || v[i] != ';') {
            q ^= v[i] == '"';
            o.push(v[i]);
            i += 1;
        }
    }
    o.into_iter().collect()
}
