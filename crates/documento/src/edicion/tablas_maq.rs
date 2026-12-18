//! More table changes: rows and columns before, merging and splitting cells, cell and row
//! properties, sorting rows, and turning text into a table and back.
use super::*;

/// Borders for the chosen cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BordesCelda {
    Todos,
    Exterior,
    Ninguno,
}
/// What changes in the chosen cells; `None` leaves it as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PropCeldas {
    /// Shading; `Some(None)` takes it away.
    pub sombreado: Option<Option<u32>>,
    pub vertical: Option<Vertical>,
    pub bordes: Option<BordesCelda>,
    /// Repeat the row at the top of each page.
    pub cabecera: Option<bool>,
    /// The row is not split between pages.
    pub no_partir: Option<bool>,
}

const ORDEN_TCPR: &[&str] = &["cnfStyle", "tcW", "gridSpan", "hMerge", "vMerge", "tcBorders", "shd", "noWrap", "tcMar", "textDirection", "tcFitText", "vAlign", "hideMark"];
const ORDEN_TRPR: &[&str] = &["cnfStyle", "divId", "gridBefore", "gridAfter", "wBefore", "wAfter", "cantSplit", "trHeight", "tblHeader", "tblCellSpacing", "jc", "hidden"];

/// Where a paragraph is in its table: the table, the row among the table's children and the
/// cell among the row's cells.
struct EnTabla {
    padre: u32,
    i: usize,
    tabla: Elem,
    fila: usize,
    celda: usize,
}
fn celdas(f: &Elem) -> impl Iterator<Item = &Elem> {
    f.elems().filter(|x| x.es("tc"))
}
fn filas(t: &Elem) -> impl Iterator<Item = (usize, &Elem)> {
    t.hijos.iter().enumerate().filter_map(|(i, h)| if let Hijo::E(x) = h { x.es("tr").then_some((i, x)) } else { None })
}
fn span(c: &Elem) -> usize {
    c.hijo("tcPr").and_then(|p| p.hijo("gridSpan")).and_then(|g| g.atr("val")).and_then(|v| v.parse().ok()).unwrap_or(1).clamp(1, 64)
}
fn vmerge(c: &Elem) -> Option<bool> {
    c.hijo("tcPr").and_then(|p| p.hijo("vMerge")).map(|m| m.atr("val").as_deref() == Some("restart"))
}
/// Text of a cell or a row, for sorting.
fn texto_de(e: &Elem) -> String {
    let mut s = String::new();
    e.recorrer(&mut |x| {
        if x.es("t") {
            s.push_str(&x.texto())
        }
    });
    s
}

impl Editor {
    fn en_tabla_de(&self, p: u32) -> R<EnTabla> {
        let fuera = "el cursor no está en una tabla";
        let r = self.raiz(p);
        let c = r.camino(p).ok_or(fuera)?;
        let sube = |n: &str, c: &[usize]| (0..c.len()).rev().find(|k| r.en(&c[..*k]).is_some_and(|x| x.es(n)));
        let kf = sube("tr", &c).ok_or(fuera)?;
        let kc = sube("tc", &c).ok_or(fuera)?;
        let kt = sube("tbl", &c[..kf]).ok_or(fuera)?;
        if kf != kt + 1 || kc != kf + 1 {
            return Err("esta tabla tiene una estructura que no se puede cambiar aquí".into());
        }
        Ok(EnTabla { padre: r.en(&c[..kt - 1]).ok_or(fuera)?.id, i: c[kt - 1], tabla: r.en(&c[..kt]).ok_or(fuera)?.clone(), fila: c[kt], celda: r.en(&c[..kf]).ok_or(fuera)?.hijos[..c[kf]].iter().filter(|h| matches!(h, Hijo::E(x) if x.es("tc"))).count() })
    }
    /// A cell like this one, empty.
    fn celda_vacia(&mut self, tc: &Elem) -> Elem {
        let mut n = self.arbol.copia(tc);
        let pp = n.hijo("p").and_then(|p| p.hijo("pPr")).cloned();
        n.hijos.retain(|h| matches!(h, Hijo::E(x) if x.es("tcPr")));
        if let Some(p) = n.hijo_mut("tcPr") {
            p.quitar("vMerge");
        }
        let mut p = self.e("p", &[]);
        p.hijos.extend(pp.map(Hijo::E));
        n.hijos.push(Hijo::E(p));
        n
    }
    fn tcpr_mut<'a>(&mut self, c: &'a mut Elem) -> &'a mut Elem {
        if c.hijo("tcPr").is_none() {
            let p = self.e("tcPr", &[]);
            c.hijos.insert(0, Hijo::E(p));
        }
        c.hijo_mut("tcPr").expect("recién puesto")
    }
    fn poner_en(&mut self, padre: &mut Elem, n: &str, attrs: &[(&str, &str)], orden: &[&str]) {
        padre.quitar(n);
        let x = self.e(n, attrs);
        insertar(padre, x, orden);
    }

    /// Whether the row of the cursor repeats as a header and whether it may not be split.
    pub fn fila_tabla(&self, p: u32) -> Option<(bool, bool)> {
        let t = self.en_tabla_de(p).ok()?;
        let Hijo::E(f) = t.tabla.hijos.get(t.fila)? else { return None };
        let pr = f.hijo("trPr");
        Some((pr.is_some_and(|x| x.hijo("tblHeader").is_some()), pr.is_some_and(|x| x.hijo("cantSplit").is_some())))
    }
    /// Position of the cursor's cell in its row.
    pub fn columna_de(&self, p: u32) -> Option<usize> {
        self.en_tabla_de(p).ok().map(|t| t.celda)
    }
    /// Text of the cells of the first row, to name the columns.
    pub fn columnas_tabla(&self, p: u32) -> Vec<String> {
        let Ok(t) = self.en_tabla_de(p) else { return vec![] };
        let v = filas(&t.tabla).next().map(|(_, f)| celdas(f).map(|c| texto_de(c).chars().take(40).collect()).collect()).unwrap_or_default();
        v
    }
    /// Row above or column to the left of the cursor.
    pub fn tabla_antes(&mut self, cur: Sitio, columna: bool) -> R<Seleccion> {
        let t = self.en_tabla_de(cur.p)?;
        self.paso((cur, cur), false, |e| {
            let EnTabla { padre, i, mut tabla, fila, celda } = t;
            let mut destino = None;
            if columna {
                let simple = filas(&tabla).all(|(_, f)| celdas(f).all(|c| span(c) == 1) && f.hijo("trPr").is_none_or(|p| p.hijo("gridBefore").is_none() && p.hijo("gridAfter").is_none()));
                if !simple || tabla.elems().any(|x| x.es("sdt")) {
                    return Err("la tabla tiene celdas combinadas: sus columnas no se cambian aquí".into());
                }
                for f in tabla.elems_mut().filter(|x| x.es("tr") || x.es("tblGrid")) {
                    let que = if f.es("tr") { "tc" } else { "gridCol" };
                    let Some(j) = f.hijos.iter().enumerate().filter(|(_, h)| matches!(h, Hijo::E(x) if x.es(que))).map(|x| x.0).nth(celda) else { continue };
                    if let Hijo::E(x) = f.hijos[j].clone() {
                        let x = if que == "tc" { e.celda_vacia(&x) } else { e.arbol.copia(&x) };
                        if que == "tc" && destino.is_none() {
                            destino = x.hijo("p").map(|p| p.id);
                        }
                        f.hijos.insert(j, Hijo::E(x));
                    }
                }
            } else if let Hijo::E(f) = tabla.hijos[fila].clone() {
                let mut n = e.arbol.copia(&f);
                n.quitar_atr("paraId");
                n.quitar_atr("textId");
                let v: Vec<Elem> = celdas(&n).cloned().collect();
                n.hijos.retain(|h| matches!(h, Hijo::E(x) if x.es("trPr") || x.es("tblPrEx")));
                for c in &v {
                    let c = e.celda_vacia(c);
                    destino = destino.or(c.hijo("p").map(|p| p.id));
                    n.hijos.push(Hijo::E(c));
                }
                // The merges that went through the old row start in the new one.
                if let Hijo::E(f) = &mut tabla.hijos[fila] {
                    let pre = e.pre.clone();
                    for (c, nueva) in f.elems_mut().filter(|x| x.es("tc")).zip(n.elems_mut().filter(|x| x.es("tc"))) {
                        if vmerge(c) == Some(true) {
                            if let Some(m) = c.hijo_mut("tcPr").and_then(|p| p.hijo_mut("vMerge")) {
                                m.quitar_atr(&format!("{pre}:val"));
                            }
                            let m = e.e("vMerge", &[("val", "restart")]);
                            let p = e.tcpr_mut(nueva);
                            insertar(p, m, ORDEN_TCPR);
                        }
                    }
                }
                tabla.hijos.insert(fila, Hijo::E(n));
            }
            e.sust(padre, i, 1, vec![Hijo::E(tabla)]);
            e.cerca(cur, destino)
        })
    }

    /// Cells between two places of the same table: rows (children of the table) and range of
    /// cells, by their position in the row.
    fn rango_celdas(&self, sel: Seleccion) -> R<(EnTabla, Vec<usize>, usize, usize)> {
        let (a, b) = self.ordenada(sel);
        let ta = self.en_tabla_de(a.p)?;
        let tb = self.en_tabla_de(b.p)?;
        if ta.tabla.id != tb.tabla.id {
            return Err("elige celdas de una misma tabla".into());
        }
        let (f0, f1) = (ta.fila.min(tb.fila), ta.fila.max(tb.fila));
        let (c0, c1) = (ta.celda.min(tb.celda), ta.celda.max(tb.celda));
        let fs = filas(&ta.tabla).map(|x| x.0).filter(|i| (f0..=f1).contains(i)).collect();
        Ok((ta, fs, c0, c1))
    }
    /// Shading, vertical alignment and borders of the chosen cells, and whether their rows
    /// repeat as headers and may be split.
    pub fn propiedades_celdas(&mut self, sel: Seleccion, p: &PropCeldas) -> R<Seleccion> {
        let (t, fs, c0, c1) = self.rango_celdas(sel)?;
        let p = p.clone();
        self.paso(sel, false, |e| {
            let EnTabla { padre, i, mut tabla, .. } = t;
            let (primera, ultima) = (fs.first().copied().unwrap_or(0), fs.last().copied().unwrap_or(0));
            for &k in &fs {
                let Hijo::E(f) = &mut tabla.hijos[k] else { continue };
                for v in [(p.cabecera, "tblHeader"), (p.no_partir, "cantSplit")] {
                    let (Some(si), n) = v else { continue };
                    if f.hijo("trPr").is_none() {
                        let x = e.e("trPr", &[]);
                        let j = f.hijos.iter().position(|h| matches!(h, Hijo::E(x) if x.es("tc"))).unwrap_or(f.hijos.len());
                        f.hijos.insert(j, Hijo::E(x));
                    }
                    let tr = f.hijo_mut("trPr").expect("recién puesto");
                    if si {
                        e.poner_en(tr, n, &[], ORDEN_TRPR);
                    } else {
                        tr.quitar(n);
                    }
                }
                let cs: Vec<usize> = f.hijos.iter().enumerate().filter(|(_, h)| matches!(h, Hijo::E(x) if x.es("tc"))).map(|x| x.0).collect();
                for (j, &h) in cs.iter().enumerate().filter(|(j, _)| (c0..=c1).contains(j)) {
                    let Hijo::E(c) = &mut f.hijos[h] else { continue };
                    let pr = e.tcpr_mut(c);
                    if let Some(s) = p.sombreado {
                        match s {
                            Some(color) => e.poner_en(pr, "shd", &[("val", "clear"), ("color", "auto"), ("fill", &format!("{color:06X}"))], ORDEN_TCPR),
                            None => {
                                pr.quitar("shd");
                            }
                        }
                    }
                    if let Some(v) = p.vertical {
                        let val = match v {
                            Vertical::Arriba => "top",
                            Vertical::Centro => "center",
                            Vertical::Abajo => "bottom",
                        };
                        e.poner_en(pr, "vAlign", &[("val", val)], ORDEN_TCPR);
                    }
                    if let Some(b) = p.bordes {
                        pr.quitar("tcBorders");
                        let mut x = e.e("tcBorders", &[]);
                        for (lado, fuera) in [("top", k == primera), ("left", j == c0), ("bottom", k == ultima), ("right", j == c1)] {
                            let linea = match b {
                                BordesCelda::Todos => true,
                                BordesCelda::Exterior => fuera,
                                BordesCelda::Ninguno => false,
                            };
                            let l = if linea { e.e(lado, &[("val", "single"), ("sz", "4"), ("space", "0"), ("color", "000000")]) } else { e.e(lado, &[("val", "nil")]) };
                            x.hijos.push(Hijo::E(l));
                        }
                        // Exterior only touches the outside of the cells in the middle.
                        if b == BordesCelda::Exterior {
                            x.hijos.retain(|h| !matches!(h, Hijo::E(l) if l.atr("val").as_deref() == Some("nil")));
                        }
                        insertar(pr, x, ORDEN_TCPR);
                    }
                }
            }
            e.sust(padre, i, 1, vec![Hijo::E(tabla)]);
            Ok(sel)
        })
    }
    /// Merges the chosen cells of one row or of one column.
    pub fn combinar_celdas(&mut self, sel: Seleccion) -> R<Seleccion> {
        let (t, fs, c0, c1) = self.rango_celdas(sel)?;
        if fs.len() > 1 && c0 != c1 || fs.len() == 1 && c0 == c1 {
            return Err("elige varias celdas de una misma fila o de una misma columna".into());
        }
        self.paso(sel, false, |e| {
            let EnTabla { padre, i, mut tabla, .. } = t;
            let mut destino = None;
            if fs.len() == 1 {
                let Hijo::E(f) = &mut tabla.hijos[fs[0]] else { return Err("fila no válida".into()) };
                let cs: Vec<usize> = f.hijos.iter().enumerate().filter(|(_, h)| matches!(h, Hijo::E(x) if x.es("tc"))).map(|x| x.0).collect();
                let quitar: Vec<usize> = cs[c0 + 1..=c1.min(cs.len() - 1)].to_vec();
                let mut total = 0;
                let mut contenido = vec![];
                for &h in &cs[c0..=c1.min(cs.len() - 1)] {
                    if let Hijo::E(c) = &f.hijos[h] {
                        total += span(c);
                        if h != cs[c0] && !texto_de(c).trim().is_empty() {
                            contenido.extend(c.hijos.iter().filter(|x| !matches!(x, Hijo::E(y) if y.es("tcPr"))).cloned());
                        }
                    }
                }
                for h in quitar.iter().rev() {
                    f.hijos.remove(*h);
                }
                let Hijo::E(c) = &mut f.hijos[cs[c0]] else { return Err("celda no válida".into()) };
                c.hijos.extend(contenido);
                destino = c.hijo("p").map(|p| p.id);
                let pr = e.tcpr_mut(c);
                pr.quitar("tcW");
                e.poner_en(pr, "gridSpan", &[("val", &total.to_string())], ORDEN_TCPR);
            } else {
                let mut contenido = vec![];
                for (n, &k) in fs.iter().enumerate() {
                    let Hijo::E(f) = &mut tabla.hijos[k] else { continue };
                    let Some(h) = f.hijos.iter().enumerate().filter(|(_, h)| matches!(h, Hijo::E(x) if x.es("tc"))).map(|x| x.0).nth(c0) else { return Err("las filas no tienen esa celda".into()) };
                    let Hijo::E(c) = &mut f.hijos[h] else { continue };
                    if n > 0 {
                        if !texto_de(c).trim().is_empty() {
                            contenido.extend(c.hijos.iter().filter(|x| !matches!(x, Hijo::E(y) if y.es("tcPr"))).cloned());
                            let pp = c.hijo("p").and_then(|p| p.hijo("pPr")).cloned();
                            c.hijos.retain(|x| matches!(x, Hijo::E(y) if y.es("tcPr")));
                            let mut p = e.e("p", &[]);
                            p.hijos.extend(pp.map(Hijo::E));
                            c.hijos.push(Hijo::E(p));
                        }
                        let pr = e.tcpr_mut(c);
                        e.poner_en(pr, "vMerge", &[], ORDEN_TCPR);
                    } else {
                        destino = c.hijo("p").map(|p| p.id);
                        let pr = e.tcpr_mut(c);
                        e.poner_en(pr, "vMerge", &[("val", "restart")], ORDEN_TCPR);
                    }
                }
                if let Some(Hijo::E(f)) = tabla.hijos.get_mut(fs[0]) {
                    if let Some(c) = f.elems_mut().filter(|x| x.es("tc")).nth(c0) {
                        c.hijos.extend(contenido);
                    }
                }
            }
            e.sust(padre, i, 1, vec![Hijo::E(tabla)]);
            e.cerca(sel.0, destino)
        })
    }
    /// Undoes a merge: the cell goes back to one column and one row.
    pub fn dividir_celda(&mut self, cur: Sitio) -> R<Seleccion> {
        let t = self.en_tabla_de(cur.p)?;
        self.paso((cur, cur), false, |e| {
            let EnTabla { padre, i, mut tabla, fila, celda } = t;
            let Hijo::E(f) = &tabla.hijos[fila] else { return Err("fila no válida".into()) };
            let c = celdas(f).nth(celda).ok_or("celda no válida")?.clone();
            let n = span(&c);
            if n > 1 {
                let Hijo::E(f) = &mut tabla.hijos[fila] else { return Err("fila no válida".into()) };
                let h = f.hijos.iter().enumerate().filter(|(_, h)| matches!(h, Hijo::E(x) if x.es("tc"))).map(|x| x.0).nth(celda).ok_or("celda no válida")?;
                let mut nuevas = vec![];
                for _ in 1..n {
                    let mut v = e.celda_vacia(&c);
                    if let Some(p) = v.hijo_mut("tcPr") {
                        p.quitar("gridSpan");
                    }
                    nuevas.push(Hijo::E(v));
                }
                if let Hijo::E(x) = &mut f.hijos[h] {
                    if let Some(p) = x.hijo_mut("tcPr") {
                        p.quitar("gridSpan");
                    }
                }
                f.hijos.splice(h + 1..h + 1, nuevas);
            } else if vmerge(&c).is_some() {
                // From the first cell of the merge down, while they continue it.
                let ks: Vec<usize> = filas(&tabla).map(|x| x.0).collect();
                let desde = ks.iter().position(|k| *k == fila).unwrap_or(0);
                let sigue = |k: usize| matches!(&tabla.hijos[k], Hijo::E(f) if celdas(f).nth(celda).is_some_and(|x| vmerge(x) == Some(false)));
                let mut ini = desde;
                while ini > 0 && sigue(ks[ini]) {
                    ini -= 1;
                }
                for (n, &k) in ks.iter().enumerate().skip(ini) {
                    let Hijo::E(f) = &mut tabla.hijos[k] else { continue };
                    let Some(x) = f.elems_mut().filter(|x| x.es("tc")).nth(celda) else { break };
                    let m = vmerge(x);
                    if n > ini && m != Some(false) {
                        break;
                    }
                    if let Some(p) = x.hijo_mut("tcPr") {
                        p.quitar("vMerge");
                    }
                }
            } else {
                return Err("esa celda no está combinada".into());
            }
            e.sust(padre, i, 1, vec![Hijo::E(tabla)]);
            Ok((cur, cur))
        })
    }
    /// New widths of the grid columns, in points: the grid, the cells and the table follow.
    pub fn anchos_columnas(&mut self, cur: Sitio, anchos: &[f32]) -> R<Seleccion> {
        let t = self.en_tabla_de(cur.p)?;
        if anchos.is_empty() || anchos.len() > 63 || anchos.iter().any(|w| !w.is_finite() || *w < 1.) {
            return Err("anchos no válidos".into());
        }
        let tw: Vec<i64> = anchos.iter().map(|w| (w * 20.).round() as i64).collect();
        self.paso((cur, cur), false, |e| {
            let EnTabla { padre, i, mut tabla, .. } = t;
            let mut g = e.e("tblGrid", &[]);
            for w in &tw {
                g.hijos.push(Hijo::E(e.e("gridCol", &[("w", &w.to_string())])));
            }
            match tabla.hijos.iter().position(|h| matches!(h, Hijo::E(x) if x.es("tblGrid"))) {
                Some(k) => tabla.hijos[k] = Hijo::E(g),
                None => {
                    let k = tabla.hijos.iter().position(|h| matches!(h, Hijo::E(x) if x.es("tblPr"))).map_or(0, |k| k + 1);
                    tabla.hijos.insert(k, Hijo::E(g));
                }
            }
            let total: i64 = tw.iter().sum();
            let pre = e.pre.clone();
            if let Some(w) = tabla.hijo_mut("tblPr").and_then(|p| p.hijo_mut("tblW")) {
                if w.atr("type").as_deref() == Some("dxa") {
                    w.poner_atr(&format!("{pre}:w"), &total.to_string());
                }
            }
            for f in tabla.elems_mut().filter(|x| x.es("tr")) {
                let antes = f.hijo("trPr").and_then(|p| p.hijo("gridBefore")).and_then(|g| g.atr("val")).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
                let mut c = antes;
                for x in f.elems_mut().filter(|x| x.es("tc")) {
                    let n = span(x);
                    let w: i64 = tw.iter().skip(c).take(n).sum();
                    c += n;
                    let pr = e.tcpr_mut(x);
                    e.poner_en(pr, "tcW", &[("w", &w.to_string()), ("type", "dxa")], ORDEN_TCPR);
                }
            }
            e.sust(padre, i, 1, vec![Hijo::E(tabla)]);
            Ok((cur, cur))
        })
    }
    /// Sorts the rows by the text of a column (numbers as numbers). Header rows stay on top.
    pub fn ordenar_tabla(&mut self, cur: Sitio, columna: usize, descendente: bool, cabecera: bool) -> R<Seleccion> {
        let t = self.en_tabla_de(cur.p)?;
        if t.tabla.elems().filter(|x| x.es("tr")).any(|f| celdas(f).any(|c| vmerge(c).is_some())) {
            return Err("la tabla tiene celdas combinadas en vertical: no se puede ordenar".into());
        }
        self.paso((cur, cur), false, |e| {
            let EnTabla { padre, i, mut tabla, .. } = t;
            let ks: Vec<usize> = filas(&tabla).map(|x| x.0).collect();
            let fija = |f: &Elem| f.hijo("trPr").is_some_and(|p| p.hijo("tblHeader").is_some());
            let mut n = ks.iter().take_while(|k| matches!(&tabla.hijos[**k], Hijo::E(f) if fija(f))).count();
            if cabecera {
                n = n.max(1);
            }
            let clave = |f: &Elem| celdas(f).nth(columna).map(texto_de).unwrap_or_default().trim().to_lowercase();
            let mut v: Vec<(String, Hijo)> = ks[n.min(ks.len())..].iter().map(|k| match &tabla.hijos[*k] {
                Hijo::E(f) => (clave(f), tabla.hijos[*k].clone()),
                h => (String::new(), h.clone()),
            }).collect();
            let num = |s: &str| s.replace('.', "").replace(',', ".").parse::<f64>().ok();
            v.sort_by(|a, b| {
                let o = match (num(&a.0), num(&b.0)) {
                    (Some(x), Some(y)) => x.total_cmp(&y),
                    _ => a.0.cmp(&b.0),
                };
                if descendente { o.reverse() } else { o }
            });
            for (k, (_, h)) in ks[n.min(ks.len())..].iter().zip(v) {
                tabla.hijos[*k] = h;
            }
            e.sust(padre, i, 1, vec![Hijo::E(tabla)]);
            Ok((cur, cur))
        })
    }
    /// The table becomes paragraphs, one per row, with tabs between the cells.
    pub fn tabla_a_texto(&mut self, cur: Sitio) -> R<Seleccion> {
        let t = self.en_tabla_de(cur.p)?;
        self.paso((cur, cur), false, |e| {
            let EnTabla { padre, i, tabla, .. } = t;
            let mut v = vec![];
            let mut destino = None;
            for (_, f) in filas(&tabla) {
                let mut p = e.e("p", &[]);
                let mut ppr = None;
                for (j, c) in celdas(f).enumerate() {
                    if j > 0 {
                        let mut r = e.e("r", &[]);
                        r.hijos.push(Hijo::E(e.e("tab", &[])));
                        p.hijos.push(Hijo::E(r));
                    }
                    for (k, q) in c.elems().filter(|x| x.es("p")).enumerate() {
                        if ppr.is_none() {
                            ppr = q.hijo("pPr").cloned();
                        }
                        if k > 0 {
                            let mut r = e.e("r", &[]);
                            let mut w = e.e("t", &[]);
                            w.hijos.push(Hijo::T(" ".into()));
                            w.poner_atr("xml:space", "preserve");
                            r.hijos.push(Hijo::E(w));
                            p.hijos.push(Hijo::E(r));
                        }
                        p.hijos.extend(q.hijos.iter().filter(|h| !matches!(h, Hijo::E(x) if x.es("pPr"))).map(|h| match h {
                            Hijo::E(x) => Hijo::E(e.arbol.copia(x)),
                            o => o.clone(),
                        }));
                    }
                }
                if let Some(x) = ppr {
                    let x = e.arbol.copia(&x);
                    p.hijos.insert(0, Hijo::E(x));
                }
                destino = destino.or(Some(p.id));
                v.push(Hijo::E(p));
            }
            e.sust(padre, i, 1, v);
            e.cerca(cur, destino)
        })
    }
    /// Chosen paragraphs of the body become a table; the tabs separate the cells.
    pub fn texto_a_tabla(&mut self, sel: Seleccion) -> R<Seleccion> {
        let (a, b) = self.ordenada(sel);
        let cuerpo = self.arbol.raiz.hijo("body").ok_or("el documento no tiene cuerpo")?;
        let pos = |p: u32| cuerpo.hijos.iter().position(|h| matches!(h, Hijo::E(x) if x.id == p));
        let (Some(i0), Some(i1)) = (pos(a.p), pos(b.p)) else { return Err("solo se convierten párrafos del cuerpo, fuera de las tablas".into()) };
        let ps: Vec<Elem> = cuerpo.hijos[i0..=i1].iter().filter_map(|h| if let Hijo::E(x) = h { Some(x.clone()) } else { None }).collect();
        if ps.iter().any(|x| !x.es("p") || x.hijo("pPr").is_some_and(|q| q.hijo("sectPr").is_some())) {
            return Err("en lo elegido hay algo que no es un párrafo de texto".into());
        }
        // Each paragraph, cut at its tabs.
        let partes: Vec<Vec<Vec<Hijo>>> = ps.iter().map(cortar_en_tabs).collect();
        let n = partes.iter().map(Vec::len).max().unwrap_or(1).clamp(1, 63);
        let s = &self.doc.secciones[self.seccion_de(a.p).min(self.doc.secciones.len().saturating_sub(1))];
        let util = (s.ancho - s.margen[1] - s.margen[3]).max(72.);
        let ancho = ((util / n as f32) * 20.) as i64;
        let id = cuerpo.id;
        self.paso(sel, false, |e| {
            let mut t = e.e("tbl", &[]);
            let mut pr = e.e("tblPr", &[]);
            pr.hijos.push(Hijo::E(e.e("tblW", &[("w", "0"), ("type", "auto")])));
            let mut bordes = e.e("tblBorders", &[]);
            for l in ["top", "left", "bottom", "right", "insideH", "insideV"] {
                bordes.hijos.push(Hijo::E(e.e(l, &[("val", "single"), ("sz", "4"), ("space", "0"), ("color", "000000")])));
            }
            pr.hijos.push(Hijo::E(bordes));
            pr.hijos.push(Hijo::E(e.e("tblLook", &[("val", "04A0")])));
            t.hijos.push(Hijo::E(pr));
            let mut g = e.e("tblGrid", &[]);
            for _ in 0..n {
                g.hijos.push(Hijo::E(e.e("gridCol", &[("w", &ancho.to_string())])));
            }
            t.hijos.push(Hijo::E(g));
            let mut destino = None;
            for (p, celdas) in ps.iter().zip(partes) {
                let mut f = e.e("tr", &[]);
                let ppr = p.hijo("pPr").cloned();
                for k in 0..n {
                    let mut c = e.e("tc", &[]);
                    let mut cp = e.e("tcPr", &[]);
                    cp.hijos.push(Hijo::E(e.e("tcW", &[("w", &ancho.to_string()), ("type", "dxa")])));
                    c.hijos.push(Hijo::E(cp));
                    let mut q = e.e("p", &[]);
                    if let Some(x) = &ppr {
                        q.hijos.push(Hijo::E(e.arbol.copia(x)));
                    }
                    for h in celdas.get(k).into_iter().flatten() {
                        q.hijos.push(match h {
                            Hijo::E(x) => Hijo::E(e.arbol.copia(x)),
                            o => o.clone(),
                        });
                    }
                    destino = destino.or(Some(q.id));
                    c.hijos.push(Hijo::E(q));
                    f.hijos.push(Hijo::E(c));
                }
                t.hijos.push(Hijo::E(f));
            }
            // Word needs a paragraph after a table at the end.
            let mut v = vec![Hijo::E(t)];
            let ultimo = e.arbol.raiz.hijo("body").is_some_and(|c| c.hijos[i1 + 1..].iter().all(|h| !matches!(h, Hijo::E(x) if x.es("p") || x.es("tbl"))));
            if ultimo {
                v.push(Hijo::E(e.e("p", &[])));
            }
            e.sust(id, i0, i1 - i0 + 1, v);
            e.cerca(a, destino)
        })
    }
}

/// The content of a paragraph cut at its tabs: runs before the first, between them and after.
fn cortar_en_tabs(p: &Elem) -> Vec<Vec<Hijo>> {
    let mut v: Vec<Vec<Hijo>> = vec![vec![]];
    for h in &p.hijos {
        match h {
            Hijo::E(x) if x.es("pPr") => {}
            Hijo::E(r) if r.es("r") && r.elems().any(|y| y.es("tab")) => {
                let rpr = r.hijo("rPr").cloned();
                let nueva = |hijos: Vec<Hijo>| {
                    let mut n = r.sin_hijos();
                    n.hijos.extend(rpr.clone().map(Hijo::E));
                    n.hijos.extend(hijos);
                    n
                };
                let mut actual = vec![];
                for y in &r.hijos {
                    match y {
                        Hijo::E(z) if z.es("rPr") => {}
                        Hijo::E(z) if z.es("tab") => {
                            if !actual.is_empty() {
                                v.last_mut().expect("hay una").push(Hijo::E(nueva(std::mem::take(&mut actual))));
                            }
                            v.push(vec![]);
                        }
                        o => actual.push(o.clone()),
                    }
                }
                if !actual.is_empty() {
                    v.last_mut().expect("hay una").push(Hijo::E(nueva(actual)));
                }
            }
            o => v.last_mut().expect("hay una").push(o.clone()),
        }
    }
    v
}
