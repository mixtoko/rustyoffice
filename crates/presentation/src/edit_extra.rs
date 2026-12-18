//! More editing on the slide trees: rotation, groups, layouts, table rows and columns, and
//! finding text. Kept apart from `edicion` so each change stays small and on its own.
use super::*;
use crate::escritura;

/// Text found in the slides: where it is and the bytes it covers in its paragraph.
#[derive(Clone, Debug, PartialEq)]
pub struct Hallazgo {
    pub diapo: usize,
    /// Top-level shape (a table's frame for text in a cell).
    pub forma: u32,
    pub cuerpo: u32,
    pub desde: PosT,
    pub hasta: PosT,
}

/// At most this many results, so a huge presentation stays responsive.
const MAX_HALLAZGOS: usize = 10_000;

fn num(e: Option<&Elem>, k: &str) -> f32 {
    e.and_then(|e| e.atr(k)).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).map_or(0., |v| (v / EMU as f64) as f32)
}
fn xfrm_mut(s: &mut Elem) -> Option<&mut Elem> {
    match s.local() {
        "graphicFrame" => s.hijo_mut("xfrm"),
        "grpSp" => s.hijo_mut("grpSpPr")?.hijo_mut("xfrm"),
        _ => s.hijo_mut("spPr")?.hijo_mut("xfrm"),
    }
}
fn poner_rot(xf: &mut Elem, grados: f32) {
    let g = grados.rem_euclid(360.);
    let r = (g as f64 * 60_000.).round() as i64 % 21_600_000;
    if r == 0 {
        xf.quitar_atr("rot");
    } else {
        xf.poner_atr("rot", &r.to_string());
    }
}
/// Byte ranges of `aguja` in `pajar`.
#[cfg(test)]
fn coincidencias(pajar: &str, aguja: &str, mayus: bool) -> Vec<(usize, usize)> {
    busqueda::Patron::nuevo(aguja, busqueda::Opciones { mayusculas: mayus, ..Default::default() }).map(|p| p.hallar(pajar)).unwrap_or_default()
}
/// Placeholders that play the same part in different layouts.
fn familia(t: &str) -> &str {
    match t {
        "title" | "ctrTitle" => "title",
        "body" | "obj" | "subTitle" => "body",
        t => t,
    }
}
/// The tables of these edits: merged cells would need much more care.
fn sin_combinar(tbl: &Elem) -> R<()> {
    let mut combinada = false;
    tbl.recorrer(&mut |e| {
        if e.es("tc") && ["gridSpan", "rowSpan", "hMerge", "vMerge"].iter().any(|k| e.atr(k).is_some_and(|v| v != "1" && v != "0" && v != "false")) {
            combinada = true;
        }
    });
    if combinada {
        return Err("esta tabla tiene celdas combinadas y aún no se pueden añadir ni quitar filas o columnas".into());
    }
    Ok(())
}
/// A copy of a cell with its text emptied, keeping the paragraph and letter formats.
fn celda_vacia(a: &mut Arbol, tc: &Elem) -> Elem {
    let mut c = a.copia(tc);
    if let Some(tx) = c.hijo_mut("txBody") {
        let mut primero = true;
        tx.hijos.retain_mut(|h| match h {
            Hijo::E(p) if p.es("p") => {
                let queda = std::mem::replace(&mut primero, false);
                if queda {
                    p.hijos.retain(|x| matches!(x, Hijo::E(e) if e.es("pPr") || e.es("endParaRPr")));
                }
                queda
            }
            _ => true,
        });
    }
    c
}
fn tabla_mut(f: &mut Elem) -> Option<&mut Elem> {
    f.hijo_mut("graphic")?.hijo_mut("graphicData")?.hijo_mut("tbl")
}

impl Editor {
    /// Turns shapes to an angle in degrees, clockwise. `formas`: id, box (for shapes that
    /// inherit their place) and angle.
    pub fn girar_formas(&mut self, i: usize, formas: &[(u32, [f32; 4], f32)]) -> R<()> {
        if formas.iter().any(|f| !f.2.is_finite()) {
            return Err("ese giro no vale".into());
        }
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let pa = prefijo(&mut x.0.raiz, A, "a");
            for (id, caja, g) in formas {
                let mut f = Self::forma_mut(&mut x.0, *id)?.clone();
                if !matches!(f.local(), "sp" | "cxnSp" | "pic" | "grpSp") {
                    return Err("esta forma no se puede girar".into());
                }
                if xfrm_de(&f).is_none() {
                    poner_xfrm(&mut x.0, &mut f, *caja, &pa);
                }
                if let Some(xf) = xfrm_mut(&mut f) {
                    poner_rot(xf, *g);
                }
                *Self::forma_mut(&mut x.0, *id)? = f;
            }
            // Connectors glued to what turned follow its sites.
            trazo::reconectar(&mut x.0);
            Ok(())
        })
    }
    /// Another layout for a slide: what has content stays; empty placeholders the new layout
    /// does not have go, and those it has that are missing are added empty.
    pub fn cambiar_diseno(&mut self, i: usize, k: usize) -> R<()> {
        let d = self.disenos.get(k).cloned().ok_or("no existe ese diseño")?;
        let parte = self.estado.diapos.get(i).ok_or("no existe esa diapositiva")?.parte.clone();
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let dir = dir_de(&parte);
            let mut hecho = false;
            for r in x.1.raiz.elems_mut() {
                if r.atr("Type").is_some_and(|t| t.ends_with("/slideLayout")) {
                    r.poner_atr("Target", &relativa(dir, &d.parte));
                    hecho = true;
                }
            }
            if !hecho {
                anadir_rel(&mut x.1, dir, "slideLayout", &d.parte, false);
            }
            let pa = prefijo(&mut x.0.raiz, A, "a");
            let pp = x.0.raiz.prefijo().to_string();
            let t = arbol_de(&x.0.raiz).ok_or("diapositiva sin formas")?;
            // id, type, index and whether it holds anything.
            let tiene: Vec<(u32, String, Option<String>, bool)> = t
                .elems()
                .filter_map(|f| {
                    let (tp, idx) = marcador_de(f)?;
                    let mut s = String::new();
                    texto_de(f, &mut s);
                    let lleno = !s.trim().is_empty() || !f.es("sp");
                    Some((f.id, tp, idx, lleno))
                })
                .filter(|m| !matches!(m.1.as_str(), "dt" | "ftr" | "sldNum" | "hdr"))
                .collect();
            let mut usados = vec![];
            let mut cambios = vec![];
            let mut nuevos = vec![];
            for (tp, idx) in &d.marcadores {
                let par = tiene.iter().find(|m| !usados.contains(&m.0) && m.2.is_some() && m.2 == *idx && familia(&m.1) == familia(tp)).or_else(|| tiene.iter().find(|m| !usados.contains(&m.0) && familia(&m.1) == familia(tp)));
                match par {
                    Some(m) => {
                        usados.push(m.0);
                        cambios.push((m.0, tp.clone(), idx.clone()));
                    }
                    None => nuevos.push((tp.clone(), idx.clone())),
                }
            }
            let fuera: Vec<u32> = tiene.iter().filter(|m| !usados.contains(&m.0) && !m.3).map(|m| m.0).collect();
            for (id, tp, idx) in cambios {
                let f = Self::forma_mut(&mut x.0, id)?;
                f.recorrer_mut(&mut |el| {
                    if el.es("ph") {
                        if tp == "obj" {
                            el.quitar_atr("type");
                        } else {
                            el.poner_atr("type", &tp);
                        }
                        match &idx {
                            Some(v) => el.poner_atr("idx", v),
                            None => el.quitar_atr("idx"),
                        }
                    }
                });
            }
            let t = arbol_mut(&mut x.0.raiz).ok_or("diapositiva sin formas")?;
            t.hijos.retain(|h| !matches!(h, Hijo::E(f) if fuera.contains(&f.id)));
            let mut n = siguiente_cnv(&x.0.raiz);
            for (tp, idx) in nuevos {
                let nombre = match tp.as_str() {
                    "title" | "ctrTitle" => "Título",
                    "subTitle" => "Subtítulo",
                    "pic" => "Imagen",
                    _ => "Contenido",
                };
                let idx = idx.map_or(String::new(), |i| format!(" idx=\"{i}\""));
                let tipo = if tp == "obj" { String::new() } else { format!(" type=\"{tp}\"") };
                let cuerpo = if matches!(tp.as_str(), "pic" | "chart" | "tbl" | "dgm" | "media" | "clipArt") { String::new() } else { format!("<{pp}:txBody><{pa}:bodyPr/><{pa}:lstStyle/><{pa}:p><{pa}:endParaRPr lang=\"es-ES\"/></{pa}:p></{pp}:txBody>") };
                let s = format!("<{pp}:sp><{pp}:nvSpPr><{pp}:cNvPr id=\"{n}\" name=\"{nombre} {n}\"/><{pp}:cNvSpPr><{pa}:spLocks noGrp=\"1\"/></{pp}:cNvSpPr><{pp}:nvPr><{pp}:ph{tipo}{idx}/></{pp}:nvPr></{pp}:nvSpPr><{pp}:spPr/>{cuerpo}</{pp}:sp>");
                n += 1;
                let f = x.0.de_texto(&s);
                let t = arbol_mut(&mut x.0.raiz).ok_or("diapositiva sin formas")?;
                // Behind what the slide already has, as the layout would draw it.
                let k = t.hijos.iter().position(|h| matches!(h, Hijo::E(f) if !f.es("nvGrpSpPr") && !f.es("grpSpPr"))).unwrap_or(t.hijos.len());
                t.hijos.insert(k, Hijo::E(f));
            }
            Ok(())
        })
    }
    /// A layout drawn as an empty slide that uses it, for the master view.
    pub fn pagina_diseno(&mut self, k: usize, f: &mut Fuentes) -> R<(Pagina, Vec<FormaVista>)> {
        self.sincronizar();
        let d = self.disenos.get(k).cloned().ok_or("no existe ese diseño")?;
        let n = Arbol::leer(plantilla::diapositiva(&d.marcadores).as_bytes()).map_err(err)?.raiz.a_nodo();
        let mut rels = Relaciones::new();
        rels.insert("rId1".into(), Relacion { tipo: "slideLayout".into(), destino: d.parte.clone(), externa: false });
        let (mut p, v, _) = self.lector.dibujar(&mut self.q, f, &n, rels, 0, true, None);
        // The hint texts of the placeholders, as Impress shows them in the master.
        p.ordenes.extend(v.iter().flat_map(|x| x.pista.iter().cloned()));
        Ok((p, v))
    }
    /// Adds a row (or column) next to `n`, after it if `detras`, as a copy with no text; or
    /// removes it.
    pub fn tabla(&mut self, i: usize, id: u32, filas: bool, n: usize, accion: Tabla) -> R<()> {
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let mut f = Self::forma_mut(&mut x.0, id)?.clone();
            let tbl = tabla_mut(&mut f).ok_or("no es una tabla")?;
            sin_combinar(tbl)?;
            let trs: Vec<usize> = tbl.hijos.iter().enumerate().filter(|(_, h)| matches!(h, Hijo::E(e) if e.es("tr"))).map(|x| x.0).collect();
            let ncol = tbl.hijo("tblGrid").map_or(0, |g| g.elems().filter(|c| c.es("gridCol")).count());
            let mut alto = 0.;
            let mut ancho = 0.;
            if filas {
                let &k = trs.get(n).ok_or("no existe esa fila")?;
                let Hijo::E(fila) = &tbl.hijos[k] else { return Err("no existe esa fila".into()) };
                alto = num(Some(fila), "h");
                match accion {
                    Tabla::Quitar => {
                        if trs.len() <= 1 {
                            return Err("una tabla necesita al menos una fila".into());
                        }
                        tbl.hijos.remove(k);
                        alto = -alto;
                    }
                    Tabla::Antes | Tabla::Detras => {
                        let mut nueva = x.0.copia(fila);
                        let celdas: Vec<Elem> = nueva.elems().filter(|c| c.es("tc")).cloned().collect();
                        let vacias: Vec<Elem> = celdas.iter().map(|c| celda_vacia(&mut x.0, c)).collect();
                        nueva.hijos.retain(|h| !matches!(h, Hijo::E(c) if c.es("tc")));
                        let k2 = nueva.hijos.iter().position(|h| matches!(h, Hijo::E(c) if c.es("extLst"))).unwrap_or(nueva.hijos.len());
                        nueva.hijos.splice(k2..k2, vacias.into_iter().map(Hijo::E));
                        let tbl = tabla_mut(&mut f).ok_or("no es una tabla")?;
                        tbl.hijos.insert(if accion == Tabla::Detras { k + 1 } else { k }, Hijo::E(nueva));
                    }
                }
            } else {
                if n >= ncol {
                    return Err("no existe esa columna".into());
                }
                let rejilla = tbl.hijo_mut("tblGrid").ok_or("tabla sin columnas")?;
                let gk: Vec<usize> = rejilla.hijos.iter().enumerate().filter(|(_, h)| matches!(h, Hijo::E(e) if e.es("gridCol"))).map(|x| x.0).collect();
                let Hijo::E(col) = rejilla.hijos[gk[n]].clone() else { return Err("no existe esa columna".into()) };
                ancho = num(Some(&col), "w");
                match accion {
                    Tabla::Quitar => {
                        if ncol <= 1 {
                            return Err("una tabla necesita al menos una columna".into());
                        }
                        rejilla.hijos.remove(gk[n]);
                        ancho = -ancho;
                    }
                    _ => {
                        let c = x.0.copia(&col);
                        let rejilla = tabla_mut(&mut f).and_then(|t| t.hijo_mut("tblGrid")).ok_or("tabla sin columnas")?;
                        rejilla.hijos.insert(if accion == Tabla::Detras { gk[n] + 1 } else { gk[n] }, Hijo::E(c));
                    }
                }
                for k in trs {
                    let tbl = tabla_mut(&mut f).ok_or("no es una tabla")?;
                    let Hijo::E(fila) = &tbl.hijos[k] else { continue };
                    let ck: Vec<usize> = fila.hijos.iter().enumerate().filter(|(_, h)| matches!(h, Hijo::E(e) if e.es("tc"))).map(|x| x.0).collect();
                    let Some(&j) = ck.get(n) else { continue };
                    let modelo = match (&fila.hijos[j], accion) {
                        (_, Tabla::Quitar) => None,
                        (Hijo::E(c), _) => Some(c.clone()),
                        _ => None,
                    };
                    let nueva = modelo.map(|c| celda_vacia(&mut x.0, &c));
                    let tbl = tabla_mut(&mut f).ok_or("no es una tabla")?;
                    let Hijo::E(fila) = &mut tbl.hijos[k] else { continue };
                    match nueva {
                        None => {
                            fila.hijos.remove(j);
                        }
                        Some(c) => fila.hijos.insert(if accion == Tabla::Detras { j + 1 } else { j }, Hijo::E(c)),
                    }
                }
            }
            // The frame grows or shrinks with the table.
            if let Some(xf) = f.hijo_mut("xfrm").and_then(|x| x.hijo_mut("ext")) {
                let (k, d) = if filas { ("cy", alto) } else { ("cx", ancho) };
                let v = num(Some(xf), k) + d;
                xf.poner_atr(k, &emu(v.max(1.)));
            }
            *Self::forma_mut(&mut x.0, id)? = f;
            Ok(())
        })
    }
    /// Text matching `que` in every slide, in order: shapes and table cells.
    pub fn buscar(&mut self, que: &str, mayus: bool) -> Vec<Hallazgo> {
        match busqueda::Patron::nuevo(que, busqueda::Opciones { mayusculas: mayus, ..Default::default() }) {
            Ok(p) if !que.contains('\n') => self.buscar_patron(&p),
            _ => vec![],
        }
    }
    /// The same with every option: whole words, regular expressions.
    pub fn buscar_patron(&mut self, patron: &busqueda::Patron) -> Vec<Hallazgo> {
        let mut v = vec![];
        if patron.vacio() {
            return v;
        }
        for d in 0..self.num() {
            let Ok(x) = self.xml(d) else { continue };
            let Some(t) = arbol_de(&x.0.raiz) else { continue };
            for f in t.elems() {
                let mut cuerpos = vec![];
                if f.es("sp") {
                    cuerpos.extend(f.hijo("txBody"));
                } else if f.es("graphicFrame") {
                    f.recorrer(&mut |e| {
                        if e.es("tc") {
                            cuerpos.extend(e.hijo("txBody"));
                        }
                    });
                }
                for tx in cuerpos {
                    for (p, par) in tx.elems().filter(|e| e.es("p")).enumerate() {
                        for (a, b) in patron.hallar_hasta(&escritura::logico(par), MAX_HALLAZGOS) {
                            v.push(Hallazgo { diapo: d, forma: f.id, cuerpo: tx.id, desde: PosT { p, i: a }, hasta: PosT { p, i: b } });
                            if v.len() >= MAX_HALLAZGOS {
                                return v;
                            }
                        }
                    }
                }
            }
        }
        v
    }
    /// Replaces found text, last first so that the earlier places stay valid. Returns how many.
    pub fn reemplazar(&mut self, h: &[Hallazgo], por: &str) -> R<usize> {
        let v: Vec<(Hallazgo, String)> = h.iter().map(|x| (x.clone(), por.to_string())).collect();
        self.reemplazar_cada(v)
    }
    /// The same with what the pattern makes of `por` at each place (`$1`, `&`).
    pub fn reemplazar_patron(&mut self, h: &[Hallazgo], patron: &busqueda::Patron, por: &str) -> R<usize> {
        let v: Vec<(Hallazgo, String)> = h
            .iter()
            .map(|x| {
                let t = self.logico(x.diapo, x.cuerpo, x.desde.p);
                (x.clone(), patron.sustituto(&t, (x.desde.i, x.hasta.i), por))
            })
            .collect();
        self.reemplazar_cada(v)
    }
    fn reemplazar_cada(&mut self, mut v: Vec<(Hallazgo, String)>) -> R<usize> {
        // From the last to the first, so earlier places stay where they were.
        v.sort_by_key(|(a, _)| std::cmp::Reverse((a.diapo, a.cuerpo, a.desde.p, a.desde.i)));
        self.agrupar(|e| {
            for (x, por) in &v {
                e.escribir(x.diapo, x.forma, x.cuerpo, x.desde, x.hasta, por, &[])?;
                e.cerrar_grupo();
            }
            Ok(v.len())
        })
    }
}

/// What to do with a table row or column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tabla {
    Antes,
    Detras,
    Quitar,
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn caja(e: &mut Editor, i: usize, id: u32) -> [f32; 4] {
        let mut f = Fuentes::default();
        e.dibujar(i, &mut f).unwrap().1.into_iter().find(|x| x.id == id).unwrap().caja
    }

    #[test]
    fn coincide_sin_distinguir_mayusculas() {
        assert_eq!(coincidencias("Año AÑO año", "año", false), vec![(0, 4), (5, 9), (10, 14)]);
        assert_eq!(coincidencias("Año AÑO año", "año", true), vec![(10, 14)]);
        assert!(coincidencias("abc", "", false).is_empty());
    }

    #[test]
    fn girar_agrupar_y_desagrupar() {
        let mut e = Editor::en_blanco();
        let a = e.insertar_forma(0, 0, [100., 100., 100., 50.]).unwrap();
        let b = e.insertar_forma(0, 2, [300., 200., 80., 80.]).unwrap();
        e.girar_formas(0, &[(a, [100., 100., 100., 50.], 30.)]).unwrap();
        let mut f = Fuentes::default();
        let (_, v) = e.dibujar(0, &mut f).unwrap();
        assert!((v.iter().find(|x| x.id == a).unwrap().giro - 30.).abs() < 0.01);
        let g = e.agrupar_formas(0, &[(a, [100., 100., 100., 50.]), (b, [300., 200., 80., 80.])]).unwrap();
        let (_, v) = e.dibujar(0, &mut f).unwrap();
        assert!(v.iter().all(|x| x.id != a && x.id != b));
        let c = v.iter().find(|x| x.id == g).unwrap().caja;
        // The group encloses the turned shape as drawn (its corners stick out of its box).
        let (x0, y0) = (150. - 55.80, 125. - 46.65);
        assert!((c[0] - x0).abs() < 0.1 && (c[1] - y0).abs() < 0.1 && (c[2] - (380. - x0)).abs() < 0.1 && (c[3] - (280. - y0)).abs() < 0.1, "{c:?}");
        // Moving the group moves what it holds; ungrouping keeps them where they are.
        e.poner_cajas(0, &[(g, [c[0] + 10., c[1], c[2], c[3]])]).unwrap();
        let sueltas = e.desagrupar(0, g).unwrap();
        assert_eq!(sueltas.len(), 2);
        let cb = caja(&mut e, 0, sueltas[1]);
        assert!((cb[0] - 310.).abs() < 0.1 && (cb[1] - 200.).abs() < 0.1, "{cb:?}");
        assert!(e.agrupar_formas(0, &[(sueltas[0], [0.; 4])]).is_err());
        // Placeholders stay out of groups.
        let (_, v) = e.dibujar(0, &mut f).unwrap();
        let titulo = v.iter().find(|x| x.marcador.is_some()).unwrap().id;
        assert!(e.agrupar_formas(0, &[(titulo, [0.; 4]), (sueltas[0], [0.; 4])]).is_err());
        let b = e.bytes().unwrap();
        assert!(Editor::nuevo(b).is_ok());
    }

    #[test]
    fn otro_diseno_conserva_lo_escrito() {
        let mut e = Editor::en_blanco();
        let mut f = Fuentes::default();
        let (_, v) = e.dibujar(0, &mut f).unwrap();
        let titulo = v.iter().find(|x| x.marcador.as_deref() == Some("ctrTitle")).unwrap().texto.clone().unwrap();
        e.escribir(0, v[0].id, titulo.cuerpo, PosT::default(), PosT::default(), "Hola", &[]).unwrap();
        let k = e.disenos().iter().position(|n| n.contains("contenido") || n.contains("Content")).unwrap_or(1);
        assert_ne!(e.diseno_de(0), Some(k));
        e.cambiar_diseno(0, k).unwrap();
        assert_eq!(e.diseno_de(0), Some(k));
        let (_, v) = e.dibujar(0, &mut f).unwrap();
        assert!(v.iter().any(|x| x.marcador.as_deref() == Some("title") && x.texto.as_ref().is_some_and(|t| t.hitos.iter().any(|h| h.log == "Hola"))), "{:?}", v.iter().map(|x| &x.marcador).collect::<Vec<_>>());
        assert!(!v.iter().any(|x| x.marcador.as_deref() == Some("subTitle")), "the empty subtitle goes");
        assert!(e.pagina_diseno(k, &mut f).is_ok_and(|(p, v)| !p.ordenes.is_empty() && !v.is_empty()));
        assert!(Editor::nuevo(e.bytes().unwrap()).is_ok());
    }

    #[test]
    fn filas_y_columnas_de_una_tabla() {
        let mut e = Editor::en_blanco();
        let t = e.insertar_tabla(0, 2, 3).unwrap();
        let c0 = caja(&mut e, 0, t);
        e.tabla(0, t, true, 0, Tabla::Detras).unwrap();
        e.tabla(0, t, false, 2, Tabla::Detras).unwrap();
        e.tabla(0, t, false, 0, Tabla::Quitar).unwrap();
        let c1 = caja(&mut e, 0, t);
        assert!(c1[3] > c0[3] && (c1[2] - c0[2]).abs() < 0.5, "{c0:?} {c1:?}");
        let x = String::from_utf8(e.bytes().unwrap()).unwrap_or_default();
        let _ = x;
        let mut q = ooxml::Paquete::de_bytes(e.bytes().unwrap()).unwrap();
        let s = String::from_utf8(q.parte("ppt/slides/slide1.xml").unwrap()).unwrap();
        assert_eq!(s.matches("<a:tr ").count(), 3);
        assert_eq!(s.matches("<a:gridCol ").count(), 3);
        assert_eq!(s.matches("<a:tc>").count(), 9);
        assert!(e.tabla(0, t, true, 9, Tabla::Quitar).is_err());
    }

    #[test]
    fn buscar_y_reemplazar_en_todas() {
        let mut e = Editor::en_blanco();
        let mut f = Fuentes::default();
        let (_, v) = e.dibujar(0, &mut f).unwrap();
        let cuerpo = v[0].texto.as_ref().unwrap().cuerpo;
        e.escribir(0, v[0].id, cuerpo, PosT::default(), PosT::default(), "Gato y gato", &[]).unwrap();
        let t = e.insertar_tabla(0, 1, 2).unwrap();
        let (_, v) = e.dibujar(0, &mut f).unwrap();
        let celda = v.iter().find(|x| x.id == t).unwrap().celdas[1].texto.cuerpo;
        e.escribir(0, t, celda, PosT::default(), PosT::default(), "otro GATO", &[]).unwrap();
        let h = e.buscar("gato", false);
        assert_eq!(h.len(), 3, "{h:?}");
        assert_eq!(h[2].forma, t);
        assert_eq!(e.buscar("gato", true).len(), 1);
        assert_eq!(e.reemplazar(&h, "perro").unwrap(), 3);
        assert!(e.buscar("gato", false).is_empty());
        assert_eq!(e.buscar("perro", false).len(), 3);
        // One undo brings everything back.
        e.deshacer(false);
        assert_eq!(e.buscar("gato", false).len(), 3);
        // A regular expression with a group in the replacement, and whole words.
        let p = busqueda::Patron::nuevo("(g)ato", busqueda::Opciones { regex: true, palabra: true, ..Default::default() }).unwrap();
        let h = e.buscar_patron(&p);
        assert_eq!(h.len(), 3);
        assert_eq!(e.reemplazar_patron(&h, &p, "$1ata").unwrap(), 3);
        assert_eq!(e.buscar("gata", false).len(), 3);
        // "GATO" keeps its capital G.
        assert_eq!(e.buscar("Gata", true).len(), 2);
    }
}
