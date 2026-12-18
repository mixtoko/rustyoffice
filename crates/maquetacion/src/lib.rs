//! Reparte un documento de Word en páginas. Medidas en puntos.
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
/// Texto colocado: sirve para buscar, seleccionar y copiar.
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
/// Sitio del párrafo editable del que sale un texto.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Sale {
    /// Identificador del párrafo, o cero si no se edita.
    pub p: u32,
    /// Posición en `Parrafo::logico`.
    pub ini: u32,
    /// Vale por un solo carácter, sea lo que sea lo que enseña.
    pub fijo: bool,
    /// Idioma del texto, para la ortografía (`documento::idioma`).
    pub idioma: u16,
}
impl TextoPag {
    /// Posición en el párrafo de un byte de lo que se ve.
    pub fn sitio(&self, byte: usize) -> u32 {
        self.sale.ini + if self.sale.fijo { (byte > 0) as u32 } else { byte as u32 }
    }
    /// Última posición que abarca.
    pub fn hasta(&self) -> u32 {
        self.sale.ini + if self.sale.fijo { 1 } else { self.forma.texto.len() as u32 }
    }
}
#[derive(Clone, Debug)]
pub struct EnlacePag {
    pub caja: [f32; 4],
    pub destino: Arc<str>,
}
#[derive(Clone, Debug, Default)]
pub struct Pagina {
    pub ancho: f32,
    pub alto: f32,
    pub ordenes: Vec<Orden>,
    pub textos: Vec<TextoPag>,
    pub enlaces: Vec<EnlacePag>,
    /// Texto comentado; el destino es el comentario.
    pub comentarios: Vec<EnlacePag>,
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

/// Contenido con coordenadas relativas a su esquina.
#[derive(Clone, Debug, Default)]
pub(crate) struct Dibujado {
    pub ord: Vec<Orden>,
    pub textos: Vec<TextoPag>,
    pub enlaces: Vec<EnlacePag>,
    pub comentarios: Vec<EnlacePag>,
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
        self.ord.append(&mut d.ord);
        self.textos.append(&mut d.textos);
        self.enlaces.append(&mut d.enlaces);
        self.comentarios.append(&mut d.comentarios);
    }
}

/// Sube solo las letras que ocupan lo mismo en mayúscula, para no mover las posiciones.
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

/// `avance` recibe las primeras páginas en cuanto están, sin cabeceras, para enseñar algo pronto.
pub fn maquetar_con(d: &Documento, f: &mut Fuentes, avance: &mut dyn FnMut(Vec<Pagina>)) -> Vec<Pagina> {
    let (p, usa_total) = paginas::Motor::nuevo(d, f, None).todo(avance);
    if usa_total {
        let n = p.len();
        return paginas::Motor::nuevo(d, f, Some(n)).todo(&mut |_| {}).0;
    }
    p
}

/// Sitios desde los que se puede recomponer sin empezar por el principio.
#[derive(Default)]
pub struct Hitos(Vec<paginas::Hito>);

/// Como `maquetar`, pero prepara lo necesario para `retocar`.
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
/// Pone al día las páginas tras cambiar un solo párrafo del cuerpo. Si hay que componerlo
/// todo otra vez devuelve `false`, y las páginas siguen como estaban.
pub fn retocar(d: &Documento, f: &mut Fuentes, sec: usize, bloque: usize, p: &mut [Pagina], h: &mut Hitos) -> bool {
    paginas::Motor::nuevo(d, f, None).retocar(sec, bloque, p, &mut h.0)
}

#[cfg(test)]
mod pruebas;
