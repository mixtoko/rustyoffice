//! Writes the document read from Word 97 as DOCX: body, styles, lists, notes,
//! headers and footers, and inline images.
use super::imagen;
use super::prop::{Borde, Car, Conmuta, Fila, Par, Sec, CURSIVA, DOBLE, MAYUS, NEGRITA, OCULTO, TACHADO, VERSALITAS};
use super::Doc;
use crate::escribir::{esc, Zip};
use crate::{Convertido, Resultado};
use std::collections::HashMap;
use std::fmt::Write as _;

const CAB: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";

/// Relationships of a part: type and target.
type Rels = Vec<(&'static str, String)>;

struct Escritor<'d, 'a> {
    d: &'d Doc<'a>,
    ids: Vec<String>,
    rpr: HashMap<(usize, usize, usize, usize, u16), (String, Car)>,
    medios: Vec<(String, Vec<u8>)>,
    llamadas: HashMap<u32, (bool, usize)>,
    dibujos: usize,
    avisos: Vec<String>,
    /// State of the open fields: has the separator already been passed?
    campos: Vec<bool>,
    anidadas: bool,
}

pub fn docx(d: &Doc) -> Resultado {
    let mut e = Escritor {
        d,
        ids: ids_estilo(d),
        rpr: HashMap::new(),
        medios: vec![],
        llamadas: HashMap::new(),
        dibujos: 0,
        avisos: d.avisos.clone(),
        campos: vec![],
        anidadas: false,
    };
    for (k, notas) in d.notas.iter().enumerate() {
        for (i, (cp, _)) in notas.iter().enumerate() {
            e.llamadas.insert(*cp, (k == 1, i + 1));
        }
    }
    let mut z = Zip::nuevo();
    let mut tipos = String::from(CAB);
    tipos.push_str(r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/><Default Extension="bmp" ContentType="image/bmp"/><Default Extension="tiff" ContentType="image/tiff"/>"#);
    let tipo = |t: &mut String, p: &str, c: &str| {
        let _ = write!(t, "<Override PartName=\"/word/{p}\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.{c}+xml\"/>");
    };
    tipo(&mut tipos, "document.xml", "document.main");
    tipo(&mut tipos, "styles.xml", "styles");
    tipo(&mut tipos, "settings.xml", "settings");
    let mut rels: Rels = vec![("styles", "styles.xml".into()), ("settings", "settings.xml".into())];
    if !d.listas.is_empty() {
        tipo(&mut tipos, "numbering.xml", "numbering");
        rels.push(("numbering", "numbering.xml".into()));
        z.poner("word/numbering.xml", numeracion(&e).as_bytes())?;
    }
    // Notes: each one is a slice of its story.
    for (k, (nombre, raiz, et)) in [("footnotes", "w:footnotes", "w:footnote"), ("endnotes", "w:endnotes", "w:endnote")].iter().enumerate() {
        if d.notas[k].is_empty() {
            continue;
        }
        let mut r: Rels = vec![];
        let mut o = format!("{CAB}<{raiz} {W}><{et} w:type=\"separator\" w:id=\"-1\"><w:p><w:r><w:separator/></w:r></w:p></{et}><{et} w:type=\"continuationSeparator\" w:id=\"0\"><w:p><w:r><w:continuationSeparator/></w:r></w:p></{et}>");
        for (i, (_, (a, b))) in d.notas[k].iter().enumerate() {
            let _ = write!(o, "<{et} w:id=\"{}\">", i + 1);
            let n = o.len();
            e.bloques(&mut o, &mut r, *a, *b, None, Some(k == 1));
            if o.len() == n {
                o.push_str("<w:p/>");
            }
            let _ = write!(o, "</{et}>");
        }
        let _ = write!(o, "</{raiz}>");
        let o = renumerar(&o, 0);
        tipo(&mut tipos, &format!("{nombre}.xml"), nombre);
        rels.push((if k == 0 { "footnotes" } else { "endnotes" }, format!("{nombre}.xml")));
        z.poner(&format!("word/{nombre}.xml"), o.as_bytes())?;
        poner_rels(&mut z, &format!("word/_rels/{nombre}.xml.rels"), &r)?;
    }
    // Headers and footers: one part per story; empty ones inherit from the previous section.
    let mut partes: HashMap<usize, String> = HashMap::new();
    let mut heredadas = [None; 6];
    let mut zonas: Vec<[Option<String>; 6]> = vec![];
    let mut nh = 0;
    for s in 0..d.secciones.len() {
        let mut z6: [Option<String>; 6] = Default::default();
        let primera = d.secciones[s].2.primera;
        for j in 0..6 {
            let k = 6 + 6 * s + j;
            if let Some(&(a, b)) = d.historias.get(k) {
                if b > a {
                    heredadas[j] = Some(k);
                }
            }
            // Only the ones in use are written: even ones if there are facing pages, first if it is asked for.
            let usada = match j {
                0 | 2 => d.pares,
                4 | 5 => primera,
                _ => true,
            };
            let Some(k) = heredadas[j].filter(|_| usada) else { continue };
            if let Some(id) = partes.get(&k) {
                z6[j] = Some(id.clone());
                continue;
            }
            let (a, b) = d.historias[k];
            let pie = j == 2 || j == 3 || j == 5;
            nh += 1;
            let nombre = format!("{}{nh}.xml", if pie { "footer" } else { "header" });
            let raiz = if pie { "w:ftr" } else { "w:hdr" };
            let mut r: Rels = vec![];
            let mut o = format!("{CAB}<{raiz} {W}>");
            let n = o.len();
            // The last paragraph mark of each story is padding.
            let b = if b > a + 1 && d.texto.get(b as usize - 1) == Some(&13) && d.texto.get(b as usize - 2) == Some(&13) { b - 1 } else { b };
            e.campos.clear();
            e.bloques(&mut o, &mut r, a, b, None, None);
            if o.len() == n {
                o.push_str("<w:p/>");
            }
            let _ = write!(o, "</{raiz}>");
            let o = renumerar(&o, 0);
            tipo(&mut tipos, &nombre, if pie { "footer" } else { "header" });
            rels.push((if pie { "footer" } else { "header" }, nombre.clone()));
            let id = format!("rId{}", rels.len());
            z.poner(&format!("word/{nombre}"), o.as_bytes())?;
            poner_rels(&mut z, &format!("word/_rels/{nombre}.rels"), &r)?;
            partes.insert(k, id.clone());
            z6[j] = Some(id);
        }
        zonas.push(z6);
    }
    // Body: each section carries its properties in its last paragraph, the last one at the end.
    let mut cuerpo = format!("{CAB}<w:document {W}><w:body>");
    let total = d.fib.ccp[0].min(d.texto.len() as u32);
    let n = d.secciones.len();
    let mut drels: Rels = vec![];
    let mut previo = 0;
    for (k, (a, b, s)) in d.secciones.iter().enumerate() {
        let a = (*a).max(previo).min(total);
        let b = if k + 1 == n { total } else { (*b).min(total) };
        if b < a {
            continue;
        }
        previo = b;
        e.campos.clear();
        let sp = sect_pr(s, &zonas[k], d.pares);
        if k + 1 == n {
            e.bloques(&mut cuerpo, &mut drels, a, b, None, None);
            cuerpo.push_str(&sp);
        } else {
            e.bloques(&mut cuerpo, &mut drels, a, b, Some(&sp), None);
        }
    }
    cuerpo.push_str("</w:body></w:document>");
    if e.anidadas {
        aviso(&mut e.avisos, "las tablas dentro de tablas se aplanan");
    }
    // The body relationships go after styles, notes and headers.
    let base = rels.len();
    let cuerpo = if drels.is_empty() { cuerpo } else { renumerar(&cuerpo, base) };
    rels.extend(drels);
    z.poner("word/document.xml", cuerpo.as_bytes())?;
    poner_rels(&mut z, "word/_rels/document.xml.rels", &rels)?;
    z.poner("word/styles.xml", estilos(&e).as_bytes())?;
    z.poner("word/settings.xml", format!("{CAB}<w:settings {W}><w:defaultTabStop w:val=\"{}\"/>{}</w:settings>", d.tab, if d.pares { "<w:evenAndOddHeaders/>" } else { "" }).as_bytes())?;
    for (n, b) in &e.medios {
        z.poner(&format!("word/media/{n}"), b)?;
    }
    tipos.push_str("</Types>");
    z.poner("[Content_Types].xml", tipos.as_bytes())?;
    z.poner("_rels/.rels", format!("{CAB}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}officeDocument\" Target=\"word/document.xml\"/></Relationships>").as_bytes())?;
    Ok(Convertido { bytes: z.fin()?, avisos: e.avisos })
}

/// In the body, relationships are numbered from 1 while writing (marked `rIdD`): at
/// the end they are shifted to come after those of styles and headers.
fn renumerar(x: &str, base: usize) -> String {
    let mut o = String::with_capacity(x.len() + 64);
    let mut resto = x;
    while let Some(i) = resto.find("\"rIdD") {
        o.push_str(&resto[..i + 1]);
        let r = &resto[i + 5..];
        let fin = r.find('"').unwrap_or(0);
        let n: usize = r[..fin].parse().unwrap_or(0);
        let _ = write!(o, "rId{}", base + n);
        resto = &r[fin..];
    }
    o.push_str(resto);
    o
}

fn poner_rels(z: &mut Zip, n: &str, r: &Rels) -> Result<(), String> {
    if r.is_empty() {
        return Ok(());
    }
    let mut o = format!("{CAB}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    for (k, (t, d)) in r.iter().enumerate() {
        let _ = write!(o, "<Relationship Id=\"rId{}\" Type=\"{REL}{t}\" Target=\"", k + 1);
        esc(&mut o, d);
        o.push_str("\"/>");
    }
    o.push_str("</Relationships>");
    z.poner(n, o.as_bytes())
}

fn aviso(v: &mut Vec<String>, a: &str) {
    if !v.iter().any(|x| x == a) {
        v.push(a.into());
    }
}

/// Style identifiers derived from the name, without repeats.
fn ids_estilo(d: &Doc) -> Vec<String> {
    let mut usados = std::collections::HashSet::new();
    d.estilos
        .iter()
        .enumerate()
        .map(|(k, e)| {
            let Some(e) = e else { return String::new() };
            let base: String = match e.sti {
                0 => "Normal".into(),
                1..=9 => format!("Heading{}", e.sti),
                65 => "DefaultParagraphFont".into(),
                105 => "TableNormal".into(),
                107 => "NoList".into(),
                _ => e.nombre.split(',').next().unwrap_or("").chars().filter(|c| c.is_alphanumeric()).collect(),
            };
            let base = if base.is_empty() { format!("Estilo{k}") } else { base };
            let mut id = base.clone();
            let mut n = 1;
            while !usados.insert(id.clone()) {
                n += 1;
                id = format!("{base}{n}");
            }
            id
        })
        .collect()
}

fn hex(o: &mut String, c: Option<u32>) {
    match c {
        Some(c) => {
            let _ = write!(o, "{c:06X}");
        }
        None => o.push_str("auto"),
    }
}

const TIPOS_BORDE: [&str; 28] = [
    "nil", "single", "thick", "double", "single", "single", "dotted", "dashed", "dotDash", "dotDotDash", "triple",
    "thinThickSmallGap", "thickThinSmallGap", "thinThickThinSmallGap", "thinThickMediumGap", "thickThinMediumGap",
    "thinThickThinMediumGap", "thinThickLargeGap", "thickThinLargeGap", "thinThickThinLargeGap", "wave", "doubleWave",
    "dashSmallGap", "dashDotStroked", "threeDEmboss", "threeDEngrave", "outset", "inset",
];

fn borde(o: &mut String, et: &str, b: &Borde) {
    let t = TIPOS_BORDE.get(b.tipo as usize).copied().unwrap_or("single");
    if b.tipo == 0 || b.tipo == 0xFF {
        let _ = write!(o, "<w:{et} w:val=\"nil\"/>");
        return;
    }
    let _ = write!(o, "<w:{et} w:val=\"{t}\" w:sz=\"{}\" w:space=\"{}\" w:color=\"", b.grosor.max(2), b.espacio);
    hex(o, b.color);
    o.push_str("\"/>");
}

/// Character properties. `base` is the style, for the relative toggle properties.
fn rpr(e: &Escritor, c: &Car, base: &Car) -> String {
    let d = e.d;
    let mut o = String::new();
    if let Some(i) = c.estilo.filter(|&i| i != 10) {
        if let Some(id) = e.ids.get(i as usize).filter(|s| !s.is_empty()) {
            let _ = write!(o, "<w:rStyle w:val=\"{id}\"/>");
        }
    }
    if let Some(f) = c.fuente.and_then(|f| d.fuentes.get(f as usize)).filter(|f| !f.is_empty()) {
        o.push_str("<w:rFonts w:ascii=\"");
        esc(&mut o, f);
        o.push_str("\" w:hAnsi=\"");
        esc(&mut o, f);
        o.push_str("\" w:cs=\"");
        esc(&mut o, f);
        o.push_str("\"/>");
    }
    let conm = |o: &mut String, k: usize, et: &str| {
        let v = c.conm[k];
        if v == Conmuta::Nada {
            return;
        }
        let r = v.sobre(base.conm[k].sobre(false));
        let _ = write!(o, "<w:{et}{}/>", if r { "" } else { " w:val=\"0\"" });
    };
    conm(&mut o, NEGRITA, "b");
    conm(&mut o, CURSIVA, "i");
    conm(&mut o, MAYUS, "caps");
    conm(&mut o, VERSALITAS, "smallCaps");
    conm(&mut o, TACHADO, "strike");
    conm(&mut o, DOBLE, "dstrike");
    conm(&mut o, OCULTO, "vanish");
    if let Some(col) = c.color {
        o.push_str("<w:color w:val=\"");
        hex(&mut o, col);
        o.push_str("\"/>");
    }
    if let Some(s) = c.espaciado.filter(|s| *s != 0) {
        let _ = write!(o, "<w:spacing w:val=\"{s}\"/>");
    }
    if let Some(t) = c.tam.filter(|t| (2..=3276).contains(t)) {
        let _ = write!(o, "<w:sz w:val=\"{t}\"/><w:szCs w:val=\"{t}\"/>");
    }
    const RESALTE: [&str; 17] = [
        "none", "black", "blue", "cyan", "green", "magenta", "red", "yellow", "white", "darkBlue", "darkCyan",
        "darkGreen", "darkMagenta", "darkRed", "darkYellow", "darkGray", "lightGray",
    ];
    if let Some(r) = c.resaltado.and_then(|r| RESALTE.get(r as usize)) {
        let _ = write!(o, "<w:highlight w:val=\"{r}\"/>");
    }
    if let Some(u) = c.subrayado {
        let v = match u {
            0 => "none",
            2 => "words",
            3 => "double",
            4 => "dotted",
            6 => "thick",
            7 => "dash",
            9 => "dotDash",
            10 => "dotDotDash",
            11 => "wave",
            20 => "dottedHeavy",
            23 => "dashedHeavy",
            25 => "dashDotHeavy",
            26 => "dashDotDotHeavy",
            27 => "wavyHeavy",
            39 => "dashLong",
            43 => "wavyDouble",
            55 => "dashLongHeavy",
            _ => "single",
        };
        let _ = write!(o, "<w:u w:val=\"{v}\"/>");
    }
    if let Some(Some(f)) = c.fondo {
        let _ = write!(o, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{f:06X}\"/>");
    }
    match c.pos {
        Some(1) => o.push_str("<w:vertAlign w:val=\"superscript\"/>"),
        Some(2) => o.push_str("<w:vertAlign w:val=\"subscript\"/>"),
        _ => {}
    }
    o
}

/// Paragraph properties (without style or list, which are set separately).
fn ppr(o: &mut String, p: &Par) {
    if p.junto_siguiente {
        o.push_str("<w:keepNext/>");
    }
    if p.lineas_juntas {
        o.push_str("<w:keepLines/>");
    }
    if p.salto_antes {
        o.push_str("<w:pageBreakBefore/>");
    }
    if let Some(v) = p.viudas {
        o.push_str(if v { "<w:widowControl/>" } else { "<w:widowControl w:val=\"0\"/>" });
    }
}
fn ppr2(o: &mut String, p: &Par) {
    if p.bordes.iter().any(|b| b.is_some()) {
        o.push_str("<w:pBdr>");
        for (k, et) in [(0, "top"), (3, "left"), (2, "bottom"), (1, "right"), (4, "between")] {
            if let Some(b) = &p.bordes[k] {
                borde(o, et, b);
            }
        }
        o.push_str("</w:pBdr>");
    }
    if let Some(Some(f)) = p.fondo {
        let _ = write!(o, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{f:06X}\"/>");
    }
    if !p.tabs.is_empty() || !p.tabs_fuera.is_empty() {
        o.push_str("<w:tabs>");
        for t in &p.tabs_fuera {
            let _ = write!(o, "<w:tab w:val=\"clear\" w:pos=\"{t}\"/>");
        }
        for t in &p.tabs {
            let v = ["left", "center", "right", "decimal", "bar", "left", "left", "left"][t.tipo as usize & 7];
            let r = ["none", "dot", "hyphen", "underscore", "heavy", "middleDot", "none", "none"][t.relleno as usize & 7];
            let _ = write!(o, "<w:tab w:val=\"{v}\" w:leader=\"{r}\" w:pos=\"{}\"/>", t.pos);
        }
        o.push_str("</w:tabs>");
    }
    if p.antes.is_some() || p.despues.is_some() || p.linea.is_some() {
        o.push_str("<w:spacing");
        if let Some(a) = p.antes {
            let _ = write!(o, " w:before=\"{a}\"");
        }
        if let Some(a) = p.despues {
            let _ = write!(o, " w:after=\"{a}\"");
        }
        if let Some((l, mult)) = p.linea {
            let (v, r) = if mult { (l.unsigned_abs(), "auto") } else if l < 0 { (l.unsigned_abs(), "exact") } else { (l as u16, "atLeast") };
            if v > 0 {
                let _ = write!(o, " w:line=\"{v}\" w:lineRule=\"{r}\"");
            }
        }
        o.push_str("/>");
    }
    if p.izquierda.is_some() || p.derecha.is_some() || p.primera.is_some() {
        o.push_str("<w:ind");
        if let Some(v) = p.izquierda {
            let _ = write!(o, " w:left=\"{v}\"");
        }
        if let Some(v) = p.derecha {
            let _ = write!(o, " w:right=\"{v}\"");
        }
        match p.primera {
            Some(v) if v < 0 => {
                let _ = write!(o, " w:hanging=\"{}\"", -(v as i32));
            }
            Some(v) => {
                let _ = write!(o, " w:firstLine=\"{v}\"");
            }
            None => {}
        }
        o.push_str("/>");
    }
    if let Some(j) = p.alineacion {
        let j = match j {
            1 => "center",
            2 => "right",
            3 => "both",
            4 | 5 | 7 | 8 | 9 => "distribute",
            _ => "left",
        };
        let _ = write!(o, "<w:jc w:val=\"{j}\"/>");
    }
    if let Some(n) = p.nivel_esquema.filter(|n| *n < 9) {
        let _ = write!(o, "<w:outlineLvl w:val=\"{n}\"/>");
    }
}

fn sect_pr(s: &Sec, zonas: &[Option<String>; 6], pares: bool) -> String {
    let mut o = String::from("<w:sectPr>");
    // Even header, odd header, even footer, odd footer, first page (header and footer).
    for (j, et, t) in [(1, "headerReference", "default"), (0, "headerReference", "even"), (4, "headerReference", "first"), (3, "footerReference", "default"), (2, "footerReference", "even"), (5, "footerReference", "first")] {
        if (t == "even" && !pares) || (t == "first" && !s.primera) {
            continue;
        }
        if let Some(id) = &zonas[j] {
            let _ = write!(o, "<w:{et} w:type=\"{t}\" r:id=\"{id}\"/>");
        }
    }
    let tipo = ["continuous", "nextColumn", "nextPage", "evenPage", "oddPage"].get(s.salto as usize).copied().unwrap_or("nextPage");
    let _ = write!(o, "<w:type w:val=\"{tipo}\"/>");
    let _ = write!(o, "<w:pgSz w:w=\"{}\" w:h=\"{}\"{}/>", s.ancho, s.alto, if s.horizontal { " w:orient=\"landscape\"" } else { "" });
    let _ = write!(o, "<w:pgMar w:top=\"{}\" w:right=\"{}\" w:bottom=\"{}\" w:left=\"{}\" w:header=\"{}\" w:footer=\"{}\" w:gutter=\"0\"/>", s.margen[0], s.margen[1], s.margen[2], s.margen[3], s.cabecera, s.pie);
    const FORMATOS: [&str; 5] = ["decimal", "upperRoman", "lowerRoman", "upperLetter", "lowerLetter"];
    let fmt = FORMATOS.get(s.num_formato as usize).copied().unwrap_or("decimal");
    if s.num_inicio.is_some() || fmt != "decimal" {
        o.push_str("<w:pgNumType");
        if fmt != "decimal" {
            let _ = write!(o, " w:fmt=\"{fmt}\"");
        }
        if let Some(n) = s.num_inicio {
            let _ = write!(o, " w:start=\"{n}\"");
        }
        o.push_str("/>");
    }
    if s.columnas > 1 {
        let _ = write!(o, "<w:cols w:num=\"{}\" w:space=\"{}\"/>", s.columnas.min(45), s.entre);
    }
    if s.primera {
        o.push_str("<w:titlePg/>");
    }
    if let Some(v) = ["top", "center", "both", "bottom"].get(s.vertical as usize).filter(|_| s.vertical > 0) {
        let _ = write!(o, "<w:vAlign w:val=\"{v}\"/>");
    }
    o.push_str("</w:sectPr>");
    o
}

/// A table row under construction: cells (XML of their paragraphs) and properties.
#[derive(Default)]
struct Tabla {
    filas: Vec<(Vec<String>, Fila)>,
    celdas: Vec<String>,
    celda: String,
}

impl Escritor<'_, '_> {
    /// Character properties of a span, with a cache: the same grpprls repeat a lot.
    fn car(&mut self, g: &[u8], prm: &[u8], estilo: u16) -> &(String, Car) {
        let k = (g.as_ptr() as usize, g.len(), prm.as_ptr() as usize, prm.len(), estilo);
        if !self.rpr.contains_key(&k) {
            let mut c = Car::default();
            c.aplicar(g);
            c.aplicar(prm);
            let mut base = self.d.car_estilo(estilo);
            if let Some(i) = c.estilo {
                let cs = self.d.car_estilo(i);
                for (k, v) in cs.conm.iter().enumerate() {
                    if *v != Conmuta::Nada {
                        base.conm[k] = *v;
                    }
                }
            }
            let s = rpr(self, &c, &base);
            self.rpr.insert(k, (s, c));
        }
        &self.rpr[&k]
    }

    /// Writes the paragraphs and tables of `[a, b)`. `fin` goes in the last paragraph (section
    /// properties). `nota` says whether this is the text of a note (and which one) for its mark.
    fn bloques(&mut self, o: &mut String, rels: &mut Rels, a: u32, b: u32, fin: Option<&str>, nota: Option<bool>) {
        let d = self.d;
        let b = b.min(d.texto.len() as u32);
        let tramos = d.tramos(a, b);
        let mut ti = 0;
        let mut tabla: Option<Tabla> = None;
        let mut cp = a;
        let mut primera_marca = nota.is_some();
        while cp < b {
            let mut m = cp;
            while m < b {
                let c = d.texto[m as usize];
                if c == 13 || c == 7 || (c == 12 && m + 1 == b && fin.is_some()) {
                    break;
                }
                m += 1;
            }
            let con_marca = m < b;
            let par = if con_marca { d.parrafo(m) } else { Par::default() };
            let ultimo = m + 1 >= b;
            let profundidad = if par.en_tabla { par.profundidad.unwrap_or(1).max(1) } else { 0 };
            // End of a row of a top-level table: its properties close the row.
            if profundidad == 1 && par.fin_fila {
                let t = tabla.get_or_insert_with(Default::default);
                let celdas = std::mem::take(&mut t.celdas);
                t.filas.push((celdas, par.fila.clone().unwrap_or_default()));
                cp = m + 1;
                if ultimo {
                    break;
                }
                continue;
            }
            if profundidad > 1 && par.fila_interior {
                self.anidadas = true;
                cp = m + 1;
                continue;
            }
            if profundidad == 0 {
                if let Some(t) = tabla.take() {
                    self.tabla(o, t);
                }
            }
            let mut x = String::new();
            x.push_str("<w:p>");
            let mut pp = String::new();
            if let Some(id) = self.ids.get(par.estilo as usize).filter(|s| !s.is_empty() && par.estilo != 0) {
                let _ = write!(pp, "<w:pStyle w:val=\"{id}\"/>");
            }
            ppr(&mut pp, &par);
            if let Some(l) = par.lista.filter(|&l| l > 0 && (l as usize) <= d.lfo.len()) {
                let _ = write!(pp, "<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{l}\"/></w:numPr>", par.nivel_lista.unwrap_or(0).min(8));
            }
            ppr2(&mut pp, &par);
            // Formatting of the paragraph mark: gives empty paragraphs their height.
            if con_marca {
                while ti < tramos.len() && tramos[ti].1 <= m {
                    ti += 1;
                }
                if let Some(t) = tramos.get(ti).filter(|t| t.0 <= m) {
                    let r = self.car(t.2, t.3, par.estilo).0.clone();
                    if !r.is_empty() {
                        let _ = write!(pp, "<w:rPr>{r}</w:rPr>");
                    }
                }
                // Goes back to walk the text from the start of the paragraph.
                ti = tramos.partition_point(|t| t.1 <= cp);
            }
            if ultimo {
                if let Some(f) = fin {
                    pp.push_str(f);
                }
            }
            if !pp.is_empty() {
                let _ = write!(x, "<w:pPr>{pp}</w:pPr>");
            }
            self.texto(&mut x, rels, &tramos, &mut ti, cp, m, par.estilo, &mut primera_marca);
            x.push_str("</w:p>");
            match (&mut tabla, profundidad) {
                (_, 0) => o.push_str(&x),
                (t, _) => {
                    let t = t.get_or_insert_with(Default::default);
                    t.celda.push_str(&x);
                    if profundidad > 1 {
                        self.anidadas = true;
                    }
                    if con_marca && d.texto[m as usize] == 7 && profundidad == 1 {
                        let c = std::mem::take(&mut t.celda);
                        t.celdas.push(c);
                    }
                }
            }
            cp = m + 1;
        }
        if let Some(mut t) = tabla.take() {
            if !t.celda.is_empty() {
                let c = std::mem::take(&mut t.celda);
                t.celdas.push(c);
            }
            if !t.celdas.is_empty() {
                let c = std::mem::take(&mut t.celdas);
                t.filas.push((c, Fila::default()));
            }
            self.tabla(o, t);
            // A section cannot end in a table: a paragraph is needed for its properties.
            if let Some(f) = fin {
                let _ = write!(o, "<w:p><w:pPr>{f}</w:pPr></w:p>");
            }
        }
    }

    /// Runs of the text `[a, m)` of a paragraph.
    #[allow(clippy::too_many_arguments)]
    fn texto(&mut self, x: &mut String, rels: &mut Rels, tramos: &[(u32, u32, &[u8], &[u8])], ti: &mut usize, a: u32, m: u32, estilo: u16, primera_marca: &mut bool) {
        let d = self.d;
        let mut cp = a;
        while cp < m {
            while *ti < tramos.len() && tramos[*ti].1 <= cp {
                *ti += 1;
            }
            let (fin, g, prm) = match tramos.get(*ti).filter(|t| t.0 <= cp) {
                Some(t) => (t.1.min(m), t.2, t.3),
                None => (m, &[][..], &[][..]),
            };
            let (r, c) = self.car(g, prm, estilo).clone();
            if c.borrado {
                cp = fin;
                continue;
            }
            let rpr = if r.is_empty() { String::new() } else { format!("<w:rPr>{r}</w:rPr>") };
            let mut t = String::new();
            // The text of field instructions goes separately, in `instrText`.
            let mut ins = String::new();
            let abre = |x: &mut String, t: &mut String| {
                if !t.is_empty() {
                    let _ = write!(x, "<w:r>{rpr}<w:t xml:space=\"preserve\">{t}</w:t></w:r>");
                    t.clear();
                }
            };
            let abre_ins = |x: &mut String, t: &mut String| {
                if !t.is_empty() {
                    let _ = write!(x, "<w:r>{rpr}<w:instrText xml:space=\"preserve\">{t}</w:instrText></w:r>");
                    t.clear();
                }
            };
            let instr = |s: &Escritor| s.campos.last() == Some(&false);
            for k in cp..fin {
                let ch = d.texto[k as usize];
                match ch {
                    0x13 => {
                        abre(x, &mut t);
                        abre_ins(x, &mut ins);
                        let _ = write!(x, "<w:r>{rpr}<w:fldChar w:fldCharType=\"begin\"/></w:r>");
                        if self.campos.len() < 64 {
                            self.campos.push(false);
                        }
                    }
                    0x14 if !self.campos.is_empty() => {
                        abre(x, &mut t);
                        abre_ins(x, &mut ins);
                        if let Some(c) = self.campos.last_mut() {
                            *c = true;
                        }
                        let _ = write!(x, "<w:r>{rpr}<w:fldChar w:fldCharType=\"separate\"/></w:r>");
                    }
                    0x15 if !self.campos.is_empty() => {
                        abre(x, &mut t);
                        abre_ins(x, &mut ins);
                        self.campos.pop();
                        let _ = write!(x, "<w:r>{rpr}<w:fldChar w:fldCharType=\"end\"/></w:r>");
                    }
                    _ if instr(self) => {
                        // Text of the field instruction.
                        if let Some(ch) = char::from_u32(ch as u32).filter(|c| *c >= ' ') {
                            esc(&mut ins, ch.encode_utf8(&mut [0; 4]));
                        }
                    }
                    9 => {
                        abre(x, &mut t);
                        let _ = write!(x, "<w:r>{rpr}<w:tab/></w:r>");
                    }
                    11 => {
                        abre(x, &mut t);
                        let _ = write!(x, "<w:r>{rpr}<w:br/></w:r>");
                    }
                    12 | 14 => {
                        abre(x, &mut t);
                        let _ = write!(x, "<w:r>{rpr}<w:br w:type=\"{}\"/></w:r>", if ch == 12 { "page" } else { "column" });
                    }
                    0x1E => {
                        abre(x, &mut t);
                        let _ = write!(x, "<w:r>{rpr}<w:noBreakHyphen/></w:r>");
                    }
                    0x1F => {
                        abre(x, &mut t);
                        let _ = write!(x, "<w:r>{rpr}<w:softHyphen/></w:r>");
                    }
                    2 if c.especial => {
                        abre(x, &mut t);
                        if let Some(n) = nota_de(self, k, primera_marca) {
                            let _ = write!(x, "<w:r>{rpr}{n}</w:r>");
                        }
                    }
                    1 if c.especial || c.imagen.is_some() => {
                        abre(x, &mut t);
                        if let Some(p) = c.imagen {
                            self.imagen(x, rels, &rpr, p);
                        }
                    }
                    8 if c.especial => {
                        aviso(&mut self.avisos, "las imágenes y formas flotantes no se traducen");
                    }
                    0x28 if c.simbolo.is_some() => {
                        abre(x, &mut t);
                        let (f, s) = c.simbolo.unwrap_or_default();
                        let fuente = d.fuentes.get(f as usize).cloned().unwrap_or_default();
                        let _ = write!(x, "<w:r>{rpr}<w:sym w:font=\"");
                        esc(x, &fuente);
                        let _ = write!(x, "\" w:char=\"{s:04X}\"/></w:r>");
                    }
                    c if c < 0x20 => {}
                    c => {
                        // Surrogate pairs: joined with the next one.
                        if (0xD800..0xDC00).contains(&c) {
                            if let Some(&b) = d.texto.get(k as usize + 1) {
                                if let Some(ch) = char::decode_utf16([c, b]).next().and_then(|r| r.ok()) {
                                    esc(&mut t, &ch.to_string());
                                }
                            }
                        } else if let Some(ch) = char::from_u32(c as u32).filter(|_| !(0xDC00..0xE000).contains(&c)) {
                            match ch {
                                '&' => t.push_str("&amp;"),
                                '<' => t.push_str("&lt;"),
                                '>' => t.push_str("&gt;"),
                                '\u{FFFE}' | '\u{FFFF}' => {}
                                ch => t.push(ch),
                            }
                        }
                    }
                }
            }
            abre(x, &mut t);
            abre_ins(x, &mut ins);
            cp = fin;
        }
    }

    fn imagen(&mut self, x: &mut String, rels: &mut Rels, rpr: &str, p: u32) {
        match imagen::leer(self.d.data, p) {
            Ok(i) => {
                self.dibujos += 1;
                let n = self.dibujos;
                let nombre = format!("imagen{n}.{}", i.ext);
                rels.push(("image", format!("media/{nombre}")));
                // In the body it is marked for renumbering; in the other parts it is already valid.
                let id = format!("rIdD{}", rels.len());
                let _ = write!(x, "<w:r>{rpr}<w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{0}\" cy=\"{1}\"/><wp:docPr id=\"{n}\" name=\"Imagen {n}\"/><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"{nombre}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"{id}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{0}\" cy=\"{1}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>", i.ancho, i.alto);
                self.medios.push((nombre, i.bytes));
            }
            Err(a) => aviso(&mut self.avisos, a),
        }
    }

    fn tabla(&mut self, o: &mut String, t: Tabla) {
        if t.filas.is_empty() {
            return;
        }
        // Grid: all the cell borders of all the rows.
        let mut rejilla: Vec<i32> = t.filas.iter().flat_map(|f| f.1.bordes_celda.iter().map(|&x| x as i32)).collect();
        rejilla.sort_unstable();
        rejilla.dedup();
        let primera = &t.filas[0].1;
        o.push_str("<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/>");
        if let Some(j) = primera.alineacion.filter(|j| *j == 1 || *j == 2) {
            let _ = write!(o, "<w:jc w:val=\"{}\"/>", if j == 1 { "center" } else { "right" });
        }
        let margen = primera.margen.unwrap_or(108).clamp(0, 2000) as i32;
        if let Some(&x) = primera.bordes_celda.first() {
            let _ = write!(o, "<w:tblInd w:w=\"{}\" w:type=\"dxa\"/>", x as i32 + margen);
        }
        if primera.bordes.iter().any(|b| b.is_some()) {
            o.push_str("<w:tblBorders>");
            for (k, et) in [(0, "top"), (1, "left"), (2, "bottom"), (3, "right"), (4, "insideH"), (5, "insideV")] {
                if let Some(b) = &primera.bordes[k] {
                    borde(o, et, b);
                }
            }
            o.push_str("</w:tblBorders>");
        }
        let _ = write!(o, "<w:tblLayout w:type=\"fixed\"/><w:tblCellMar><w:left w:w=\"{margen}\" w:type=\"dxa\"/><w:right w:w=\"{margen}\" w:type=\"dxa\"/></w:tblCellMar><w:tblLook w:val=\"0000\"/></w:tblPr><w:tblGrid>");
        for w in rejilla.windows(2) {
            let _ = write!(o, "<w:gridCol w:w=\"{}\"/>", w[1] - w[0]);
        }
        if rejilla.len() < 2 {
            let n = t.filas.iter().map(|f| f.0.len()).max().unwrap_or(1);
            for _ in 0..n {
                let _ = write!(o, "<w:gridCol w:w=\"{}\"/>", 9000 / n.max(1));
            }
        }
        o.push_str("</w:tblGrid>");
        for (celdas, f) in &t.filas {
            o.push_str("<w:tr>");
            let mut tr = String::new();
            if f.no_partir {
                tr.push_str("<w:cantSplit/>");
            }
            if let Some(h) = f.alto.filter(|h| *h != 0) {
                let _ = write!(tr, "<w:trHeight w:val=\"{}\" w:hRule=\"{}\"/>", h.unsigned_abs(), if h < 0 { "exact" } else { "atLeast" });
            }
            if f.cabecera {
                tr.push_str("<w:tblHeader/>");
            }
            if !tr.is_empty() {
                let _ = write!(o, "<w:trPr>{tr}</w:trPr>");
            }
            let mut k = 0;
            while k < celdas.len() {
                let p = f.celdas.get(k).cloned().unwrap_or_default();
                // Old-style horizontal merge: the first cell takes over the ones that follow it.
                let mut fin = k + 1;
                if p.fusion_h & 1 != 0 {
                    while fin < celdas.len() && f.celdas.get(fin).is_some_and(|c| c.fusion_h & 2 != 0 && c.fusion_h & 1 == 0) {
                        fin += 1;
                    }
                }
                let (x0, x1) = (f.bordes_celda.get(k).copied(), f.bordes_celda.get(fin).copied());
                let (span, ancho) = match (x0, x1) {
                    (Some(a), Some(b)) => {
                        let (a, b) = (a as i32, b as i32);
                        (rejilla.iter().filter(|&&g| g > a && g <= b).count().max(1), (b - a).max(0))
                    }
                    _ => (1, 0),
                };
                o.push_str("<w:tc><w:tcPr>");
                if ancho > 0 {
                    let _ = write!(o, "<w:tcW w:w=\"{ancho}\" w:type=\"dxa\"/>");
                }
                if span > 1 {
                    let _ = write!(o, "<w:gridSpan w:val=\"{span}\"/>");
                }
                if p.fusion_v & 1 != 0 {
                    o.push_str(if p.fusion_v & 2 != 0 { "<w:vMerge w:val=\"restart\"/>" } else { "<w:vMerge/>" });
                }
                if p.bordes.iter().any(|b| b.is_some_and(|b| b.tipo != 0)) {
                    o.push_str("<w:tcBorders>");
                    for (i, et) in [(0, "top"), (1, "left"), (2, "bottom"), (3, "right")] {
                        if let Some(b) = p.bordes[i].filter(|b| b.tipo != 0) {
                            borde(o, et, &b);
                        }
                    }
                    o.push_str("</w:tcBorders>");
                }
                if let Some(c) = p.fondo {
                    let _ = write!(o, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{c:06X}\"/>");
                }
                if p.vertical > 0 {
                    let _ = write!(o, "<w:vAlign w:val=\"{}\"/>", if p.vertical == 1 { "center" } else { "bottom" });
                }
                o.push_str("</w:tcPr>");
                let x = &celdas[k];
                if x.is_empty() {
                    o.push_str("<w:p/>");
                } else {
                    o.push_str(x);
                }
                o.push_str("</w:tc>");
                k = fin;
            }
            if celdas.is_empty() {
                o.push_str("<w:tc><w:p/></w:tc>");
            }
            o.push_str("</w:tr>");
        }
        o.push_str("</w:tbl>");
    }
}

/// Note reference in the text, or the mark at the start of the note text.
fn nota_de(e: &Escritor, cp: u32, primera_marca: &mut bool) -> Option<String> {
    if let Some(&(fin, id)) = e.llamadas.get(&cp) {
        return Some(format!("<w:{}Reference w:id=\"{id}\"/>", if fin { "endnote" } else { "footnote" }));
    }
    if *primera_marca {
        *primera_marca = false;
        // Inside the endnote text there are no footnote references: this is known from the range.
        let final_ = e.d.notas[1].iter().any(|(_, (a, b))| (*a..*b).contains(&cp));
        return Some(if final_ { "<w:endnoteRef/>".into() } else { "<w:footnoteRef/>".into() });
    }
    None
}

fn estilos(e: &Escritor) -> String {
    let d = e.d;
    let mut o = format!("{CAB}<w:styles {W}><w:docDefaults><w:rPrDefault><w:rPr>");
    if let Some(f) = d.fuentes.get(d.fuente_defecto as usize).filter(|f| !f.is_empty()) {
        o.push_str("<w:rFonts w:ascii=\"");
        esc(&mut o, f);
        o.push_str("\" w:hAnsi=\"");
        esc(&mut o, f);
        o.push_str("\" w:cs=\"");
        esc(&mut o, f);
        o.push_str("\"/>");
    }
    o.push_str("<w:sz w:val=\"20\"/><w:szCs w:val=\"20\"/></w:rPr></w:rPrDefault><w:pPrDefault/></w:docDefaults>");
    for (k, s) in d.estilos.iter().enumerate() {
        let Some(s) = s else { continue };
        let tipo = match s.tipo {
            1 => "paragraph",
            2 => "character",
            3 => "table",
            4 => "numbering",
            _ => continue,
        };
        let defecto = matches!((s.tipo, s.sti), (1, 0) | (2, 65) | (3, 105) | (4, 107));
        let _ = write!(o, "<w:style w:type=\"{tipo}\" w:styleId=\"{}\"{}><w:name w:val=\"", e.ids[k], if defecto { " w:default=\"1\"" } else { "" });
        let nombre = match s.sti {
            0 => "Normal".to_string(),
            1..=9 => format!("heading {}", s.sti),
            _ => s.nombre.split(',').next().unwrap_or("").to_string(),
        };
        esc(&mut o, &nombre);
        o.push_str("\"/>");
        for (x, et) in [(s.base, "basedOn"), (s.siguiente.filter(|_| s.tipo == 1), "next")] {
            if let Some(id) = x.and_then(|b| e.ids.get(b as usize)).filter(|id| !id.is_empty()) {
                let _ = write!(o, "<w:{et} w:val=\"{id}\"/>");
            }
        }
        if s.tipo == 1 || s.tipo == 4 || s.tipo == 3 {
            let mut p = Par::default();
            p.aplicar(&s.papx);
            let mut pp = String::new();
            ppr(&mut pp, &p);
            if let Some(l) = p.lista.filter(|&l| l > 0 && (l as usize) <= d.lfo.len()) {
                let _ = write!(pp, "<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{l}\"/></w:numPr>", p.nivel_lista.unwrap_or(0).min(8));
            }
            ppr2(&mut pp, &p);
            if s.sti >= 1 && s.sti <= 9 && p.nivel_esquema.is_none() {
                let _ = write!(pp, "<w:outlineLvl w:val=\"{}\"/>", s.sti - 1);
            }
            if !pp.is_empty() {
                let _ = write!(o, "<w:pPr>{pp}</w:pPr>");
            }
        }
        let mut c = Car::default();
        c.aplicar(&s.chpx);
        c.estilo = None;
        let base = s.base.map(|b| d.car_estilo(b)).unwrap_or_default();
        let r = rpr(e, &c, &base);
        if !r.is_empty() {
            let _ = write!(o, "<w:rPr>{r}</w:rPr>");
        }
        o.push_str("</w:style>");
    }
    o.push_str("</w:styles>");
    o
}

fn numeracion(e: &Escritor) -> String {
    let d = e.d;
    let mut o = format!("{CAB}<w:numbering {W}>");
    for (k, l) in d.listas.iter().enumerate() {
        let _ = write!(o, "<w:abstractNum w:abstractNumId=\"{k}\"><w:multiLevelType w:val=\"{}\"/>", if l.niveles.len() == 1 { "singleLevel" } else { "hybridMultilevel" });
        for (i, n) in l.niveles.iter().enumerate() {
            let fmt = match n.formato {
                1 => "upperRoman",
                2 => "lowerRoman",
                3 => "upperLetter",
                4 => "lowerLetter",
                5 => "ordinal",
                6 => "cardinalText",
                7 => "ordinalText",
                22 => "decimalZero",
                23 => "bullet",
                255 => "none",
                _ => "decimal",
            };
            let mut texto = String::new();
            for c in n.texto.encode_utf16() {
                if c < 9 {
                    let _ = write!(texto, "%{}", c + 1);
                } else if let Some(ch) = char::from_u32(c as u32) {
                    texto.push(ch);
                }
            }
            let _ = write!(o, "<w:lvl w:ilvl=\"{i}\"><w:start w:val=\"{}\"/><w:numFmt w:val=\"{fmt}\"/>", n.inicio.clamp(0, 32767));
            if n.sigue == 1 {
                o.push_str("<w:suff w:val=\"space\"/>");
            } else if n.sigue == 2 {
                o.push_str("<w:suff w:val=\"nothing\"/>");
            }
            o.push_str("<w:lvlText w:val=\"");
            esc(&mut o, &texto);
            let _ = write!(o, "\"/><w:lvlJc w:val=\"{}\"/>", ["left", "center", "right", "left"][n.alineacion as usize & 3]);
            let mut p = Par::default();
            p.aplicar(&n.papx);
            let mut pp = String::new();
            ppr2(&mut pp, &p);
            if !pp.is_empty() {
                let _ = write!(o, "<w:pPr>{pp}</w:pPr>");
            }
            let mut c = Car::default();
            c.aplicar(&n.chpx);
            let r = rpr(e, &c, &Car::default());
            if !r.is_empty() {
                let _ = write!(o, "<w:rPr>{r}</w:rPr>");
            }
            o.push_str("</w:lvl>");
        }
        o.push_str("</w:abstractNum>");
    }
    for (k, id) in d.lfo.iter().enumerate() {
        if let Some(a) = d.listas.iter().position(|l| l.id == *id) {
            let _ = write!(o, "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"{a}\"/></w:num>", k + 1);
        }
    }
    o.push_str("</w:numbering>");
    o
}
