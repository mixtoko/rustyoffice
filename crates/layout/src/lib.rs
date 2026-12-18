//! Splits a Word document into pages. Measurements in points.
mod formula;
mod hyphenation;
mod paginas;
mod parrafo;
mod tabla;

use dibujo::{Forma, Fuentes, Orden};
use documento::Documento;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tras {
    Nada,
    Tab,
    Linea,
    Parrafo,
}
/// Placed text: used to search, select and copy.
#[derive(Clone, Debug)]
pub struct TextoPag {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub tam: f32,
    pub forma: Arc<Forma>,
    pub tras: Tras,
    pub sale: Sale,
}
/// Location of the editable paragraph a text comes from.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Sale {
    /// Paragraph identifier, or zero if it is not edited.
    pub p: u32,
    /// Position in `Parrafo::logico`.
    pub ini: u32,
    /// Counts as a single character, whatever it shows.
    pub fijo: bool,
    /// Language of the text, for spell checking (`documento::idioma`).
    pub idioma: u16,
}
impl TextoPag {
    /// Position in the paragraph of each byte of what is shown.
    pub fn sitio(&self, byte: usize) -> u32 {
        self.sale.ini + if self.sale.fijo { (byte > 0) as u32 } else { byte as u32 }
    }
    /// Last position it spans.
    pub fn hasta(&self) -> u32 {
        self.sale.ini + if self.sale.fijo { 1 } else { self.forma.texto.len() as u32 }
    }
}
#[derive(Clone, Debug)]
pub struct EnlacePag {
    pub caja: [f32; 4],
    /// In comments, their positions in `Documento::comentarios` separated by spaces.
    pub destino: Arc<str>,
}
/// Place on the page where a comment starts, to show it in the margin.
#[derive(Clone, Debug)]
pub struct Globo {
    pub x: f32,
    pub y: f32,
    pub h: f32,
    /// Position in `Documento::comentarios`.
    pub comentario: usize,
    pub datos: Arc<documento::Comentario>,
}
/// Image, shape or chart placed on the page, to select it and change it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObjetoPag {
    pub caja: [f32; 4],
    /// Paragraph and position of the object in it.
    pub sale: Sale,
    pub flotante: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Pagina {
    pub ancho: f32,
    pub alto: f32,
    pub ordenes: Vec<Orden>,
    pub textos: Vec<TextoPag>,
    pub enlaces: Vec<EnlacePag>,
    /// Commented text; the target is the comment.
    pub comentarios: Vec<EnlacePag>,
    /// Comments that start on the page, one per comment and in order.
    pub globos: Vec<Globo>,
    pub objetos: Vec<ObjetoPag>,
    pub tablas: Vec<TablaPag>,
}
impl Pagina {
    pub fn texto(&self) -> String {
        let mut s = String::new();
        for t in &self.textos {
            s.push_str(&t.forma.texto);
            match t.tras {
                Tras::Nada => {}
                Tras::Tab => s.push('\t'),
                Tras::Linea | Tras::Parrafo => s.push('\n'),
            }
        }
        s
    }
}

/// A table of the body on a page: its box, its column edges from the left of the box and its
/// first paragraph, to change the widths by dragging.
#[derive(Clone, Debug, PartialEq)]
pub struct TablaPag {
    pub caja: [f32; 4],
    pub bordes: Vec<f32>,
    pub p: u32,
}
/// Content with coordinates relative to its corner.
#[derive(Clone, Debug, Default)]
pub(crate) struct Dibujado {
    pub ord: Vec<Orden>,
    pub textos: Vec<TextoPag>,
    pub enlaces: Vec<EnlacePag>,
    pub comentarios: Vec<EnlacePag>,
    pub globos: Vec<Globo>,
    pub objetos: Vec<ObjetoPag>,
    pub tablas: Vec<TablaPag>,
}

/// Colour of each author of changes, like LibreOffice's.
pub fn color_autor(a: &str) -> u32 {
    const C: [u32; 9] = [0xC69200, 0x0646A2, 0x579D1C, 0x692B9D, 0xC5000B, 0x008080, 0x8C8400, 0x35556B, 0xD17600];
    let h = a.bytes().fold(5381u32, |h, b| h.wrapping_mul(33) ^ b as u32);
    C[h as usize % C.len()]
}

/// Updates the text of the comments without laying out the pages again.
pub fn refrescar_globos(d: &Documento, p: &mut [Pagina]) {
    for g in p.iter_mut().flat_map(|p| &mut p.globos) {
        if let Some(c) = d.comentarios.get(g.comentario) {
            if *g.datos != *c {
                g.datos = Arc::new(c.clone());
            }
        }
    }
}

pub fn mover(o: &mut Orden, dx: f32, dy: f32) {
    match o {
        Orden::Rect { x, y, .. }
        | Orden::Velo { x, y, .. }
        | Orden::Texto { x, y, .. }
        | Orden::Imagen { x, y, .. }
        | Orden::Recorte { x, y, .. } => {
            *x += dx;
            *y += dy;
        }
        Orden::Linea { x0, y0, x1, y1, .. } => {
            *x0 += dx;
            *x1 += dx;
            *y0 += dy;
            *y1 += dy;
        }
        Orden::Poligono { puntos, .. } => puntos.iter_mut().for_each(|p| {
            p.0 += dx;
            p.1 += dy;
        }),
        Orden::Figura(g) => g.transformar(&|p| (p.0 + dx, p.1 + dy)),
        Orden::FinRecorte => {}
    }
}

impl Dibujado {
    pub fn meter(&mut self, mut d: Dibujado, dx: f32, dy: f32) {
        d.ord.iter_mut().for_each(|o| mover(o, dx, dy));
        d.textos.iter_mut().for_each(|t| {
            t.x += dx;
            t.y += dy;
        });
        d.enlaces.iter_mut().chain(&mut d.comentarios).for_each(|e| {
            e.caja[0] += dx;
            e.caja[1] += dy;
        });
        d.globos.iter_mut().for_each(|g| {
            g.x += dx;
            g.y += dy;
        });
        self.globos.append(&mut d.globos);
        d.objetos.iter_mut().for_each(|o| {
            o.caja[0] += dx;
            o.caja[1] += dy;
        });
        self.objetos.append(&mut d.objetos);
        for mut t in d.tablas {
            t.caja[0] += dx;
            t.caja[1] += dy;
            // The rows of one table, one after another, make one box.
            match self.tablas.last_mut() {
                Some(u) if u.p == t.p && (u.caja[1] + u.caja[3] - t.caja[1]).abs() < 0.5 && u.bordes == t.bordes => u.caja[3] += t.caja[3],
                _ => self.tablas.push(t),
            }
        }
        self.ord.append(&mut d.ord);
        self.textos.append(&mut d.textos);
        self.enlaces.append(&mut d.enlaces);
        self.comentarios.append(&mut d.comentarios);
    }
}

/// Raises only the letters that take the same space in upper case, so positions do not move.
pub(crate) fn mayusculas(s: &str) -> String {
    s.chars()
        .map(|c| {
            let mut m = c.to_uppercase();
            m.next().filter(|x| m.next().is_none() && x.len_utf8() == c.len_utf8()).unwrap_or(c)
        })
        .collect()
}

pub fn maquetar(d: &Documento, f: &mut Fuentes) -> Vec<Pagina> {
    maquetar_con(d, f, &mut |_| {})
}

/// `avance` receives the first pages as soon as they are ready, without headers, to show something early.
pub fn maquetar_con(d: &Documento, f: &mut Fuentes, avance: &mut dyn FnMut(Vec<Pagina>)) -> Vec<Pagina> {
    let (p, usa_total) = paginas::Motor::nuevo(d, f, None).todo(avance);
    if usa_total {
        let n = p.len();
        return paginas::Motor::nuevo(d, f, Some(n)).todo(&mut |_| {}).0;
    }
    p
}

/// Places from which layout can resume without starting from the beginning.
#[derive(Default)]
pub struct Hitos(Vec<paginas::Hito>);

/// Like `maquetar`, but prepares what `retocar` needs.
pub fn maquetar_editable(d: &Documento, f: &mut Fuentes) -> (Vec<Pagina>, Hitos) {
    let mut m = paginas::Motor::nuevo(d, f, None);
    m.hitos = Some(vec![]);
    let (p, usa_total, h) = m.todo_con(&mut |_| {});
    if usa_total {
        let n = p.len();
        return (paginas::Motor::nuevo(d, f, Some(n)).todo(&mut |_| {}).0, Hitos::default());
    }
    (p, Hitos(h))
}
/// Updates the pages after changing a single body paragraph. If everything has to be laid out
/// again it returns `false`, and the pages stay as they were.
pub fn retocar(d: &Documento, f: &mut Fuentes, sec: usize, bloque: usize, p: &mut [Pagina], h: &mut Hitos) -> bool {
    paginas::Motor::nuevo(d, f, None).retocar(sec, bloque, p, &mut h.0)
}

/// Like `retocar`, after the paragraph at `bloque` was cut in two (Enter): the blocks after it
/// moved one place, so the milestones after it are moved too before looking for one that
/// did not change.
pub fn retocar_partido(d: &Documento, f: &mut Fuentes, sec: usize, bloque: usize, p: &mut [Pagina], h: &mut Hitos) -> bool {
    for x in &mut h.0 {
        x.mover(sec, bloque, 1);
    }
    paginas::Motor::nuevo(d, f, None).retocar(sec, bloque + 1, p, &mut h.0)
}

/// The pages from `desde` (at most `n`) laid out at once from the closest milestone, as an
/// approximation while the whole document is laid out again in another thread.
pub fn vistazo(d: &Documento, f: &mut Fuentes, desde: usize, n: usize, h: &Hitos) -> Option<(usize, Vec<Pagina>)> {
    paginas::Motor::nuevo(d, f, None).vistazo(desde, n, &h.0)
}

#[cfg(test)]
mod pruebas;
#[cfg(test)]
mod pruebas_maqueta;
#[cfg(test)]
mod tests_typography;
