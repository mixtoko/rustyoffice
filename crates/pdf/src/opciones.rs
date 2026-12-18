//! Export options: metadata, bookmarks, links, comments and images.
use crate::{cadena, n, Escritor};
use std::collections::HashMap;
use std::fmt::Write;

/// How images are stored.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Calidad {
    /// As they come; JPEGs pass through untouched.
    SinPerdidas,
    /// Recompressed as JPEG with this quality (1 to 100).
    Jpeg(u8),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Imagenes {
    pub calidad: Calidad,
    /// Maximum dots per inch, relative to the size they are shown at.
    pub ppp: u32,
}
impl Default for Imagenes {
    fn default() -> Self {
        // More than 300 dots per inch is not noticeable.
        Imagenes { calidad: Calidad::SinPerdidas, ppp: 300 }
    }
}

/// Comment on part of a page.
#[derive(Clone, Debug, PartialEq)]
pub struct Nota {
    pub pagina: usize,
    /// x, y, width and height of what is commented; y from the top.
    pub caja: [f32; 4],
    pub texto: String,
}

/// Entry of the PDF reader's side outline.
#[derive(Clone, Debug, PartialEq)]
pub struct Marcador {
    pub titulo: String,
    /// 1 is the top level.
    pub nivel: u8,
    pub pagina: usize,
    /// From the top edge, in points.
    pub y: f32,
}

#[derive(Clone, Debug)]
pub struct Opciones {
    pub titulo: String,
    pub autor: String,
    pub asunto: String,
    pub marcadores: Vec<Marcador>,
    /// Clickable links, to the web and within the document.
    pub enlaces: bool,
    /// Target of internal links (`#nombre`): page and height from the top.
    pub destinos: HashMap<String, (usize, f32)>,
    /// Comments, which go as PDF notes.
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

/// Info dictionary.
pub(crate) fn info(op: &Opciones) -> String {
    let mut s = format!("<</Title {}/Producer(RustyOffice)", cadena(&op.titulo));
    for (k, v) in [("Author", &op.autor), ("Subject", &op.asunto)] {
        if !v.trim().is_empty() {
            let _ = write!(s, "/{k} {}", cadena(v.trim()));
        }
    }
    s + ">>"
}

/// Target within the document.
pub(crate) fn destino(paginas: &[(usize, f32)], pagina: usize, y: f32) -> Option<String> {
    let (id, alto) = *paginas.get(pagina)?;
    Some(format!("[{id} 0 R/XYZ null {} null]", n((alto - y).clamp(0., alto))))
}

/// Writes the bookmark tree and returns its object. `paginas`: object and height of each one.
pub(crate) fn esquema(w: &mut Escritor, m: &[Marcador], paginas: &[(usize, f32)]) -> Option<usize> {
    // Only those that lead to a page that exists; 10,000 at most.
    let m: Vec<&Marcador> = m.iter().filter(|x| x.pagina < paginas.len() && !x.titulo.trim().is_empty()).take(10_000).collect();
    if m.is_empty() {
        return None;
    }
    let raiz = w.reservar();
    let ids: Vec<usize> = m.iter().map(|_| w.reservar()).collect();
    // Parent of each one: the previous one with a lower level. Level jumps leave no gaps.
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
            // Negative: the reader shows it collapsed. Only the first level is expanded.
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

/// Note with a comment, at the corner of what is commented.
pub(crate) fn nota(caja: [f32; 4], texto: &str, alto: f32) -> String {
    let (x, y) = (caja[0] + caja[2], alto - caja[1]);
    let t: String = texto.chars().take(4000).collect();
    format!("<</Type/Annot/Subtype/Text/F 4/Name/Comment/C[1 .82 .2]/Rect[{} {} {} {}]/Contents {}>>", n(x), n(y - 16.), n(x + 16.), n(y), cadena(&t))
}
