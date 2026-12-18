//! The document as RTF, for programs that read nothing else: page size and margins, fonts,
//! sizes, colours, bold, italic, underline, strikeout, raised and lowered text, alignment,
//! indents and spacing, list markers, links, footnotes and tables (nested ones as text).
//! Changes are shown as accepted, like the other exports.
use crate::*;
use std::collections::HashMap;
use std::fmt::Write;

/// Points to twips.
fn tw(pt: f32) -> i64 {
    (pt * 20.).round().clamp(-1e7, 1e7) as i64
}
fn borrado(t: &Trozo) -> bool {
    t.prop.cambio.as_ref().is_some_and(|c| c.tipo == TipoRev::Borrado)
}
/// Text with the RTF specials escaped and everything past ASCII as `\uN?`.
fn escapar(s: &str, o: &mut String) {
    for c in s.chars() {
        match c {
            '\\' | '{' | '}' => {
                o.push('\\');
                o.push(c);
            }
            '\t' => o.push_str("\\tab "),
            '\n' => o.push_str("\\line "),
            c if c.is_control() => {}
            c if c.is_ascii() => o.push(c),
            c => {
                let mut b = [0u16; 2];
                for u in c.encode_utf16(&mut b) {
                    let _ = write!(o, "\\u{}?", *u as i16);
                }
            }
        }
    }
}
fn enlace_seguro(d: &str) -> bool {
    let l = d.trim().to_lowercase();
    l.starts_with("http://") || l.starts_with("https://") || l.starts_with("mailto:")
}

/// Fonts and colours, numbered in order of appearance.
#[derive(Default)]
struct Tablas {
    fuentes: Vec<Arc<str>>,
    colores: Vec<Color>,
    de_fuente: HashMap<Arc<str>, usize>,
    de_color: HashMap<Color, usize>,
}
impl Tablas {
    fn fuente(&mut self, f: &Arc<str>) -> usize {
        if let Some(i) = self.de_fuente.get(f) {
            return *i;
        }
        if self.fuentes.len() >= 500 {
            return 0;
        }
        self.fuentes.push(f.clone());
        self.de_fuente.insert(f.clone(), self.fuentes.len() - 1);
        self.fuentes.len() - 1
    }
    /// Index in the colour table; 0 is the automatic colour.
    fn color(&mut self, c: Color) -> usize {
        if let Some(i) = self.de_color.get(&c) {
            return *i;
        }
        if self.colores.len() >= 500 {
            return 0;
        }
        self.colores.push(c);
        self.de_color.insert(c, self.colores.len());
        self.colores.len()
    }
}

struct Rtf<'a> {
    d: &'a Documento,
    t: Tablas,
    o: String,
}
impl Rtf<'_> {
    fn trozo(&mut self, p: &PropC, texto: &str) {
        let f = self.t.fuente(&p.fuente);
        let _ = write!(self.o, "{{\\f{f}\\fs{}", (p.tam * 2.).round().clamp(2., 3276.) as i64);
        for (si, k) in [(p.negrita, "\\b"), (p.cursiva, "\\i"), (p.subrayado.is_some(), "\\ul"), (p.tachado, "\\strike"), (p.mayusculas, "\\caps"), (p.versalitas, "\\scaps"), (p.oculto, "\\v"), (p.posicion > 0, "\\super"), (p.posicion < 0, "\\sub")] {
            if si {
                self.o.push_str(k);
            }
        }
        if let Some(c) = p.color {
            let _ = write!(self.o, "\\cf{}", self.t.color(c));
        }
        if let Some(c) = p.fondo {
            let _ = write!(self.o, "\\chcbpat{}", self.t.color(c));
        }
        self.o.push(' ');
        escapar(texto, &mut self.o);
        self.o.push('}');
    }
    fn parrafo(&mut self, p: &Parrafo, en_tabla: bool, ultimo_de_celda: bool, nivel: u8) {
        self.o.push_str("\\pard\\plain");
        if en_tabla {
            self.o.push_str("\\intbl");
        }
        if p.prop.salto_antes && !en_tabla {
            self.o.push_str("\\pagebb");
        }
        self.o.push_str(match p.prop.alin {
            Alin::Centro => "\\qc",
            Alin::Derecha => "\\qr",
            Alin::Justificado => "\\qj",
            Alin::Izquierda => "\\ql",
        });
        let _ = write!(self.o, "\\li{}\\ri{}\\fi{}\\sb{}\\sa{}", tw(p.prop.izq), tw(p.prop.der), tw(p.prop.primera), tw(p.prop.antes), tw(p.prop.despues));
        match p.prop.interlinea {
            Interlinea::Multiple(m) if (m - 1.).abs() > 0.01 => {
                let _ = write!(self.o, "\\sl{}\\slmult1", (m.clamp(0.1, 20.) * 240.).round() as i64);
            }
            Interlinea::Minimo(v) => {
                let _ = write!(self.o, "\\sl{}\\slmult0", tw(v));
            }
            Interlinea::Exacto(v) => {
                let _ = write!(self.o, "\\sl-{}\\slmult0", tw(v));
            }
            _ => {}
        }
        if let Some(n) = p.prop.esquema.filter(|n| *n < 9) {
            let _ = write!(self.o, "\\outlinelevel{n}");
        }
        if let Some(c) = p.prop.fondo {
            let _ = write!(self.o, "\\cbpat{}", self.t.color(c));
        }
        self.o.push(' ');
        if let Some(m) = p.marca.as_ref().filter(|_| p.prop.num.is_some()) {
            let prop = m.prop.clone();
            self.trozo(&prop, &format!("{}\t", m.texto.trim()));
        }
        for t in &p.trozos {
            if borrado(t) {
                continue;
            }
            match &t.cont {
                Cont::Texto(x) => match t.prop.enlace.as_deref().filter(|d| enlace_seguro(d)) {
                    Some(d) => {
                        self.o.push_str("{\\field{\\*\\fldinst HYPERLINK \"");
                        escapar(&d.replace(['"', '\\'], ""), &mut self.o);
                        self.o.push_str("\"}{\\fldrslt ");
                        self.trozo(&t.prop, x);
                        self.o.push_str("}}");
                    }
                    None => self.trozo(&t.prop, x),
                },
                Cont::Tab => self.o.push_str("\\tab "),
                Cont::SaltoLinea => self.o.push_str("\\line "),
                Cont::SaltoPagina if !en_tabla => self.o.push_str("\\page "),
                Cont::SaltoColumna if !en_tabla => self.o.push_str("\\column "),
                Cont::NumPagina => self.o.push_str("{\\field{\\*\\fldinst PAGE}{\\fldrslt 1}}"),
                Cont::NumPaginas => self.o.push_str("{\\field{\\*\\fldinst NUMPAGES}{\\fldrslt 1}}"),
                Cont::Field(f) => self.trozo(&t.prop, &f.value(&self.d.field_data, crate::idioma::nombre(t.prop.idioma).as_deref().unwrap_or("es-ES"))),
                // Notes inside notes or too deep are left out.
                Cont::Nota(i) if nivel == 0 => {
                    if let Some(n) = self.d.notas.get(*i) {
                        let _ = write!(self.o, "{{\\super\\chftn}}{{\\footnote{} \\pard\\plain{{\\super\\chftn}} ", if n.final_ { "\\ftnalt" } else { "" });
                        self.bloques(&n.bloques, false, 1);
                        self.o.push('}');
                    }
                }
                _ => {}
            }
        }
        self.o.push_str(if ultimo_de_celda { "\\cell\n" } else { "\\par\n" });
    }
    fn tabla(&mut self, t: &Tabla, nivel: u8) {
        for f in t.filas.iter().take(10_000) {
            self.o.push_str("\\trowd\\trgaph108");
            if f.cabecera {
                self.o.push_str("\\trhdr");
            }
            if f.alto > 0. {
                let _ = write!(self.o, "\\trrh{}{}", if f.exacto { "-" } else { "" }, tw(f.alto));
            }
            // Right edge of each cell, from the grid.
            let mut col = f.antes;
            let mut x: f32 = t.rejilla.iter().take(col).sum();
            let mut bordes = vec![];
            for c in &f.celdas {
                let w: f32 = t.rejilla.iter().skip(col).take(c.columnas.max(1)).sum();
                x += if w > 0. { w } else { c.ancho.unwrap_or(72.) };
                col += c.columnas.max(1);
                bordes.push((x, c.fondo, c.union));
            }
            for (x, fondo, union) in bordes {
                self.o.push_str("\\clbrdrt\\brdrs\\brdrw10\\clbrdrl\\brdrs\\brdrw10\\clbrdrb\\brdrs\\brdrw10\\clbrdrr\\brdrs\\brdrw10");
                match union {
                    UnionV::Inicio => self.o.push_str("\\clvmgf"),
                    UnionV::Sigue => self.o.push_str("\\clvmrg"),
                    UnionV::No => {}
                }
                if let Some(c) = fondo {
                    let _ = write!(self.o, "\\clcbpat{}", self.t.color(c));
                }
                let _ = write!(self.o, "\\cellx{}", tw(x));
            }
            self.o.push('\n');
            for c in &f.celdas {
                let ps: Vec<&Bloque> = c.bloques.iter().collect();
                if ps.is_empty() {
                    self.o.push_str("\\pard\\plain\\intbl \\cell\n");
                }
                for (k, b) in ps.iter().enumerate() {
                    let ultimo = k + 1 == ps.len();
                    match b {
                        Bloque::Parrafo(p) => self.parrafo(p, true, ultimo, nivel),
                        // RTF nests tables in its own way: these go as text, a row per line.
                        Bloque::Tabla(t) => {
                            let mut s = String::new();
                            texto_de_tabla(t, &mut s, 0);
                            self.o.push_str("\\pard\\plain\\intbl ");
                            escapar(s.trim_end(), &mut self.o);
                            self.o.push_str(if ultimo { "\\cell\n" } else { "\\par\n" });
                        }
                    }
                }
            }
            self.o.push_str("\\row\n");
        }
        self.o.push_str("\\pard\n");
    }
    fn bloques(&mut self, v: &[Bloque], en_tabla: bool, nivel: u8) {
        for b in v {
            match b {
                Bloque::Parrafo(p) => self.parrafo(p, en_tabla, false, nivel),
                Bloque::Tabla(t) => self.tabla(t, nivel),
            }
        }
    }
}
/// A nested table as text: cells by tabs, rows by lines.
fn texto_de_tabla(t: &Tabla, s: &mut String, nivel: u8) {
    for f in t.filas.iter().take(10_000) {
        for (i, c) in f.celdas.iter().enumerate() {
            if i > 0 {
                s.push('\t');
            }
            for (k, b) in c.bloques.iter().enumerate() {
                if k > 0 {
                    s.push(' ');
                }
                match b {
                    Bloque::Parrafo(p) => p.trozos.iter().filter(|t| !borrado(t)).for_each(|t| match &t.cont {
                        Cont::Texto(x) => s.push_str(x),
                        Cont::Tab | Cont::SaltoLinea => s.push(' '),
                        _ => {}
                    }),
                    Bloque::Tabla(t) if nivel < 8 => {
                        let mut x = String::new();
                        texto_de_tabla(t, &mut x, nivel + 1);
                        s.push_str(&x.replace(['\n', '\t'], " "));
                    }
                    Bloque::Tabla(_) => {}
                }
            }
        }
        s.push('\n');
    }
}

/// The whole document in RTF.
pub fn rtf(d: &Documento) -> String {
    let mut r = Rtf { d, t: Tablas::default(), o: String::new() };
    if let Some(s) = d.secciones.first() {
        let _ = writeln!(r.o, "\\paperw{}\\paperh{}\\margt{}\\margr{}\\margb{}\\margl{}", tw(s.ancho), tw(s.alto), tw(s.margen[0]), tw(s.margen[1]), tw(s.margen[2]), tw(s.margen[3]));
    }
    for (i, s) in d.secciones.iter().enumerate() {
        if i > 0 {
            let _ = write!(r.o, "\\sect\\sectd\\pgwsxn{}\\pghsxn{}\\margtsxn{}\\margrsxn{}\\margbsxn{}\\marglsxn{}", tw(s.ancho), tw(s.alto), tw(s.margen[0]), tw(s.margen[1]), tw(s.margen[2]), tw(s.margen[3]));
        }
        if s.columnas > 1 {
            let _ = write!(r.o, "\\cols{}\\colsx{}", s.columnas.min(20), tw(s.entre_columnas));
        }
        r.o.push('\n');
        r.bloques(&s.bloques, false, 0);
    }
    let mut cab = String::from("{\\rtf1\\ansi\\ansicpg1252\\deff0\\uc1\n{\\fonttbl");
    if r.t.fuentes.is_empty() {
        r.t.fuentes.push("Calibri".into());
    }
    for (i, f) in r.t.fuentes.iter().enumerate() {
        let _ = write!(cab, "{{\\f{i}\\fnil ");
        escapar(&f.replace(';', ""), &mut cab);
        cab.push_str(";}");
    }
    cab.push_str("}\n{\\colortbl;");
    for c in &r.t.colores {
        let _ = write!(cab, "\\red{}\\green{}\\blue{};", c >> 16 & 255, c >> 8 & 255, c & 255);
    }
    cab.push_str("}\n\\viewkind4\n");
    cab.push_str(&r.o);
    cab.push_str("}\n");
    cab
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::edicion::{Editor, FormatoC};

    #[test]
    fn formato_tablas_notas_y_letras() {
        let mut e = Editor::en_blanco();
        let s = e.inicio();
        let s = e.escribir((s, s), "Hola ", &[]).unwrap();
        let s = e.escribir(s, "negrita", &[FormatoC::Negrita(true), FormatoC::Color(Some(0xC00000))]).unwrap();
        let s = e.escribir(s, " {año} \\ 日€", &[FormatoC::Negrita(false), FormatoC::Color(None)]).unwrap();
        let s = e.insertar_nota(s, false).unwrap();
        let s = e.escribir(s, "La nota", &[]).unwrap();
        let _ = s;
        let ini = e.inicio();
        let s = e.insertar_tabla((ini, ini), 2, 2).unwrap();
        e.escribir(s, "celda", &[]).unwrap();
        let r = rtf(&e.doc);
        assert!(r.starts_with("{\\rtf1") && r.ends_with("}\n"));
        assert_eq!(r.matches('{').count() - r.matches("\\{").count(), r.matches('}').count() - r.matches("\\}").count(), "balanced groups");
        assert!(r.contains("\\b ") || r.contains("\\b\\cf1 "), "{r}");
        assert!(r.contains("\\red192\\green0\\blue0;"));
        assert!(r.contains("\\{a\\u241?o\\} \\\\ \\u26085?\\u8364?"), "{r}");
        assert!(r.contains("{\\footnote") && r.contains("La nota"));
        assert_eq!(r.matches("\\row").count(), 2);
        assert_eq!(r.matches("\\cell\n").count(), 4);
        assert!(r.contains("\\paperw11906") || r.contains("\\paperw12240"), "page size in twips");
    }

    #[test]
    fn letras_fuera_del_plano_basico() {
        let mut o = String::new();
        escapar("😀", &mut o);
        assert_eq!(o, "\\u-10179?\\u-8704?");
    }
}
