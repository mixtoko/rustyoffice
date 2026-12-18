//! Propiedades de Word 97 en forma de sprm (modificadores): carácter, párrafo, tabla y sección.
use crate::lectura::{u16_, u32_};

/// Recorre los sprm de un grpprl: código y operando. Se para en el primero que no cabe.
pub fn sprms(g: &[u8]) -> impl Iterator<Item = (u16, &[u8])> {
    let mut p = 0;
    std::iter::from_fn(move || {
        let s = u16_(g, p);
        if p + 2 > g.len() {
            return None;
        }
        let n = match s >> 13 {
            0 | 1 => 1,
            2 | 4 | 5 => 2,
            3 => 4,
            7 => 3,
            _ => match s {
                // Estos dos llevan el tamaño en dos bytes.
                0xD608 => u16_(g, p + 2) as usize + 1,
                0xC615 => {
                    let n = *g.get(p + 2)? as usize;
                    if n == 255 {
                        // sprmPChgTabs largo: se calcula con las tablas de quitar y añadir.
                        let q = p + 3;
                        let del = *g.get(q)? as usize;
                        let add = *g.get(q + 1 + 4 * del)? as usize;
                        2 + 4 * del + 3 * add
                    } else {
                        n + 1
                    }
                }
                _ => *g.get(p + 2)? as usize + 1,
            },
        };
        let d = g.get(p + 2..p + 2 + n)?;
        p += 2 + n;
        Some((s, d))
    })
}

/// Colores de los índices `ico` de Word.
pub const ICO: [u32; 17] = [
    0, 0x000000, 0x0000FF, 0x00FFFF, 0x00FF00, 0xFF00FF, 0xFF0000, 0xFFFF00, 0xFFFFFF, 0x000080, 0x008080, 0x008000,
    0x800080, 0x800000, 0x808000, 0x808080, 0xC0C0C0,
];

/// COLORREF: rojo, verde, azul y un byte que, a 0xFF, dice automático.
pub fn colorref(d: &[u8]) -> Option<u32> {
    let d = d.get(..4)?;
    (d[3] != 0xFF).then(|| (d[0] as u32) << 16 | (d[1] as u32) << 8 | d[2] as u32)
}
fn ico(i: u8) -> Option<u32> {
    (i > 0).then(|| ICO.get(i as usize).copied()).flatten()
}

/// Valor de una propiedad que se enciende y se apaga (negrita…): 0x80 es «como el estilo» y
/// 0x81 «lo contrario del estilo».
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Conmuta {
    #[default]
    Nada,
    Si,
    No,
    Contrario,
}
impl Conmuta {
    fn de(v: u8) -> Conmuta {
        match v {
            0 => Conmuta::No,
            1 => Conmuta::Si,
            0x81 => Conmuta::Contrario,
            _ => Conmuta::Nada,
        }
    }
    /// Valor efectivo sobre el del estilo.
    pub fn sobre(self, base: bool) -> bool {
        match self {
            Conmuta::Nada => base,
            Conmuta::Si => true,
            Conmuta::No => false,
            Conmuta::Contrario => !base,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Car {
    /// Negrita, cursiva, tachado, doble tachado, mayúsculas, versalitas, oculto, contorno.
    pub conm: [Conmuta; 8],
    pub subrayado: Option<u8>,
    /// Color: `Some(None)` es automático.
    pub color: Option<Option<u32>>,
    /// En medios puntos.
    pub tam: Option<u16>,
    pub pos: Option<u8>,
    pub fuente: Option<u16>,
    pub estilo: Option<u16>,
    pub resaltado: Option<u8>,
    pub fondo: Option<Option<u32>>,
    /// Carácter especial (nota, imagen, campo...).
    pub especial: bool,
    pub imagen: Option<u32>,
    pub ole: bool,
    pub simbolo: Option<(u16, u16)>,
    pub borrado: bool,
    pub espaciado: Option<i16>,
}
pub const NEGRITA: usize = 0;
pub const CURSIVA: usize = 1;
pub const TACHADO: usize = 2;
pub const DOBLE: usize = 3;
pub const MAYUS: usize = 4;
pub const VERSALITAS: usize = 5;
pub const OCULTO: usize = 6;

impl Car {
    pub fn aplicar(&mut self, g: &[u8]) {
        for (s, d) in sprms(g) {
            let b = d.first().copied().unwrap_or(0);
            let w = u16_(d, 0);
            match s {
                0x0835 => self.conm[NEGRITA] = Conmuta::de(b),
                0x0836 => self.conm[CURSIVA] = Conmuta::de(b),
                0x0837 => self.conm[TACHADO] = Conmuta::de(b),
                0x2A53 => self.conm[DOBLE] = Conmuta::de(b),
                0x083B => self.conm[MAYUS] = Conmuta::de(b),
                0x083A => self.conm[VERSALITAS] = Conmuta::de(b),
                0x083C => self.conm[OCULTO] = Conmuta::de(b),
                0x0838 => self.conm[7] = Conmuta::de(b),
                0x2A3E => self.subrayado = Some(b),
                0x2A42 => self.color = Some(ico(b)),
                0x6870 => self.color = Some(colorref(d)),
                0x4A43 => self.tam = Some(w),
                0x2A48 => self.pos = Some(b),
                0x4A4F => self.fuente = Some(w),
                0x4A30 => self.estilo = Some(w),
                0x2A0C => self.resaltado = Some(b),
                0x4866 => {
                    // Shd80: fondo en los bits 5-9 y trama en los 10-15.
                    let fondo = ico(((w >> 5) & 0x1F) as u8);
                    let delante = ico((w & 0x1F) as u8);
                    self.fondo = Some(if w >> 10 == 1 { delante } else { fondo });
                }
                0xCA71 => {
                    let d = d.get(1..).unwrap_or(&[]);
                    let trama = u16_(d, 8);
                    self.fondo = Some(if trama == 1 { colorref(d) } else { colorref(d.get(4..).unwrap_or(&[])) });
                }
                0x0855 => self.especial = b != 0,
                0x6A03 => self.imagen = Some(u32_(d, 0)),
                0x080A => self.ole = b != 0,
                0x6A09 => self.simbolo = Some((u16_(d, 0), u16_(d, 2))),
                0x0800 => self.borrado = b != 0,
                0x8840 => self.espaciado = Some(w as i16),
                _ => {}
            }
        }
    }
}

/// Borde: grosor en octavos de punto, tipo, color y separación en puntos.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Borde {
    pub grosor: u8,
    pub tipo: u8,
    pub color: Option<u32>,
    pub espacio: u8,
}
pub fn brc80(d: &[u8]) -> Borde {
    let d = &[d, &[0; 4]].concat()[..4];
    if d == [0xFF; 4] {
        return Borde::default();
    }
    Borde { grosor: d[0], tipo: d[1], color: ico(d[2]), espacio: d[3] & 0x1F }
}
pub fn brc(d: &[u8]) -> Borde {
    let d = &[d, &[0; 8]].concat()[..8];
    Borde { grosor: d[4], tipo: d[5], color: colorref(d), espacio: d[6] & 0x1F }
}

#[derive(Clone, Debug, Default)]
pub struct Tab {
    pub pos: i16,
    pub tipo: u8,
    pub relleno: u8,
}

#[derive(Clone, Debug, Default)]
pub struct Par {
    pub estilo: u16,
    pub alineacion: Option<u8>,
    pub junto_siguiente: bool,
    pub lineas_juntas: bool,
    pub salto_antes: bool,
    pub viudas: Option<bool>,
    pub nivel_lista: Option<u8>,
    pub lista: Option<u16>,
    pub izquierda: Option<i16>,
    pub derecha: Option<i16>,
    pub primera: Option<i16>,
    /// Interlineado: valor y si es múltiplo (240 = sencillo).
    pub linea: Option<(i16, bool)>,
    pub antes: Option<u16>,
    pub despues: Option<u16>,
    pub en_tabla: bool,
    pub fin_fila: bool,
    pub profundidad: Option<u32>,
    pub celda_interior: bool,
    pub fila_interior: bool,
    pub nivel_esquema: Option<u8>,
    pub tabs_fuera: Vec<i16>,
    pub tabs: Vec<Tab>,
    pub bordes: [Option<Borde>; 5],
    pub fondo: Option<Option<u32>>,
    /// Lo que dice de la fila de tabla, en el último párrafo de cada fila.
    pub fila: Option<Fila>,
}

fn tabs(p: &mut Par, d: &[u8]) {
    let mut i = 1;
    let del = d.get(i).copied().unwrap_or(0) as usize;
    i += 1;
    for k in 0..del {
        p.tabs_fuera.push(u16_(d, i + 2 * k) as i16);
    }
    i += 2 * del;
    let add = d.get(i).copied().unwrap_or(0) as usize;
    i += 1;
    for k in 0..add {
        let t = d.get(i + 2 * add + k).copied().unwrap_or(0);
        p.tabs.push(Tab { pos: u16_(d, i + 2 * k) as i16, tipo: t & 7, relleno: (t >> 3) & 7 });
    }
}

impl Par {
    pub fn aplicar(&mut self, g: &[u8]) {
        for (s, d) in sprms(g) {
            let b = d.first().copied().unwrap_or(0);
            let w = u16_(d, 0);
            match s {
                0x4600 => self.estilo = w,
                0x2403 | 0x2461 => self.alineacion = Some(b),
                0x2405 => self.lineas_juntas = b != 0,
                0x2406 => self.junto_siguiente = b != 0,
                0x2407 => self.salto_antes = b != 0,
                0x2431 => self.viudas = Some(b != 0),
                0x260A => self.nivel_lista = Some(b),
                0x460B => self.lista = Some(w),
                0x840F | 0x845E => self.izquierda = Some(w as i16),
                0x840E | 0x845D => self.derecha = Some(w as i16),
                0x8411 | 0x8460 => self.primera = Some(w as i16),
                0x6412 => self.linea = Some((w as i16, u16_(d, 2) == 1)),
                0xA413 => self.antes = Some(w),
                0xA414 => self.despues = Some(w),
                0x2416 => self.en_tabla = b != 0,
                0x2417 => self.fin_fila = b != 0,
                0x6649 => self.profundidad = Some(u32_(d, 0)),
                0x244B => self.celda_interior = b != 0,
                0x244C => self.fila_interior = b != 0,
                0x2640 => self.nivel_esquema = Some(b),
                0xC60D | 0xC615 => tabs(self, d),
                0x6424..=0x6427 => self.bordes[[0, 3, 2, 1][(s - 0x6424) as usize]] = Some(brc80(d)),
                0x6428 => self.bordes[4] = Some(brc80(d)),
                0xC64E..=0xC651 => self.bordes[[0, 3, 2, 1][(s - 0xC64E) as usize]] = Some(brc(&d[1..])),
                0xC652 => self.bordes[4] = Some(brc(&d[1..])),
                0x442D => {
                    let fondo = ico(((w >> 5) & 0x1F) as u8);
                    let delante = ico((w & 0x1F) as u8);
                    self.fondo = Some(if w >> 10 == 1 { delante } else { fondo });
                }
                0xC64D => {
                    let d = &d[1..];
                    self.fondo = Some(if u16_(d, 8) == 1 { colorref(d) } else { colorref(d.get(4..).unwrap_or(&[])) });
                }
                s if s >> 10 & 7 == 5 => self.fila.get_or_insert_with(Default::default).aplicar(s, d),
                _ => {}
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Celda {
    pub fusion_h: u8,
    pub fusion_v: u8,
    pub vertical: u8,
    /// Arriba, izquierda, abajo, derecha.
    pub bordes: [Option<Borde>; 4],
    pub fondo: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct Fila {
    pub bordes_celda: Vec<i16>,
    pub celdas: Vec<Celda>,
    pub alto: Option<i16>,
    pub cabecera: bool,
    pub no_partir: bool,
    pub alineacion: Option<u8>,
    pub margen: Option<i16>,
    /// Arriba, izquierda, abajo, derecha, interior horizontal y vertical.
    pub bordes: [Option<Borde>; 6],
}

impl Fila {
    fn aplicar(&mut self, s: u16, d: &[u8]) {
        let w = u16_(d, 0);
        match s {
            0xD608 => {
                // Operando: tamaño (2 bytes), número de celdas, sus bordes y sus TC80.
                let d = d.get(2..).unwrap_or(&[]);
                let n = d.first().copied().unwrap_or(0) as usize;
                self.bordes_celda = (0..=n).map(|k| u16_(d, 1 + 2 * k) as i16).collect();
                let tc = 1 + 2 * (n + 1);
                self.celdas = (0..n)
                    .map(|k| {
                        let t = d.get(tc + 20 * k..tc + 20 * k + 20);
                        match t {
                            Some(t) => {
                                let g = u16_(t, 0);
                                Celda {
                                    fusion_h: (g & 3) as u8,
                                    fusion_v: ((g >> 5) & 3) as u8,
                                    vertical: ((g >> 7) & 3) as u8,
                                    bordes: [Some(brc80(&t[4..8])), Some(brc80(&t[8..12])), Some(brc80(&t[12..16])), Some(brc80(&t[16..20]))],
                                    fondo: None,
                                }
                            }
                            None => Celda::default(),
                        }
                    })
                    .collect();
            }
            0x9407 => self.alto = Some(w as i16),
            0x3404 => self.cabecera = d.first() == Some(&1),
            0x3403 => self.no_partir = d.first() == Some(&1),
            0x5400 | 0x548A => self.alineacion = Some(w as u8),
            0x9602 => self.margen = Some(w as i16),
            0xD605 => {
                for k in 0..6 {
                    self.bordes[k] = d.get(1 + 4 * k..5 + 4 * k).map(brc80);
                }
            }
            0xD613 => {
                for k in 0..6 {
                    self.bordes[k] = d.get(1 + 8 * k..9 + 8 * k).map(brc);
                }
            }
            0xD609 => {
                let n = d.first().copied().unwrap_or(0) as usize / 2;
                for k in 0..n.min(self.celdas.len()) {
                    let v = u16_(d, 1 + 2 * k);
                    let fondo = ico(((v >> 5) & 0x1F) as u8);
                    let delante = ico((v & 0x1F) as u8);
                    self.celdas[k].fondo = if v >> 10 == 1 { delante } else { fondo };
                }
            }
            0xD612 => {
                let n = d.first().copied().unwrap_or(0) as usize / 10;
                for k in 0..n.min(self.celdas.len()) {
                    let x = &d[1 + 10 * k..];
                    self.celdas[k].fondo = if u16_(x, 8) == 1 { colorref(x) } else { colorref(x.get(4..).unwrap_or(&[])) };
                }
            }
            _ => {}
        }
    }
}

#[derive(Clone, Debug)]
pub struct Sec {
    pub ancho: u16,
    pub alto: u16,
    /// Arriba, derecha, abajo, izquierda (twips).
    pub margen: [i32; 4],
    pub cabecera: u16,
    pub pie: u16,
    pub columnas: u16,
    pub entre: u16,
    pub salto: u8,
    pub horizontal: bool,
    pub primera: bool,
    pub num_formato: u8,
    pub num_inicio: Option<u16>,
    pub vertical: u8,
}
impl Default for Sec {
    fn default() -> Self {
        Sec {
            ancho: 12240,
            alto: 15840,
            margen: [1440, 1800, 1440, 1800],
            cabecera: 720,
            pie: 720,
            columnas: 1,
            entre: 720,
            salto: 2,
            horizontal: false,
            primera: false,
            num_formato: 0,
            num_inicio: None,
            vertical: 0,
        }
    }
}
impl Sec {
    pub fn aplicar(&mut self, g: &[u8]) {
        let mut reinicia = false;
        let mut inicio = None;
        for (s, d) in sprms(g) {
            let w = u16_(d, 0);
            let b = d.first().copied().unwrap_or(0);
            match s {
                0xB01F => self.ancho = w,
                0xB020 => self.alto = w,
                0x9023 => self.margen[0] = w as i16 as i32,
                0xB022 => self.margen[1] = w as i32,
                0x9024 => self.margen[2] = w as i16 as i32,
                0xB021 => self.margen[3] = w as i32,
                0xB017 => self.cabecera = w,
                0xB018 => self.pie = w,
                0x500B => self.columnas = w.saturating_add(1),
                0x900C => self.entre = w,
                0x3009 => self.salto = b,
                0x301D => self.horizontal = b == 2,
                0x300A => self.primera = b != 0,
                0x300E => self.num_formato = b,
                0x3011 => reinicia = b != 0,
                0x501C => inicio = Some(w),
                0x301A => self.vertical = b,
                _ => {}
            }
        }
        if reinicia {
            self.num_inicio = Some(inicio.unwrap_or(1));
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn sprms_y_propiedades() {
        // Negrita, tamaño 24 medios puntos, color rojo por COLORREF.
        let g = [0x35, 0x08, 1, 0x43, 0x4A, 24, 0, 0x70, 0x68, 0xFF, 0, 0, 0];
        let mut c = Car::default();
        c.aplicar(&g);
        assert_eq!(c.conm[NEGRITA], Conmuta::Si);
        assert_eq!(c.tam, Some(24));
        assert_eq!(c.color, Some(Some(0xFF0000)));
        // Un sprm cortado no lee fuera.
        assert_eq!(sprms(&g[..g.len() - 1]).count(), 2);
        let mut p = Par::default();
        p.aplicar(&[0x03, 0x24, 1, 0x13, 0xA4, 0xF0, 0x00]);
        assert_eq!((p.alineacion, p.antes), (Some(1), Some(240)));
    }
}
