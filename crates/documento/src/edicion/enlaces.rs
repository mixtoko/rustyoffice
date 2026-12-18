//! Hyperlinks, bookmarks, cross-references, fields and table of contents.
use super::comentarios::meter_en;
use super::*;

const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// Fields that can be inserted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CampoNuevo {
    Pagina,
    Paginas,
    Fecha,
}

/// Address accepted for a link: web, email or a bookmark (`#nombre`).
pub fn destino_valido(s: &str) -> Option<String> {
    let s: String = s.trim().chars().filter(|c| !c.is_control()).take(2000).collect();
    if s.is_empty() || s.contains(char::is_whitespace) && !s.starts_with('#') {
        return None;
    }
    let l = s.to_lowercase();
    if l.starts_with("http://") || l.starts_with("https://") || l.starts_with("mailto:") {
        return Some(s);
    }
    if let Some(m) = s.strip_prefix('#') {
        return (!m.is_empty()).then(|| s.clone());
    }
    if s.contains('@') && !s.contains('/') {
        return Some(format!("mailto:{s}"));
    }
    // Without a scheme, as in the browser.
    (s.contains('.') && !s.contains(':')).then(|| format!("https://{s}"))
}
/// Valid bookmark name.
pub fn nombre_marcador(s: &str) -> String {
    let mut n: String = s.trim().chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).take(40).collect();
    if !n.chars().next().is_some_and(char::is_alphabetic) {
        n.insert(0, 'M');
        n.truncate(40);
    }
    n
}
fn es_enlace_estilo(v: &str) -> bool {
    let v = v.to_lowercase();
    v.contains("hyperlink") || v.contains("hipervnculo") || v.contains("hipervínculo") || v.contains("internetlink")
}

impl Editor {
    /// Splits the paragraph at a position all the way to the top. Returns the index where the second part starts.
    fn cortar_arriba(&mut self, p: &mut Elem, f: &[Fuente], i: u32) -> usize {
        let Some((c, m)) = punto(p, f, i) else {
            return if i == 0 { tras_ppr(p) } else { p.hijos.len() };
        };
        let Some(e) = p.en_mut(&c[..1]) else { return p.hijos.len() };
        if c.len() == 1 {
            return c[0] + !matches!(m, Corte::Antes) as usize;
        }
        let n = cortar(&mut self.arbol, e, &c[1..], m);
        let sobra = hueco(e);
        let mut pos = c[0];
        if sobra {
            p.hijos.remove(pos);
        } else {
            pos += 1;
        }
        if !hueco(&n) {
            p.hijos.insert(pos, Hijo::E(n));
        }
        pos
    }
    /// New external relationship of the document.
    fn relacion(&mut self, destino: &str) -> R<String> {
        let r = ooxml::partes::rels_de(&self.parte);
        if !self.q.existe(&r) {
            self.q.poner(&r, b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>".to_vec());
        }
        let id = ooxml::partes::editar(&mut self.q, &r, |a| {
            let usados: HashSet<String> = a.raiz.elems().filter_map(|e| e.atr("Id")).collect();
            let id = (1..).map(|i| format!("rId{i}")).find(|i| !usados.contains(i)).unwrap_or_default();
            let pre = a.raiz.prefijo().to_string();
            let mut e = a.nuevo(&if pre.is_empty() { "Relationship".into() } else { format!("{pre}:Relationship") });
            e.poner_atr("Id", &id);
            e.poner_atr("Type", &format!("{R_NS}/hyperlink"));
            e.poner_atr("Target", destino);
            e.poner_atr("TargetMode", "External");
            a.raiz.hijos.push(Hijo::E(e));
            Ok(id)
        })
        .map_err(err)?;
        self.q.renovar();
        if self.arbol.raiz.atr("xmlns:r").is_none() {
            self.arbol.raiz.poner_atr("xmlns:r", R_NS);
        }
        Ok(id)
    }
    fn elem_enlace(&mut self, destino: &str) -> R<Elem> {
        let pre = self.pre.clone();
        let mut h = self.e("hyperlink", &[]);
        if let Some(m) = destino.strip_prefix('#') {
            h.poner_atr(&format!("{pre}:anchor"), m);
        } else {
            let id = self.relacion(destino)?;
            h.poner_atr("r:id", &id);
        }
        h.poner_atr(&format!("{pre}:history"), "1");
        Ok(h)
    }
    pub(super) fn elem_enlace_pub(&mut self, destino: &str) -> R<Elem> {
        self.elem_enlace(destino)
    }
    /// Hyperlink on the selection; with nothing selected, changes the one at the cursor or types `texto` linked.
    pub fn poner_enlace(&mut self, sel: Seleccion, destino: &str, texto: &str) -> R<Seleccion> {
        let d = destino_valido(destino).ok_or("esa dirección no vale: pon una web (https://…), un correo o un marcador")?;
        let (a, b) = self.ordenada(sel);
        if a.p != b.p {
            return Err("el enlace tiene que estar dentro de un párrafo".into());
        }
        let mut h = self.elem_enlace(&d)?;
        self.paso(sel, false, |e| {
            let (pp, k, mut x) = e.donde(a.p)?;
            let f = e.fuentes(a.p);
            let mut b = b;
            if a == b {
                // The link already at the cursor changes its target.
                let dentro = tramos(&f).filter(|(i, y)| y.id != 0 && *i <= a.i && a.i <= i + y.largo).find_map(|(_, y)| {
                    let c = x.camino(y.id)?;
                    (1..c.len()).find_map(|n| x.en(&c[..n]).filter(|z| z.es("hyperlink")).map(|z| z.id))
                });
                if let Some(id) = dentro {
                    let viejo = x.buscar_mut(id).ok_or("no se encuentra el enlace")?;
                    viejo.quitar_atr("anchor");
                    viejo.quitar_atr("r:id");
                    for (k2, v) in h.atr("anchor").map(|v| ("anchor", v)).into_iter().chain(h.atr("r:id").map(|v| ("r:id", v))) {
                        let n = if k2 == "r:id" { "r:id".to_string() } else { format!("{}:{k2}", e.pre) };
                        viejo.poner_atr(&n, &v);
                    }
                    e.poner_parrafo(pp, k, x);
                    return Ok(sel);
                }
                let t: String = if texto.trim().is_empty() { d.trim_start_matches("mailto:").to_string() } else { texto.chars().filter(|c| !c.is_control()).take(1000).collect() };
                let mut f2 = f.clone();
                let r = e.tirada(&t, formato_en(&x, &f, a.i).as_ref());
                h.hijos.push(Hijo::E(r));
                e.pintar_enlace(&mut h);
                meter_en(&mut e.arbol, &mut x, &mut f2, a.i, vec![h]);
                e.poner_parrafo(pp, k, x);
                b.i += t.len() as u32;
                return Ok((b, b));
            }
            let kb = e.cortar_arriba(&mut x, &f, b.i);
            let n0 = x.hijos.len();
            let ka = e.cortar_arriba(&mut x, &f, a.i);
            let kb = kb + (x.hijos.len() - n0);
            let medio: Vec<Hijo> = x.hijos.drain(ka..kb).collect();
            for m in medio {
                match m {
                    // No links inside links.
                    Hijo::E(y) if y.es("hyperlink") => h.hijos.extend(y.hijos),
                    o => h.hijos.push(o),
                }
            }
            e.pintar_enlace(&mut h);
            x.hijos.insert(ka, Hijo::E(h));
            e.poner_parrafo(pp, k, x);
            Ok((a, b))
        })
    }
    /// Formats a single run.
    pub(super) fn formatear_tirada(&mut self, r: &mut Elem, v: &[FormatoC]) {
        let mut pr = match r.hijo("rPr") {
            Some(p) => p.clone(),
            None => self.e("rPr", &[]),
        };
        self.caracter(&mut pr, v);
        r.quitar("rPr");
        r.hijos.insert(0, Hijo::E(pr));
    }
    /// Link colour and underline on the runs.
    fn pintar_enlace(&mut self, h: &mut Elem) {
        let mut v = vec![];
        h.recorrer(&mut |r| {
            if r.es("r") {
                v.push(r.id);
            }
        });
        for id in v {
            let Some(mut r) = h.buscar(id).cloned() else { continue };
            self.formatear_tirada(&mut r, &[FormatoC::Color(Some(0x0563C1)), FormatoC::Subrayado(true)]);
            if let Some(x) = h.buscar_mut(id) {
                *x = r;
            }
        }
    }
    /// Removes the links from the selection or from the cursor, keeping their text.
    pub fn quitar_enlace(&mut self, sel: Seleccion) -> R<Seleccion> {
        let (a, b) = self.ordenada(sel);
        let ps = self.abarca((a, b));
        let mut hay = false;
        let r = self.paso(sel, false, |e| {
            for p in ps {
                let f = e.fuentes(p);
                let (d, h) = (if p == a.p { a.i } else { 0 }, if p == b.p { b.i } else { largo(&f) });
                let (pp, k, mut x) = e.donde(p)?;
                let mut ids = vec![];
                for (i, y) in tramos(&f).filter(|(i, y)| y.id != 0 && *i <= h && d <= i + y.largo) {
                    let _ = i;
                    if let Some(c) = x.camino(y.id) {
                        for n in 1..c.len() {
                            if let Some(z) = x.en(&c[..n]).filter(|z| z.es("hyperlink")) {
                                if !ids.contains(&z.id) {
                                    ids.push(z.id);
                                }
                            }
                        }
                    }
                }
                if ids.is_empty() {
                    continue;
                }
                hay = true;
                for id in ids {
                    let Some(c) = x.camino(id) else { continue };
                    let Some((n, resto)) = c.split_last() else { continue };
                    let Some(padre) = x.en_mut(resto) else { continue };
                    let Some(Hijo::E(mut z)) = padre.hijos.get(*n).cloned() else { continue };
                    z.recorrer_mut(&mut |r| {
                        if !r.es("r") {
                            return;
                        }
                        let Some(pr) = r.hijo_mut("rPr") else { return };
                        if pr.hijo("rStyle").and_then(|s| s.atr("val")).is_some_and(|v| es_enlace_estilo(&v)) {
                            pr.quitar("rStyle");
                        }
                        if pr.hijo("color").and_then(|s| s.atr("val")).is_some_and(|v| matches!(v.to_uppercase().as_str(), "0563C1" | "0000FF" | "000080" | "467886")) {
                            pr.quitar("color");
                            pr.quitar("u");
                        }
                    });
                    padre.hijos.splice(*n..*n + 1, z.hijos.into_iter().filter(|h| !matches!(h, Hijo::E(y) if y.es("rPr"))));
                }
                e.poner_parrafo(pp, k, x);
            }
            Ok(sel)
        })?;
        if !hay {
            return Err("ahí no hay ningún enlace".into());
        }
        Ok(r)
    }
    /// Target of the link at a position.
    pub fn enlace_en(&self, s: Sitio) -> Option<String> {
        let p = self.parrafo(s.p)?;
        let mut q = 0;
        for t in &p.trozos {
            let fin = q + t.cont.largo() as u32;
            if q <= s.i && s.i <= fin && t.prop.enlace.is_some() {
                return t.prop.enlace.as_deref().map(String::from);
            }
            q = fin;
        }
        None
    }

    // ---------- Bookmarks and references ----------

    /// Bookmarks of the document with the paragraph they start in; not the internal ones (`_…`).
    pub fn marcadores(&self) -> Vec<(String, Sitio)> {
        let mut v = vec![];
        for p in &self.ids {
            let Some(e) = self.raiz(*p).buscar(*p) else { continue };
            e.recorrer(&mut |x| {
                if x.es("bookmarkStart") {
                    if let Some(n) = x.atr("name").filter(|n| !n.starts_with('_')) {
                        v.push((n, Sitio { p: *p, i: 0 }));
                    }
                }
            });
        }
        v
    }
    /// Where a bookmark is, including internal ones such as those of the table of contents.
    pub fn ir_a_marcador(&self, nombre: &str) -> Option<Sitio> {
        let nombre = nombre.trim_start_matches('#');
        let p = self.ids.iter().find(|p| {
            let mut si = false;
            if let Some(e) = self.raiz(**p).buscar(**p) {
                e.recorrer(&mut |x| si |= x.es("bookmarkStart") && x.atr("name").as_deref() == Some(nombre));
            }
            si
        })?;
        Some(Sitio { p: *p, i: 0 })
    }
    pub fn poner_marcador(&mut self, sel: Seleccion, nombre: &str) -> R<Seleccion> {
        let n = nombre_marcador(nombre);
        if self.ir_a_marcador(&n).is_some() {
            return Err(format!("ya hay un marcador «{n}»"));
        }
        let (a, b) = self.ordenada(sel);
        self.paso(sel, false, |e| {
            let id = e.id_anotacion();
            let ini = e.e("bookmarkStart", &[("id", &id), ("name", &n)]);
            let fin = e.e("bookmarkEnd", &[("id", &id)]);
            let (pb, ib, mut x) = e.donde(b.p)?;
            let mut f = e.fuentes(b.p);
            meter_en(&mut e.arbol, &mut x, &mut f, b.i, vec![fin]);
            if a.p == b.p {
                meter_en(&mut e.arbol, &mut x, &mut f, a.i, vec![ini]);
                e.poner_parrafo(pb, ib, x);
            } else {
                e.poner_parrafo(pb, ib, x);
                let (pa, ia, mut y) = e.donde(a.p)?;
                let mut f = e.fuentes(a.p);
                meter_en(&mut e.arbol, &mut y, &mut f, a.i, vec![ini]);
                e.poner_parrafo(pa, ia, y);
            }
            Ok(sel)
        })
    }
    /// Complex field with its last result already set.
    fn campo(&mut self, instr: &str, resultado: &str, rpr: Option<&Elem>) -> Vec<Elem> {
        let mut v = vec![];
        let pr = |e: &mut Self| rpr.map(|r| e.arbol.copia(r));
        for (k, x) in [("begin", ""), ("instr", instr), ("separate", ""), ("res", resultado), ("end", "")] {
            let mut r = self.e("r", &[]);
            if let Some(p) = pr(self) {
                r.hijos.push(Hijo::E(p));
            }
            match k {
                "instr" => {
                    let mut t = self.e("instrText", &[]);
                    t.poner_texto(&format!(" {x} "));
                    t.poner_atr("xml:space", "preserve");
                    r.hijos.push(Hijo::E(t));
                }
                "res" => r.hijos.extend(self.contenido(x)),
                _ => {
                    let f = self.e("fldChar", &[("fldCharType", k)]);
                    r.hijos.push(Hijo::E(f));
                }
            }
            v.push(r);
        }
        v
    }
    /// Page number, total pages or date at the cursor.
    pub fn insertar_campo(&mut self, sel: Seleccion, c: CampoNuevo, pagina: usize, total: usize) -> R<Seleccion> {
        let (instr, res) = match c {
            CampoNuevo::Pagina => ("PAGE".to_string(), pagina.to_string()),
            CampoNuevo::Paginas => ("NUMPAGES".to_string(), total.to_string()),
            CampoNuevo::Fecha => ("DATE \\@ \"dd/MM/yyyy\"".to_string(), ahora().get(..10).map(|f| format!("{}/{}/{}", &f[8..10], &f[5..7], &f[..4])).unwrap_or_default()),
        };
        self.meter_campo(sel, &instr, &res)
    }
    pub(super) fn meter_campo(&mut self, sel: Seleccion, instr: &str, res: &str) -> R<Seleccion> {
        self.paso(sel, false, |e| {
            let a = e.borrar_sel(sel)?;
            e.releer()?;
            let a = e.fuera_de_borrado(a);
            let (pp, k, mut x) = e.donde(a.p)?;
            let mut f = e.fuentes(a.p);
            let rpr = formato_en(&x, &f, a.i);
            let v = e.campo(instr, res, rpr.as_ref());
            meter_en(&mut e.arbol, &mut x, &mut f, a.i, v);
            e.poner_parrafo(pp, k, x);
            e.releer()?;
            let s = Sitio { p: a.p, i: (a.i + res.len() as u32).min(e.largo(a.p)) };
            Ok((s, s))
        })
    }
    /// Cross-reference to a bookmark: its text, or the page where it is.
    pub fn insertar_referencia(&mut self, sel: Seleccion, nombre: &str, pagina: Option<usize>) -> R<Seleccion> {
        let s = self.ir_a_marcador(nombre).ok_or("ese marcador ya no está")?;
        match pagina {
            Some(n) => self.meter_campo(sel, &format!("PAGEREF {nombre} \\h"), &n.to_string()),
            None => {
                let t: String = self.parrafo(s.p).map(|p| p.texto()).unwrap_or_default().trim().chars().take(200).collect();
                let t = if t.is_empty() { nombre.to_string() } else { t };
                self.meter_campo(sel, &format!("REF {nombre} \\h"), &t)
            }
        }
    }

    // ---------- Table of contents ----------

    /// Headings of the body for the table of contents: paragraph, level and text.
    pub fn titulos(&self) -> Vec<(u32, u8, String)> {
        let mut v = vec![];
        for s in &self.doc.secciones {
            for b in &s.bloques {
                let Bloque::Parrafo(p) = b else { continue };
                let Some(n) = p.prop.esquema.filter(|n| *n < 3) else { continue };
                let t: String = p.texto().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect();
                if !t.is_empty() && p.id != 0 {
                    v.push((p.id, n, t));
                }
            }
        }
        v
    }
    /// The existing table of contents: its element and where it is in the body.
    fn indice_actual(&self) -> Option<(u32, usize)> {
        let cuerpo = self.arbol.raiz.hijo("body")?;
        cuerpo.hijos.iter().enumerate().find_map(|(i, h)| {
            let Hijo::E(x) = h else { return None };
            let g = x.hijo("sdtPr")?.hijo("docPartObj")?.hijo("docPartGallery")?.atr("val")?;
            (x.es("sdt") && g == "Table of Contents").then_some((cuerpo.id, i))
        })
    }
    pub fn hay_indice(&self) -> bool {
        self.indice_actual().is_some()
    }
    /// The new table of contents, with its bookmarks on the headings. `pagina` gives the page of a paragraph.
    fn hacer_indice(&mut self, pagina: &dyn Fn(u32) -> Option<usize>) -> R<Elem> {
        let titulos = self.titulos();
        let ancho = self.doc.secciones.first().map_or(451., |s| s.ancho - s.margen[1] - s.margen[3]);
        let pos = ((ancho * 20.) as i32).to_string();
        let mut sdt = self.xml("<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val=\"Table of Contents\"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent/></w:sdt>");
        let mut cont = vec![];
        let tit = self.xml("<w:p><w:pPr><w:spacing w:before=\"240\" w:after=\"120\"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val=\"32\"/></w:rPr><w:t>Índice</w:t></w:r></w:p>");
        cont.push(tit);
        let n = titulos.len();
        for (k, (p, nivel, texto)) in titulos.into_iter().enumerate() {
            // Each heading carries its bookmark so the table of contents jumps to it.
            let marca = self.marca_indice(p);
            let mut par = self.xml(&format!(
                "<w:p><w:pPr><w:tabs><w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"{pos}\"/></w:tabs><w:spacing w:after=\"60\"/><w:ind w:left=\"{}\"/></w:pPr></w:p>",
                nivel as u32 * 220
            ));
            if k == 0 {
                par.hijos.extend(self.campo_inicio("TOC \\o \"1-3\" \\h \\z \\u"));
            }
            let mut h = self.e("hyperlink", &[("anchor", &marca), ("history", "1")]);
            let t = self.tirada(&texto, None);
            let tab = self.tirada("\t", None);
            let num = self.tirada(&pagina(p).map_or("?".into(), |n| n.to_string()), None);
            h.hijos.extend([Hijo::E(t), Hijo::E(tab), Hijo::E(num)]);
            par.hijos.push(Hijo::E(h));
            if k + 1 == n {
                let r = self.xml("<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
                par.hijos.push(Hijo::E(r));
            }
            cont.push(par);
        }
        if n == 0 {
            let p = self.xml("<w:p><w:r><w:t>No hay títulos: usa los estilos Título 1, 2 o 3.</w:t></w:r></w:p>");
            cont.push(p);
        }
        if let Some(c) = sdt.hijo_mut("sdtContent") {
            c.hijos = cont.into_iter().map(Hijo::E).collect();
        }
        Ok(sdt)
    }
    pub(super) fn campo_inicio(&mut self, instr: &str) -> Vec<Hijo> {
        let mut v = self.campo(instr, "", None);
        v.truncate(3);
        v.into_iter().map(Hijo::E).collect()
    }
    /// `_Toc…` bookmark of a heading, setting it if it has none.
    pub(super) fn marca_indice(&mut self, p: u32) -> String {
        let Ok((pp, i, mut x)) = self.donde(p) else { return String::new() };
        if let Some(n) = x.elems().filter(|y| y.es("bookmarkStart")).filter_map(|y| y.atr("name")).find(|n| n.starts_with("_Toc")) {
            return n;
        }
        let id = self.id_anotacion();
        let nombre = format!("_Toc{}", 100_000_000 + id.parse::<u64>().unwrap_or(0));
        let ini = self.e("bookmarkStart", &[("id", &id), ("name", &nombre)]);
        let fin = self.e("bookmarkEnd", &[("id", &id)]);
        let k = tras_ppr(&x);
        x.hijos.insert(k, Hijo::E(ini));
        x.hijos.push(Hijo::E(fin));
        self.poner_parrafo(pp, i, x);
        nombre
    }
    /// Puts the table of contents before the paragraph at the cursor, or updates it if there is one.
    pub fn insertar_indice(&mut self, sel: Seleccion, pagina: &dyn Fn(u32) -> Option<usize>) -> R<Seleccion> {
        if let Some((cuerpo, i)) = self.indice_actual() {
            return self.paso(sel, false, |e| {
                let x = e.hacer_indice(pagina)?;
                e.sust(cuerpo, i, 1, vec![Hijo::E(x)]);
                Ok(sel)
            });
        }
        let cuerpo = self.arbol.raiz.hijo("body").map(|b| b.id).ok_or("el documento no tiene cuerpo")?;
        let (padre, i, _) = self.donde(sel.1.p)?;
        if padre != cuerpo {
            return Err("el índice va fuera de tablas y cuadros".into());
        }
        self.paso(sel, false, |e| {
            let x = e.hacer_indice(pagina)?;
            e.sust(cuerpo, i, 0, vec![Hijo::E(x)]);
            Ok(sel)
        })
    }
}
