//! Opciones de exportación: metadatos, marcadores, enlaces, comentarios e imágenes.
use crate::{cadena, n, Escritor};
use std::collections::HashMap;
use std::fmt::Write;

/// Cómo se guardan las imágenes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Calidad {
    /// Como vienen; las JPEG pasan tal cual.
    SinPerdidas,
    /// Se vuelven a comprimir en JPEG con esta calidad (1 a 100).
    Jpeg(u8),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Imagenes {
    pub calidad: Calidad,
    /// Puntos por pulgada como mucho, sobre el tamaño con que se ven.
    pub ppp: u32,
}
impl Default for Imagenes {
    fn default() -> Self {
        // Más de 300 puntos por pulgada no se nota.
        Imagenes { calidad: Calidad::SinPerdidas, ppp: 300 }
    }
}

/// Comentario sobre una parte de una página.
#[derive(Clone, Debug, PartialEq)]
pub struct Nota {
    pub pagina: usize,
    /// x, y, ancho y alto de lo comentado; y desde arriba.
    pub caja: [f32; 4],
    pub texto: String,
}

/// Entrada del índice lateral del lector de PDF.
#[derive(Clone, Debug, PartialEq)]
pub struct Marcador {
    pub titulo: String,
    /// 1 es el nivel más alto.
    pub nivel: u8,
    pub pagina: usize,
    /// Desde el borde de arriba, en puntos.
    pub y: f32,
}

#[derive(Clone, Debug)]
pub struct Opciones {
    pub titulo: String,
    pub autor: String,
    pub asunto: String,
    pub marcadores: Vec<Marcador>,
    /// Enlaces que se pueden pulsar, a la web y dentro del documento.
    pub enlaces: bool,
    /// Destino de los enlaces internos (`#nombre`): página y altura desde arriba.
    pub destinos: HashMap<String, (usize, f32)>,
    /// Comentarios, que van como notas del PDF.
    pub notas: Vec<Nota>,
    pub imagenes: Imagenes,
}
impl Default for Opciones {
    fn default() -> Self {
        Opciones { titulo: String::new(), autor: String::new(), asunto: String::new(), marcadores: vec![], enlaces: true, destinos: HashMap::new(), notas: vec![], imagenes: Imagenes::default() }
    }
}
impl Opciones {
    pub fn con_titulo(t: &str) -> Opciones {
        Opciones { titulo: t.into(), ..Default::default() }
    }
}

/// Diccionario de información.
pub(crate) fn info(op: &Opciones) -> String {
    let mut s = format!("<</Title {}/Producer(RustyOffice)", cadena(&op.titulo));
    for (k, v) in [("Author", &op.autor), ("Subject", &op.asunto)] {
        if !v.trim().is_empty() {
            let _ = write!(s, "/{k} {}", cadena(v.trim()));
        }
    }
    s + ">>"
}

/// Destino dentro del documento.
pub(crate) fn destino(paginas: &[(usize, f32)], pagina: usize, y: f32) -> Option<String> {
    let (id, alto) = *paginas.get(pagina)?;
    Some(format!("[{id} 0 R/XYZ null {} null]", n((alto - y).clamp(0., alto))))
}

/// Escribe el árbol de marcadores y devuelve su objeto. `paginas`: objeto y alto de cada una.
pub(crate) fn esquema(w: &mut Escritor, m: &[Marcador], paginas: &[(usize, f32)]) -> Option<usize> {
    // Solo los que llevan a una página que existe; como mucho 10 000.
    let m: Vec<&Marcador> = m.iter().filter(|x| x.pagina < paginas.len() && !x.titulo.trim().is_empty()).take(10_000).collect();
    if m.is_empty() {
        return None;
    }
    let raiz = w.reservar();
    let ids: Vec<usize> = m.iter().map(|_| w.reservar()).collect();
    // Padre de cada uno: el anterior de nivel menor. Los saltos de nivel no dejan huecos.
    let mut padre: Vec<Option<usize>> = vec![None; m.len()];
    let mut pila: Vec<usize> = vec![];
    for i in 0..m.len() {
        while pila.last().is_some_and(|&j| m[j].nivel >= m[i].nivel) {
            pila.pop();
        }
        padre[i] = pila.last().copied();
        pila.push(i);
    }
    let mut por_padre: HashMap<Option<usize>, Vec<usize>> = HashMap::new();
    for i in 0..m.len() {
        por_padre.entry(padre[i]).or_default().push(i);
    }
    for i in 0..m.len() {
        let hermanos = &por_padre[&padre[i]];
        let k = hermanos.iter().position(|x| *x == i).unwrap_or(0);
        let mut s = format!("<</Title {}/Parent {} 0 R", cadena(m[i].titulo.trim()), padre[i].map_or(raiz, |p| ids[p]));
        if k > 0 {
            let _ = write!(s, "/Prev {} 0 R", ids[hermanos[k - 1]]);
        }
        if let Some(x) = hermanos.get(k + 1) {
            let _ = write!(s, "/Next {} 0 R", ids[*x]);
        }
        if let Some(h) = por_padre.get(&Some(i)) {
            // Negativo: el lector lo enseña cerrado. Solo se abre el primer nivel.
            let _ = write!(s, "/First {} 0 R/Last {} 0 R/Count -{}", ids[h[0]], ids[h[h.len() - 1]], h.len());
        }
        if let Some(d) = destino(paginas, m[i].pagina, m[i].y) {
            let _ = write!(s, "/Dest{d}");
        }
        s.push_str(">>");
        w.poner(ids[i], &s);
    }
    let arriba = &por_padre[&None];
    w.poner(raiz, &format!("<</Type/Outlines/First {} 0 R/Last {} 0 R/Count {}>>", ids[arriba[0]], ids[arriba[arriba.len() - 1]], arriba.len()));
    Some(raiz)
}

/// Nota con un comentario, en la esquina de lo comentado.
pub(crate) fn nota(caja: [f32; 4], texto: &str, alto: f32) -> String {
    let (x, y) = (caja[0] + caja[2], alto - caja[1]);
    let t: String = texto.chars().take(4000).collect();
    format!("<</Type/Annot/Subtype/Text/F 4/Name/Comment/C[1 .82 .2]/Rect[{} {} {} {}]/Contents {}>>", n(x), n(y - 16.), n(x + 16.), n(y), cadena(&t))
}
