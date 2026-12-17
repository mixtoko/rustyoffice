//! Texto con varios formatos en una o más líneas, para celdas e interfaz.
use dibujo::{Cara, Forma, Fuentes, Orden, Patron};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Tramo {
    pub texto: String,
    pub cara: Arc<Cara>,
    pub tam: f32,
    pub color: u32,
    pub subrayado: bool,
    pub tachado: bool,
    /// Fracción del cuerpo que sube la base.
    pub sube: f32,
}
#[derive(Clone, Debug)]
struct Pieza {
    x: f32,
    ancho: f32,
    tramo: usize,
    forma: Arc<Forma>,
}
#[derive(Clone, Debug, Default)]
pub struct Linea {
    piezas: Vec<Pieza>,
    pub ancho: f32,
    pub asc: f32,
    pub desc: f32,
}
impl Linea {
    pub fn alto(&self) -> f32 {
        self.asc + self.desc
    }
    pub fn pintar(&self, t: &[Tramo], x: f32, base: f32, o: &mut Vec<Orden>) {
        for p in &self.piezas {
            let t = &t[p.tramo];
            let y = base - t.sube * t.tam;
            o.push(Orden::Texto { x: x + p.x, y, tam: t.tam, color: t.color, forma: p.forma.clone(), giro: 0. });
            let mut raya = |y| {
                let g = (t.tam / 15.).max(0.6);
                o.push(Orden::Linea { x0: x + p.x, y0: y, x1: x + p.x + p.ancho, y1: y, grosor: g, color: t.color, patron: Patron::Continuo });
            };
            if t.subrayado {
                raya(base + t.tam * 0.12);
            }
            if t.tachado {
                raya(y - t.tam * 0.27);
            }
        }
    }
    fn medir(&mut self, t: &[Tramo], defecto: usize) {
        let m = |s: &mut Self, t: &Tramo| {
            s.asc = s.asc.max((t.cara.ascenso + t.cara.entrelinea + t.sube.max(0.)) * t.tam);
            s.desc = s.desc.max((t.cara.descenso - t.sube.min(0.)) * t.tam);
        };
        if self.piezas.is_empty() {
            if let Some(t) = t.get(defecto) {
                m(self, t);
            }
        }
        for i in 0..self.piezas.len() {
            m(self, &t[self.piezas[i].tramo]);
        }
        self.ancho = self.piezas.last().map_or(0., |p| p.x + p.ancho);
    }
}

/// Reparte en líneas. Sin `ancho`, los saltos de línea no cuentan.
pub fn componer(t: &[Tramo], ancho: Option<f32>, f: &mut Fuentes) -> Vec<Linea> {
    const MAX: usize = 2000;
    let mut v = vec![Linea::default()];
    let mut x = 0.;
    for (k, r) in t.iter().enumerate() {
        let Some(w) = ancho else {
            let s: String = r.texto.chars().filter(|c| *c != '\n' && *c != '\r').take(4000).collect();
            if !s.is_empty() {
                let forma = f.formar(&r.cara, &s);
                let a = forma.ancho * r.tam;
                v[0].piezas.push(Pieza { x, ancho: a, tramo: k, forma });
                x += a;
            }
            continue;
        };
        for (i, parrafo) in r.texto.split('\n').enumerate() {
            if v.len() > MAX {
                break;
            }
            if i > 0 {
                v.last_mut().expect("hay línea").medir(t, k);
                v.push(Linea::default());
                x = 0.;
            }
            for pal in parrafo.trim_end_matches('\r').split_inclusive(|c| c == ' ' || c == '-') {
                let mut resto = pal;
                while !resto.is_empty() && v.len() <= MAX {
                    let forma = f.formar(&r.cara, resto);
                    let a = forma.ancho * r.tam;
                    let sin = if resto.ends_with(' ') { f.ancho(&r.cara, resto.trim_end()) * r.tam } else { a };
                    let mut pon = |x: &mut f32, forma: Arc<Forma>, a| {
                        v.last_mut().expect("hay línea").piezas.push(Pieza { x: *x, ancho: a, tramo: k, forma });
                        *x += a;
                    };
                    if x + sin <= w + 0.01 {
                        pon(&mut x, forma, a);
                        break;
                    }
                    if x > 0. {
                        v.last_mut().expect("hay línea").medir(t, k);
                        v.push(Linea::default());
                        x = 0.;
                        continue;
                    }
                    let mut b = forma.byte_en((w / r.tam - 0.3).max(0.));
                    while b > 0 && !resto.is_char_boundary(b) {
                        b -= 1;
                    }
                    let b = if b == 0 { resto.chars().next().map_or(1, char::len_utf8) } else { b };
                    let forma = f.formar(&r.cara, &resto[..b]);
                    let a = forma.ancho * r.tam;
                    pon(&mut x, forma, a);
                    resto = &resto[b..];
                }
            }
        }
    }
    v.last_mut().expect("hay línea").medir(t, t.len().saturating_sub(1));
    v
}
