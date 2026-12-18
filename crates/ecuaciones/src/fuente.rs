//! La fuente matemática: constantes, corrección de cursiva, sitio de los acentos y variantes
//! que crecen, de la tabla MATH de OpenType. Se carga del sistema la primera vez que hace falta.
use dibujo::{Cara, Fuentes};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use swash::{tag_from_bytes, FontRef};

/// Fuentes con tabla MATH, de la más parecida a Word a la más corriente.
const CANDIDATAS: [&str; 6] = ["Cambria Math", "STIX Two Math", "Libertinus Math", "Latin Modern Math", "DejaVu Math TeX Gyre", "Noto Sans Math"];

/// Índices de las constantes, en el orden de la tabla `MathConstants`.
pub mod k {
    pub const ESCALA_INDICE: usize = 0;
    pub const ESCALA_INDICE2: usize = 1;
    pub const DELIM_MIN: usize = 2;
    pub const OPERADOR_GRANDE_MIN: usize = 3;
    pub const EJE: usize = 5;
    pub const ALTO_BASE_ACENTO: usize = 6;
    pub const SUB_BAJA: usize = 8;
    pub const SUB_TOPE_MAX: usize = 9;
    pub const SUB_CAIDA_MIN: usize = 10;
    pub const SUP_SUBE: usize = 11;
    pub const SUP_SUBE_APRETADO: usize = 12;
    pub const SUP_FONDO_MIN: usize = 13;
    pub const SUP_CAIDA_MAX: usize = 14;
    pub const SUBSUP_HUECO_MIN: usize = 15;
    pub const SUP_FONDO_MAX_CON_SUB: usize = 16;
    pub const ESPACIO_TRAS_INDICE: usize = 17;
    pub const LIM_ARRIBA_HUECO: usize = 18;
    pub const LIM_ARRIBA_SUBE: usize = 19;
    pub const LIM_ABAJO_HUECO: usize = 20;
    pub const LIM_ABAJO_BAJA: usize = 21;
    pub const PILA_ARRIBA: usize = 22;
    pub const PILA_ARRIBA_D: usize = 23;
    pub const PILA_ABAJO: usize = 24;
    pub const PILA_ABAJO_D: usize = 25;
    pub const PILA_HUECO: usize = 26;
    pub const PILA_HUECO_D: usize = 27;
    pub const ESTIRADO_HUECO_ARRIBA: usize = 30;
    pub const ESTIRADO_HUECO_ABAJO: usize = 31;
    pub const NUM_SUBE: usize = 32;
    pub const NUM_SUBE_D: usize = 33;
    pub const DEN_BAJA: usize = 34;
    pub const DEN_BAJA_D: usize = 35;
    pub const NUM_HUECO: usize = 36;
    pub const NUM_HUECO_D: usize = 37;
    pub const RAYA_FRACCION: usize = 38;
    pub const DEN_HUECO: usize = 39;
    pub const DEN_HUECO_D: usize = 40;
    pub const SESGADA_HUECO_H: usize = 41;
    pub const SESGADA_HUECO_V: usize = 42;
    pub const SOBRE_HUECO: usize = 43;
    pub const SOBRE_RAYA: usize = 44;
    pub const SOBRE_EXTRA: usize = 45;
    pub const BAJO_HUECO: usize = 46;
    pub const BAJO_RAYA: usize = 47;
    pub const BAJO_EXTRA: usize = 48;
    pub const RAIZ_HUECO: usize = 49;
    pub const RAIZ_HUECO_D: usize = 50;
    pub const RAIZ_RAYA: usize = 51;
    pub const RAIZ_EXTRA: usize = 52;
    pub const RAIZ_ANTES_GRADO: usize = 53;
    pub const RAIZ_TRAS_GRADO: usize = 54;
    pub const RAIZ_SUBE_GRADO: usize = 55;
    pub const N: usize = 56;
}

/// Valores razonables, en milésimas de cuerpo, para una fuente sin tabla MATH.
const POR_DEFECTO: [i16; k::N] = [
    70, 55, 1300, 1300, 150, 250, 450, 650, 150, 350, 50, 360, 290, 110, 250, 200, 350, 40, 110, 180, 170, 600, 440, 680, 350, 690, 200, 450, 300, 600, 200, 170, 400, 680, 340, 690,
    40, 120, 50, 40, 120, 350, 100, 120, 50, 50, 120, 50, 50, 50, 150, 50, 50, 280, -550, 60,
];

#[derive(Clone, Copy, Debug)]
pub struct Parte {
    pub glifo: u16,
    pub ini: u16,
    pub fin: u16,
    pub avance: u16,
    pub extensor: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Construccion {
    /// Variantes de menor a mayor, con lo que miden.
    pub variantes: Vec<(u16, u16)>,
    /// Piezas de abajo arriba (o de izquierda a derecha) para montar cualquier tamaño.
    pub montaje: Vec<Parte>,
}

pub struct Mat {
    pub cara: Arc<Cara>,
    pub upem: f32,
    /// Tiene tabla MATH: si no, las constantes son aproximadas y no hay variantes.
    pub propia: bool,
    k: [i16; k::N],
    italico: HashMap<u16, i16>,
    acento: HashMap<u16, i16>,
    vert: HashMap<u16, Construccion>,
    horiz: HashMap<u16, Construccion>,
    pub solape: u16,
    cajas: Mutex<HashMap<u16, [f32; 4]>>,
}

fn u16_(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]))
}
fn i16_(b: &[u8], i: usize) -> Option<i16> {
    u16_(b, i).map(|x| x as i16)
}
/// Glifos de una tabla de cobertura, en orden.
fn cobertura(b: &[u8], o: usize) -> Vec<u16> {
    let mut v = vec![];
    match u16_(b, o) {
        Some(1) => {
            let n = u16_(b, o + 2).unwrap_or(0) as usize;
            for i in 0..n {
                match u16_(b, o + 4 + 2 * i) {
                    Some(g) => v.push(g),
                    None => break,
                }
            }
        }
        Some(2) => {
            let n = u16_(b, o + 2).unwrap_or(0) as usize;
            for i in 0..n {
                let r = o + 4 + 6 * i;
                let (Some(a), Some(z), Some(ini)) = (u16_(b, r), u16_(b, r + 2), u16_(b, r + 4)) else { break };
                for g in a..=z.max(a) {
                    let k = ini as usize + (g - a) as usize;
                    if v.len() <= k {
                        v.resize(k + 1, 0);
                    }
                    v[k] = g;
                    if v.len() > 65_536 {
                        return v;
                    }
                }
            }
        }
        _ => {}
    }
    v
}
/// Tabla de valores (`MathValueRecord`) por glifo.
fn valores(b: &[u8], o: usize) -> HashMap<u16, i16> {
    let mut m = HashMap::new();
    let Some(c) = u16_(b, o) else { return m };
    let n = u16_(b, o + 2).unwrap_or(0) as usize;
    for (i, g) in cobertura(b, o + c as usize).into_iter().enumerate().take(n) {
        if let Some(v) = i16_(b, o + 4 + 4 * i) {
            m.insert(g, v);
        }
    }
    m
}
fn construcciones(b: &[u8], base: usize, cob: usize, n: usize, desde: usize) -> HashMap<u16, Construccion> {
    let mut m = HashMap::new();
    if cob == 0 {
        return m;
    }
    for (i, g) in cobertura(b, base + cob).into_iter().enumerate().take(n) {
        let Some(off) = u16_(b, desde + 2 * i).filter(|o| *o != 0) else { continue };
        let c = base + off as usize;
        let mut con = Construccion::default();
        let nv = u16_(b, c + 2).unwrap_or(0) as usize;
        for j in 0..nv.min(64) {
            if let (Some(v), Some(a)) = (u16_(b, c + 4 + 4 * j), u16_(b, c + 6 + 4 * j)) {
                con.variantes.push((v, a));
            }
        }
        if let Some(mo) = u16_(b, c).filter(|o| *o != 0) {
            let a = c + mo as usize;
            let np = u16_(b, a + 4).unwrap_or(0) as usize;
            for j in 0..np.min(32) {
                let p = a + 6 + 10 * j;
                let (Some(glifo), Some(ini), Some(fin), Some(avance), Some(fl)) = (u16_(b, p), u16_(b, p + 2), u16_(b, p + 4), u16_(b, p + 6), u16_(b, p + 8)) else { break };
                con.montaje.push(Parte { glifo, ini, fin, avance, extensor: fl & 1 != 0 });
            }
        }
        m.insert(g, con);
    }
    m
}

impl Mat {
    fn de(cara: Arc<Cara>) -> Mat {
        let f = cara.fuente();
        let upem = f.metrics(&[]).units_per_em.max(1) as f32;
        let mut m = Mat {
            upem,
            propia: false,
            k: POR_DEFECTO.map(|v| v),
            italico: HashMap::new(),
            acento: HashMap::new(),
            vert: HashMap::new(),
            horiz: HashMap::new(),
            solape: (upem * 0.02) as u16,
            cajas: Mutex::new(HashMap::new()),
            cara: cara.clone(),
        };
        // Las constantes por defecto están en milésimas: se pasan a unidades de la fuente.
        for (i, v) in m.k.iter_mut().enumerate() {
            if i > k::ESCALA_INDICE2 && i != k::RAIZ_SUBE_GRADO {
                *v = (*v as f32 * upem / 1000.) as i16;
            }
        }
        let Some(b) = f.table(tag_from_bytes(b"MATH")).filter(|b| b.len() > 10) else { return m };
        let (c, g, v) = (u16_(b, 4).unwrap_or(0) as usize, u16_(b, 6).unwrap_or(0) as usize, u16_(b, 8).unwrap_or(0) as usize);
        if c != 0 && b.len() >= c + 214 {
            for i in 0..4 {
                m.k[i] = i16_(b, c + 2 * i).unwrap_or(m.k[i]);
            }
            for i in 0..51 {
                m.k[4 + i] = i16_(b, c + 8 + 4 * i).unwrap_or(0);
            }
            m.k[k::RAIZ_SUBE_GRADO] = i16_(b, c + 212).unwrap_or(60);
            m.propia = true;
        }
        if g != 0 {
            if let Some(o) = u16_(b, g).filter(|o| *o != 0) {
                m.italico = valores(b, g + o as usize);
            }
            if let Some(o) = u16_(b, g + 2).filter(|o| *o != 0) {
                m.acento = valores(b, g + o as usize);
            }
        }
        if v != 0 {
            m.solape = u16_(b, v).unwrap_or(0);
            let (cv, ch) = (u16_(b, v + 2).unwrap_or(0) as usize, u16_(b, v + 4).unwrap_or(0) as usize);
            let (nv, nh) = (u16_(b, v + 6).unwrap_or(0) as usize, u16_(b, v + 8).unwrap_or(0) as usize);
            m.vert = construcciones(b, v, cv, nv, v + 10);
            m.horiz = construcciones(b, v, ch, nh, v + 10 + 2 * nv);
        }
        m
    }
    fn fuente(&self) -> FontRef<'_> {
        self.cara.fuente()
    }
    /// Constante en unidades de la fuente (o porcentaje, las de escala).
    pub fn k(&self, i: usize) -> f32 {
        self.k[i] as f32
    }
    pub fn glifo(&self, c: char) -> u16 {
        self.fuente().charmap().map(c)
    }
    pub fn avance(&self, g: u16) -> f32 {
        self.fuente().glyph_metrics(&[]).advance_width(g)
    }
    pub fn italico(&self, g: u16) -> f32 {
        self.italico.get(&g).copied().unwrap_or(0) as f32
    }
    pub fn acento(&self, g: u16) -> Option<f32> {
        self.acento.get(&g).map(|v| *v as f32)
    }
    pub fn vertical(&self, g: u16) -> Option<&Construccion> {
        self.vert.get(&g)
    }
    pub fn horizontal(&self, g: u16) -> Option<&Construccion> {
        self.horiz.get(&g)
    }
    /// Caja de tinta del glifo: x mínima, y mínima, x máxima, y máxima, en unidades de la fuente.
    pub fn caja(&self, g: u16) -> [f32; 4] {
        if let Some(c) = self.cajas.lock().ok().and_then(|m| m.get(&g).copied()) {
            return c;
        }
        let c = self.caja_glyf(g).unwrap_or_else(|| self.caja_dibujo(g));
        if let Ok(mut m) = self.cajas.lock() {
            if m.len() > 20_000 {
                m.clear();
            }
            m.insert(g, c);
        }
        c
    }
    fn caja_glyf(&self, g: u16) -> Option<[f32; 4]> {
        let f = self.fuente();
        let head = f.table(tag_from_bytes(b"head"))?;
        let loca = f.table(tag_from_bytes(b"loca"))?;
        let glyf = f.table(tag_from_bytes(b"glyf"))?;
        let largo = i16_(head, 50)? != 0;
        let i = g as usize;
        let (a, z) = if largo {
            let r = |k: usize| loca.get(4 * k..4 * k + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
            (r(i)?, r(i + 1)?)
        } else {
            (u16_(loca, 2 * i)? as usize * 2, u16_(loca, 2 * i + 2)? as usize * 2)
        };
        if z <= a {
            return Some([0.; 4]);
        }
        Some([i16_(glyf, a + 2)? as f32, i16_(glyf, a + 4)? as f32, i16_(glyf, a + 6)? as f32, i16_(glyf, a + 8)? as f32])
    }
    fn caja_dibujo(&self, g: u16) -> [f32; 4] {
        let mut cx = swash::scale::ScaleContext::new();
        let mut s = cx.builder(self.fuente()).size(self.upem).build();
        match s.scale_outline(g) {
            Some(o) => {
                let b = o.bounds();
                [b.min.x, b.min.y, b.max.x, b.max.y]
            }
            None => [0., 0., self.avance(g), self.upem * 0.7],
        }
    }
}

static FUENTE: Mutex<Option<Arc<Mat>>> = Mutex::new(None);

/// La fuente matemática, cargada la primera vez. Sin ninguna instalada, una corriente con
/// medidas aproximadas.
pub fn fuente(f: &mut Fuentes) -> Arc<Mat> {
    let mut g = FUENTE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(m) = g.as_ref() {
        return m.clone();
    }
    let m = CANDIDATAS
        .iter()
        .find_map(|n| {
            let c = f.exacta(n)?;
            let m = Mat::de(c);
            m.propia.then_some(m)
        })
        .unwrap_or_else(|| {
            let c = ["DejaVu Serif", "Liberation Serif", "Noto Serif"].iter().find_map(|n| f.exacta(n)).unwrap_or_else(|| f.buscar("Caladea", false, false));
            Mat::de(c)
        });
    let m = Arc::new(m);
    *g = Some(m.clone());
    m
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn tabla_math() {
        let mut f = Fuentes::default();
        let m = fuente(&mut f);
        if !m.propia {
            eprintln!("sin fuente matemática en el sistema: {}", m.cara.familia);
            return;
        }
        assert!(m.k(k::ESCALA_INDICE) > 40. && m.k(k::ESCALA_INDICE) < 100.);
        assert!(m.k(k::EJE) > 0.);
        let p = m.glifo('(');
        let c = m.vertical(p).expect("los paréntesis crecen");
        assert!(c.variantes.len() > 1);
        assert!(!c.montaje.is_empty());
        let s = m.glifo('∑');
        assert!(m.vertical(s).is_some_and(|c| !c.variantes.is_empty()));
        let x = m.glifo('∫');
        assert!(m.italico(x) > 0.);
        let caja = m.caja(m.glifo('x'));
        assert!(caja[3] > 0. && caja[2] > caja[0]);
        assert!(m.acento(m.glifo('\u{302}')).is_some());
    }
}
