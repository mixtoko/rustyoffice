//! Text with several formats on one or more lines, for cells and the interface.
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
    /// Fraction of the font size by which the baseline is raised.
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
    /// Pieces of the line in order: run, x from the line start, and shaped text.
    pub fn trozos(&self) -> impl Iterator<Item = (usize, f32, &Arc<Forma>)> {
        self.piezas.iter().map(|p| (p.tramo, p.x, &p.forma))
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

/// Splits into lines. Without `ancho`, line breaks do not count.
/// Stops splitting once it goes past `tope` in height: the rest would not be seen.
pub fn componer(t: &[Tramo], ancho: Option<f32>, tope: f32, f: &mut Fuentes) -> Vec<Linea> {
    const MAX: usize = 2000;
    let mut alto = 0f32;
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
            if v.len() > MAX || alto > tope {
                break;
            }
            if i > 0 {
                let u = v.last_mut().expect("hay línea");
                u.medir(t, k);
                alto += u.alto();
                v.push(Linea::default());
                x = 0.;
            }
            for pal in parrafo.trim_end_matches('\r').split_inclusive(|c| c == ' ' || c == '-') {
                let mut resto = pal;
                // A huge word is measured in pieces, always longer than a line.
                let trozo = ((w / r.tam.max(0.1)) as usize * 4 + 8).clamp(16, 1000);
                while !resto.is_empty() && v.len() <= MAX && alto <= tope {
                    let corte = resto.char_indices().nth(trozo).map_or(resto.len(), |c| c.0);
                    let (todo, cola) = (resto, &resto[corte..]);
                    let resto_t = &todo[..corte];
                    let forma = f.formar(&r.cara, resto_t);
                    let a = forma.ancho * r.tam;
                    let sin = if resto_t.ends_with(' ') { f.ancho(&r.cara, resto_t.trim_end()) * r.tam } else { a };
                    let mut pon = |x: &mut f32, forma: Arc<Forma>, a| {
                        v.last_mut().expect("hay línea").piezas.push(Pieza { x: *x, ancho: a, tramo: k, forma });
                        *x += a;
                    };
                    if x + sin <= w + 0.01 {
                        pon(&mut x, forma, a);
                        resto = cola;
                        continue;
                    }
                    if x > 0. {
                        let u = v.last_mut().expect("hay línea");
                        u.medir(t, k);
                        alto += u.alto();
                        v.push(Linea::default());
                        x = 0.;
                        continue;
                    }
                    let mut b = forma.byte_en((w / r.tam - 0.3).max(0.));
                    b = b.min(resto_t.len());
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

#[cfg(test)]
mod pruebas {
    use super::*;
    fn tramo(s: &str, f: &mut Fuentes) -> Vec<Tramo> {
        vec![Tramo { texto: s.into(), cara: f.buscar("Carlito", false, false), tam: 15., color: 0, subrayado: false, tachado: false, sube: 0. }]
    }
    #[test]
    fn palabra_enorme() {
        let mut f = Fuentes::default();
        let t = tramo(&"QUJDRE".repeat(5000), &mut f);
        let i = std::time::Instant::now();
        let v = componer(&t, Some(80.), 30., &mut f);
        assert!((2..5).contains(&v.len()) && v.iter().all(|l| l.ancho <= 80.1));
        let v = componer(&t, Some(80.), f32::INFINITY, &mut f);
        assert!(v.len() > 1000 && v.iter().all(|l| l.ancho <= 80.1));
        assert!(i.elapsed().as_secs() < 5);
    }
    #[test]
    fn no_pierde_letras() {
        let mut f = Fuentes::default();
        let s = format!("iii {} fin\nñandú-{}", "i".repeat(300), "ñ".repeat(90));
        let t = tramo(&s, &mut f);
        let v = componer(&t, Some(60.), f32::INFINITY, &mut f);
        let u: String = v.iter().flat_map(|l| l.piezas.iter().map(|p| p.forma.texto.to_string())).collect();
        assert_eq!(u, s.replace('\n', ""));
    }
}
