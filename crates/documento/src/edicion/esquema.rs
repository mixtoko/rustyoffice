//! Lo que enseña el navegador: títulos, tablas, imágenes, comentarios y marcadores, y mover
//! capítulos enteros.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoEntrada {
    /// Con su nivel de esquema, desde 0.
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
    /// Dónde está: párrafo y posición.
    pub sitio: Sitio,
    /// Orden del párrafo en el documento.
    pub orden: usize,
}
const MAX_TEXTO: usize = 120;

fn corto(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(MAX_TEXTO).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Editor {
    /// Posición de un párrafo editable en el orden del documento.
    pub fn orden_de(&self, p: u32) -> Option<usize> {
        self.orden.get(&p).copied()
    }
    /// Todo lo del cuerpo, en orden. Se calcula una vez y luego se cambia por párrafos.
    pub fn esquema(&self) -> Vec<Entrada> {
        let mut v = vec![];
        let (mut tablas, mut imagenes) = (0, 0);
        let mut vistos = HashSet::new();
        for s in &self.doc.secciones {
            for b in &s.bloques {
                match b {
                    Bloque::Parrafo(p) => self.entradas(p, &mut imagenes, &mut vistos, &mut v),
                    Bloque::Tabla(t) => {
                        tablas += 1;
                        let mut primero = None;
                        let mut texto = String::new();
                        parrafos(std::slice::from_ref(b), &mut |p| {
                            if p.id != 0 && primero.is_none() {
                                primero = Some(p.id);
                            }
                            if texto.len() < MAX_TEXTO {
                                texto.push_str(&p.texto());
                                texto.push(' ');
                            }
                        });
                        if let Some(p) = primero {
                            let f = t.filas.len();
                            let c = t.rejilla.len().max(t.filas.first().map_or(0, |x| x.celdas.len()));
                            v.push(Entrada { tipo: TipoEntrada::Tabla, texto: format!("Tabla {tablas} ({f}×{c}): {}", corto(&texto)), sitio: Sitio { p, i: 0 }, orden: self.orden_de(p).unwrap_or(0) });
                        }
                        // Lo de dentro de las celdas también cuenta.
                        let mut dentro = vec![];
                        parrafos(std::slice::from_ref(b), &mut |p| dentro.push(p));
                        for p in dentro {
                            self.entradas(p, &mut imagenes, &mut vistos, &mut v);
                        }
                    }
                }
            }
        }
        v
    }
    /// Lo de un párrafo, para ponerlo al día tras escribir en él.
    pub fn esquema_de(&self, id: u32, imagenes_antes: usize) -> Vec<Entrada> {
        let mut v = vec![];
        let mut n = imagenes_antes;
        if let Some(p) = self.parrafo(id) {
            self.entradas(p, &mut n, &mut HashSet::new(), &mut v);
        }
        v
    }
    fn entradas(&self, p: &Parrafo, imagenes: &mut usize, vistos: &mut HashSet<String>, v: &mut Vec<Entrada>) {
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
                if matches!(o.dibujo, Dibujo::Imagen { .. } | Dibujo::Grafico(_) | Dibujo::Caja { .. } | Dibujo::Grupo(_)) {
                    *imagenes += 1;
                    let que = match o.dibujo {
                        Dibujo::Imagen { .. } => "Imagen",
                        Dibujo::Grafico(_) => "Gráfico",
                        Dibujo::Caja { .. } => "Cuadro",
                        _ => "Dibujo",
                    };
                    let alt = self.objeto_en(Sitio { p: p.id, i }).and_then(|x| self.texto_alternativo(x)).unwrap_or_default();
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
        // Marcadores que no son de Word (los suyos empiezan por _).
        if let Some(e) = self.arbol.raiz.buscar(p.id) {
            for m in e.elems().filter(|x| x.es("bookmarkStart")) {
                if let Some(n) = m.atr("name").filter(|n| !n.starts_with('_')) {
                    v.push(Entrada { tipo: TipoEntrada::Marcador, texto: corto(&n), sitio: Sitio { p: p.id, i: 0 }, orden });
                }
            }
        }
    }

    /// Sube (`d < 0`) o baja un título con todo lo que cuelga de él, por encima o por debajo
    /// del capítulo vecino del mismo nivel.
    pub fn mover_capitulo(&mut self, sel: Seleccion, titulo: u32, d: i32) -> R<Seleccion> {
        let cuerpo = self.arbol.raiz.hijo("body").ok_or("el documento no tiene cuerpo")?;
        let nivel = |id: u32| self.parrafo(id).and_then(|p| p.prop.esquema).filter(|_| self.parrafo(id).is_some_and(|p| !p.texto().trim().is_empty()));
        // Nivel de cada hijo del cuerpo; lo que no es un título, ninguno.
        let niveles: Vec<Option<u8>> = cuerpo.hijos.iter().map(|h| if let Hijo::E(x) = h { if x.es("p") { nivel(x.id) } else { None } } else { None }).collect();
        let fin_cuerpo = cuerpo.hijos.iter().rposition(|h| matches!(h, Hijo::E(x) if x.es("sectPr"))).unwrap_or(cuerpo.hijos.len());
        let k = cuerpo.hijos.iter().position(|h| matches!(h, Hijo::E(x) if x.id == titulo)).ok_or("solo se mueven los títulos del cuerpo")?;
        let n = niveles[k].ok_or("eso no es un título")?;
        let fin = |desde: usize| (desde + 1..fin_cuerpo).find(|j| niveles[*j].is_some_and(|m| m <= n)).unwrap_or(fin_cuerpo);
        let (a, b) = (k, fin(k));
        let (x, y, z) = if d < 0 {
            // El anterior del mismo nivel, sin pasar a uno de nivel más alto.
            let ant = (0..a).rev().find(|j| niveles[*j].is_some_and(|m| m <= n)).filter(|j| niveles[*j] == Some(n)).ok_or("no hay otro capítulo encima")?;
            (ant, a, b)
        } else {
            if b >= fin_cuerpo || niveles[b] != Some(n) {
                return Err("no hay otro capítulo debajo".into());
            }
            (a, b, fin(b))
        };
        // Un cambio de sección dentro movería también el papel.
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
