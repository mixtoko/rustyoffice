//! Comentarios: ponerlos sobre lo elegido, responder, cambiar, resolver y quitar.
//! También las piezas comunes para meter marcas en un punto del texto y crear partes.
use super::*;

const W14: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const W15: &str = "http://schemas.microsoft.com/office/word/2012/wordml";
const CABECERA: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

/// Mete elementos en una posición del párrafo, entre dos tiradas. Deja `f` al día.
pub(super) fn meter_en(a: &mut Arbol, p: &mut Elem, f: &mut Vec<Fuente>, i: u32, nuevos: Vec<Elem>) {
    aislar(a, p, f, i);
    let izq = tramos(f).filter(|(x, y)| y.id != 0 && x + y.largo == i && y.largo > 0).last().and_then(|(_, y)| camino(p, y.id));
    let der = tramos(f).find(|(x, y)| y.id != 0 && *x == i && y.largo > 0).and_then(|(_, y)| camino(p, y.id));
    let tras = izq.is_some();
    let (mut padre, mut k) = match (izq, der) {
        (Some(c), _) => (c[..c.len() - 2].to_vec(), c[c.len() - 2] + 1),
        (_, Some(c)) => (c[..c.len() - 2].to_vec(), c[c.len() - 2]),
        _ if i == 0 => (vec![], tras_ppr(p)),
        _ => (vec![], p.hijos.len()),
    };
    // Nada nuevo dentro de lo borrado: se sale del envoltorio.
    while p.en(&padre).is_some_and(|x| matches!(x.local(), "del" | "moveFrom")) {
        let Some(u) = padre.pop() else { break };
        k = if tras { u + 1 } else { u };
    }
    if let Some(x) = p.en_mut(&padre) {
        for (n, e) in nuevos.into_iter().enumerate() {
            x.hijos.insert(k + n, Hijo::E(e));
        }
    }
}

/// Identificador de párrafo de Word (`w14:paraId`): ocho cifras hexadecimales por debajo de 0x80000000.
pub(super) fn id_parrafo(semilla: u64) -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    let mut x = t ^ semilla.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    format!("{:08X}", (x as u32 & 0x7FFF_FFFF).max(1))
}

impl Editor {
    /// Parte relacionada con el documento, creándola vacía si no está, y cargada para editarla.
    pub(super) fn parte_editable(&mut self, tipo: &str, nombre: &str, contenido: &str, vacia: &str, rel: Option<&str>) -> R<usize> {
        if let Some(p) = self.parte_de(tipo) {
            return self.cargar_parte(&p).ok_or_else(|| "no se puede leer una parte del documento".into());
        }
        self.q.renovar();
        let dir = self.parte.rsplit_once('/').map_or("word", |d| d.0).to_string();
        let p = format!("{dir}/{nombre}.xml");
        if self.q.existe(&p) {
            return Err("el documento tiene una parte suelta con ese nombre".into());
        }
        let parte = self.parte.clone();
        let id = ooxml::partes::anadir_parte(&mut self.q, &parte, &p, vacia.as_bytes().to_vec(), tipo, contenido).map_err(err)?;
        if let Some(t) = rel {
            let r = ooxml::partes::rels_de(&parte);
            ooxml::partes::editar(&mut self.q, &r, |a| {
                for e in a.raiz.elems_mut() {
                    if e.atr("Id").as_deref() == Some(id.as_str()) {
                        e.poner_atr("Type", t);
                    }
                }
                Ok(())
            })
            .map_err(err)?;
        }
        self.cargar_parte(&p).ok_or_else(|| "no se puede leer una parte nueva".into())
    }
    fn partes_comentarios(&mut self) -> R<usize> {
        let vacia = format!("{CABECERA}<w:comments xmlns:w=\"{W}\" xmlns:w14=\"{W14}\"/>");
        self.parte_editable("comments", "comments", "application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml", &vacia, None)
    }
    fn partes_extendidas(&mut self) -> R<usize> {
        let vacia = format!("{CABECERA}<w15:commentsEx xmlns:w15=\"{W15}\"/>");
        self.parte_editable(
            "commentsExtended",
            "commentsExtended",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.commentsExtended+xml",
            &vacia,
            Some("http://schemas.microsoft.com/office/2011/relationships/commentsExtended"),
        )
    }
    /// Añade un hijo al final de la raíz de otra parte, para poder deshacerlo.
    fn anadir_a_parte(&mut self, k: usize, e: Elem) {
        let r = &self.otras[k].arbol.raiz;
        let (id, n) = (r.id, r.hijos.len());
        self.sust(id, n, 0, vec![Hijo::E(e)]);
    }
    /// Sustituye un elemento, esté donde esté.
    pub(super) fn cambiar_elem(&mut self, id: u32, nuevo: Option<Elem>) {
        let r = self.raiz(id);
        let Some(c) = r.camino(id) else { return };
        let Some((k, resto)) = c.split_last() else { return };
        let Some(padre) = r.en(resto).map(|x| x.id) else { return };
        self.sust(padre, *k, 1, nuevo.into_iter().map(Hijo::E).collect());
    }
    /// Párrafos de un comentario con su texto.
    fn parrafos_comentario(&mut self, texto: &str, para_id: &str) -> Vec<Hijo> {
        let lineas: Vec<&str> = texto.split('\n').collect();
        let n = lineas.len();
        let mut v = vec![];
        for (i, l) in lineas.into_iter().enumerate() {
            let mut p = self.e("p", &[]);
            if i + 1 == n {
                p.poner_atr("w14:paraId", para_id);
            }
            let pp = self.xml("<w:pPr><w:pStyle w:val=\"CommentText\"/></w:pPr>");
            p.hijos.push(Hijo::E(pp));
            if i == 0 {
                let r = self.xml("<w:r><w:rPr><w:rStyle w:val=\"CommentReference\"/></w:rPr><w:annotationRef/></w:r>");
                p.hijos.push(Hijo::E(r));
            }
            if !l.is_empty() {
                let r = self.tirada(l, None);
                p.hijos.push(Hijo::E(r));
            }
            v.push(Hijo::E(p));
        }
        v
    }
    fn nuevo_comentario(&mut self, k: usize, id: &str, texto: &str) -> String {
        let para = id_parrafo(self.sig_rev + self.sig);
        // La raíz tiene que saber qué es `w14`.
        let raiz = &mut self.otras[k].arbol.raiz;
        if raiz.atr("xmlns:w14").is_none() {
            raiz.poner_atr("xmlns:w14", W14);
            self.otras[k].sucia = true;
        }
        let pre = self.pre.clone();
        let mut c = self.e("comment", &[("id", id)]);
        c.poner_atr(&format!("{pre}:author"), &self.autor.clone());
        c.poner_atr(&format!("{pre}:date"), &ahora());
        let ini: String = self.autor.split_whitespace().filter_map(|p| p.chars().next()).take(3).collect();
        c.poner_atr(&format!("{pre}:initials"), &ini);
        let t: String = texto.replace("\r\n", "\n").chars().filter(|c| !c.is_control() || *c == '\n').take(20_000).collect();
        c.hijos = self.parrafos_comentario(&t, &para);
        self.anadir_a_parte(k, c);
        para
    }
    /// Comentario sobre lo elegido; sin nada elegido, sobre la palabra del cursor.
    pub fn comentar(&mut self, sel: Seleccion, texto: &str) -> R<Seleccion> {
        let (mut a, mut b) = self.ordenada(sel);
        if a == b {
            let t = self.logico(a.p);
            a.i = saltar(&t, (a.i as usize + 1).min(t.len()), -1, true) as u32;
            b.i = saltar(&t, a.i as usize, 1, true) as u32;
            while b.i > a.i && t[..b.i as usize].ends_with(' ') {
                b.i -= 1;
            }
        }
        if a == b {
            return Err("elige el texto que quieres comentar".into());
        }
        let k = self.partes_comentarios()?;
        self.paso(sel, false, |e| {
            let id = e.id_anotacion();
            let ini = e.e("commentRangeStart", &[("id", &id)]);
            let fin = e.e("commentRangeEnd", &[("id", &id)]);
            let r = e.xml(&format!("<w:r><w:rPr><w:rStyle w:val=\"CommentReference\"/></w:rPr><w:commentReference w:id=\"{id}\"/></w:r>"));
            let (pb, ib, mut x) = e.donde(b.p)?;
            let mut f = e.fuentes(b.p);
            meter_en(&mut e.arbol, &mut x, &mut f, b.i, vec![fin, r]);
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
            e.nuevo_comentario(k, &id, texto);
            Ok((a, b))
        })
    }
    /// Elementos de los documentos que llevan un identificador de comentario.
    fn marcas_comentario(&self, id: &str) -> Vec<(u32, &'static str)> {
        let mut v = vec![];
        let mut mirar = |r: &Elem| {
            r.recorrer(&mut |x| {
                let que = match x.local() {
                    "commentRangeStart" => "ini",
                    "commentRangeEnd" => "fin",
                    "commentReference" => "ref",
                    _ => return,
                };
                if x.atr("id").as_deref() == Some(id) {
                    v.push((x.id, que));
                }
            })
        };
        mirar(&self.arbol.raiz);
        self.otras.iter().filter(|p| !p.nombre.contains("comments")).for_each(|p| mirar(&p.arbol.raiz));
        v
    }
    fn elem_comentario(&self, idx: usize) -> R<(String, u32, usize)> {
        let c = self.doc.comentarios.get(idx).ok_or("ese comentario ya no está")?;
        let k = self.otras.iter().position(|p| p.arbol.raiz.local() == "comments").ok_or("no hay comentarios")?;
        let mut e = None;
        self.otras[k].arbol.raiz.recorrer(&mut |x| {
            if e.is_none() && x.es("comment") && x.atr("id").as_deref() == Some(c.id.as_str()) {
                e = Some(x.id);
            }
        });
        Ok((c.id.clone(), e.ok_or("ese comentario ya no está")?, k))
    }
    /// `w14:paraId` del último párrafo de un comentario, poniéndoselo si no tiene.
    fn para_id_de(&mut self, elem: u32) -> String {
        let Some(mut c) = self.raiz(elem).buscar(elem).cloned() else { return String::new() };
        if let Some(p) = c.elems().filter(|x| x.es("p")).last() {
            if let Some(i) = p.atr("paraId") {
                return i;
            }
        }
        let nuevo = id_parrafo(elem as u64);
        let Some(p) = c.elems_mut().filter(|x| x.es("p")).last() else { return String::new() };
        p.poner_atr("w14:paraId", &nuevo);
        if let Some(k) = self.parte_de_id(elem) {
            let raiz = &mut self.otras[k].arbol.raiz;
            if raiz.atr("xmlns:w14").is_none() {
                raiz.poner_atr("xmlns:w14", W14);
                self.otras[k].sucia = true;
            }
        }
        self.cambiar_elem(elem, Some(c));
        nuevo
    }
    /// Pone o cambia la entrada de un comentario en `commentsExtended`.
    fn extender(&mut self, para: &str, padre: Option<&str>, hecho: Option<bool>) -> R<()> {
        let k = self.partes_extendidas()?;
        let mut existe = None;
        self.otras[k].arbol.raiz.recorrer(&mut |x| {
            if x.es("commentEx") && x.atr("paraId").as_deref() == Some(para) {
                existe = Some(x.clone());
            }
        });
        let pre = self.otras[k].arbol.raiz.prefijo().to_string();
        let mut e = match &existe {
            Some(x) => x.clone(),
            None => {
                let mut e = self.arbol.nuevo(&format!("{pre}:commentEx"));
                e.poner_atr(&format!("{pre}:paraId"), para);
                e.poner_atr(&format!("{pre}:done"), "0");
                e
            }
        };
        if let Some(p) = padre {
            e.poner_atr(&format!("{pre}:paraIdParent"), p);
        }
        if let Some(h) = hecho {
            e.poner_atr(&format!("{pre}:done"), if h { "1" } else { "0" });
        }
        match existe {
            Some(x) => self.cambiar_elem(x.id, Some(e)),
            None => self.anadir_a_parte(k, e),
        }
        Ok(())
    }
    /// Responde a un comentario: otro con el mismo texto marcado.
    pub fn responder(&mut self, sel: Seleccion, idx: usize, texto: &str) -> R<Seleccion> {
        let raiz = self.doc.comentarios.get(idx).and_then(|c| c.padre).unwrap_or(idx);
        let (cid, elem, k) = self.elem_comentario(raiz)?;
        self.paso(sel, false, |e| {
            let id = e.id_anotacion();
            // Las marcas van junto a las del comentario al que responde.
            for (m, que) in e.marcas_comentario(&cid) {
                let nuevo = match que {
                    "ini" => e.e("commentRangeStart", &[("id", &id)]),
                    "fin" => e.e("commentRangeEnd", &[("id", &id)]),
                    _ => e.xml(&format!("<w:r><w:rPr><w:rStyle w:val=\"CommentReference\"/></w:rPr><w:commentReference w:id=\"{id}\"/></w:r>")),
                };
                let r = e.raiz(m);
                let Some(c) = r.camino(m) else { continue };
                // La referencia va en su tirada: la nueva, detrás de ella.
                let c = if que == "ref" && c.len() > 1 { c[..c.len() - 1].to_vec() } else { c };
                let Some((i, resto)) = c.split_last() else { continue };
                let Some(padre) = r.en(resto).map(|x| x.id) else { continue };
                e.sust(padre, i + 1, 0, vec![Hijo::E(nuevo)]);
            }
            let padre = e.para_id_de(elem);
            let para = e.nuevo_comentario(k, &id, texto);
            e.extender(&padre, None, None)?;
            e.extender(&para, Some(&padre), None)?;
            Ok(sel)
        })
    }
    pub fn cambiar_comentario(&mut self, sel: Seleccion, idx: usize, texto: &str) -> R<Seleccion> {
        let (_, elem, _) = self.elem_comentario(idx)?;
        self.paso(sel, false, |e| {
            let mut c = e.raiz(elem).buscar(elem).cloned().ok_or("ese comentario ya no está")?;
            let para = c.elems().filter(|x| x.es("p")).last().and_then(|p| p.atr("paraId")).unwrap_or_else(|| id_parrafo(elem as u64));
            let t: String = texto.replace("\r\n", "\n").chars().filter(|c| !c.is_control() || *c == '\n').take(20_000).collect();
            c.hijos = e.parrafos_comentario(&t, &para);
            e.cambiar_elem(elem, Some(c));
            Ok(sel)
        })
    }
    pub fn resolver_comentario(&mut self, sel: Seleccion, idx: usize, hecho: bool) -> R<Seleccion> {
        let (_, elem, _) = self.elem_comentario(idx)?;
        self.paso(sel, false, |e| {
            let para = e.para_id_de(elem);
            e.extender(&para, None, Some(hecho))?;
            Ok(sel)
        })
    }
    /// Quita un comentario con sus respuestas y sus marcas en el texto.
    pub fn borrar_comentario(&mut self, sel: Seleccion, idx: usize) -> R<Seleccion> {
        let mut todos = vec![idx];
        todos.extend((0..self.doc.comentarios.len()).filter(|i| self.doc.comentarios[*i].padre == Some(idx)));
        let v: Vec<(String, u32)> = todos.iter().filter_map(|i| self.elem_comentario(*i).ok()).map(|x| (x.0, x.1)).collect();
        self.paso(sel, false, |e| {
            for (cid, elem) in v {
                let para = e.raiz(elem).buscar(elem).and_then(|c| c.elems().filter(|x| x.es("p")).last().and_then(|p| p.atr("paraId")));
                for (m, que) in e.marcas_comentario(&cid) {
                    // La referencia se lleva su tirada si no tiene más.
                    let r = e.raiz(m);
                    let quita = match r.camino(m) {
                        Some(c) if que == "ref" && c.len() > 1 => r.en(&c[..c.len() - 1]).filter(|t| t.es("r") && t.elems().all(|x| matches!(x.local(), "rPr" | "commentReference"))).map_or(m, |t| t.id),
                        _ => m,
                    };
                    e.cambiar_elem(quita, None);
                }
                e.cambiar_elem(elem, None);
                if let Some(p) = para {
                    let mut ex = None;
                    for o in &e.otras {
                        o.arbol.raiz.recorrer(&mut |x| {
                            if x.es("commentEx") && x.atr("paraId").as_deref() == Some(p.as_str()) {
                                ex = Some(x.id);
                            }
                        });
                    }
                    if let Some(x) = ex {
                        e.cambiar_elem(x, None);
                    }
                }
            }
            Ok(sel)
        })
    }
    /// Comentario que abarca una posición.
    pub fn comentario_en(&self, s: Sitio) -> Option<usize> {
        let p = self.parrafo(s.p)?;
        let mut q = 0;
        let mut ultimo = None;
        for t in &p.trozos {
            let fin = q + t.cont.largo() as u32;
            if let Some(c) = &t.prop.comentario {
                if q <= s.i && s.i <= fin {
                    ultimo = c.split(' ').filter_map(|i| i.parse().ok()).next();
                    if s.i < fin {
                        break;
                    }
                }
            }
            q = fin;
        }
        ultimo
    }
}
