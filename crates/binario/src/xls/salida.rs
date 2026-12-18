//! Writes the workbook read from BIFF as a minimal XLSX that `hoja` understands.
use super::formula::error;
use super::{Celda, Cadena, Formula, Hoja, Libro, Valor, Xf};
use crate::escribir::{col, esc, num, Zip};
use crate::{Convertido, Resultado};
use std::collections::HashMap;
use std::fmt::Write as _;

const NS: &str = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
const CAB: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";

pub fn xlsx(l: &Libro) -> Resultado {
    let hojas: Vec<usize> = (0..l.hojas.len()).filter(|&i| l.hojas[i].tipo == 0).collect();
    if hojas.is_empty() {
        return Err("El libro de Excel no tiene hojas de cálculo que se puedan abrir.".into());
    }
    let mut z = Zip::nuevo();
    let mut tipos = String::from(CAB);
    tipos.push_str(r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="vml" ContentType="application/vnd.openxmlformats-officedocument.vmlDrawing"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/><Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>"#);
    let mut wrels = format!("{CAB}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    let mut libro = format!("{CAB}<workbook {NS}>");
    if l.f1904 {
        libro.push_str("<workbookPr date1904=\"1\"/>");
    }
    // Position of each BIFF sheet in the XLSX (chart sheets do not get through).
    let mut sitio: HashMap<usize, usize> = HashMap::new();
    for (k, &i) in hojas.iter().enumerate() {
        sitio.insert(i, k);
    }
    let activa = sitio.get(&(l.activa as usize)).copied().unwrap_or(0);
    let _ = write!(libro, "<bookViews><workbookView activeTab=\"{activa}\"/></bookViews><sheets>");
    for (k, &i) in hojas.iter().enumerate() {
        let h = &l.hojas[i];
        let n = k + 1;
        libro.push_str("<sheet name=\"");
        esc(&mut libro, &nombre_hoja(&h.nombre, k));
        let _ = write!(libro, "\" sheetId=\"{n}\"");
        match h.estado {
            1 => libro.push_str(" state=\"hidden\""),
            2 => libro.push_str(" state=\"veryHidden\""),
            _ => {}
        }
        let _ = write!(libro, " r:id=\"rId{n}\"/>");
        let _ = write!(wrels, "<Relationship Id=\"rId{n}\" Type=\"{REL}worksheet\" Target=\"worksheets/sheet{n}.xml\"/>");
        let _ = write!(tipos, "<Override PartName=\"/xl/worksheets/sheet{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>");
    }
    libro.push_str("</sheets>");
    let mut nombres = String::new();
    let mut avisos = l.avisos.clone();
    for n in &l.nombres {
        if n.funcion {
            continue;
        }
        let Some(f) = &n.formula else {
            if !n.nombre.starts_with("_xlnm.") {
                aviso(&mut avisos, "algunos nombres definidos no se pudieron traducir");
            }
            continue;
        };
        let local = match n.hoja {
            Some(h) => match sitio.get(&(h as usize)) {
                Some(&k) => Some(k),
                None => continue,
            },
            None => None,
        };
        nombres.push_str("<definedName name=\"");
        esc(&mut nombres, &n.nombre);
        nombres.push('"');
        if let Some(k) = local {
            let _ = write!(nombres, " localSheetId=\"{k}\"");
        }
        if n.oculto {
            nombres.push_str(" hidden=\"1\"");
        }
        nombres.push('>');
        esc(&mut nombres, f);
        nombres.push_str("</definedName>");
    }
    if !nombres.is_empty() {
        let _ = write!(libro, "<definedNames>{nombres}</definedNames>");
    }
    libro.push_str("</workbook>");
    let k = hojas.len();
    let _ = write!(wrels, "<Relationship Id=\"rId{}\" Type=\"{REL}styles\" Target=\"styles.xml\"/>", k + 1);
    let _ = write!(wrels, "<Relationship Id=\"rId{}\" Type=\"{REL}sharedStrings\" Target=\"sharedStrings.xml\"/></Relationships>", k + 2);

    for (k, &i) in hojas.iter().enumerate() {
        let n = k + 1;
        let h = &l.hojas[i];
        let (x, rels, extra) = hoja(l, h, n, k == activa);
        z.poner(&format!("xl/worksheets/sheet{n}.xml"), x.as_bytes())?;
        if let Some(r) = rels {
            z.poner(&format!("xl/worksheets/_rels/sheet{n}.xml.rels"), r.as_bytes())?;
        }
        for (nombre, b) in extra {
            if nombre.ends_with(".xml") {
                let _ = write!(tipos, "<Override PartName=\"/{nombre}\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml\"/>");
            }
            z.poner(&nombre, b.as_bytes())?;
        }
    }
    tipos.push_str("</Types>");
    z.poner("[Content_Types].xml", tipos.as_bytes())?;
    z.poner("_rels/.rels", format!("{CAB}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>").as_bytes())?;
    z.poner("xl/workbook.xml", libro.as_bytes())?;
    z.poner("xl/_rels/workbook.xml.rels", wrels.as_bytes())?;
    z.poner("xl/styles.xml", estilos(l).as_bytes())?;
    z.poner("xl/sharedStrings.xml", cadenas(l).as_bytes())?;
    Ok(Convertido { bytes: z.fin()?, avisos })
}

fn aviso(v: &mut Vec<String>, a: &str) {
    if !v.iter().any(|x| x == a) {
        v.push(a.into());
    }
}

/// Excel does not allow empty sheet names or names containing `[]:*?/\`.
fn nombre_hoja(n: &str, k: usize) -> String {
    let s: String = n.chars().filter(|c| !"[]:*?/\\".contains(*c)).take(31).collect();
    if s.trim().is_empty() {
        format!("Hoja{}", k + 1)
    } else {
        s
    }
}

fn color(o: &mut String, l: &Libro, etiqueta: &str, i: u16) {
    if let Some(c) = l.color(i) {
        let _ = write!(o, "<{etiqueta} rgb=\"FF{c:06X}\"/>");
    }
}

fn fuente(o: &mut String, l: &Libro, f: &super::Fuente, rpr: bool) {
    if f.negrita {
        o.push_str("<b/>");
    }
    if f.cursiva {
        o.push_str("<i/>");
    }
    if f.tachado {
        o.push_str("<strike/>");
    }
    match f.subrayado {
        1 => o.push_str("<u/>"),
        2 => o.push_str("<u val=\"double\"/>"),
        0x21 => o.push_str("<u val=\"singleAccounting\"/>"),
        0x22 => o.push_str("<u val=\"doubleAccounting\"/>"),
        _ => {}
    }
    match f.posicion {
        1 => o.push_str("<vertAlign val=\"superscript\"/>"),
        2 => o.push_str("<vertAlign val=\"subscript\"/>"),
        _ => {}
    }
    let _ = write!(o, "<sz val=\"{}\"/>", if f.alto >= 20 { f.alto as f64 / 20. } else { 10. });
    color(o, l, "color", f.color);
    o.push_str(if rpr { "<rFont val=\"" } else { "<name val=\"" });
    esc(o, if f.nombre.is_empty() { "Arial" } else { &f.nombre });
    o.push_str("\"/>");
}

fn estilos(l: &Libro) -> String {
    let mut o = format!("{CAB}<styleSheet {NS}>");
    let fmts: Vec<&(u16, String)> = l.formatos.iter().filter(|f| f.0 > 0).collect();
    if !fmts.is_empty() {
        let _ = write!(o, "<numFmts count=\"{}\">", fmts.len());
        for (id, c) in fmts {
            let _ = write!(o, "<numFmt numFmtId=\"{id}\" formatCode=\"");
            esc(&mut o, c);
            o.push_str("\"/>");
        }
        o.push_str("</numFmts>");
    }
    let defecto = [super::Fuente { alto: 200, nombre: "Arial".into(), color: 0x7FFF, ..Default::default() }];
    let fuentes: &[super::Fuente] = if l.fuentes.is_empty() { &defecto } else { &l.fuentes };
    let _ = write!(o, "<fonts count=\"{}\">", fuentes.len());
    for f in fuentes {
        o.push_str("<font>");
        fuente(&mut o, l, f, false);
        o.push_str("</font>");
    }
    o.push_str("</fonts>");
    // Fills and borders are shared between XFs: each one is written once.
    let xf_defecto = [Xf { formato: 0, v: 2, bloqueada: true, ..Default::default() }];
    let xfs: &[Xf] = if l.xfs.is_empty() { &xf_defecto } else { &l.xfs };
    let mut rellenos: Vec<(u8, Option<u32>, Option<u32>)> = vec![(0, None, None), (17, None, None)];
    let mut bordes: Vec<super::Bordes> = vec![Default::default()];
    let mut ids = Vec::with_capacity(xfs.len());
    for x in xfs {
        let r = if x.patron == 0 { (0, None, None) } else { (x.patron.min(18), l.color(x.delante), l.color(x.detras)) };
        let ir = rellenos.iter().position(|y| *y == r).unwrap_or_else(|| {
            rellenos.push(r);
            rellenos.len() - 1
        });
        let ib = bordes.iter().position(|y| *y == x.bordes).unwrap_or_else(|| {
            bordes.push(x.bordes.clone());
            bordes.len() - 1
        });
        ids.push((ir, ib));
    }
    const PATRONES: [&str; 19] = [
        "none", "solid", "mediumGray", "darkGray", "lightGray", "darkHorizontal", "darkVertical", "darkDown", "darkUp",
        "darkGrid", "darkTrellis", "lightHorizontal", "lightVertical", "lightDown", "lightUp", "lightGrid",
        "lightTrellis", "gray125", "gray0625",
    ];
    let _ = write!(o, "<fills count=\"{}\">", rellenos.len());
    for (p, a, b) in &rellenos {
        let _ = write!(o, "<fill><patternFill patternType=\"{}\">", PATRONES[*p as usize]);
        if let Some(a) = a {
            let _ = write!(o, "<fgColor rgb=\"FF{a:06X}\"/>");
        }
        if let Some(b) = b {
            let _ = write!(o, "<bgColor rgb=\"FF{b:06X}\"/>");
        }
        o.push_str("</patternFill></fill>");
    }
    o.push_str("</fills>");
    const TRAZOS: [&str; 14] = [
        "", "thin", "medium", "dashed", "dotted", "thick", "double", "hair", "mediumDashed", "dashDot", "mediumDashDot",
        "dashDotDot", "mediumDashDotDot", "slantDashDot",
    ];
    let _ = write!(o, "<borders count=\"{}\">", bordes.len());
    for b in &bordes {
        o.push_str("<border");
        if b.diagonal & 1 != 0 {
            o.push_str(" diagonalDown=\"1\"");
        }
        if b.diagonal & 2 != 0 {
            o.push_str(" diagonalUp=\"1\"");
        }
        o.push('>');
        for (k, e) in ["left", "right", "top", "bottom", "diagonal"].iter().enumerate() {
            let (t, c) = b.lados[k];
            match TRAZOS.get(t as usize).filter(|t| !t.is_empty()) {
                Some(t) => {
                    let _ = write!(o, "<{e} style=\"{t}\">");
                    color(&mut o, l, "color", c);
                    let _ = write!(o, "</{e}>");
                }
                None => {
                    let _ = write!(o, "<{e}/>");
                }
            }
        }
        o.push_str("</border>");
    }
    o.push_str("</borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>");
    const H: [&str; 8] = ["general", "left", "center", "right", "fill", "justify", "centerContinuous", "distributed"];
    const V: [&str; 5] = ["top", "center", "bottom", "justify", "distributed"];
    let _ = write!(o, "<cellXfs count=\"{}\">", xfs.len());
    for (x, (ir, ib)) in xfs.iter().zip(ids) {
        let f = if (x.fuente as usize) < fuentes.len() { x.fuente } else { 0 };
        let _ = write!(o, "<xf numFmtId=\"{}\" fontId=\"{f}\" fillId=\"{ir}\" borderId=\"{ib}\" xfId=\"0\"", x.formato);
        if x.formato != 0 {
            o.push_str(" applyNumberFormat=\"1\"");
        }
        let mut a = String::new();
        if x.h > 0 && (x.h as usize) < H.len() {
            let _ = write!(a, " horizontal=\"{}\"", H[x.h as usize]);
        }
        if x.v != 2 && (x.v as usize) < V.len() {
            let _ = write!(a, " vertical=\"{}\"", V[x.v as usize]);
        }
        if x.ajuste {
            a.push_str(" wrapText=\"1\"");
        }
        if x.sangria > 0 {
            let _ = write!(a, " indent=\"{}\"", x.sangria);
        }
        if x.giro > 0 && (x.giro <= 180 || x.giro == 255) {
            let _ = write!(a, " textRotation=\"{}\"", x.giro);
        }
        if x.encoger {
            a.push_str(" shrinkToFit=\"1\"");
        }
        let protec = !x.bloqueada || x.oculta;
        if a.is_empty() && !protec {
            o.push_str("/>");
            continue;
        }
        o.push('>');
        if !a.is_empty() {
            let _ = write!(o, "<alignment{a}/>");
        }
        if protec {
            let _ = write!(o, "<protection locked=\"{}\" hidden=\"{}\"/>", x.bloqueada as u8, x.oculta as u8);
        }
        o.push_str("</xf>");
    }
    o.push_str("</cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>");
    o
}

fn t(o: &mut String, s: &str) {
    if s.starts_with(char::is_whitespace) || s.ends_with(char::is_whitespace) {
        o.push_str("<t xml:space=\"preserve\">");
    } else {
        o.push_str("<t>");
    }
    esc(o, s);
    o.push_str("</t>");
}

fn rico(o: &mut String, l: &Libro, c: &Cadena) {
    if c.tramos.is_empty() {
        t(o, &c.texto);
        return;
    }
    let u: Vec<u16> = c.texto.encode_utf16().collect();
    let mut cortes: Vec<(usize, Option<u16>)> = vec![(0, None)];
    for &(i, f) in &c.tramos {
        let i = (i as usize).min(u.len());
        if cortes.last().is_some_and(|c| c.0 == i) {
            cortes.pop();
        }
        if cortes.last().is_none_or(|c| c.0 < i) || cortes.is_empty() {
            cortes.push((i, Some(f)));
        }
    }
    for (k, &(i, f)) in cortes.iter().enumerate() {
        let fin = cortes.get(k + 1).map_or(u.len(), |c| c.0);
        if fin <= i {
            continue;
        }
        o.push_str("<r>");
        if let Some(f) = f.and_then(|f| l.fuentes.get(f as usize)) {
            o.push_str("<rPr>");
            fuente(o, l, f, true);
            o.push_str("</rPr>");
        }
        t(o, &String::from_utf16_lossy(&u[i..fin]));
        o.push_str("</r>");
    }
}

fn cadenas(l: &Libro) -> String {
    let mut o = String::with_capacity(64 + l.sst.iter().map(|c| c.texto.len() + 16).sum::<usize>());
    o.push_str(CAB);
    let _ = write!(o, "<sst {NS} count=\"{0}\" uniqueCount=\"{0}\">", l.sst.len());
    for c in &l.sst {
        o.push_str("<si>");
        rico(&mut o, l, c);
        o.push_str("</si>");
    }
    o.push_str("</sst>");
    o
}

fn celda(o: &mut String, f: u16, c: u16) {
    col(o, c as u32);
    let _ = write!(o, "{}", f as u32 + 1);
}

fn rango(o: &mut String, r: [u16; 4]) {
    celda(o, r[0], r[2]);
    if r[0] != r[1] || r[2] != r[3] {
        o.push(':');
        celda(o, r[1], r[3]);
    }
}

fn valor(o: &mut String, l: &Libro, v: &Valor, s: &str, f: Option<&Formula>) {
    let tipo = match v {
        Valor::Sst(_) => " t=\"s\"",
        Valor::Texto(_) if f.is_some() => " t=\"str\"",
        Valor::Texto(_) => " t=\"inlineStr\"",
        Valor::Bool(_) => " t=\"b\"",
        Valor::Error(_) => " t=\"e\"",
        _ => "",
    };
    o.push_str(s);
    o.push_str(tipo);
    o.push('>');
    if let Some(f) = f {
        if let Some(x) = &f.texto {
            match f.matriz {
                Some(r) => {
                    o.push_str("<f t=\"array\" ref=\"");
                    rango(o, r);
                    o.push_str("\">");
                }
                None => o.push_str("<f>"),
            }
            esc(o, x);
            o.push_str("</f>");
        }
    }
    match v {
        Valor::Num(n) => {
            o.push_str("<v>");
            num(o, *n);
            o.push_str("</v>");
        }
        Valor::Sst(i) => {
            let i = if (*i as usize) < l.sst.len() { *i } else { 0 };
            let _ = write!(o, "<v>{i}</v>");
        }
        Valor::Texto(x) if f.is_some() => {
            o.push_str("<v>");
            esc(o, x);
            o.push_str("</v>");
        }
        Valor::Texto(x) => {
            o.push_str("<is>");
            t(o, x);
            o.push_str("</is>");
        }
        Valor::Bool(b) => {
            let _ = write!(o, "<v>{}</v>", *b as u8);
        }
        Valor::Error(e) => {
            let _ = write!(o, "<v>{}</v>", error(*e));
        }
        Valor::Vacio | Valor::Formula(_) => {}
    }
    o.push_str("</c>");
}

/// XML of the sheet, its relationships and attached parts (comments).
fn hoja(l: &Libro, h: &Hoja, n: usize, activa: bool) -> (String, Option<String>, Vec<(String, String)>) {
    let nxf = l.xfs.len().max(1) as u16;
    let mut o = String::with_capacity(1024 + h.celdas.len() * 34);
    o.push_str(CAB);
    let _ = write!(o, "<worksheet {NS}>");
    if h.pagina.ajustar {
        o.push_str("<sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr>");
    }
    if let (Some(a), Some(b)) = (h.celdas.first(), h.celdas.last()) {
        let maxc = h.celdas.iter().map(|c| c.c).max().unwrap_or(0);
        o.push_str("<dimension ref=\"");
        rango(&mut o, [a.f, b.f, 0, maxc]);
        o.push_str("\"/>");
    }
    o.push_str("<sheetViews><sheetView workbookViewId=\"0\"");
    if h.sin_rejilla {
        o.push_str(" showGridLines=\"0\"");
    }
    if h.derecha_izquierda {
        o.push_str(" rightToLeft=\"1\"");
    }
    if activa {
        o.push_str(" tabSelected=\"1\"");
    }
    if let Some(z) = h.zoom.filter(|z| (10..=400).contains(z)) {
        let _ = write!(o, " zoomScale=\"{z}\"");
    }
    match h.panel {
        Some((c, f)) if c > 0 || f > 0 => {
            o.push_str("><pane");
            if c > 0 {
                let _ = write!(o, " xSplit=\"{c}\"");
            }
            if f > 0 {
                let _ = write!(o, " ySplit=\"{f}\"");
            }
            o.push_str(" topLeftCell=\"");
            celda(&mut o, f, c);
            let p = match (c > 0, f > 0) {
                (true, true) => "bottomRight",
                (false, true) => "bottomLeft",
                _ => "topRight",
            };
            let _ = write!(o, "\" activePane=\"{p}\" state=\"frozen\"/></sheetView></sheetViews>");
        }
        _ => o.push_str("/></sheetViews>"),
    }
    let alto = h.alto_defecto.filter(|a| *a > 0.).unwrap_or(12.75);
    o.push_str("<sheetFormatPr");
    if let Some(b) = h.ancho_base.filter(|b| *b > 0 && *b < 256) {
        let _ = write!(o, " baseColWidth=\"{b}\"");
    }
    if let Some(a) = h.ancho_defecto.filter(|a| *a > 0.) {
        let _ = write!(o, " defaultColWidth=\"{a}\"");
    }
    let _ = write!(o, " defaultRowHeight=\"{alto}\"/>");
    if !h.columnas.is_empty() {
        o.push_str("<cols>");
        let mut cs = h.columnas.clone();
        cs.sort_by_key(|c| c.de);
        let mut hasta = 0u32;
        for c in cs {
            // Overlapping or reversed ranges are not valid in XLSX.
            let de = (c.de as u32).max(hasta);
            if c.a as u32 + 1 <= de {
                continue;
            }
            let _ = write!(o, "<col min=\"{}\" max=\"{}\" width=\"{}\" customWidth=\"1\"", de + 1, c.a as u32 + 1, c.ancho);
            if c.xf != 15 && c.xf < nxf {
                let _ = write!(o, " style=\"{}\"", c.xf);
            }
            if c.oculta {
                o.push_str(" hidden=\"1\"");
            }
            if c.nivel > 0 {
                let _ = write!(o, " outlineLevel=\"{}\"", c.nivel);
            }
            o.push_str("/>");
            hasta = c.a as u32 + 1;
        }
        o.push_str("</cols>");
    }
    o.push_str("<sheetData>");
    let mut filas: Vec<u16> = h
        .filas
        .iter()
        .filter(|(_, x)| x.oculta || x.xf.is_some() || x.nivel > 0 || x.propio || (x.alto - alto).abs() > 0.05)
        .map(|(f, _)| *f)
        .collect();
    filas.sort_unstable();
    let mut fs = filas.iter().peekable();
    let mut cs = h.celdas.iter().peekable();
    let mut buf = String::new();
    loop {
        let f = match (fs.peek(), cs.peek()) {
            (Some(&&a), Some(b)) => a.min(b.f),
            (Some(&&a), None) => a,
            (None, Some(b)) => b.f,
            (None, None) => break,
        };
        if fs.peek() == Some(&&f) {
            fs.next();
        }
        let _ = write!(o, "<row r=\"{}\"", f as u32 + 1);
        if let Some(x) = h.filas.get(&f) {
            if x.propio || (x.alto - alto).abs() > 0.05 {
                let _ = write!(o, " ht=\"{}\"", x.alto);
                if x.propio {
                    o.push_str(" customHeight=\"1\"");
                }
            }
            if x.oculta {
                o.push_str(" hidden=\"1\"");
            }
            if let Some(s) = x.xf.filter(|&s| s < nxf) {
                let _ = write!(o, " s=\"{s}\" customFormat=\"1\"");
            }
            if x.nivel > 0 {
                let _ = write!(o, " outlineLevel=\"{}\"", x.nivel);
            }
        }
        o.push('>');
        while let Some(c) = cs.peek().filter(|c| c.f == f) {
            escribir_celda(&mut o, &mut buf, l, c, nxf);
            cs.next();
        }
        o.push_str("</row>");
    }
    o.push_str("</sheetData>");
    if let Some(r) = h.filtro {
        o.push_str("<autoFilter ref=\"");
        rango(&mut o, r);
        o.push_str("\"/>");
    }
    if !h.combinadas.is_empty() {
        let _ = write!(o, "<mergeCells count=\"{}\">", h.combinadas.len());
        for r in &h.combinadas {
            o.push_str("<mergeCell ref=\"");
            rango(&mut o, *r);
            o.push_str("\"/>");
        }
        o.push_str("</mergeCells>");
    }
    let mut rels = String::new();
    let mut nrel = 0;
    if !h.enlaces.is_empty() {
        o.push_str("<hyperlinks>");
        for e in &h.enlaces {
            o.push_str("<hyperlink ref=\"");
            rango(&mut o, e.rango);
            o.push('"');
            if let Some(u) = &e.url {
                nrel += 1;
                let _ = write!(o, " r:id=\"rId{nrel}\"");
                let _ = write!(rels, "<Relationship Id=\"rId{nrel}\" Type=\"{REL}hyperlink\" Target=\"");
                esc(&mut rels, u);
                rels.push_str("\" TargetMode=\"External\"/>");
            }
            if let Some(x) = &e.lugar {
                o.push_str(" location=\"");
                esc(&mut o, x.trim_start_matches('#'));
                o.push('"');
            }
            if let Some(x) = &e.nota {
                o.push_str(" tooltip=\"");
                esc(&mut o, x);
                o.push('"');
            }
            o.push_str("/>");
        }
        o.push_str("</hyperlinks>");
    }
    let p = &h.pagina;
    if p.margenes.iter().any(|m| m.is_some()) {
        let m = |i: usize, d: f64| p.margenes[i].unwrap_or(d);
        let _ = write!(o, "<pageMargins left=\"{}\" right=\"{}\" top=\"{}\" bottom=\"{}\" header=\"0.5\" footer=\"0.5\"/>", m(0, 0.75), m(1, 0.75), m(2, 1.), m(3, 1.));
    }
    if p.papel.is_some() || p.escala.is_some() || p.horizontal || p.ajustar {
        o.push_str("<pageSetup");
        if let Some(x) = p.papel {
            let _ = write!(o, " paperSize=\"{x}\"");
        }
        if let Some(x) = p.escala {
            let _ = write!(o, " scale=\"{x}\"");
        }
        if p.ajustar {
            let _ = write!(o, " fitToWidth=\"{}\" fitToHeight=\"{}\"", p.ajuste.0, p.ajuste.1);
        }
        if p.horizontal {
            o.push_str(" orientation=\"landscape\"");
        }
        o.push_str("/>");
    }
    if !p.encabezado.is_empty() || !p.pie.is_empty() {
        o.push_str("<headerFooter>");
        for (e, x) in [("oddHeader", &p.encabezado), ("oddFooter", &p.pie)] {
            if !x.is_empty() {
                let _ = write!(o, "<{e}>");
                esc(&mut o, x);
                let _ = write!(o, "</{e}>");
            }
        }
        o.push_str("</headerFooter>");
    }
    let mut extra = vec![];
    if !h.notas.is_empty() {
        let (c, v) = notas(h, n);
        let _ = write!(rels, "<Relationship Id=\"rId{}\" Type=\"{REL}comments\" Target=\"../comments{n}.xml\"/>", nrel + 1);
        let _ = write!(rels, "<Relationship Id=\"rId{}\" Type=\"{REL}vmlDrawing\" Target=\"../drawings/vmlDrawing{n}.vml\"/>", nrel + 2);
        let _ = write!(o, "<legacyDrawing r:id=\"rId{}\"/>", nrel + 2);
        extra.push((format!("xl/comments{n}.xml"), c));
        extra.push((format!("xl/drawings/vmlDrawing{n}.vml"), v));
    }
    o.push_str("</worksheet>");
    let rels = (!rels.is_empty()).then(|| {
        format!("{CAB}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rels}</Relationships>")
    });
    (o, rels, extra)
}

fn escribir_celda(o: &mut String, buf: &mut String, l: &Libro, c: &Celda, nxf: u16) {
    buf.clear();
    buf.push_str("<c r=\"");
    celda(buf, c.f, c.c);
    buf.push('"');
    if c.xf != 0 && c.xf < nxf {
        let _ = write!(buf, " s=\"{}\"", c.xf);
    }
    match &c.v {
        Valor::Vacio => {
            o.push_str(buf);
            o.push_str("/>");
        }
        Valor::Formula(f) => valor(o, l, &f.resultado, buf, Some(f)),
        v => valor(o, l, v, buf, None),
    }
}

/// Comments and their VML drawing (Excel does not show them without it).
fn notas(h: &Hoja, n: usize) -> (String, String) {
    let mut autores: Vec<&str> = vec![];
    for (_, _, a, _) in &h.notas {
        if !autores.contains(&a.as_str()) {
            autores.push(a);
        }
    }
    let mut c = format!("{CAB}<comments xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><authors>");
    for a in &autores {
        c.push_str("<author>");
        esc(&mut c, a);
        c.push_str("</author>");
    }
    c.push_str("</authors><commentList>");
    let mut v = format!("<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"{n}\"/></o:shapelayout><v:shapetype id=\"_x0000_t202\" coordsize=\"21600,21600\" o:spt=\"202\" path=\"m,l,21600r21600,l21600,xe\"><v:stroke joinstyle=\"miter\"/><v:path gradientshapeok=\"t\" o:connecttype=\"rect\"/></v:shapetype>");
    for (k, (f, col_, a, t_)) in h.notas.iter().enumerate() {
        let id = autores.iter().position(|x| x == a).unwrap_or(0);
        c.push_str("<comment ref=\"");
        celda(&mut c, *f, *col_);
        let _ = write!(c, "\" authorId=\"{id}\"><text>");
        t(&mut c, t_);
        c.push_str("</text></comment>");
        let _ = write!(v, "<v:shape id=\"_x0000_s{}\" type=\"#_x0000_t202\" style=\"position:absolute;margin-left:59.25pt;margin-top:1.5pt;width:108pt;height:59.25pt;z-index:{};visibility:hidden\" fillcolor=\"#ffffe1\" o:insetmode=\"auto\"><v:fill color2=\"#ffffe1\"/><v:shadow on=\"t\" color=\"black\" obscured=\"t\"/><v:path o:connecttype=\"none\"/><v:textbox style=\"mso-direction-alt:auto\"><div style=\"text-align:left\"></div></v:textbox><x:ClientData ObjectType=\"Note\"><x:MoveWithCells/><x:SizeWithCells/><x:Anchor>{}, 15, {}, 2, {}, 15, {}, 16</x:Anchor><x:AutoFill>False</x:AutoFill><x:Row>{f}</x:Row><x:Column>{col_}</x:Column></x:ClientData></v:shape>",
            n * 1024 + k + 1, k + 1, *col_ as u32 + 1, f, *col_ as u32 + 3, *f as u32 + 4);
    }
    c.push_str("</commentList></comments>");
    v.push_str("</xml>");
    (c, v)
}
