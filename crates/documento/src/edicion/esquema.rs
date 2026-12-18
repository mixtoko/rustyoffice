//! What the navigator shows: headings, tables, images, comments and bookmarks, and moving
//! whole chapters.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoEntrada {
    /// With its outline level, from 0.
    Titulo(u8),
    Tabla,
    Imagen,
    Comentario,
    Marcador,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Entrada {
    pub tipo: TipoEntrada,
    pub texto: String,
    /// Where it is: paragraph and position.
    pub sitio: Sitio,
    /// Order of the paragraph in the document.
    pub orden: usize,
}
const MAX_TEXTO: usize = 120;

fn corto(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(MAX_TEXTO).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What is only in the XML: alternative texts of drawings and bookmarks of each paragraph.
#[derive(Default)]
struct Extra {
    alts: HashMap<u32, String>,
    marcas: HashMap<u32, Vec<String>>,
}
impl Extra {
    fn leer(&mut self, e: &Elem, p: u32) {
        let p = if e.es("p") { e.id } else { p };
        if e.es("bookmarkStart") {
            // Word's own (hidden) ones start with _.
            if let Some(n) = e.atr("name").filter(|n| !n.starts_with('_')) {
                self.marcas.entry(p).or_default().push(n);
            }
        } else if e.es("drawing") {
            if let Some(d) = e.elems().find(|m| m.es("inline") || m.es("anchor")).and_then(|m| m.hijo("docPr")).and_then(|d| d.atr("descr")) {
                self.alts.insert(e.id, d);
            }
        }
        for h in e.elems() {
            self.leer(h, p);
        }
    }
}

impl Editor {
    /// Position of an editable paragraph in document order.
    pub fn orden_de(&self, p: u32) -> Option<usize> {
        self.orden.get(&p).copied()
    }
    /// Everything in the body, in order. Computed once and then changed block by block.
    pub fn esquema(&self) -> Vec<Entrada> {
        let mut x = Extra::default();
        x.leer(&self.arbol.raiz, 0);
        let mut v = vec![];
        let (mut tablas, mut imagenes) = (0, 0);
        for s in &self.doc.secciones {
            for b in &s.bloques {
                self.entradas_bloque(b, &mut tablas, &mut imagenes, &x, &mut v);
            }
        }
        v
    }
    /// The content of a body block after changing it: the paragraphs it has and their entries.
    pub fn esquema_bloque(&self, sec: usize, b: usize, tablas_antes: usize, imagenes_antes: usize) -> Option<(Vec<u32>, Vec<Entrada>)> {
        let x = self.doc.secciones.get(sec)?.bloques.get(b)?;
        let mut ids = vec![];
        parrafos(std::slice::from_ref(x), &mut |p| ids.push(p.id));
        // One search for the whole block: its element under the body.
        let mut extra = Extra::default();
        if let Some(c) = ids.iter().find(|i| **i != 0).and_then(|i| self.arbol.raiz.camino(*i)) {
            if let Some(e) = self.arbol.raiz.en(&c[..c.len().min(2)]) {
                extra.leer(e, 0);
            }
        }
        let mut v = vec![];
        let (mut t, mut i) = (tablas_antes, imagenes_antes);
        self.entradas_bloque(x, &mut t, &mut i, &extra, &mut v);
        Some((ids, v))
    }
    fn entradas_bloque(&self, b: &Bloque, tablas: &mut usize, imagenes: &mut usize, x: &Extra, v: &mut Vec<Entrada>) {
        let mut vistos = HashSet::new();
        match b {
            Bloque::Parrafo(p) => self.entradas(p, imagenes, &mut vistos, x, v),
            Bloque::Tabla(t) => {
                *tablas += 1;
                let mut primero = None;
                let mut texto = String::new();
                let mut dentro = vec![];
                parrafos(std::slice::from_ref(b), &mut |p| {
                    if p.id != 0 && primero.is_none() {
                        primero = Some(p.id);
                    }
                    if texto.len() < MAX_TEXTO {
                        texto.push_str(&p.texto());
                        texto.push(' ');
                    }
                    dentro.push(p);
                });
                if let Some(p) = primero {
                    let f = t.filas.len();
                    let c = t.rejilla.len().max(t.filas.first().map_or(0, |x| x.celdas.len()));
                    v.push(Entrada { tipo: TipoEntrada::Tabla, texto: format!("Tabla {tablas} ({f}×{c}): {}", corto(&texto)), sitio: Sitio { p, i: 0 }, orden: self.orden_de(p).unwrap_or(0) });
                }
                // What is inside the cells counts too.
                for p in dentro {
                    self.entradas(p, imagenes, &mut vistos, x, v);
                }
            }
        }
    }
    fn entradas(&self, p: &Parrafo, imagenes: &mut usize, vistos: &mut HashSet<String>, x: &Extra, v: &mut Vec<Entrada>) {
        if p.id == 0 {
            return;
        }
        let orden = self.orden_de(p.id).unwrap_or(0);
        let texto = p.texto();
        if let Some(n) = p.prop.esquema {
            if !texto.trim().is_empty() {
                let marca = p.marca.as_ref().map(|m| format!("{} ", m.texto)).unwrap_or_default();
                v.push(Entrada { tipo: TipoEntrada::Titulo(n), texto: corto(&format!("{marca}{texto}")), sitio: Sitio { p: p.id, i: 0 }, orden });
            }
        }
        let mut i = 0u32;
        for t in &p.trozos {
            if let Cont::Objeto(o) = &t.cont {
                if matches!(o.dibujo, Dibujo::Imagen { .. } | Dibujo::Grafico(_) | Dibujo::Caja { .. } | Dibujo::Grupo(_) | Dibujo::Figura { .. }) {
                    *imagenes += 1;
                    let que = match o.dibujo {
                        Dibujo::Imagen { .. } => "Imagen",
                        Dibujo::Grafico(_) => "Gráfico",
                        Dibujo::Caja { .. } => "Cuadro",
                        Dibujo::Figura { .. } => "Forma",
                        _ => "Dibujo",
                    };
                    // The drawing comes from the sources of the paragraph, without searching the tree.
                    let id = tramos(&p.fuentes).find(|(a, y)| *a == i && !y.texto && y.largo == 1).map(|x| x.1.id);
                    let alt = id.and_then(|i| x.alts.get(&i).cloned()).unwrap_or_default();
                    let texto = if alt.is_empty() { format!("{que} {imagenes}") } else { format!("{que} {imagenes}: {}", corto(&alt)) };
                    v.push(Entrada { tipo: TipoEntrada::Imagen, texto, sitio: Sitio { p: p.id, i }, orden });
                }
            }
            if let Some(c) = &t.prop.comentario {
                for k in c.split(' ') {
                    if vistos.insert(k.to_string()) {
                        if let Some(x) = k.parse::<usize>().ok().and_then(|k| self.doc.comentarios.get(k)) {
                            let quien = if x.autor.is_empty() { String::new() } else { format!("{}: ", x.autor) };
                            v.push(Entrada { tipo: TipoEntrada::Comentario, texto: corto(&format!("{quien}{}", x.texto)), sitio: Sitio { p: p.id, i }, orden });
                        }
                    }
                }
            }
            i += t.cont.largo() as u32;
        }
        for n in x.marcas.get(&p.id).into_iter().flatten() {
            v.push(Entrada { tipo: TipoEntrada::Marcador, texto: corto(n), sitio: Sitio { p: p.id, i: 0 }, orden });
        }
    }

    /// Moves a heading up (`d < 0`) or down with everything hanging from it, above or below
    /// the neighbouring chapter of the same level.
    pub fn mover_capitulo(&mut self, sel: Seleccion, titulo: u32, d: i32) -> R<Seleccion> {
        let cuerpo = self.arbol.raiz.hijo("body").ok_or("el documento no tiene cuerpo")?;
        let nivel = |id: u32| self.parrafo(id).and_then(|p| p.prop.esquema).filter(|_| self.parrafo(id).is_some_and(|p| !p.texto().trim().is_empty()));
        // Level of each child of the body; what is not a heading, none.
        let niveles: Vec<Option<u8>> = cuerpo.hijos.iter().map(|h| if let Hijo::E(x) = h { if x.es("p") { nivel(x.id) } else { None } } else { None }).collect();
        let fin_cuerpo = cuerpo.hijos.iter().rposition(|h| matches!(h, Hijo::E(x) if x.es("sectPr"))).unwrap_or(cuerpo.hijos.len());
        let k = cuerpo.hijos.iter().position(|h| matches!(h, Hijo::E(x) if x.id == titulo)).ok_or("solo se mueven los títulos del cuerpo")?;
        let n = niveles[k].ok_or("eso no es un título")?;
        let fin = |desde: usize| (desde + 1..fin_cuerpo).find(|j| niveles[*j].is_some_and(|m| m <= n)).unwrap_or(fin_cuerpo);
        let (a, b) = (k, fin(k));
        let (x, y, z) = if d < 0 {
            // The previous one of the same level, without crossing into one of a higher level.
            let ant = (0..a).rev().find(|j| niveles[*j].is_some_and(|m| m <= n)).filter(|j| niveles[*j] == Some(n)).ok_or("no hay otro capítulo encima")?;
            (ant, a, b)
        } else {
            if b >= fin_cuerpo || niveles[b] != Some(n) {
                return Err("no hay otro capítulo debajo".into());
            }
            (a, b, fin(b))
        };
        // A section change inside would also move the paper.
        let corta = cuerpo.hijos[x..z].iter().any(|h| matches!(h, Hijo::E(e) if e.hijo("pPr").is_some_and(|q| q.hijo("sectPr").is_some())));
        if corta {
            return Err("el capítulo cruza un cambio de sección".into());
        }
        let id = cuerpo.id;
        let mut v: Vec<Hijo> = cuerpo.hijos[y..z].to_vec();
        v.extend(cuerpo.hijos[x..y].iter().cloned());
        self.paso(sel, false, |e| {
            e.sust(id, x, z - x, v);
            Ok(sel)
        })
    }
}
