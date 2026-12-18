//! Changes that move cells or sheets: everything that names them has to be fixed.
use crate::analizar::{leer_ref, nombre_hoja};
use crate::edicion::{err, Editor, Eje2};
use crate::funciones::{citar_hoja, fichas, Ficha};
use crate::recalculo::Pos;
use crate::trozos::{con_atributos, hijos, texto, Trozo};
use crate::volcar::{alrededor, insertar, Cambios};
use crate::{letras, referencia, Libro, Rango, MAX_COLS, MAX_FILAS};
use ooxml::arbol::{escapar, Arbol, Elem, Hijo};
use ooxml::{Error, Paquete};
use std::collections::BTreeSet;
use std::sync::Arc;

type R<T> = Result<T, String>;

#[derive(Clone, Debug)]
pub(crate) enum Op {
    /// Inserts (positive `n`) or removes rows or columns starting at one.
    Mover { eje: Eje2, en: u32, n: i64 },
    Renombrar(String),
    Quitar,
    /// Moves the references that fit entirely inside the range.
    Llevar { de: Rango, df: i64, dc: i64 },
    /// Inserts one row before each of these rows, in one pass: the same as one insertion
    /// per position from the bottom up. Sorted; a repeated position inserts that many rows.
    Filas(Vec<u32>),
}
impl Op {
    /// Moves rows or columns of its own sheet.
    fn mueve(&self) -> bool {
        matches!(self, Op::Mover { .. } | Op::Filas(_))
    }
}
/// Where row `x` ends up after inserting a row before each of `v`.
fn tras_filas(v: &[u32], x: u32) -> u32 {
    x.saturating_add(v.partition_point(|p| *p <= x) as u32).min(MAX_FILAS - 1)
}

/// Where a span ends up after inserting or removing. `None` if it disappears.
fn tramo(a: u32, b: u32, en: u32, n: i64, max: u32) -> Option<(u32, u32)> {
    if n > 0 {
        let m = |x: u32| if x >= en { x as i64 + n } else { x as i64 };
        // A whole column or row stays whole.
        if a == 0 && b == max - 1 {
            return Some((a, b));
        }
        let (a, b) = (m(a), m(b));
        return (a < max as i64).then_some((a as u32, b.min(max as i64 - 1) as u32));
    }
    let k = (-n) as u32;
    let fin = en + k;
    if a >= en && b < fin {
        return None;
    }
    if a == 0 && b == max - 1 {
        return Some((a, b));
    }
    let a2 = if a < en { a } else if a < fin { en } else { a - k };
    let b2 = if b < en { b } else if b < fin { en.checked_sub(1)? } else { b - k };
    Some((a2, b2))
}
pub(crate) fn mover_rango(r: Rango, op: &Op) -> Option<Rango> {
    match op {
        Op::Mover { eje: Eje2::Filas, en, n } => tramo(r.f0, r.f1, *en, *n, MAX_FILAS).map(|(f0, f1)| Rango { f0, f1, ..r }),
        Op::Mover { en, n, .. } => tramo(r.c0, r.c1, *en, *n, MAX_COLS).map(|(c0, c1)| Rango { c0, c1, ..r }),
        // A whole column stays whole.
        Op::Filas(_) if r.f0 == 0 && r.f1 == MAX_FILAS - 1 => Some(r),
        Op::Filas(v) => Some(Rango { f0: tras_filas(v, r.f0), f1: tras_filas(v, r.f1), ..r }),
        Op::Llevar { de, df, dc } if r.f0 >= de.f0 && r.f1 <= de.f1 && r.c0 >= de.c0 && r.c1 <= de.c1 => {
            let m = |x: u32, d: i64| (x as i64 + d) as u32;
            Some(Rango { f0: m(r.f0, *df), f1: m(r.f1, *df), c0: m(r.c0, *dc), c1: m(r.c1, *dc) })
        }
        _ => Some(r),
    }
}

/// Fixes a formula. `propia` says whether it is on the sheet that changes. `None` if nothing changes.
pub(crate) fn corregir(f: &str, propia: bool, hoja: &str, op: &Op) -> Option<String> {
    let v = fichas(f);
    let mut o = String::with_capacity(f.len() + 8);
    let mut cambia = false;
    let mut i = 0;
    // With a sheet prefix, the position where it starts.
    let mut prefijo: Option<(bool, usize)> = None;
    let sale = |x: &Ficha| match x {
        Ficha::Ident(t) | Ficha::Cadena(t) | Ficha::Num(t) | Ficha::Error(t) | Ficha::Op(t) => t.clone(),
    };
    while i < v.len() {
        if let Ficha::Ident(t) = &v[i] {
            if t.ends_with('!') {
                let n = nombre_hoja(t);
                let es = n.to_lowercase() == hoja.to_lowercase() && !(i > 0 && v[i - 1] == Ficha::Op(":".into()));
                prefijo = Some((es, o.len()));
                match op {
                    Op::Renombrar(nuevo) if es => {
                        o.push_str(&citar_hoja(nuevo));
                        o.push('!');
                        cambia = true;
                    }
                    _ => o.push_str(t),
                }
                i += 1;
                continue;
            }
        }
        let func = v.get(i + 1) == Some(&Ficha::Op("(".into()));
        let (es, donde) = prefijo.take().map_or((propia, o.len()), |p| p);
        if let Some((a, b, n)) = leer_ref(&v, i).filter(|_| !func) {
            if !es {
                // From another sheet: copied whole, its second corner too.
                v[i..i + n].iter().for_each(|x| o.push_str(&sale(x)));
                i += n;
                continue;
            }
            let r = crate::analizar::caja(&a, &b);
            match op {
                Op::Renombrar(_) => {}
                Op::Quitar => {
                    o.truncate(donde);
                    o.push_str("#REF!");
                    cambia = true;
                    i += n;
                    continue;
                }
                _ => match mover_rango(r, op) {
                    None => {
                        o.push_str("#REF!");
                        cambia = true;
                        i += n;
                        continue;
                    }
                    Some(q) if q != r => {
                        let k = |x: &crate::analizar::Esq, f: u32, c: u32| format!("{}{}{}{}", if x.1 { "$" } else { "" }, letras(c), if x.3 { "$" } else { "" }, f + 1);
                        let filas = a.0 == 0 && b.0 == MAX_COLS - 1 && matches!(&v[i], Ficha::Num(_)) || matches!(&v[i], Ficha::Ident(t) if t.starts_with('$') && t[1..].bytes().all(|b| b.is_ascii_digit()));
                        let columnas = n == 3 && matches!(&v[i], Ficha::Ident(t) if t.trim_start_matches('$').bytes().all(|b| b.is_ascii_alphabetic()));
                        let d = |b: bool| if b { "$" } else { "" };
                        o.push_str(&if filas {
                            format!("{}{}:{}{}", d(a.3), q.f0 + 1, d(b.3), q.f1 + 1)
                        } else if columnas {
                            format!("{}{}:{}{}", d(a.1), letras(q.c0), d(b.1), letras(q.c1))
                        } else if n == 3 {
                            // Which corner carried each mark is respected.
                            let (p, s) = (
                                (if a.2 <= b.2 { q.f0 } else { q.f1 }, if a.0 <= b.0 { q.c0 } else { q.c1 }),
                                (if a.2 <= b.2 { q.f1 } else { q.f0 }, if a.0 <= b.0 { q.c1 } else { q.c0 }),
                            );
                            format!("{}:{}", k(&a, p.0, p.1), k(&b, s.0, s.1))
                        } else {
                            k(&a, q.f0, q.c0)
                        });
                        cambia = true;
                        i += n;
                        continue;
                    }
                    _ => {}
                },
            }
            v[i..i + n].iter().for_each(|x| o.push_str(&sale(x)));
            i += n;
            continue;
        }
        o.push_str(&sale(&v[i]));
        i += 1;
    }
    cambia.then_some(o)
}
pub(crate) fn mover_refs(f: &str, propia: bool, hoja: &str, de: Rango, df: i64, dc: i64) -> Option<String> {
    // With a zero shift it only asks whether it names something in that range.
    if df == 0 && dc == 0 {
        return corregir(f, propia, hoja, &Op::Quitar);
    }
    corregir(f, propia, hoja, &Op::Llevar { de, df, dc })
}

use ooxml::partes::{editar, rels_de};
pub(crate) use ooxml::partes::anadir_parte;
/// Removes the part, its content type and the relationships that name it from `desde`.
pub(crate) fn quitar_parte(q: &mut Paquete, desde: &str, parte: &str) -> Result<(), Error> {
    q.borrar(parte);
    let dir = desde.rsplit_once('/').map_or("", |d| d.0).to_string();
    editar(q, &rels_de(desde), |a| {
        a.raiz.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.atr("Target").is_some_and(|t| ooxml::resolver(&dir, &t).eq_ignore_ascii_case(parte))));
        Ok(())
    })?;
    editar(q, "[Content_Types].xml", |a| {
        a.raiz.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.atr("PartName").is_some_and(|t| t.trim_start_matches('/').eq_ignore_ascii_case(parte))));
        Ok(())
    })
}

pub(crate) const LIBRO: &[&str] = &[
    "fileVersion", "fileSharing", "workbookPr", "workbookProtection", "bookViews", "sheets", "functionGroups", "externalReferences", "definedNames", "calcPr",
    "oleSize", "customWorkbookViews", "pivotCaches",
];
/// Excel will compute everything on opening, and the old calculation chain is removed.
pub(crate) fn pedir_calculo(q: &mut Paquete, libro: &str) -> Result<(), Error> {
    if let Some(c) = q.relaciones(libro).values().find(|r| r.tipo == "calcChain").map(|r| r.destino.clone()) {
        quitar_parte(q, libro, &c)?;
    }
    editar(q, libro, |a| {
        if a.raiz.hijo("calcPr").is_none() {
            let pre = a.raiz.prefijo().to_string();
            let e = a.nuevo(&if pre.is_empty() { "calcPr".into() } else { format!("{pre}:calcPr") });
            insertar(&mut a.raiz, e, LIBRO);
        }
        if let Some(c) = a.raiz.hijo_mut("calcPr") {
            c.poner_atr("fullCalcOnLoad", "1");
        }
        Ok(())
    })
}

/// Fixes a part with loose formulas: charts, tables, sheet headers.
fn corregir_arbol(e: &mut Elem, propia: bool, hoja: &str, op: &Op) -> Result<(), String> {
    let es_formula = matches!(e.local(), "f" | "formula" | "formula1" | "formula2" | "definedName" | "calculatedColumnFormula" | "totalsRowFormula");
    if es_formula && e.elems().next().is_none() {
        let t = e.texto();
        if let Some(n) = corregir(&t, propia, hoja, op) {
            e.poner_texto(&n);
        }
    }
    if e.es("cfvo") && e.atr("type").as_deref() == Some("formula") {
        if let Some(n) = e.atr("val").and_then(|t| corregir(&t, propia, hoja, op)) {
            e.poner_atr("val", &n);
        }
    }
    if e.es("hyperlink") {
        if let Some(n) = e.atr("location").and_then(|t| corregir(&t, false, hoja, op)) {
            e.poner_atr("location", &n);
        }
    }
    if propia && op.mueve() {
        if e.es("sqref") {
            let v: Vec<String> = Rango::lista(&e.texto()).into_iter().filter_map(|r| mover_rango(r, op)).map(|r| r.a1()).collect();
            e.poner_texto(&v.join(" "));
        }
        for k in ["ref", "sqref", "topLeftCell", "activeCell"] {
            // `r:id` and the like are not cells.
            let Some(t) = e.atr(k).filter(|t| !Rango::lista(t).is_empty()) else { continue };
            let v: Vec<String> = Rango::lista(&t).into_iter().filter_map(|r| mover_rango(r, op)).map(|r| r.a1()).collect();
            if v.is_empty() {
                if matches!(k, "topLeftCell" | "activeCell") || e.es("selection") || e.es("dimension") {
                    e.poner_atr(k, "A1");
                } else {
                    e.poner_atr(k, "");
                }
            } else {
                e.poner_atr(k, &v.join(" "));
            }
        }
        if let Op::Mover { eje, en, n } = op {
            if e.es(if *eje == Eje2::Filas { "rowBreaks" } else { "colBreaks" }) {
                for b in e.elems_mut() {
                    let Some(i) = b.atr("id").and_then(|i| i.parse::<u32>().ok()) else { continue };
                    let i = if i > *en { (i as i64 + n).max(*en as i64) } else { i as i64 };
                    b.poner_atr("id", &i.to_string());
                }
            }
        }
        if let (Op::Filas(v), true) = (op, e.es("rowBreaks")) {
            for b in e.elems_mut() {
                let Some(i) = b.atr("id").and_then(|i| i.parse::<u32>().ok()) else { continue };
                b.poner_atr("id", &tras_filas(v, i).to_string());
            }
        }
    }
    for h in e.elems_mut() {
        corregir_arbol(h, propia, hoja, op)?;
    }
    // Whatever has been left without cells disappears.
    let sin = |x: &Elem| {
        matches!(x.local(), "mergeCell" | "hyperlink" | "autoFilter" | "ignoredError" | "protectedRange" | "comment" | "threadedComment" | "sortState" | "sortCondition") && (x.atr("ref").as_deref() == Some("") || x.atr("sqref").as_deref() == Some(""))
            || matches!(x.local(), "conditionalFormatting" | "dataValidation") && (x.atr("sqref").as_deref() == Some("") || x.hijo("sqref").is_some_and(|s| s.texto().is_empty()))
            || x.es("mergeCell") && x.atr("ref").is_some_and(|r| !r.contains(':'))
    };
    e.hijos.retain(|h| !matches!(h, Hijo::E(x) if sin(x)));
    e.hijos.retain(|h| !matches!(h, Hijo::E(x) if matches!(x.local(), "mergeCells" | "hyperlinks" | "dataValidations" | "ignoredErrors" | "protectedRanges") && x.elems().next().is_none()));
    for x in e.elems_mut().filter(|x| matches!(x.local(), "mergeCells" | "dataValidations")) {
        if x.atr("count").is_some() {
            let n = x.elems().count();
            x.poner_atr("count", &n.to_string());
        }
    }
    Ok(())
}

/// Rows of the sheet with the cells in their new place and the formulas fixed.
fn corregir_filas(s: &str, pre: &str, l: &Libro, i: usize, propia: bool, hoja: &str, op: &Op) -> Result<String, Error> {
    let h = &l.hojas[i];
    let mut o = String::with_capacity(s.len() + s.len() / 8);
    let mueve = propia && op.mueve();
    let mut f_ant: Option<u32> = None;
    for fila in hijos(s)? {
        let f = fila.atr("r").and_then(|r| r.parse::<u32>().ok()).map_or(f_ant.map_or(0, |f| f + 1), |r| r.saturating_sub(1));
        f_ant = Some(f);
        let nueva = if mueve { mover_rango(Rango { f0: f, c0: 0, f1: f, c1: MAX_COLS - 1 }, op).map(|r| r.f0) } else { Some(f) };
        let Some(g) = nueva else { continue };
        let a = if mueve { con_atributos(fila.attrs, &[("r", Some((g + 1).to_string())), ("spans", None)]) } else { fila.attrs.to_string() };
        o.push_str(&format!("<{pre}row{a}>"));
        let mut col = 0;
        for c in hijos(fila.dentro)? {
            if c.local() != "c" {
                o.push_str(c.todo(fila.dentro));
                continue;
            }
            let x = c.atr("r").and_then(referencia).map_or(col, |r| r.1);
            col = x + 1;
            let sitio = if mueve { mover_rango(Rango { f0: f, c0: x, f1: f, c1: x }, op).map(|r| r.c0) } else { Some(x) };
            let Some(y) = sitio else { continue };
            let dentro = if c.dentro.contains(&format!("<{pre}f")[..]) { corregir_f(&c, pre, l, h, (f, x), propia, hoja, op)? } else { c.dentro.to_string() };
            let a = if mueve { con_atributos(c.attrs, &[("r", Some(format!("{}{}", letras(y), g + 1)))]) } else { c.attrs.to_string() };
            if dentro.is_empty() { o.push_str(&format!("<{pre}c{a}/>")) } else { o.push_str(&format!("<{pre}c{a}>{dentro}</{pre}c>")) }
        }
        o.push_str(&format!("</{pre}row>"));
    }
    Ok(o)
}
#[allow(clippy::too_many_arguments)]
fn corregir_f(c: &Trozo, pre: &str, _: &Libro, h: &crate::Hoja, p: (u32, u32), propia: bool, hoja: &str, op: &Op) -> Result<String, Error> {
    let mut o = String::new();
    for e in hijos(c.dentro)? {
        if e.local() != "f" {
            o.push_str(e.todo(c.dentro));
            continue;
        }
        // Shared ones are written out whole: once moved they are no longer equal to each other.
        let compartida = e.atr("t") == Some("shared");
        let Some(t) = h.formula(p.0, p.1) else {
            o.push_str(e.todo(c.dentro));
            continue;
        };
        let nueva = corregir(&t, propia, hoja, op).unwrap_or(t);
        let mut a = if compartida { con_atributos(e.attrs, &[("t", None), ("si", None), ("ref", None)]) } else { e.attrs.to_string() };
        if propia && op.mueve() {
            if let Some(r) = e.atr("ref").filter(|_| !compartida).and_then(Rango::leer).and_then(|r| mover_rango(r, op)) {
                a = con_atributos(&a, &[("ref", Some(r.a1()))]);
            }
        }
        o.push_str(&format!("<{pre}f{a}>{}</{pre}f>", escapar(&nueva)));
    }
    Ok(o)
}

/// Parts of the package that hang from a sheet, by relationship type.
fn colgadas(q: &mut Paquete, parte: &str, tipo: &str) -> Vec<String> {
    q.relaciones(parte).values().filter(|r| r.tipo == tipo && !r.externa).map(|r| r.destino.clone()).collect()
}

impl Editor {
    /// Applies the operation to the whole workbook and reads it again.
    fn operar(&mut self, l: &mut Libro, i: usize, op: &Op) -> R<()> {
        self.volcar(l)?;
        let nombre = l.hojas[i].nombre.clone();
        let q = &mut self.paquete;
        // The name may come with other capitalization or with letters like `&#241;`: when in doubt, look.
        let nombra = |s: &str| s.contains('!') || s.contains("&#") || s.contains(&*escapar(&nombre)) || s.contains(&*nombre);
        for (j, parte) in self.partes.iter().enumerate() {
            let propia = j == i;
            if propia && matches!(op, Op::Quitar) {
                continue;
            }
            let s = texto(&q.parte(parte).map_err(err)?).map_err(err)?;
            if !propia && !nombra(&s) {
                continue;
            }
            let toca_filas = op.mueve() && propia || nombra(&s);
            let (n, r) = alrededor(
                &s,
                |a, pre| {
                    let r = corregir_arbol(&mut a.raiz, propia, &nombre, op);
                    if let (true, Op::Mover { eje: Eje2::Columnas, en, n }) = (propia, op) {
                        mover_cols(a, pre, *en, *n);
                    }
                    Ok(r)
                },
                |f, pre| if toca_filas { corregir_filas(f, pre, l, j, propia, &nombre, op) } else { Ok(f.to_string()) },
            )
            .map_err(err)?;
            r?;
            q.poner(parte, n.into_bytes());
        }
        self.operar_partes(i, &nombre, op)
    }
    /// Is there anything apart from the cells that uses what is going to be moved? Names, charts, validations and conditional formatting.
    pub(crate) fn lo_usan(&mut self, l: &Libro, i: usize, op: &Op) -> R<bool> {
        let nombre = l.hojas[i].nombre.clone();
        let toca = |f: &str, propia| corregir(f, propia, &nombre, op).is_some();
        if l.nombres.iter().any(|n| toca(&n.formula, false)) {
            return Ok(true);
        }
        for (j, h) in l.hojas.iter().enumerate() {
            for o in &h.objetos {
                let crate::Contenido::Grafico(g) = &o.contenido else { continue };
                if g.grupos.iter().flat_map(|g| &g.series).flat_map(|s| &s.refs).flatten().any(|r| toca(r, j == i)) {
                    return Ok(true);
                }
            }
        }
        Ok(self.llevar_marcos(i, &nombre, op, false)?)
    }
    /// Validations and conditional formatting of all the sheets. Returns whether anything changes.
    fn llevar_marcos(&mut self, i: usize, nombre: &str, op: &Op, poner: bool) -> R<bool> {
        let mut cambia = false;
        for (j, parte) in self.partes.iter().enumerate() {
            let s = texto(&self.paquete.parte(parte).map_err(err)?).map_err(err)?;
            if !s.contains("conditionalFormatting") && !s.contains("dataValidation") {
                continue;
            }
            let mut este = false;
            let (n, r) = alrededor(
                &s,
                |a, _| {
                    let ver = |a: &Arbol| {
                        let mut o = String::new();
                        a.raiz.escribir(&mut o);
                        o
                    };
                    let antes = ver(a);
                    let r = corregir_arbol(&mut a.raiz, j == i, nombre, op);
                    este = ver(a) != antes;
                    Ok(r)
                },
                |f, _| Ok(f.to_string()),
            )
            .map_err(err)?;
            r?;
            cambia |= este;
            if este && poner {
                self.paquete.poner(parte, n.into_bytes());
            }
        }
        Ok(cambia)
    }
    /// Finishes moving some cells: whatever uses them without being a cell. `l` already has the cells in place.
    pub(crate) fn llevar(&mut self, l: &mut Libro, i: usize, op: &Op, dest: Rango) -> R<()> {
        self.volcar(l)?;
        let nombre = l.hojas[i].nombre.clone();
        self.llevar_marcos(i, &nombre, op, true)?;
        self.operar_partes(i, &nombre, op)?;
        self.releer(l)?;
        let g = crate::recalculo::Grafo::nuevo(l);
        let mut inicio: Vec<Pos> = l.hojas[i].en_rango(dest).map(|(f, c)| (i, f, c.col as u32)).collect();
        if let Op::Llevar { de, .. } = op {
            inicio.extend((de.f0..=de.f1).flat_map(|f| (de.c0..=de.c1).map(move |c| (i, f, c))).take(100_000));
        }
        let que = g.afectadas(l, &inicio);
        self.recalcular(l, &que.into_iter().collect::<Vec<_>>(), &mut vec![]);
        Ok(())
    }
    fn operar_partes(&mut self, i: usize, nombre: &str, op: &Op) -> R<()> {
        let q = &mut self.paquete;
        let nombra = |s: &str| s.contains('!') || s.contains("&#") || s.contains(&*escapar(nombre)) || s.contains(nombre);
        // Defined names, charts, tables and pivot table sources.
        let partes: Vec<String> = q.nombres().filter(|n| n.ends_with(".xml") && (n.starts_with("xl/charts/chart") || n.starts_with("xl/tables/") || n.starts_with("xl/pivotcache/pivotcachedefinition")) || *n == self.parte_libro.to_lowercase()).map(String::from).collect();
        let tablas = colgadas(q, &self.partes[i], "table");
        for p in partes {
            let b = q.parte(&p).map_err(err)?;
            let suya = tablas.iter().any(|t| t.eq_ignore_ascii_case(&p));
            if !suya && !nombra(&String::from_utf8_lossy(&b)) {
                continue;
            }
            let mut a = Arbol::leer(&b).map_err(err)?;
            corregir_arbol(&mut a.raiz, suya, nombre, op)?;
            a.raiz.recorrer_mut(&mut |e| {
                if e.es("worksheetSource") && e.atr("sheet").is_some_and(|s| s.eq_ignore_ascii_case(nombre)) {
                    match op {
                        Op::Renombrar(n) => e.poner_atr("sheet", n),
                        _ => {
                            if let Some(r) = e.atr("ref").as_deref().and_then(Rango::leer).and_then(|r| mover_rango(r, op)) {
                                e.poner_atr("ref", &r.a1());
                            }
                        }
                    }
                }
            });
            q.poner(&p, a.escribir());
        }
        if op.mueve() {
            let eje = match op {
                Op::Mover { eje, .. } => eje,
                _ => &Eje2::Filas,
            };
            for p in colgadas(q, &self.partes[i], "comments").into_iter().chain(colgadas(q, &self.partes[i], "threadedComment")) {
                let mut a = Arbol::leer(&q.parte(&p).map_err(err)?).map_err(err)?;
                corregir_arbol(&mut a.raiz, true, nombre, op)?;
                q.poner(&p, a.escribir());
            }
            let filas = *eje == Eje2::Filas;
            let mover = |x: u32| {
                let r = if filas { Rango { f0: x, f1: x, c0: 0, c1: 0 } } else { Rango { f0: 0, f1: 0, c0: x, c1: x } };
                mover_rango(r, op).map(|r| if filas { r.f0 } else { r.c0 })
            };
            let en = match op {
                Op::Mover { en, .. } => en,
                _ => &0,
            };
            for p in colgadas(q, &self.partes[i], "drawing") {
                let mut a = Arbol::leer(&q.parte(&p).map_err(err)?).map_err(err)?;
                a.raiz.recorrer_mut(&mut |e| {
                    if e.es("from") || e.es("to") {
                        if let Some(x) = e.hijo_mut(if filas { "row" } else { "col" }) {
                            let v: u32 = x.texto().trim().parse().unwrap_or(0);
                            x.poner_texto(&mover(v).unwrap_or(*en).to_string());
                        }
                    }
                });
                q.poner(&p, a.escribir());
            }
            // Old-style notes repeat their cell in a separate drawing.
            for p in colgadas(q, &self.partes[i], "vmlDrawing") {
                let Ok(mut a) = Arbol::leer(&q.parte(&p).map_err(err)?) else { return Err("Esta hoja tiene notas que RustyOffice no sabe mover".into()) };
                a.raiz.recorrer_mut(&mut |e| {
                    if e.es("ClientData") {
                        let k = if filas { "Row" } else { "Column" };
                        let Some(v) = e.hijo(k).and_then(|x| x.texto().trim().parse::<u32>().ok()) else { return };
                        let nuevo = mover(v).unwrap_or(*en);
                        if let Some(x) = e.hijo_mut(k) {
                            x.poner_texto(&nuevo.to_string());
                        }
                        if let Some(x) = e.hijo_mut("Anchor") {
                            let mut n: Vec<i64> = x.texto().split(',').filter_map(|t| t.trim().parse().ok()).collect();
                            if n.len() == 8 {
                                for k in if filas { [2, 6] } else { [0, 4] } {
                                    n[k] = (n[k] + nuevo as i64 - v as i64).max(0);
                                }
                                x.poner_texto(&n.iter().map(i64::to_string).collect::<Vec<_>>().join(", "));
                            }
                        }
                    }
                });
                q.poner(&p, a.escribir());
            }
        }
        Ok(())
    }
    pub(crate) fn releer(&mut self, l: &mut Libro) -> R<()> {
        self.paquete.renovar();
        let avisos = std::mem::take(&mut l.avisos);
        let mut n = Libro::de_paquete(&mut self.paquete, &mut |_| {}).map_err(err)?;
        n.avisos = avisos;
        n.activa = l.activa;
        self.partes = crate::lector::partes(&mut self.paquete, &self.parte_libro).map_err(err)?;
        self.k = vec![Cambios::default(); self.partes.len()];
        self.olvidar_grafo();
        self.calcular = true;
        *l = n;
        Ok(())
    }
    /// Deletes the visible rows of a span. With a filter on, the hidden ones stay.
    pub fn quitar_filas(&mut self, l: &mut Libro, i: usize, f0: u32, n: u32) -> R<()> {
        let h = l.hojas[i].clone();
        if !h.hay_filtradas(f0, f0 + n - 1) {
            return self.insertar(l, i, Eje2::Filas, f0, -(n as i64));
        }
        let mut v: Vec<(u32, u32)> = vec![];
        for f in (f0..f0 + n).filter(|f| !h.filtrada(*f)) {
            match v.last_mut() {
                Some(t) if t.0 + t.1 == f => t.1 += 1,
                _ => v.push((f, 1)),
            }
        }
        if v.len() > 50 {
            return Err("Son demasiados grupos de filas sueltas: ordena antes por esa columna, o quita el filtro".into());
        }
        let (Some(a), Some(b)) = (v.first().copied(), v.last().copied()) else { return Ok(()) };
        self.entero(l, (i, Rango { f0: a.0, c0: 0, f1: b.0 + b.1 - 1, c1: MAX_COLS - 1 }), |s, l| {
            // All together is a single step.
            s.sin_apuntar(|s| v.iter().rev().try_for_each(|(f, n)| s.insertar(l, i, Eje2::Filas, *f, -(*n as i64))))
        })
    }
    /// Inserts (positive `n`) or deletes rows or columns.
    pub fn insertar(&mut self, l: &mut Libro, i: usize, eje: Eje2, en: u32, n: i64) -> R<()> {
        if self.es_csv() {
            return Err("En un CSV todavía no se pueden insertar ni quitar filas: guárdalo como Excel".into());
        }
        let h = l.hojas[i].clone();
        let filas = eje == Eje2::Filas;
        let k = n.unsigned_abs() as u32;
        if n == 0 || k > 100_000 {
            return Err("Son demasiadas de una vez".into());
        }
        use crate::proteccion::Permiso::*;
        crate::proteccion::permitido(&h, match (filas, n > 0) {
            (true, true) => InsertarFilas,
            (true, false) => BorrarFilas,
            (false, true) => InsertarColumnas,
            (false, false) => BorrarColumnas,
        })?;
        if h.protegida && n < 0 {
            // Deleting may not take locked cells with something in them.
            let r = if filas { Rango { f0: en, c0: 0, f1: en + k - 1, c1: MAX_COLS - 1 } } else { Rango { f0: 0, c0: en, f1: MAX_FILAS - 1, c1: en + k - 1 } };
            if h.en_rango(r).any(|(_, c)| (c.tipo != crate::Tipo::Vacia || c.formula) && !l.estilos.estilo(c.estilo).libre) {
                return Err("La hoja está protegida: hay celdas bloqueadas en lo que se eliminaría".into());
            }
        }
        let (usado, max) = if filas { (h.usadas.0, MAX_FILAS) } else { (h.usadas.1, MAX_COLS) };
        if n > 0 && usado.max(en) as u64 + k as u64 > max as u64 {
            return Err("No cabe en la hoja".into());
        }
        let op = Op::Mover { eje, en, n };
        let fin = en + if n < 0 { k } else { 0 };
        let lado = |r: &Rango| if filas { (r.f0, r.f1) } else { (r.c0, r.c1) };
        let otra = |que: &str| Err(format!("{que}: esta operación no se puede hacer aquí"));
        if h.dinamicas.iter().any(|r| lado(r).1 >= en) {
            return otra("Movería una tabla dinámica");
        }
        // Splits the range: it starts before and ends after.
        let corta = |r: &Rango| {
            let (a, b) = lado(r);
            if n > 0 { en > a && en <= b } else { a < fin && b >= en }
        };
        if h.matrices.iter().any(|r| (r.f0, r.c0) != (r.f1, r.c1) && corta(r)) {
            return otra("Cortaría una fórmula matricial");
        }
        if !filas && h.filtro.as_ref().is_some_and(|g| !g.criterios.is_empty() && corta(&g.rango)) {
            return Err("Quita antes el filtro: con columnas filtradas no se pueden insertar ni eliminar columnas dentro".into());
        }
        for t in &h.tablas {
            let r = &t.rango;
            let mal = if filas {
                let datos = (r.f0 + t.cabecera as u32, r.f1.saturating_sub(t.totales as u32));
                n < 0 && (t.cabecera && (en..fin).contains(&r.f0) || t.totales && (en..fin).contains(&r.f1) || en <= datos.0 && fin > datos.1 && corta(r)) || n > 0 && t.totales && en == r.f1 + 1 && false
            } else {
                corta(r)
            };
            if mal {
                return otra("Rompería una tabla");
            }
        }
        if self.paquete.relaciones(&self.partes[i]).values().any(|r| matches!(r.tipo.as_str(), "control" | "oleObject" | "ctrlProp" | "queryTable")) {
            return otra("La hoja tiene controles u objetos incrustados");
        }
        let foco = if filas { Rango { f0: en, c0: 0, f1: en + k - 1, c1: MAX_COLS - 1 } } else { Rango { f0: 0, c0: en, f1: MAX_FILAS - 1, c1: en + k - 1 } };
        self.entero(l, (i, foco), |s, l| {
            // What changes its result: whoever used what was removed and whoever looks at positions.
            let mut que: BTreeSet<Pos> = BTreeSet::new();
            let g = s.tomar_grafo(l);
            let mut inicio: Vec<Pos> = vec![];
            if n < 0 {
                inicio.extend(h.en_rango(foco).map(|(f, c)| (i, f, c.col as u32)));
            }
            for (j, h) in l.hojas.iter().enumerate() {
                for (f, c, _) in &h.formulas {
                    let t = h.formula(*f, *c as u32).unwrap_or_default().to_uppercase();
                    if ["ROW", "COLUMN", "OFFSET", "INDIRECT", "COUNTBLANK", "CELL(", "ADDRESS", "COUNTIF"].iter().any(|x| t.contains(x)) {
                        inicio.push((j, *f, *c as u32));
                        que.insert((j, *f, *c as u32));
                    }
                }
            }
            que.extend(g.afectadas(l, &inicio));
            s.operar(l, i, &op)?;
            s.releer(l)?;
            let que: Vec<Pos> = que
                .into_iter()
                .filter_map(|(j, f, c)| if j == i { mover_rango(Rango::una(f, c), &op).map(|r| (j, r.f0, r.c0)) } else { Some((j, f, c)) })
                .filter(|p| l.hojas[p.0].celda(p.1, p.2).is_some_and(|c| c.formula))
                .collect();
            s.recalcular(l, &que, &mut vec![]);
            Ok(())
        })
    }
    /// Inserts one row before each row of `pos` (sorted) in a single pass over the book:
    /// the same result as one insertion per position, from the bottom up. For callers that
    /// already keep their own undo step.
    pub(crate) fn insertar_filas_en(&mut self, l: &mut Libro, i: usize, pos: Vec<u32>) -> R<()> {
        if self.es_csv() {
            return Err("En un CSV todavía no se pueden insertar ni quitar filas: guárdalo como Excel".into());
        }
        let (Some(&primera), k) = (pos.first(), pos.len() as u64) else { return Ok(()) };
        let h = l.hojas[i].clone();
        crate::proteccion::permitido(&h, crate::proteccion::Permiso::InsertarFilas)?;
        if k > 100_000 || h.usadas.0.max(primera) as u64 + k > MAX_FILAS as u64 {
            return Err("No cabe en la hoja".into());
        }
        let otra = |que: &str| Err(format!("{que}: esta operación no se puede hacer aquí"));
        if h.dinamicas.iter().any(|r| r.f1 >= primera) {
            return otra("Movería una tabla dinámica");
        }
        if h.matrices.iter().any(|r| (r.f0, r.c0) != (r.f1, r.c1) && pos.iter().any(|p| *p > r.f0 && *p <= r.f1)) {
            return otra("Cortaría una fórmula matricial");
        }
        if self.paquete.relaciones(&self.partes[i]).values().any(|r| matches!(r.tipo.as_str(), "control" | "oleObject" | "ctrlProp" | "queryTable")) {
            return otra("La hoja tiene controles u objetos incrustados");
        }
        let op = Op::Filas(pos);
        // Formulas that look at positions get a new result, and so does whatever uses them.
        let mut inicio: Vec<Pos> = vec![];
        for (j, h) in l.hojas.iter().enumerate() {
            for (f, c, _) in &h.formulas {
                let t = h.formula(*f, *c as u32).unwrap_or_default().to_uppercase();
                if ["ROW", "COLUMN", "OFFSET", "INDIRECT", "COUNTBLANK", "CELL(", "ADDRESS", "COUNTIF"].iter().any(|x| t.contains(x)) {
                    inicio.push((j, *f, *c as u32));
                }
            }
        }
        let mut que: BTreeSet<Pos> = inicio.iter().copied().collect();
        if !inicio.is_empty() {
            let g = self.tomar_grafo(l);
            que.extend(g.afectadas(l, &inicio));
        }
        self.operar(l, i, &op)?;
        self.releer(l)?;
        let que: Vec<Pos> = que
            .into_iter()
            .filter_map(|(j, f, c)| if j == i { mover_rango(Rango::una(f, c), &op).map(|r| (j, r.f0, r.c0)) } else { Some((j, f, c)) })
            .filter(|p| l.hojas[p.0].celda(p.1, p.2).is_some_and(|c| c.formula))
            .collect();
        self.recalcular(l, &que, &mut vec![]);
        Ok(())
    }
    pub(crate) fn nombre_valido(&self, l: &Libro, i: Option<usize>, n: &str) -> R<()> {
        if n.trim().is_empty() || n.chars().count() > 31 {
            return Err("El nombre de la hoja debe tener entre 1 y 31 caracteres".into());
        }
        if n.contains(['[', ']', ':', '*', '?', '/', '\\']) || n.starts_with('\'') || n.ends_with('\'') || n.chars().any(char::is_control) {
            return Err("El nombre de la hoja no puede llevar [ ] : * ? / \\ ni apóstrofos en los extremos".into());
        }
        if l.hojas.iter().enumerate().any(|(j, h)| Some(j) != i && h.nombre.to_lowercase() == n.to_lowercase()) {
            return Err("Ya hay una hoja con ese nombre".into());
        }
        Ok(())
    }
    pub fn renombrar(&mut self, l: &mut Libro, i: usize, n: &str) -> R<()> {
        if self.es_csv() {
            return Err("Un CSV solo tiene una hoja, sin nombre propio".into());
        }
        if l.hojas[i].nombre == n {
            return Ok(());
        }
        self.estructura_libre(l)?;
        self.nombre_valido(l, Some(i), n)?;
        self.entero(l, (i, Rango::una(0, 0)), |s, l| {
            s.operar(l, i, &Op::Renombrar(n.into()))?;
            s.hoja_xml(|v, _| {
                if let Some(e) = v.get_mut(i) {
                    e.poner_atr("name", n);
                }
            })?;
            s.releer(l)
        })
    }
    /// Changes the workbook's list of sheets.
    pub(crate) fn hoja_xml(&mut self, f: impl FnOnce(&mut Vec<Elem>, &mut Arbol)) -> R<()> {
        let p = self.parte_libro.clone();
        editar(&mut self.paquete, &p, |a| {
            let Some(s) = a.raiz.hijo("sheets").cloned() else { return Err(Error::Danado("el libro no tiene hojas".into())) };
            let mut v: Vec<Elem> = s.elems().cloned().collect();
            f(&mut v, a);
            if let Some(s) = a.raiz.hijo_mut("sheets") {
                s.hijos = v.into_iter().map(Hijo::E).collect();
            }
            Ok(())
        })
        .map_err(err)
    }
    /// New sheet after the given one. Returns its position.
    pub fn hoja_nueva(&mut self, l: &mut Libro, tras: usize) -> R<usize> {
        if self.es_csv() {
            return Err("Un CSV solo tiene una hoja: guárdalo como Excel para añadir más".into());
        }
        self.estructura_libre(l)?;
        let base = crate::rotulos::rotulo("Hoja");
        let nombre = (1..).map(|i| format!("{base}{i}")).find(|n| self.nombre_valido(l, None, n).is_ok()).unwrap_or_default();
        self.entero(l, (tras, Rango::una(0, 0)), |s, l| {
            s.volcar(l)?;
            let parte = (1..).map(|i| format!("xl/worksheets/sheet{i}.xml")).find(|p| !s.paquete.existe(p)).unwrap_or_default();
            let libro = s.parte_libro.clone();
            let id = anadir_parte(&mut s.paquete, &libro, &parte, crate::nuevo::hoja_vacia().into_bytes(), "worksheet", "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml").map_err(err)?;
            s.hoja_xml(|v, a| {
                let num = v.iter().filter_map(|e| e.atr("sheetId")?.parse::<u32>().ok()).max().unwrap_or(0) + 1;
                let pre = a.raiz.prefijo().to_string();
                let mut e = a.nuevo(&if pre.is_empty() { "sheet".into() } else { format!("{pre}:sheet") });
                e.poner_atr("name", &nombre);
                e.poner_atr("sheetId", &num.to_string());
                // The relationship prefix, whichever one the workbook uses.
                let r = a.raiz.nombre_espacio("http://schemas.openxmlformats.org/officeDocument/2006/relationships");
                match r {
                    Some(r) => e.poner_atr(&format!("{r}:id"), &id),
                    None => {
                        e.poner_atr("xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships");
                        e.poner_atr("r:id", &id);
                    }
                }
                v.insert((tras + 1).min(v.len()), e);
            })?;
            s.renumerar(tras + 1, 1)?;
            if tras + 1 < l.hojas.len() {
                return s.releer(l);
            }
            // At the end nothing moves: adding it is enough, without reading the whole workbook again.
            l.hojas.push(Arc::new(crate::Hoja { nombre: nombre.clone(), cargada: true, ..Default::default() }));
            s.partes.push(parte);
            s.k.push(Cambios::default());
            Ok(())
        })?;
        Ok(tras + 1)
    }
    /// The sheet names and the active sheet store positions, which change.
    fn renumerar(&mut self, en: usize, d: i64) -> R<()> {
        let p = self.parte_libro.clone();
        editar(&mut self.paquete, &p, |a| {
            let mover = |e: &mut Elem, k: &str| {
                if let Some(i) = e.atr(k).and_then(|i| i.parse::<i64>().ok()).filter(|i| *i >= en as i64) {
                    e.poner_atr(k, &(i + d).max(0).to_string());
                }
            };
            if let Some(n) = a.raiz.hijo_mut("definedNames") {
                if d < 0 {
                    let quitada = en.to_string();
                    n.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.atr("localSheetId").as_deref() == Some(&quitada)));
                }
                n.elems_mut().for_each(|e| mover(e, "localSheetId"));
            }
            if a.raiz.hijo("definedNames").is_some_and(|n| n.elems().next().is_none()) {
                a.raiz.quitar("definedNames");
            }
            if let Some(v) = a.raiz.hijo_mut("bookViews") {
                for e in v.elems_mut() {
                    mover(e, "activeTab");
                    mover(e, "firstSheet");
                }
            }
            Ok(())
        })
        .map_err(err)
    }
    pub fn quitar_hoja(&mut self, l: &mut Libro, i: usize) -> R<()> {
        self.estructura_libre(l)?;
        if l.hojas.iter().enumerate().filter(|(j, h)| *j != i && !h.oculta).count() == 0 {
            return Err("El libro necesita al menos una hoja a la vista".into());
        }
        if l.hojas.iter().any(|h| !h.dinamicas.is_empty()) {
            return Err("El libro tiene tablas dinámicas: esta operación no se puede hacer aquí".into());
        }
        self.entero(l, (i.saturating_sub(1), Rango::una(0, 0)), |s, l| {
            let nombre = l.hojas[i].nombre.clone();
            // Formulas that used the sheet: they will give #¡REF!.
            let que: Vec<Pos> = l.hojas.iter().enumerate().filter(|x| x.0 != i).flat_map(|(j, h)| {
                let nombre = &nombre;
                h.formulas.iter().filter(move |x| h.formula(x.0, x.1 as u32).is_some_and(|t| corregir(&t, false, nombre, &Op::Quitar).is_some())).map(move |x| (j, x.0, x.1 as u32))
            }).collect();
            let g = crate::recalculo::Grafo::nuevo(l);
            let mut todas: BTreeSet<Pos> = g.afectadas(l, &que).into_iter().collect();
            todas.extend(que);
            s.operar(l, i, &Op::Quitar)?;
            let (parte, libro) = (s.partes[i].clone(), s.parte_libro.clone());
            quitar_parte(&mut s.paquete, &libro, &parte).map_err(err)?;
            s.hoja_xml(|v, _| {
                v.remove(i);
            })?;
            s.renumerar(i, -1)?;
            l.activa = l.activa.saturating_sub((l.activa >= i) as usize);
            s.releer(l)?;
            let que: Vec<Pos> = todas.into_iter().filter(|p| p.0 != i).map(|p| (p.0 - (p.0 > i) as usize, p.1, p.2)).filter(|p| l.hojas[p.0].celda(p.1, p.2).is_some_and(|c| c.formula)).collect();
            s.recalcular(l, &que, &mut vec![]);
            Ok(())
        })
    }
}

/// Column widths after inserting or removing.
fn mover_cols(a: &mut Arbol, pre: &str, en: u32, n: i64) {
    let Some(cols) = a.raiz.hijo("cols").cloned() else { return };
    let mut v = vec![];
    for c in cols.elems() {
        let p = |k: &str| c.atr(k).and_then(|x| x.parse::<u32>().ok()).and_then(|x| x.checked_sub(1));
        let (Some(x), Some(y)) = (p("min"), p("max")) else { continue };
        let mut pon = |x: u32, y: u32| {
            let mut e = c.clone();
            e.poner_atr("min", &(x + 1).to_string());
            e.poner_atr("max", &(y + 1).min(MAX_COLS).to_string());
            v.push(Hijo::E(e));
        };
        // New ones take the width of the column on their left.
        if n > 0 && x >= en {
            if (x as i64 + n) < MAX_COLS as i64 {
                pon(x + n as u32, (y as i64 + n).min(MAX_COLS as i64 - 1) as u32);
            }
        } else if n > 0 {
            pon(x, if y + 1 >= en { (y as i64 + n).min(MAX_COLS as i64 - 1) as u32 } else { y });
        } else if let Some((x, y)) = tramo(x, y, en, n, u32::MAX) {
            pon(x, y);
        }
    }
    if v.is_empty() {
        a.raiz.quitar("cols");
    } else if let Some(c) = a.raiz.hijo_mut("cols") {
        c.hijos = v;
    }
    let _ = pre;
}

#[cfg(test)]
mod pruebas {
    use super::*;
    fn fila(f: &str, en: u32, n: i64) -> String {
        corregir(f, true, "Hoja 1", &Op::Mover { eje: Eje2::Filas, en, n }).unwrap_or_else(|| f.into())
    }
    #[test]
    fn corrige_formulas() {
        assert_eq!(fila("A1+A5+$A$5", 2, 1), "A1+A6+$A$6");
        assert_eq!(fila("SUM(A1:A10)&\"A5\"", 4, 2), "SUM(A1:A12)&\"A5\"");
        assert_eq!(fila("SUM(A1:A10)+A5", 4, -1), "SUM(A1:A9)+#REF!");
        assert_eq!((fila("SUM(A3:A5)", 2, -3), fila("SUM(A3:A6)", 2, -3), fila("SUM(A1:A4)", 2, -3)), ("SUM(#REF!)".into(), "SUM(A3:A3)".into(), "SUM(A1:A2)".into()));
        assert_eq!(fila("SUM(A:A)+SUM($2:4)+'Hoja 1'!B9+Otra!B9+LOG10(A9)", 1, 1), "SUM(A:A)+SUM($3:5)+'Hoja 1'!B10+Otra!B9+LOG10(A10)");
        let c = |f: &str, en, n| corregir(f, true, "x", &Op::Mover { eje: Eje2::Columnas, en, n }).unwrap_or_else(|| f.into());
        assert_eq!((c("SUM(B:$C)+D4", 1, 1), c("SUM(B:C)", 2, -1), c("SUM(1:2)", 0, 1)), ("SUM(C:$D)+E4".into(), "SUM(B:B)".into(), "SUM(1:2)".into()));
        let r = |f: &str, op| corregir(f, false, "Hoja 1", &op);
        assert_eq!(r("SUM('Hoja 1'!A1:B2)+A1", Op::Renombrar("Día".into())).unwrap(), "SUM(Día!A1:B2)+A1");
        assert_eq!(r("'hoja 1'!A1+A1", Op::Renombrar("a'b".into())).unwrap(), "'a''b'!A1+A1");
        assert_eq!(r("SUM('Hoja 1'!A1:B2)+A1", Op::Quitar).unwrap(), "SUM(#REF!)+A1");
        assert_eq!(r("Otra!A1", Op::Quitar), None);
        assert_eq!(fila("SUM(Otra!$A$5:$A$9,A5:A9)", 1, 1), "SUM(Otra!$A$5:$A$9,A6:A10)");
        assert_eq!(mover_refs("A1+SUM(A1:A2)+SUM(A1:A3)", true, "x", Rango { f0: 0, c0: 0, f1: 1, c1: 0 }, 5, 1).unwrap(), "B6+SUM(B6:B7)+SUM(A1:A3)");
    }
    #[test]
    fn filas_de_una_vez_como_una_a_una() {
        // One pass must give what one insertion per position gives, from the bottom up.
        let pos = vec![1, 3, 3, 7, 12];
        for f in ["A1+A2+$B$4+C8:D13", "SUM(A2:A12)+SUM($A$4:A7)+A13", "SUM(A:A)+SUM(2:9)+Otra!A5", "'Hoja 1'!A12*A3"] {
            let mut uno = f.to_string();
            for &p in pos.iter().rev() {
                uno = fila(&uno, p, 1);
            }
            let junto = corregir(f, true, "Hoja 1", &Op::Filas(pos.clone())).unwrap_or_else(|| f.into());
            assert_eq!(junto, uno, "{f}");
        }
        assert_eq!(tras_filas(&pos, 0), 0);
        assert_eq!((tras_filas(&pos, 2), tras_filas(&pos, 3)), (3, 6));
    }
}
