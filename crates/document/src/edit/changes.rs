//! Track changes: record what is typed and deleted, and accept or reject it.
use super::*;

/// Wrapper of inserted, deleted or moved text.
pub(super) fn es_rev(e: &Elem) -> bool {
    matches!(e.local(), "ins" | "del" | "moveFrom" | "moveTo")
}
fn borra(e: &Elem) -> bool {
    matches!(e.local(), "del" | "moveFrom")
}
/// The innermost change an element of the paragraph is in.
pub(super) fn rev_de(p: &Elem, id: u32) -> Option<&Elem> {
    let c = p.camino(id)?;
    (1..c.len()).rev().filter_map(|k| p.en(&c[..k])).find(|e| es_rev(e))
}
/// Deleted text becomes normal text again.
fn revivir(e: &mut Elem) {
    e.recorrer_mut(&mut |x| {
        let n = match x.local() {
            "delText" => "t",
            "delInstrText" => "instrText",
            _ => return,
        };
        let pre = x.prefijo().to_string();
        x.nombre = if pre.is_empty() { n.into() } else { format!("{pre}:{n}").into() };
    });
}
/// The text becomes deleted.
fn matar(e: &mut Elem) {
    e.recorrer_mut(&mut |x| {
        let n = match x.local() {
            "t" => "delText",
            "instrText" => "delInstrText",
            _ => return,
        };
        let pre = x.prefijo().to_string();
        x.nombre = if pre.is_empty() { n.into() } else { format!("{pre}:{n}").into() };
    });
}

/// Current date and time in UTC, as Word stores them.
pub fn ahora() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    let (d, r) = (s.div_euclid(86400), s.rem_euclid(86400));
    // From days since 1970 to a date (Howard Hinnant's algorithm).
    let z = d + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    let ano = yoe + era * 400 + (mes <= 2) as i64;
    format!("{ano:04}-{mes:02}-{dia:02}T{:02}:{:02}:{:02}Z", r / 3600, r % 3600 / 60, r % 60)
}

/// What a change holds.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Blanco {
    /// Inserted, deleted or moved text: the element that wraps it.
    Envoltura(u32),
    /// Changed format of a run.
    Formato(u32),
    /// Inserted or deleted paragraph mark.
    Marca,
    /// Changed paragraph format.
    Parrafo,
}

/// What goes before `trackRevisions` in the settings.
const ANTES_DE_REGISTRAR: &[&str] = &[
    "writeProtection", "view", "zoom", "removePersonalInformation", "removeDateAndTime", "doNotDisplayPageBoundaries", "displayBackgroundShape", "printPostScriptOverText",
    "printFractionalCharacterWidth", "printFormsData", "embedTrueTypeFonts", "embedSystemFonts", "saveSubsetFonts", "saveFormsData", "mirrorMargins", "alignBordersAndEdges",
    "bordersDoNotSurroundHeader", "bordersDoNotSurroundFooter", "gutterAtTop", "hideSpellingErrors", "hideGrammaticalErrors", "activeWritingStyle", "proofState", "formsDesign",
    "attachedTemplate", "linkStyles", "stylePaneFormatFilter", "stylePaneSortMethod", "documentType", "mailMerge", "revisionView", "trackRevisions",
];

impl Editor {
    /// Saves in the settings whether changes are tracked, so other programs keep doing it.
    pub(super) fn guardar_registro(&mut self) {
        let quiere = self.doc.registrar;
        let tiene = self.parte_de("settings").and_then(|p| self.q.xml(&p).ok()).and_then(|n| n.hijo("trackRevisions").map(|x| x.activo())).unwrap_or(false);
        if quiere == tiene {
            return;
        }
        let vacia = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:settings xmlns:w=\"{W}\"/>");
        let Ok((parte, mut a)) = self.leer_parte("settings", "settings", &vacia) else { return };
        a.raiz.quitar("trackRevisions");
        if quiere {
            let pre = a.raiz.prefijo().to_string();
            let e = a.nuevo(&format!("{pre}:trackRevisions"));
            insertar(&mut a.raiz, e, ANTES_DE_REGISTRAR);
        }
        self.q.poner(&parte, a.escribir());
    }
    /// New identifier for a change or a comment, not repeating any in the document.
    pub(super) fn id_anotacion(&mut self) -> String {
        if self.sig_rev == 0 {
            let mut m = 0u64;
            let mut mirar = |e: &Elem| {
                e.recorrer(&mut |x| {
                    if matches!(x.local(), "ins" | "del" | "moveFrom" | "moveTo" | "comment" | "commentRangeStart" | "bookmarkStart" | "footnote" | "endnote") || x.local().ends_with("Change") {
                        m = m.max(x.atr("id").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0).min(1 << 40));
                    }
                })
            };
            mirar(&self.arbol.raiz);
            self.otras.iter().for_each(|p| mirar(&p.arbol.raiz));
            self.sig_rev = m + 1;
        }
        self.sig_rev += 1;
        (self.sig_rev - 1).to_string()
    }
    fn marca_rev(&mut self, tipo: &str) -> Elem {
        let id = self.id_anotacion();
        let autor = self.autor.clone();
        self.e(tipo, &[("id", &id), ("author", &autor), ("date", &ahora())])
    }
    fn mio(&self, e: &Elem) -> bool {
        e.atr("author").as_deref() == Some(self.autor.as_str())
    }

    /// Types outside other people's changes; if `registra`, as inserted by the author.
    /// `como` is the format it will have, otherwise that of the position.
    pub(super) fn insertar_rev(&mut self, p: &mut Elem, f: &[Fuente], i: u32, s: &str, registra: bool, como: Option<Option<Elem>>) {
        if s.is_empty() {
            return;
        }
        abrir_en(p, f, i);
        // What is typed next goes into what is already inserted.
        if registra && como.is_none() && !s.contains(['\t', '\n', '\u{c}']) {
            let izq = tramos(f).find(|(a, x)| i > *a && i <= a + x.largo && x.id != 0 && x.texto && !x.borrado);
            if let Some((a, x)) = izq {
                if rev_de(p, x.id).is_some_and(|r| r.es("ins") && self.mio(r)) && alternativa(p, x.id).is_none() {
                    if let Some(t) = p.buscar_mut(x.id) {
                        let mut v = t.texto();
                        v.insert_str((i - a) as usize, s);
                        poner_t(t, &v);
                        return;
                    }
                }
            }
        }
        let rpr = como.unwrap_or_else(|| formato_en(p, f, i));
        let mut nueva = self.tirada(s, rpr.as_ref());
        if registra {
            let mut w = self.marca_rev("ins");
            w.hijos.push(Hijo::E(nueva));
            nueva = w;
        }
        let Some((c, m)) = borde(p, f, i).or_else(|| punto(p, f, i)) else {
            let k = if i == 0 && !f.is_empty() { tras_ppr(p) } else { p.hijos.len() };
            p.hijos.insert(k, Hijo::E(nueva));
            return;
        };
        // It is cut at the outermost change it is in, so it ends up outside it.
        let r = c.len() - 1;
        let k = (1..r).find(|k| p.en(&c[..*k]).is_some_and(es_rev)).unwrap_or(r);
        if k == 0 {
            return;
        }
        let padre = c[..k - 1].to_vec();
        let Some(e) = p.en_mut(&c[..k]) else { return };
        let n = cortar(&mut self.arbol, e, &c[k..], m);
        let sobra = hueco(e);
        let Some(x) = p.en_mut(&padre) else { return };
        let mut pos = c[k - 1];
        if sobra {
            x.hijos.remove(pos);
        } else {
            pos += 1;
        }
        if !hueco(&n) {
            x.hijos.insert(pos, Hijo::E(n));
        }
        x.hijos.insert(pos, Hijo::E(nueva));
    }

    /// Marks a stretch of a single paragraph as deleted; what the author inserted is really removed.
    /// Returns how many bytes were really removed and keeps `f` up to date.
    pub(super) fn tachar_en(&mut self, p: &mut Elem, f: &mut Vec<Fuente>, a: u32, b: u32) -> u32 {
        if a >= b {
            return 0;
        }
        aislar(&mut self.arbol, p, f, a);
        aislar(&mut self.arbol, p, f, b);
        let mut tiradas: Vec<u32> = vec![];
        for (ini, x) in tramos(f) {
            if x.id == 0 || x.borrado || x.largo == 0 || ini < a || ini + x.largo > b {
                continue;
            }
            let Some(c) = camino(p, x.id) else { continue };
            let Some(r) = p.en(&c[..c.len() - 1]).filter(|r| r.es("r")) else { continue };
            if !tiradas.contains(&r.id) {
                tiradas.push(r.id);
            }
        }
        let mut quitado = 0;
        for r in tiradas {
            let Some(c) = p.camino(r) else { continue };
            let Some(t) = p.en(&c) else { continue };
            let mut dentro = HashSet::new();
            t.recorrer(&mut |y| {
                dentro.insert(y.id);
            });
            if rev_de(p, r).is_some_and(|v| matches!(v.local(), "ins" | "moveTo") && self.mio(v)) {
                quitar(p, r);
                quitado += f.iter().filter(|x| dentro.contains(&x.id)).map(|x| x.largo).sum::<u32>();
                f.retain(|x| !dentro.contains(&x.id));
                continue;
            }
            f.iter_mut().filter(|x| dentro.contains(&x.id)).for_each(|x| x.borrado = true);
            let (k, resto) = c.split_last().unwrap_or((&0, &[]));
            let k = *k;
            let antes = k.checked_sub(1).and_then(|j| p.en(resto)?.hijos.get(j)).is_some_and(|h| matches!(h, Hijo::E(e) if e.es("del") && self.mio(e)));
            let despues = p.en(resto).and_then(|x| x.hijos.get(k + 1)).is_some_and(|h| matches!(h, Hijo::E(e) if e.es("del") && self.mio(e)));
            let w = if antes || despues { None } else { Some(self.marca_rev("del")) };
            let Some(x) = p.en_mut(resto) else { continue };
            let Hijo::E(mut t) = x.hijos.remove(k) else { continue };
            matar(&mut t);
            match (antes, despues, w) {
                (true, _, _) => {
                    if let Some(Hijo::E(d)) = x.hijos.get_mut(k - 1) {
                        if !d.hijos.last_mut().is_some_and(|u| if let Hijo::E(u) = u { fundir(u, &t, false) } else { false }) {
                            d.hijos.push(Hijo::E(t));
                        }
                    }
                }
                (_, true, _) => {
                    if let Some(Hijo::E(d)) = x.hijos.get_mut(k) {
                        let j = d.hijos.iter().position(|h| matches!(h, Hijo::E(e) if e.es("r"))).unwrap_or(d.hijos.len());
                        if !d.hijos.get_mut(j).is_some_and(|u| if let Hijo::E(u) = u { fundir(u, &t, true) } else { false }) {
                            d.hijos.insert(j, Hijo::E(t));
                        }
                    }
                }
                (_, _, Some(mut w)) => {
                    w.hijos.push(Hijo::E(t));
                    x.hijos.insert(k, Hijo::E(w));
                }
                _ => {}
            }
        }
        quitado
    }
    /// Inserted or deleted paragraph mark.
    pub(super) fn marcar_parrafo(&mut self, p: &mut Elem, tipo: &str) {
        let w = self.marca_rev(tipo);
        if p.hijo("pPr").is_none() {
            let pp = self.e("pPr", &[]);
            p.hijos.insert(0, Hijo::E(pp));
        }
        let rpr = self.e("rPr", &[]);
        let Some(pp) = p.hijo_mut("pPr") else { return };
        if pp.hijo("rPr").is_none() {
            insertar(pp, rpr, ORDEN_P);
        }
        if let Some(r) = pp.hijo_mut("rPr") {
            r.quitar("ins");
            r.quitar("del");
            r.hijos.insert(0, Hijo::E(w));
        }
    }
    fn marca_de(&self, p: u32) -> Option<&Elem> {
        let e = self.raiz(p).buscar(p)?.hijo("pPr")?.hijo("rPr")?;
        e.hijo("ins").or(e.hijo("del"))
    }
    /// Deletes a selection, leaving it marked as deleted.
    pub(super) fn borrar_rev(&mut self, s: Seleccion) -> R<Sitio> {
        let (a, b) = self.ordenada(s);
        if a == b {
            return Ok(a);
        }
        let ps = self.abarca((a, b));
        let (pa, ia, _) = self.donde(a.p)?;
        let (pb, ib, _) = self.donde(b.p)?;
        let raiz = self.raiz(pa);
        let seguidos = pa == pb && raiz.buscar(pa).is_some_and(|x| x.hijos[ia..=ib].iter().all(|h| !matches!(h, Hijo::E(e) if !e.es("p"))));
        let mut v = vec![];
        for p in &ps {
            let mut f = self.fuentes(*p);
            let (d, h) = (if *p == a.p { a.i } else { 0 }, if *p == b.p { b.i } else { largo(&f) });
            let (pp, i, mut e) = self.donde(*p)?;
            self.tachar_en(&mut e, &mut f, d, h);
            v.push((pp, i, e));
        }
        if !seguidos || v.len() < 2 {
            for (pp, i, e) in v {
                self.poner_parrafo(pp, i, e);
            }
            return Ok(a);
        }
        // The paragraph marks in between are left deleted; those the author added are removed.
        let mut es: Vec<Elem> = v.into_iter().map(|x| x.2).collect();
        for k in (0..es.len() - 1).rev() {
            let propia = es[k].hijo("pPr").and_then(|x| x.hijo("rPr")).and_then(|x| x.hijo("ins")).is_some_and(|x| self.mio(x));
            if propia {
                let mut sig = es.remove(k + 1);
                tomar_marca(&mut es[k], &sig);
                self.unir_en(&mut es[k], &mut sig, false, false);
            } else {
                self.marcar_parrafo(&mut es[k], "del");
            }
        }
        es.iter().for_each(|e| {
            self.tocados.insert(e.id);
        });
        self.sust(pa, ia, ib - ia + 1, es.into_iter().map(Hijo::E).collect());
        Ok(a)
    }

    // ---------- Accept and reject ----------

    /// Change at a position, looking to the left first.
    /// What is inserted in the middle of a deleted text goes after it, or it would be deleted too.
    pub(super) fn fuera_de_borrado(&self, s: Sitio) -> Sitio {
        let f = self.fuentes(s.p);
        let mut i = s.i;
        for (a, x) in tramos(&f) {
            if x.borrado && a < i && i < a + x.largo {
                i = a + x.largo;
            }
        }
        Sitio { i, ..s }
    }
    /// There is a tracked change at the cursor.
    pub fn cambio_en(&self, s: Sitio) -> bool {
        self.doc.hay_cambios && self.blanco_en(s).is_some()
    }
    fn blanco_en(&self, s: Sitio) -> Option<Blanco> {
        let e = self.raiz(s.p).buscar(s.p)?;
        let f = self.fuentes(s.p);
        let izq = tramos(&f).filter(|(a, x)| x.id != 0 && s.i > *a && s.i <= a + x.largo).map(|x| x.1.id);
        let der = tramos(&f).filter(|(a, x)| x.id != 0 && s.i >= *a && s.i < a + x.largo).map(|x| x.1.id);
        for id in izq.chain(der) {
            if let Some(r) = rev_de(e, id) {
                return Some(Blanco::Envoltura(r.id));
            }
            let c = camino(e, id)?;
            let r = e.en(&c[..c.len() - 1])?;
            if r.hijo("rPr").and_then(|x| x.hijo("rPrChange")).is_some() {
                return Some(Blanco::Formato(r.id));
            }
        }
        if s.i >= largo(&f) && self.marca_de(s.p).is_some() {
            return Some(Blanco::Marca);
        }
        e.hijo("pPr").and_then(|x| x.hijo("pPrChange")).map(|_| Blanco::Parrafo)
    }
    /// What a change spans in its paragraph.
    fn alcance(&self, p: u32, b: Blanco) -> Seleccion {
        let f = self.fuentes(p);
        let fin = largo(&f);
        let r = |id: u32| -> Option<(u32, u32)> {
            let e = self.raiz(p).buscar(id)?;
            let v: Vec<(u32, u32)> = tramos(&f).filter(|(_, x)| x.id != 0 && e.buscar(x.id).is_some()).map(|(a, x)| (a, a + x.largo)).collect();
            Some((v.iter().map(|x| x.0).min()?, v.iter().map(|x| x.1).max()?))
        };
        let (a, b) = match b {
            Blanco::Envoltura(id) | Blanco::Formato(id) => r(id).unwrap_or((0, 0)),
            Blanco::Marca => (fin, fin),
            Blanco::Parrafo => (0, fin),
        };
        (Sitio { p, i: a }, Sitio { p, i: b })
    }
    /// Changes of a paragraph, in order.
    fn cambios_de(&self, p: u32) -> Vec<(Seleccion, Blanco)> {
        let Some(par) = self.parrafo(p) else { return vec![] };
        let Some(e) = self.raiz(p).buscar(p) else { return vec![] };
        let mut v = vec![];
        if e.hijo("pPr").and_then(|x| x.hijo("pPrChange")).is_some() {
            v.push(Blanco::Parrafo);
        }
        if par.trozos.iter().any(|t| t.prop.cambio.is_some()) {
            for (_, x) in tramos(&par.fuentes).filter(|x| x.1.id != 0) {
                let b = match rev_de(e, x.id) {
                    Some(r) => Blanco::Envoltura(r.id),
                    None => match camino(e, x.id).and_then(|c| e.en(&c[..c.len() - 1])) {
                        Some(r) if r.hijo("rPr").and_then(|y| y.hijo("rPrChange")).is_some() => Blanco::Formato(r.id),
                        _ => continue,
                    },
                };
                if !v.contains(&b) {
                    v.push(b);
                }
            }
        }
        if self.marca_de(p).is_some() {
            v.push(Blanco::Marca);
        }
        v.into_iter().map(|b| (self.alcance(p, b), b)).collect()
    }
    /// Next change from a position (or previous, with negative `d`), wrapping around at the end.
    pub fn siguiente_cambio(&self, desde: Sitio, d: i32) -> Option<Seleccion> {
        if !self.doc.hay_cambios {
            return None;
        }
        let k = *self.orden.get(&desde.p).unwrap_or(&0);
        let n = self.ids.len();
        for paso in 0..=n {
            let j = if d >= 0 { (k + paso) % n } else { (k + n * 2 - paso) % n };
            let p = self.ids[j];
            let mut v = self.cambios_de(p);
            if d < 0 {
                v.reverse();
            }
            let vale = |s: &Seleccion| match (paso, d >= 0) {
                (0, true) => s.0.i > desde.i || s.0.i == desde.i && s.1.i > desde.i,
                (0, false) => s.1.i < desde.i,
                (x, _) if x == n => if d >= 0 { s.0.i <= desde.i } else { s.1.i >= desde.i },
                _ => true,
            };
            if let Some((s, _)) = v.into_iter().find(|(s, _)| vale(s)) {
                return Some(s);
            }
        }
        None
    }
    /// Accepts or rejects the change at the position or, if there is none, the next one. Returns where it ends up.
    pub fn decidir(&mut self, sel: Seleccion, acepta: bool) -> R<Seleccion> {
        let s = self.ordenada(sel).1;
        let (s, b) = match self.blanco_en(s).or_else(|| self.blanco_en(self.ordenada(sel).0)) {
            Some(b) => (s, b),
            None => {
                let x = self.siguiente_cambio(s, 1).ok_or("no hay cambios registrados")?;
                (x.1, self.blanco_en(x.1).or_else(|| self.blanco_en(x.0)).ok_or("no hay cambios registrados")?)
            }
        };
        let r = self.paso(sel, false, |e| {
            e.resolver(s.p, b, acepta)?;
            Ok((Sitio { p: s.p, i: 0 }, Sitio { p: s.p, i: 0 }))
        })?;
        // Stays at the place of the change, or at the next one.
        let a = Sitio { i: self.alcance(s.p, b).0.i.min(self.largo(s.p)), ..s };
        let a = if self.existe(a) { a } else { r.0 };
        Ok(self.siguiente_cambio(a, 1).filter(|x| x.0.p == a.p && x.0.i == a.i).unwrap_or((a, a)))
    }
    fn resolver(&mut self, p: u32, b: Blanco, acepta: bool) -> R<()> {
        let (pp, i, mut e) = self.donde(p)?;
        let junta = match b {
            Blanco::Envoltura(id) => {
                resolver_envoltura(&mut e, id, acepta);
                false
            }
            Blanco::Formato(id) => {
                if let Some(r) = e.buscar_mut(id) {
                    resolver_formato(r, "rPr", acepta);
                }
                false
            }
            Blanco::Parrafo => {
                resolver_formato(&mut e, "pPr", acepta);
                false
            }
            Blanco::Marca => {
                let r = e.hijo_mut("pPr").and_then(|x| x.hijo_mut("rPr"));
                let Some(r) = r else { return Ok(()) };
                let ins = r.hijo("ins").is_some();
                r.quitar("ins");
                r.quitar("del");
                ins != acepta
            }
        };
        if junta {
            if let Some((pb, ib, mut eb)) = self.vecino(p, 1).and_then(|q| self.donde(q).ok()).filter(|x| x.0 == pp && x.1 == i + 1) {
                let _ = pb;
                tomar_marca(&mut e, &eb);
                self.unir_en(&mut e, &mut eb, false, false);
                self.tocados.insert(e.id);
                self.sust(pp, i, ib - i + 1, vec![Hijo::E(e)]);
                return Ok(());
            }
        }
        self.poner_parrafo(pp, i, e);
        Ok(())
    }
    /// Accepts or rejects all changes in the document, in a single step.
    pub fn decidir_todos(&mut self, sel: Seleccion, acepta: bool) -> R<Seleccion> {
        let ids = self.ids.clone();
        let r = self.paso(sel, false, |e| {
            // Everything is read again, to know that no change is left.
            e.pend.todo = true;
            // Back to front: joining paragraphs does not move the earlier ones.
            for p in ids.iter().rev() {
                if !e.existe(Sitio { p: *p, i: 0 }) {
                    continue;
                }
                let v = e.cambios_de(*p);
                if v.is_empty() {
                    continue;
                }
                let (pp, i, mut x) = e.donde(*p)?;
                let mut marca = false;
                for (_, b) in &v {
                    match *b {
                        Blanco::Envoltura(id) => resolver_envoltura(&mut x, id, acepta),
                        Blanco::Formato(id) => {
                            if let Some(r) = x.buscar_mut(id) {
                                resolver_formato(r, "rPr", acepta);
                            }
                        }
                        Blanco::Parrafo => resolver_formato(&mut x, "pPr", acepta),
                        Blanco::Marca => marca = true,
                    }
                }
                e.poner_parrafo(pp, i, x);
                if marca {
                    e.resolver(*p, Blanco::Marca, acepta)?;
                }
            }
            // Inserted or deleted rows, and other changed formats.
            let mut filas = vec![];
            let mut mirar = |r: &Elem| {
                r.recorrer(&mut |x| {
                    if x.es("tr") {
                        if let Some(m) = x.hijo("trPr").and_then(|t| t.hijo("ins").or(t.hijo("del"))) {
                            filas.push((x.id, m.es("ins")));
                        }
                    }
                })
            };
            mirar(&e.arbol.raiz);
            e.otras.iter().for_each(|o| mirar(&o.arbol.raiz));
            for (f, ins) in filas {
                let r = e.raiz(f);
                let Some(c) = r.camino(f) else { continue };
                let Some((k, resto)) = c.split_last() else { continue };
                let Some(padre) = r.en(resto).map(|x| x.id) else { continue };
                if ins != acepta {
                    e.sust(padre, *k, 1, vec![]);
                } else if let Some(mut x) = r.en(&c).cloned() {
                    if let Some(t) = x.hijo_mut("trPr") {
                        t.quitar("ins");
                        t.quitar("del");
                    }
                    e.sust(padre, *k, 1, vec![Hijo::E(x)]);
                }
            }
            let s = e.inicio();
            Ok((s, s))
        })?;
        Ok(r)
    }
}

/// Joins the deleted text of two runs with the same format.
fn fundir(u: &mut Elem, t: &Elem, delante: bool) -> bool {
    let solo = |r: &Elem| r.es("r") && r.elems().all(|x| matches!(x.local(), "rPr" | "delText")) && r.elems().filter(|x| x.es("delText")).count() == 1;
    let pr = |r: &Elem| {
        let mut o = String::new();
        if let Some(x) = r.hijo("rPr") {
            x.escribir(&mut o);
        }
        o
    };
    if !solo(u) || !solo(t) || pr(u) != pr(t) {
        return false;
    }
    let nuevo = t.hijo("delText").map(|x| x.texto()).unwrap_or_default();
    let Some(d) = u.hijo_mut("delText") else { return false };
    let v = if delante { nuevo + &d.texto() } else { d.texto() + &nuevo };
    poner_t(d, &v);
    true
}
/// When removing the mark of a paragraph, it takes that of the next one.
fn tomar_marca(a: &mut Elem, b: &Elem) {
    let m = b.hijo("pPr").and_then(|x| x.hijo("rPr")).cloned();
    let Some(pp) = a.hijo_mut("pPr") else { return };
    pp.quitar("rPr");
    if let Some(m) = m {
        insertar(pp, m, ORDEN_P);
    }
}
/// Removes the wrapper of a change, keeping or removing what it holds.
fn resolver_envoltura(p: &mut Elem, id: u32, acepta: bool) {
    let Some(c) = p.camino(id) else { return };
    let Some((k, resto)) = c.split_last() else { return };
    let Some(x) = p.en_mut(resto) else { return };
    let Some(Hijo::E(w)) = x.hijos.get_mut(*k) else { return };
    let queda = acepta != borra(w);
    if queda {
        let mut v = std::mem::take(&mut w.hijos);
        if borra(w) {
            v.iter_mut().for_each(|h| if let Hijo::E(e) = h { revivir(e) });
        }
        x.hijos.splice(*k..*k + 1, v);
    } else {
        x.hijos.remove(*k);
    }
}
/// Keeps the new format, or goes back to the one before the change.
fn resolver_formato(e: &mut Elem, pr: &str, acepta: bool) {
    let cambio = format!("{pr}Change");
    let Some(x) = e.hijo_mut(pr) else { return };
    let Some(viejo) = x.hijo(&cambio).and_then(|c| c.hijo(pr)).cloned() else {
        x.quitar(&cambio);
        return;
    };
    if acepta {
        x.quitar(&cambio);
        return;
    }
    // What is not format (the paragraph mark, the section) stays.
    let mut quedan: Vec<Hijo> = x.hijos.iter().filter(|h| matches!(h, Hijo::E(y) if matches!(y.local(), "rPr" | "sectPr") && pr == "pPr")).cloned().collect();
    x.hijos = viejo.hijos;
    x.hijos.append(&mut quedan);
}
