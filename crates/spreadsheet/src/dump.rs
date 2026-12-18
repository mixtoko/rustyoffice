//! Carries the changes of a sheet into its XML, leaving everything else as it was.
use crate::trozos::{atributos, con_atributos, hijos, partir, siguiente, Trozo};
use crate::{letras, referencia, Formula, Hoja, Libro, Tipo, ERRORES, MAX_COLS, MAX_FILAS};
use ooxml::arbol::{escapar, Arbol, Elem, Hijo};
use ooxml::Error;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

pub const ESTILO: u8 = 1;
/// The result of a formula that is still the same.
pub const VALOR: u8 = 2;
pub const CONTENIDO: u8 = 4;

#[derive(Clone, Debug, Default)]
pub struct Cambios {
    pub celdas: BTreeMap<(u32, u32), u8>,
    /// Rows with another height (in pixels, and whether the user set it) or another style.
    pub filas: BTreeMap<u32, (Option<(f32, bool)>, bool)>,
    /// Columns with another width or another style, in order.
    pub cols: Vec<(u32, u32, Option<f32>, Option<u16>)>,
    pub combinadas: bool,
    pub fijas: bool,
    pub filtro: bool,
    pub impresion: bool,
    /// The outline changed: rows in `filas` get their levels written again.
    pub esquema: bool,
    /// Relationship to its drawing, if it is new.
    pub dibujo: Option<String>,
}
impl Cambios {
    pub fn vacio(&self) -> bool {
        self.celdas.is_empty() && self.filas.is_empty() && self.cols.is_empty() && !self.combinadas && !self.fijas && !self.filtro && !self.impresion && !self.esquema && self.dibujo.is_none()
    }
}

/// Order the format requires for the parts of a sheet.
pub(crate) const ORDEN: &[&str] = &[
    "sheetPr", "dimension", "sheetViews", "sheetFormatPr", "cols", "sheetData", "sheetCalcPr", "sheetProtection", "protectedRanges", "scenarios",
    "autoFilter", "sortState", "dataConsolidate", "customSheetViews", "mergeCells", "phoneticPr", "conditionalFormatting", "dataValidations",
    "hyperlinks", "printOptions", "pageMargins", "pageSetup", "headerFooter", "rowBreaks", "colBreaks", "customProperties", "cellWatches",
    "ignoredErrors", "smartTags", "drawing", "legacyDrawing", "legacyDrawingHF", "picture", "oleObjects", "controls", "webPublishItems", "tableParts", "extLst",
];
pub(crate) use ooxml::arbol::insertar;

/// Cell text: control characters go as `_x0001_`.
fn texto_celda(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let b = s.as_bytes();
    for (i, c) in s.char_indices() {
        let parece = c == '_' && b.get(i + 1) == Some(&b'x') && b.get(i + 6) == Some(&b'_') && s.get(i + 2..i + 6).is_some_and(|h| h.bytes().all(|b| b.is_ascii_hexdigit()));
        if parece {
            o.push_str("_x005F_");
        } else if (c as u32) < 32 && c != '\n' && c != '\t' {
            let _ = write!(o, "_x{:04X}_", c as u32);
        } else {
            o.push(c);
        }
    }
    escapar(&o)
}

fn celda(o: &mut String, l: &Libro, h: &Hoja, pre: &str, f: u32, c: u32, que: u8, antes: Option<&Trozo>) -> Result<(), Error> {
    let Some(x) = h.celda(f, c) else { return Ok(()) };
    let estilo = (x.estilo > 0).then(|| x.estilo.to_string());
    if let Some(t) = antes.filter(|_| que == ESTILO) {
        let a = con_atributos(t.attrs, &[("s", estilo)]);
        let _ = if t.dentro.is_empty() { write!(o, "<{}{a}/>", t.nombre) } else { write!(o, "<{}{a}>{}</{}>", t.nombre, t.dentro, t.nombre) };
        return Ok(());
    }
    let sin_valor = h.sin_valor.contains(&(f, c));
    let formula = if !x.formula {
        String::new()
    } else {
        let original = match antes {
            Some(t) if que & CONTENIDO == 0 => hijos(t.dentro)?.into_iter().find(|e| e.local() == "f").map(|e| e.todo(t.dentro).to_string()),
            _ => None,
        };
        original.unwrap_or_else(|| h.formula(f, c).map(|t| format!("<{pre}f>{}</{pre}f>", escapar(&t))).unwrap_or_default())
    };
    let v = |t: &str| format!("<{pre}v>{t}</{pre}v>");
    let (tipo, valor) = match x.tipo {
        _ if sin_valor => ("", String::new()),
        Tipo::Vacia => ("", String::new()),
        Tipo::Num => ("", v(&f64::from_bits(x.dato).to_string())),
        Tipo::Logico => ("b", v(if x.dato != 0 { "1" } else { "0" })),
        Tipo::Error => ("e", v(ERRORES.get(x.dato as usize).map_or("#VALUE!", |e| e.0))),
        _ if x.formula => ("str", v(&texto_celda(l.crudo(h, x)))),
        Tipo::Compartido => ("s", v(&x.dato.to_string())),
        Tipo::Propio => ("inlineStr", format!("<{pre}is><{pre}t xml:space=\"preserve\">{}</{pre}t></{pre}is>", texto_celda(l.crudo(h, x)))),
    };
    // A formula that stays the same keeps its marks, like the one of dynamic arrays.
    let resto = antes.filter(|_| x.formula && que & CONTENIDO == 0).map(|t| con_atributos(t.attrs, &[("r", None), ("s", None), ("t", None), ("vm", None)])).unwrap_or_default();
    let _ = write!(o, "<{pre}c r=\"{}{}\"", letras(c), f + 1);
    if let Some(s) = estilo {
        let _ = write!(o, " s=\"{s}\"");
    }
    if !tipo.is_empty() {
        let _ = write!(o, " t=\"{tipo}\"");
    }
    o.push_str(&resto);
    if formula.is_empty() && valor.is_empty() {
        o.push_str("/>");
    } else {
        let _ = write!(o, ">{formula}{valor}</{pre}c>");
    }
    Ok(())
}

fn fila(o: &mut String, l: &Libro, h: &Hoja, pre: &str, f: u32, k: &Cambios, antes: Option<&Trozo>) -> Result<(), Error> {
    let cambia = k.filas.get(&f);
    let mut v: Vec<(&str, Option<String>)> = vec![("spans", None)];
    if let Some((alto, estilo)) = cambia {
        if let Some((a, propio)) = alto {
            v.push(("hidden", (*a == 0.).then(|| "1".into())));
            // When a row is hidden its height is noted, for when it comes back.
            let a = if *a > 0. { a } else { h.altos_previos.get(&f).unwrap_or(a) };
            let propio = &(*propio && (*a == 0. || h.altos_fijos.binary_search(&f).is_ok()));
            if *a > 0. {
                v.push(("ht", Some(((*a * 72. / 96. * 100.).round() / 100.).to_string())));
                v.push(("customHeight", propio.then(|| "1".into())));
            }
        }
        if *estilo {
            let e = h.filas.binary_search_by_key(&f, |x| x.num).ok().and_then(|i| h.filas[i].estilo);
            v.push(("s", e.map(|e| e.to_string())));
            v.push(("customFormat", e.map(|_| "1".into())));
        }
    }
    if k.esquema || antes.is_none() {
        v.extend(crate::esquema::atributos_fila(&h.esquema, f));
    }
    let a = match antes {
        Some(t) => con_atributos(t.attrs, &v),
        None => con_atributos(&format!(" r=\"{}\"", f + 1), &v),
    };
    let mut cambios = k.celdas.range((f, 0)..=(f, u32::MAX)).map(|(p, q)| (p.1, *q)).peekable();
    let mut d = String::new();
    if let Some(t) = antes {
        let mut col = 0;
        for x in hijos(t.dentro)? {
            if x.local() != "c" {
                d.push_str(x.todo(t.dentro));
                continue;
            }
            let c = x.atr("r").and_then(referencia).map_or(col, |r| r.1);
            col = c + 1;
            while let Some((n, q)) = cambios.next_if(|n| n.0 < c) {
                celda(&mut d, l, h, pre, f, n, q, None)?;
            }
            match cambios.next_if(|n| n.0 == c) {
                Some((_, q)) => celda(&mut d, l, h, pre, f, c, q, Some(&x))?,
                None => d.push_str(x.todo(t.dentro)),
            }
        }
    }
    for (c, q) in cambios {
        celda(&mut d, l, h, pre, f, c, q, None)?;
    }
    if d.is_empty() {
        // A row that says nothing is not needed.
        if atributos(&a).any(|x| x.0 != "r") {
            let _ = write!(o, "<{pre}row{a}/>");
        }
    } else {
        let _ = write!(o, "<{pre}row{a}>{d}</{pre}row>");
    }
    Ok(())
}

/// The rows of the sheet with the changes applied.
fn filas(s: &str, l: &Libro, h: &Hoja, pre: &str, k: &Cambios) -> Result<String, Error> {
    let mut o = String::with_capacity(s.len() + 4096);
    let tocadas: BTreeSet<u32> = k.celdas.keys().map(|x| x.0).chain(k.filas.keys().copied()).collect();
    let mut tocadas = tocadas.into_iter().peekable();
    let cierre = format!("</{pre}row>");
    let abre = format!("<{pre}row");
    let rapido = !s.contains("<![CDATA[") && !s.contains("<!--");
    let (mut i, mut copiado) = (0, 0);
    let mut n: Option<u32> = None;
    loop {
        // Without looking inside the rows that do not change.
        let t = if rapido && s[i..].starts_with(&abre) {
            let g = s[i..].find('>').ok_or_else(|| Error::Danado("fila incompleta".into()))? + i;
            if s.as_bytes()[g - 1] == b'/' {
                Trozo { nombre: &abre[1..], attrs: &s[i + abre.len()..g - 1], dentro: "", ini: i, fin: g + 1 }
            } else {
                let z = s[g..].find(&cierre).ok_or_else(|| Error::Danado("fila incompleta".into()))? + g;
                Trozo { nombre: &abre[1..], attrs: &s[i + abre.len()..g], dentro: &s[g + 1..z], ini: i, fin: z + cierre.len() }
            }
        } else {
            match siguiente(s, i)? {
                Some(t) => t,
                None => break,
            }
        };
        i = t.fin;
        let f = t.atr("r").and_then(|r| r.trim().parse::<u32>().ok()).map_or(n.map_or(0, |n| n + 1), |r| r.saturating_sub(1));
        if n.is_some_and(|n| f <= n) {
            return todas(l, h, pre);
        }
        n = Some(f);
        while let Some(x) = tocadas.next_if(|x| *x < f) {
            o.push_str(&s[copiado..t.ini]);
            copiado = t.ini;
            fila(&mut o, l, h, pre, x, k, None)?;
        }
        if tocadas.next_if_eq(&f).is_some() {
            o.push_str(&s[copiado..t.ini]);
            fila(&mut o, l, h, pre, f, k, Some(&t))?;
            copiado = t.fin;
        }
        if tocadas.peek().is_none() {
            break;
        }
    }
    o.push_str(&s[copiado..]);
    for x in tocadas {
        fila(&mut o, l, h, pre, x, k, None)?;
    }
    Ok(o)
}
/// For sheets with rows out of order: all of them are written again.
fn todas(l: &Libro, h: &Hoja, pre: &str) -> Result<String, Error> {
    let mut k = Cambios::default();
    for (i, f) in h.filas.iter().enumerate() {
        k.filas.insert(f.num, (Some((h.alto.tam(f.num) as f32, false)), f.estilo.is_some()));
        for c in h.rango_fila(i) {
            k.celdas.insert((f.num, c.col as u32), CONTENIDO);
        }
    }
    let mut o = String::new();
    for f in k.filas.keys() {
        fila(&mut o, l, h, pre, *f, &k, None)?;
    }
    Ok(o)
}

/// Applies width or style to a span of columns, splitting those that cross it.
pub(crate) fn columnas(a: &mut Arbol, pre: &str, c0: u32, c1: u32, ancho: Option<f32>, estilo: Option<u16>) {
    if a.raiz.hijo("cols").is_none() {
        let e = a.nuevo(&format!("{pre}cols"));
        insertar(&mut a.raiz, e, ORDEN);
    }
    let Some(cols) = a.raiz.hijo("cols").cloned() else { return };
    let mut v: Vec<(u32, u32, Elem)> = cols
        .elems()
        .filter_map(|c| Some((c.atr("min")?.parse::<u32>().ok()?.checked_sub(1)?, c.atr("max")?.parse::<u32>().ok()?.checked_sub(1)?, c.clone())))
        .collect();
    v.sort_by_key(|c| c.0);
    let cambiar = |e: &mut Elem| {
        if let Some(w) = ancho {
            if w > 0. {
                e.quitar_atr("hidden");
                e.poner_atr("width", &((w / 7. * 1e4).round() / 1e4).to_string());
                e.poner_atr("customWidth", "1");
                e.quitar_atr("bestFit");
            } else {
                e.poner_atr("hidden", "1");
            }
        }
        if let Some(s) = estilo {
            e.poner_atr("style", &s.to_string());
        }
    };
    let mut r: Vec<(u32, u32, Elem)> = vec![];
    let mut libre = c0;
    for (x, y, e) in v {
        if y < c0 || x > c1 {
            r.push((x, y, e));
            continue;
        }
        if x < c0 {
            r.push((x, c0 - 1, e.clone()));
        }
        let (m, n) = (x.max(c0), y.min(c1));
        if libre < m {
            let mut nueva = a.nuevo(&format!("{pre}col"));
            cambiar(&mut nueva);
            r.push((libre, m - 1, nueva));
        }
        let mut otra = e.clone();
        cambiar(&mut otra);
        r.push((m, n, otra));
        libre = n + 1;
        if y > c1 {
            r.push((c1 + 1, y, e));
        }
    }
    if libre <= c1 {
        let mut nueva = a.nuevo(&format!("{pre}col"));
        cambiar(&mut nueva);
        r.push((libre, c1, nueva));
    }
    r.sort_by_key(|c| c.0);
    let defecto = a.raiz.hijo("sheetFormatPr").and_then(|f| f.atr("defaultColWidth")).unwrap_or_else(|| "9.140625".into());
    let hijos: Vec<Hijo> = r
        .into_iter()
        .map(|(x, y, mut e)| {
            e.poner_atr("min", &(x + 1).to_string());
            e.poner_atr("max", &(y + 1).min(MAX_COLS).to_string());
            // Excel requires the width even if only the style changes.
            if e.atr("width").is_none() {
                e.poner_atr("width", &defecto);
            }
            Hijo::E(e)
        })
        .collect();
    if let Some(c) = a.raiz.hijo_mut("cols") {
        c.hijos = hijos;
    }
}

/// Head and tail of the sheet as a tree, with a gap where the cells go.
pub fn alrededor<T>(s: &str, f: impl FnOnce(&mut Arbol, &str) -> Result<T, Error>, celdas: impl FnOnce(&str, &str) -> Result<String, Error>) -> Result<(String, T), Error> {
    let p = partir(s)?;
    let hueco = format!("<{}sheetData/>", p.pre);
    let mut a = Arbol::leer(format!("{}{hueco}{}", p.antes, p.despues).as_bytes())?;
    let r = f(&mut a, p.pre)?;
    let t = String::from_utf8(a.escribir()).map_err(|_| Error::Danado("hoja no válida".into()))?;
    let (x, y) = t.split_once(&hueco).ok_or_else(|| Error::Danado("hoja no válida".into()))?;
    let d = celdas(p.filas, p.pre)?;
    let mut o = String::with_capacity(x.len() + d.len() + y.len() + 64);
    let _ = write!(o, "{x}<{0}sheetData{1}>{d}</{0}sheetData>{y}", p.pre, p.attrs);
    Ok((o, r))
}

/// The XML of the sheet with the changes.
pub fn hoja(s: &str, l: &Libro, h: &Hoja, k: &Cambios) -> Result<String, Error> {
    // If the cell that holds a shared formula changes, the others need their own.
    let mut k = k.clone();
    let rotas: BTreeSet<u32> = h.bases.iter().filter(|(_, b)| k.celdas.get(&(b.0, b.1 as u32)).is_some_and(|q| q & CONTENIDO != 0)).map(|b| *b.0).collect();
    if !rotas.is_empty() {
        for (f, c, x) in &h.formulas {
            if matches!(x, Formula::Compartida(i) if rotas.contains(i)) {
                *k.celdas.entry((*f, *c as u32)).or_default() |= CONTENIDO;
            }
        }
    }
    let r = alrededor(
        s,
        |a, pre| {
            if let Some(d) = a.raiz.hijo_mut("dimension") {
                let (f, c) = (h.usadas.0.clamp(1, MAX_FILAS), h.usadas.1.clamp(1, MAX_COLS));
                d.poner_atr("ref", &format!("A1:{}{f}", letras(c - 1)));
            }
            for (c0, c1, w, e) in &k.cols {
                columnas(a, pre, *c0, *c1, *w, *e);
            }
            if k.combinadas {
                a.raiz.quitar("mergeCells");
                if !h.combinadas.is_empty() {
                    let mut e = a.nuevo(&format!("{pre}mergeCells"));
                    e.poner_atr("count", &h.combinadas.len().to_string());
                    for r in &h.combinadas {
                        let mut x = a.nuevo(&format!("{pre}mergeCell"));
                        x.poner_atr("ref", &r.a1());
                        e.hijos.push(Hijo::E(x));
                    }
                    insertar(&mut a.raiz, e, ORDEN);
                }
            }
            if k.filtro {
                let e = h.filtro.as_ref().map(|g| g.escribir(a, pre));
                a.raiz.quitar("autoFilter");
                if let Some(e) = e {
                    insertar(&mut a.raiz, e, ORDEN);
                }
            }
            if k.fijas {
                fijar(a, pre, h.fijas);
                crate::split::write_pane(a, pre, h);
            }
            if let Some(d) = &k.dibujo {
                let e = a.de_texto(&format!("<{pre}drawing xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:id=\"{d}\"/>"));
                insertar(&mut a.raiz, e, ORDEN);
            }
            if k.impresion {
                papel(a, pre, &h.impresion);
            }
            crate::esquema::volcar(a, pre, &h.esquema, &k, ORDEN);
            Ok(())
        },
        |f, pre| if k.celdas.is_empty() && k.filas.is_empty() { Ok(f.to_string()) } else { filas(f, l, h, pre, &k) },
    )?;
    Ok(r.0)
}

fn papel(a: &mut Arbol, pre: &str, p: &crate::Impresion) {
    crate::paginas::volcar_saltos(a, pre, &p.saltos);
    for n in ["sheetPr", "printOptions", "pageMargins", "pageSetup", "headerFooter"] {
        if a.raiz.hijo(n).is_none() {
            let e = a.nuevo(&format!("{pre}{n}"));
            insertar(&mut a.raiz, e, ORDEN);
        }
    }
    let ajuste = a.nuevo(&format!("{pre}pageSetUpPr"));
    if let Some(e) = a.raiz.hijo_mut("sheetPr") {
        if e.hijo("pageSetUpPr").is_none() && p.ajustar.is_some() {
            e.hijos.push(Hijo::E(ajuste));
        }
        if let Some(x) = e.hijo_mut("pageSetUpPr") {
            x.quitar_atr("fitToPage");
            if p.ajustar.is_some() {
                x.poner_atr("fitToPage", "1");
            }
        }
    }
    if let Some(e) = a.raiz.hijo_mut("printOptions") {
        e.quitar_atr("gridLines");
        if p.cuadricula {
            e.poner_atr("gridLines", "1");
        }
    }
    if let Some(e) = a.raiz.hijo_mut("pageMargins") {
        for (i, k) in ["left", "right", "top", "bottom", "header", "footer"].iter().enumerate() {
            e.poner_atr(k, &format!("{:.4}", p.margen[i] / 72.));
        }
    }
    let zonas = [("oddHeader", &p.cabecera), ("oddFooter", &p.pie)].map(|(n, s)| {
        let mut x = a.nuevo(&format!("{pre}{n}"));
        x.poner_texto(s);
        x
    });
    if let Some(e) = a.raiz.hijo_mut("headerFooter") {
        for (i, x) in zonas.into_iter().enumerate() {
            e.quitar(x.local());
            if !x.texto().is_empty() {
                e.hijos.insert(i.min(e.hijos.len()), Hijo::E(x));
            }
        }
    }
    if let Some(e) = a.raiz.hijo_mut("pageSetup") {
        // The printer settings would override the ones here.
        ["id", "fitToWidth", "fitToHeight", "scale"].iter().for_each(|k| e.quitar_atr(k));
        // A paper that is not in the list stays as it came.
        if let Some(n) = ooxml::papel::papel(p.papel.0, p.papel.1) {
            e.poner_atr("paperSize", &ooxml::papel::PAPELES[n as usize].3.to_string());
        }
        e.poner_atr("orientation", if p.papel.0 > p.papel.1 { "landscape" } else { "portrait" });
        match p.ajustar {
            Some((w, h)) => {
                e.poner_atr("fitToWidth", &w.to_string());
                e.poner_atr("fitToHeight", &h.to_string());
            }
            None if p.escala != 1. => e.poner_atr("scale", &((p.escala * 100.).round() as u32).to_string()),
            None => {}
        }
    }
}
fn fijar(a: &mut Arbol, pre: &str, (f, c): (u32, u32)) {
    if a.raiz.hijo("sheetViews").is_none() {
        let e = a.de_texto(&format!("<{pre}sheetViews><{pre}sheetView workbookViewId=\"0\"/></{pre}sheetViews>"));
        insertar(&mut a.raiz, e, ORDEN);
    }
    let mut pane = a.nuevo(&format!("{pre}pane"));
    if c > 0 {
        pane.poner_atr("xSplit", &c.to_string());
    }
    if f > 0 {
        pane.poner_atr("ySplit", &f.to_string());
    }
    pane.poner_atr("topLeftCell", &format!("{}{}", letras(c), f + 1));
    let zona = match (f > 0, c > 0) {
        (true, true) => "bottomRight",
        (true, false) => "bottomLeft",
        _ => "topRight",
    };
    pane.poner_atr("activePane", zona);
    pane.poner_atr("state", "frozen");
    let mut sel = a.nuevo(&format!("{pre}selection"));
    sel.poner_atr("pane", zona);
    let Some(v) = a.raiz.hijo_mut("sheetViews").and_then(|v| v.hijo_mut("sheetView")) else { return };
    v.quitar("pane");
    v.quitar("selection");
    v.quitar_atr("topLeftCell");
    if f > 0 || c > 0 {
        v.hijos.insert(0, Hijo::E(sel));
        v.hijos.insert(0, Hijo::E(pane));
    }
}
