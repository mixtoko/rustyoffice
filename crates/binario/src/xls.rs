//! Excel 97-2003 (.xls, BIFF8) y Excel 95 (BIFF5) a XLSX.
//!
//! Se recorre el flujo `Workbook` una sola vez por subflujo: primero lo global (fuentes,
//! formatos, XF, cadenas compartidas, nombres) y luego cada hoja desde su posición.
mod formula;
mod funciones;
mod salida;

use crate::cfb::Cfb;
use crate::lectura::{cp1252, u16_, u32_, L};
use crate::Resultado;
use std::collections::HashMap;

/// Hojas como mucho: más es un archivo roto o malicioso.
const MAX_HOJAS: usize = 4096;

/// Traduce un .xls a XLSX en memoria.
pub fn a_xlsx(b: &[u8]) -> Resultado {
    if b.len() > crate::MAX_ARCHIVO {
        return Err("El archivo es demasiado grande para abrirlo con seguridad.".into());
    }
    let c = Cfb::abrir(b)?;
    let w = c
        .flujo("Workbook")
        .or_else(|| c.flujo("Book"))
        .ok_or("No es una hoja de Excel: le falta el libro.")?;
    if cifrado(&w) {
        return Err(crate::CIFRADO.into());
    }
    let l = leer(&w)?;
    salida::xlsx(&l)
}

/// ¿Tiene el libro un registro FILEPASS (contraseña de apertura) antes de acabar lo global?
pub fn cifrado(w: &[u8]) -> bool {
    Registros::new(w).take(10_000).take_while(|r| r.0 != 0x000A).any(|r| r.0 == 0x002F)
}

/// Registros de BIFF: tipo y datos.
#[derive(Clone, Copy)]
pub(crate) struct Registros<'a> {
    b: &'a [u8],
    pub p: usize,
}
impl<'a> Registros<'a> {
    fn new(b: &'a [u8]) -> Self {
        Registros { b, p: 0 }
    }
    fn en(b: &'a [u8], p: usize) -> Self {
        Registros { b, p }
    }
    /// Los CONTINUE que siguen al registro actual.
    fn continuaciones(&mut self) -> Vec<&'a [u8]> {
        let mut o = vec![];
        while let Some((0x003C, d)) = self.clone().next() {
            o.push(d);
            self.next();
        }
        o
    }
}
impl<'a> Iterator for Registros<'a> {
    type Item = (u16, &'a [u8]);
    fn next(&mut self) -> Option<Self::Item> {
        let t = u16_(self.b, self.p);
        let n = u16_(self.b, self.p + 2) as usize;
        let d = self.b.get(self.p + 4..self.p + 4 + n)?;
        self.p += 4 + n;
        Some((t, d))
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Fuente {
    /// En veinteavos de punto.
    pub alto: u16,
    pub negrita: bool,
    pub cursiva: bool,
    pub tachado: bool,
    pub subrayado: u8,
    /// 1 superíndice, 2 subíndice.
    pub posicion: u16,
    pub color: u16,
    pub nombre: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct Bordes {
    /// Izquierda, derecha, arriba, abajo y diagonal: estilo y color.
    pub lados: [(u8, u16); 5],
    /// 1 bajando, 2 subiendo, 3 ambas.
    pub diagonal: u8,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Xf {
    pub fuente: u16,
    pub formato: u16,
    pub bloqueada: bool,
    pub oculta: bool,
    pub h: u8,
    pub v: u8,
    pub ajuste: bool,
    pub giro: u8,
    pub sangria: u8,
    pub encoger: bool,
    pub bordes: Bordes,
    pub patron: u8,
    pub delante: u16,
    pub detras: u16,
}

/// Cadena con tramos de formato: (carácter UTF-16 donde empieza, fuente).
#[derive(Debug, Clone, Default)]
pub(crate) struct Cadena {
    pub texto: String,
    pub tramos: Vec<(u16, u16)>,
}

#[derive(Debug, Clone)]
pub(crate) enum Valor {
    Vacio,
    Num(f64),
    Sst(u32),
    Texto(String),
    Bool(bool),
    Error(u8),
    Formula(Box<Formula>),
}

#[derive(Debug, Clone)]
pub(crate) struct Formula {
    pub texto: Option<String>,
    pub resultado: Valor,
    /// Celda base de una fórmula compartida o matricial (PtgExp) aún sin resolver.
    pub exp: Option<(u16, u16)>,
    /// Rango de una fórmula matricial, en su celda de arriba a la izquierda.
    pub matriz: Option<[u16; 4]>,
}

#[derive(Debug, Clone)]
pub(crate) struct Celda {
    pub f: u16,
    pub c: u16,
    pub xf: u16,
    pub v: Valor,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Fila {
    pub alto: f64,
    /// Alto puesto a mano (si no, Excel lo ajusta al contenido).
    pub propio: bool,
    pub oculta: bool,
    pub xf: Option<u16>,
    pub nivel: u8,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Columna {
    pub de: u16,
    pub a: u16,
    pub ancho: f64,
    pub xf: u16,
    pub oculta: bool,
    pub nivel: u8,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Enlace {
    /// Primera fila, última, primera columna, última.
    pub rango: [u16; 4],
    pub url: Option<String>,
    pub lugar: Option<String>,
    pub nota: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Pagina {
    pub margenes: [Option<f64>; 4],
    pub papel: Option<u16>,
    pub escala: Option<u16>,
    pub horizontal: bool,
    pub ajustar: bool,
    pub ajuste: (u16, u16),
    pub encabezado: String,
    pub pie: String,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Hoja {
    pub nombre: String,
    /// 0 visible, 1 oculta, 2 muy oculta.
    pub estado: u8,
    pub tipo: u8,
    pub pos: u32,
    pub celdas: Vec<Celda>,
    pub filas: HashMap<u16, Fila>,
    pub columnas: Vec<Columna>,
    pub combinadas: Vec<[u16; 4]>,
    pub enlaces: Vec<Enlace>,
    /// Celda, autor y texto.
    pub notas: Vec<(u16, u16, String, String)>,
    /// Filas y columnas inmovilizadas.
    pub panel: Option<(u16, u16)>,
    pub sin_rejilla: bool,
    pub derecha_izquierda: bool,
    pub seleccionada: bool,
    pub zoom: Option<u16>,
    pub ancho_defecto: Option<f64>,
    pub ancho_base: Option<u16>,
    pub alto_defecto: Option<f64>,
    pub pagina: Pagina,
    pub filtro: Option<[u16; 4]>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Nombre {
    pub nombre: String,
    /// Hoja (base 0) si es local.
    pub hoja: Option<u16>,
    pub oculto: bool,
    pub funcion: bool,
    pub formula: Option<String>,
    rgce: Vec<u8>,
    extra: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Libro {
    pub biff8: bool,
    pub f1904: bool,
    pub fuentes: Vec<Fuente>,
    pub formatos: Vec<(u16, String)>,
    pub xfs: Vec<Xf>,
    pub paleta: Vec<u32>,
    pub sst: Vec<Cadena>,
    pub hojas: Vec<Hoja>,
    pub nombres: Vec<Nombre>,
    /// Referencias externas (XTI): libro, primera y última hoja.
    pub externas: Vec<(u16, i16, i16)>,
    /// Libros referenciados: ¿es este mismo?, ¿es de complementos?, nombres externos.
    pub libros: Vec<(bool, bool, Vec<String>)>,
    pub activa: u16,
    /// Nombres de las hojas, para las fórmulas (las hojas se leen fuera de `hojas`).
    pub nombres_hoja: Vec<String>,
    pub avisos: Vec<String>,
    /// Fórmulas que no se pudieron traducir y se quedan como valor.
    pub sin_traducir: usize,
}

impl Libro {
    pub fn aviso(&mut self, a: &str) {
        if !self.avisos.iter().any(|x| x == a) {
            self.avisos.push(a.into());
        }
    }
    /// Color RGB de un índice de paleta; `None` es automático.
    pub fn color(&self, i: u16) -> Option<u32> {
        const BASE: [u32; 8] = [0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF];
        match i {
            0..=7 => Some(BASE[i as usize]),
            8..=63 => self.paleta.get(i as usize - 8).copied(),
            _ => None,
        }
    }
    /// Cadena de BIFF: en BIFF8 con su byte de opciones (UTF-16 o Latin-1); en BIFF5, de un byte.
    fn cadena(&self, l: &mut L, largo16: bool) -> Option<String> {
        let n = if largo16 { l.u16()? as usize } else { l.u8()? as usize };
        self.chars(l, n)
    }
    fn chars(&self, l: &mut L, n: usize) -> Option<String> {
        if self.biff8 {
            let op = l.u8()?;
            l.chars(n, op & 1 != 0)
        } else {
            Some(cp1252(l.bytes(n)?))
        }
    }
}

pub(crate) const PALETA: [u32; 56] = [
    0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF, 0x800000, 0x008000, 0x000080,
    0x808000, 0x800080, 0x008080, 0xC0C0C0, 0x808080, 0x9999FF, 0x993366, 0xFFFFCC, 0xCCFFFF, 0x660066, 0xFF8080,
    0x0066CC, 0xCCCCFF, 0x000080, 0xFF00FF, 0xFFFF00, 0x00FFFF, 0x800080, 0x800000, 0x008080, 0x0000FF, 0x00CCFF,
    0xCCFFFF, 0xCCFFCC, 0xFFFF99, 0x99CCFF, 0xFF99CC, 0xCC99FF, 0xFFCC99, 0x3366FF, 0x33CCCC, 0x99CC00, 0xFFCC00,
    0xFF9900, 0xFF6600, 0x666699, 0x969696, 0x003366, 0x339966, 0x003300, 0x333300, 0x993300, 0x993366, 0x333399,
    0x333333,
];

/// Lee una cadena de caracteres repartida en trozos (registro y sus CONTINUE). Al saltar de
/// trozo en mitad de los caracteres, el trozo nuevo empieza con su propio byte de opciones.
struct Trozos<'a> {
    s: Vec<&'a [u8]>,
    i: usize,
    p: usize,
}
impl<'a> Trozos<'a> {
    fn byte(&mut self) -> Option<u8> {
        loop {
            let s = self.s.get(self.i)?;
            if let Some(&v) = s.get(self.p) {
                self.p += 1;
                return Some(v);
            }
            self.i += 1;
            self.p = 0;
        }
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes([self.byte()?, self.byte()?]))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes([self.byte()?, self.byte()?, self.byte()?, self.byte()?]))
    }
    fn salta(&mut self, mut n: usize) -> Option<()> {
        while n > 0 {
            let s = self.s.get(self.i)?;
            let k = n.min(s.len() - self.p.min(s.len()));
            if k == 0 {
                self.i += 1;
                self.p = 0;
                continue;
            }
            self.p += k;
            n -= k;
        }
        Some(())
    }
    fn chars(&mut self, mut n: usize, mut anchos: bool) -> Option<String> {
        let mut o = String::with_capacity(n.min(4096));
        let mut u = vec![];
        while n > 0 {
            let s = self.s.get(self.i)?;
            let ancho = if anchos { 2 } else { 1 };
            let caben = (s.len() - self.p.min(s.len())) / ancho;
            if caben == 0 {
                self.i += 1;
                let s = self.s.get(self.i)?;
                anchos = s.first()? & 1 != 0;
                self.p = 1;
                continue;
            }
            let k = caben.min(n);
            let b = &s[self.p..self.p + k * ancho];
            if anchos {
                u.extend(b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])));
            } else {
                // Lo que vaya en UTF-16 antes se vuelca primero, para no desordenar.
                o.extend(char::decode_utf16(u.drain(..)).map(|c| c.unwrap_or('\u{FFFD}')));
                o.extend(b.iter().map(|&c| c as char));
            }
            self.p += k * ancho;
            n -= k;
        }
        o.extend(char::decode_utf16(u.drain(..)).map(|c| c.unwrap_or('\u{FFFD}')));
        Some(o)
    }
}

/// SST: cadenas compartidas, con sus tramos de formato y lo extendido (fonética) saltado.
fn leer_sst(d: &[u8], cont: Vec<&[u8]>) -> Vec<Cadena> {
    let total = u32_(d, 4) as usize;
    let mut s = vec![d.get(8..).unwrap_or(&[])];
    s.extend(cont);
    let tope: usize = s.iter().map(|s| s.len()).sum::<usize>() / 3 + 1;
    let mut t = Trozos { s, i: 0, p: 0 };
    let mut o = Vec::with_capacity(total.min(tope));
    for _ in 0..total.min(tope) {
        let r = (|| {
            let n = t.u16()? as usize;
            let op = t.byte()?;
            let runs = if op & 8 != 0 { t.u16()? as usize } else { 0 };
            let ext = if op & 4 != 0 { t.u32()? as usize } else { 0 };
            let texto = t.chars(n, op & 1 != 0)?;
            let mut tramos = Vec::with_capacity(runs.min(1024));
            for _ in 0..runs {
                tramos.push((t.u16()?, t.u16()?));
            }
            t.salta(ext)?;
            Some(Cadena { texto, tramos })
        })();
        match r {
            Some(c) => o.push(c),
            None => break,
        }
    }
    o
}

fn rk(v: u32) -> f64 {
    let x = if v & 2 != 0 { (v as i32 >> 2) as f64 } else { f64::from_bits(((v & 0xFFFF_FFFC) as u64) << 32) };
    if v & 1 != 0 {
        x / 100.
    } else {
        x
    }
}

pub(crate) fn leer(w: &[u8]) -> Result<Libro, String> {
    let mut it = Registros::new(w);
    let Some((t, d)) = it.next() else { return Err("El libro de Excel está vacío.".into()) };
    if t != 0x0809 {
        return Err("Es una hoja de Excel anterior a Excel 95: Oficina no sabe abrirla.".into());
    }
    let mut l = Libro { biff8: u16_(d, 0) >= 0x0600, paleta: PALETA.to_vec(), ..Default::default() };
    if u16_(d, 0) < 0x0500 {
        return Err("Es una hoja de Excel anterior a Excel 95: Oficina no sabe abrirla.".into());
    }
    let mut cp = 1252u16;
    while let Some((t, d)) = it.next() {
        let mut r = L::new(d);
        match t {
            0x000A => break,
            0x002F => return Err(crate::CIFRADO.into()),
            0x0022 => l.f1904 = u16_(d, 0) == 1,
            0x0042 => cp = u16_(d, 0),
            0x003D => l.activa = u16_(d, 10),
            0x0031 => {
                let f = (|| {
                    let alto = r.u16()?;
                    let g = r.u16()?;
                    let color = r.u16()?;
                    let peso = r.u16()?;
                    let posicion = r.u16()?;
                    let subrayado = r.u8()?;
                    r.salta(3)?;
                    let nombre = l.cadena(&mut r, false).unwrap_or_default();
                    Some(Fuente {
                        alto,
                        cursiva: g & 2 != 0,
                        tachado: g & 8 != 0,
                        negrita: peso >= 600,
                        color,
                        posicion,
                        subrayado,
                        nombre,
                    })
                })();
                l.fuentes.push(f.unwrap_or_default());
                // El índice 4 no existe en BIFF: se rellena para que cuadren los demás.
                if l.fuentes.len() == 4 {
                    l.fuentes.push(Fuente::default());
                }
            }
            0x041E | 0x001E => {
                let id = r.u16().unwrap_or(0);
                let c = l.cadena(&mut r, l.biff8);
                if let Some(c) = c {
                    l.formatos.push((id, c));
                }
            }
            0x00E0 => l.xfs.push(if l.biff8 { xf8(d) } else { xf5(d) }),
            0x0092 => {
                let n = u16_(d, 0) as usize;
                for k in 0..n.min(56) {
                    let c = d.get(2 + 4 * k..6 + 4 * k).unwrap_or(&[0, 0, 0, 0]);
                    l.paleta[k] = (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32;
                }
            }
            0x0085 if l.hojas.len() < MAX_HOJAS => {
                let pos = r.u32().unwrap_or(0);
                let estado = r.u8().unwrap_or(0) & 3;
                let tipo = r.u8().unwrap_or(0);
                let nombre = l.cadena(&mut r, false).unwrap_or_default();
                l.hojas.push(Hoja { nombre, estado, tipo, pos, ..Default::default() });
            }
            0x00FC => {
                let c = it.continuaciones();
                l.sst = leer_sst(d, c);
            }
            0x0018 => {
                if let Some(n) = nombre(&l, d) {
                    l.nombres.push(n)
                }
            }
            0x0017 if l.biff8 => {
                let n = r.u16().unwrap_or(0);
                for _ in 0..n {
                    let (Some(a), Some(b), Some(c)) = (r.u16(), r.i16(), r.i16()) else { break };
                    l.externas.push((a, b, c));
                }
            }
            0x01AE => {
                let m = u16_(d, 2);
                l.libros.push((m == 0x0401, m == 0x3A01, vec![]));
            }
            0x0023 => {
                let mut r = L::en(d, 6);
                let n = l.cadena(&mut r, false).unwrap_or_default();
                if let Some(b) = l.libros.last_mut() {
                    b.2.push(n);
                } else {
                    l.libros.push((false, true, vec![n]));
                }
            }
            0x00EB => {}
            _ => {}
        }
    }
    if !matches!(cp, 1200 | 1252 | 367 | 0x8001) && !l.biff8 {
        l.aviso("algunos caracteres pueden salir mal (página de códigos antigua)");
    }
    if l.hojas.is_empty() {
        return Err("El libro de Excel no tiene hojas.".into());
    }
    l.nombres_hoja = l.hojas.iter().map(|h| h.nombre.clone()).collect();
    // Fórmulas de los nombres: ya se conocen las hojas y las referencias externas.
    for i in 0..l.nombres.len() {
        let n = &l.nombres[i];
        let f = formula::traducir(&l, &n.rgce, &n.extra, (0, 0), true);
        l.nombres[i].formula = f;
    }
    let mut hojas = std::mem::take(&mut l.hojas);
    for (i, h) in hojas.iter_mut().enumerate() {
        match h.tipo {
            0 => leer_hoja(&mut l, w, h, i as u16),
            2 => l.aviso("las hojas de gráfico no se traducen"),
            6 => l.aviso("las macros no se ejecutan ni se conservan"),
            _ => l.aviso("las hojas de macros antiguas no se traducen"),
        }
    }
    l.hojas = hojas;
    if l.sin_traducir > 0 {
        let a = format!("{} fórmulas no se pudieron traducir y se quedan como valor", l.sin_traducir);
        l.aviso(&a);
    }
    Ok(l)
}

fn nombre(l: &Libro, d: &[u8]) -> Option<Nombre> {
    let g = u16_(d, 0);
    let n = *d.get(3)? as usize;
    let cce = u16_(d, 4) as usize;
    let itab = u16_(d, 8);
    let mut r = L::en(d, 14);
    let texto = if l.biff8 { l.chars(&mut r, n)? } else { cp1252(r.bytes(n)?) };
    let texto = if g & 0x20 != 0 {
        let c = texto.chars().next().map_or(0xFF, |c| c as u32);
        const INTERNOS: [&str; 14] = [
            "Consolidate_Area", "Auto_Open", "Auto_Close", "Extract", "Database", "Criteria", "Print_Area",
            "Print_Titles", "Recorder", "Data_Form", "Auto_Activate", "Auto_Deactivate", "Sheet_Title",
            "_FilterDatabase",
        ];
        format!("_xlnm.{}", INTERNOS.get(c as usize).copied().unwrap_or("Desconocido"))
    } else {
        texto
    };
    let rgce = r.bytes(cce).unwrap_or(&[]).to_vec();
    let extra = d.get(r.p..).unwrap_or(&[]).to_vec();
    Some(Nombre {
        nombre: texto,
        hoja: (itab > 0).then(|| itab - 1),
        oculto: g & 1 != 0,
        funcion: g & 0x0E != 0,
        formula: None,
        rgce,
        extra,
    })
}

fn xf8(d: &[u8]) -> Xf {
    let g = u16_(d, 4);
    let a = *d.get(6).unwrap_or(&0);
    let s = *d.get(8).unwrap_or(&0);
    let b1 = u32_(d, 10);
    let b2 = u32_(d, 14);
    let f = u16_(d, 18);
    let lado = |e: u32, c: u32| ((e & 0xF) as u8, (c & 0x7F) as u16);
    Xf {
        fuente: u16_(d, 0),
        formato: u16_(d, 2),
        bloqueada: g & 1 != 0,
        oculta: g & 2 != 0,
        h: a & 7,
        ajuste: a & 8 != 0,
        v: (a >> 4) & 7,
        giro: *d.get(7).unwrap_or(&0),
        sangria: s & 0xF,
        encoger: s & 0x10 != 0,
        bordes: Bordes {
            lados: [
                lado(b1, b1 >> 16),
                lado(b1 >> 4, b1 >> 23),
                lado(b1 >> 8, b2),
                lado(b1 >> 12, b2 >> 7),
                lado(b2 >> 21, b2 >> 14),
            ],
            diagonal: (b1 >> 30) as u8,
        },
        patron: (b2 >> 26) as u8,
        delante: f & 0x7F,
        detras: (f >> 7) & 0x7F,
    }
}

fn xf5(d: &[u8]) -> Xf {
    let g = u16_(d, 4);
    let a = *d.get(6).unwrap_or(&0);
    let o = *d.get(7).unwrap_or(&0) & 3;
    let c1 = u32_(d, 8);
    let c2 = u32_(d, 12);
    let lado = |e: u32, c: u32| ((e & 7) as u8, (c & 0x7F) as u16);
    Xf {
        fuente: u16_(d, 0),
        formato: u16_(d, 2),
        bloqueada: g & 1 != 0,
        oculta: g & 2 != 0,
        h: a & 7,
        ajuste: a & 8 != 0,
        v: (a >> 4) & 7,
        giro: [0, 255, 90, 180][o as usize],
        bordes: Bordes {
            lados: [lado(c2 >> 3, c2 >> 16), lado(c2 >> 6, c2 >> 23), lado(c2, c2 >> 9), lado(c1 >> 22, c1 >> 25), (0, 0)],
            diagonal: 0,
        },
        patron: ((c1 >> 16) & 0x3F) as u8,
        delante: (c1 & 0x7F) as u16,
        detras: ((c1 >> 7) & 0x7F) as u16,
        ..Default::default()
    }
}

/// Lee una cadena de un registro: XLUnicodeString en BIFF8, largo de 16 bits y bytes en BIFF5.
fn texto(l: &Libro, d: &[u8], p: usize) -> String {
    l.cadena(&mut L::en(d, p), true).unwrap_or_default()
}

/// Hipervínculo (HLINK): rango, y el objeto de enlace con sus campos opcionales.
fn enlace(d: &[u8]) -> Option<Enlace> {
    let mut r = L::new(d);
    let rango = [r.u16()?, r.u16()?, r.u16()?, r.u16()?];
    r.salta(16 + 4)?;
    let g = r.u32()?;
    let cadena = |r: &mut L| -> Option<String> {
        let n = r.u32()? as usize;
        let s = r.chars(n.min(r.queda() / 2), true)?;
        Some(s.trim_end_matches('\0').to_string())
    };
    let mut e = Enlace { rango, ..Default::default() };
    if g & 0x10 != 0 {
        cadena(&mut r)?;
    }
    if g & 0x80 != 0 {
        cadena(&mut r)?;
    }
    if g & 1 != 0 {
        if g & 0x100 != 0 {
            e.url = Some(cadena(&mut r)?);
        } else {
            let clsid = r.bytes(16)?;
            const URL: [u8; 16] = [0xE0, 0xC9, 0xEA, 0x79, 0xF9, 0xBA, 0xCE, 0x11, 0x8C, 0x82, 0x00, 0xAA, 0x00, 0x4B, 0xA9, 0x0B];
            const ARCHIVO: [u8; 16] = [3, 3, 0, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
            if clsid == URL {
                let n = r.u32()? as usize;
                let b = r.bytes(n.min(r.queda()))?;
                let u = crate::lectura::utf16(&b[..b.len() & !1]);
                e.url = Some(u.split('\0').next().unwrap_or("").to_string());
            } else if clsid == ARCHIVO {
                let arriba = r.u16()? as usize;
                let n = r.u32()? as usize;
                let ansi = cp1252(r.bytes(n)?);
                r.salta(2 + 2 + 16 + 4)?;
                let mut ruta = ansi.trim_end_matches('\0').to_string();
                if r.u32()? > 0 {
                    let n = r.u32()? as usize;
                    r.salta(2)?;
                    ruta = crate::lectura::utf16(r.bytes(n)?);
                }
                e.url = Some(format!("{}{}", "../".repeat(arriba.min(32)), ruta.replace('\\', "/")));
            } else {
                return Some(e);
            }
        }
    }
    if g & 8 != 0 {
        e.lugar = Some(cadena(&mut r)?);
    }
    Some(e)
}

/// Texto de un cuadro de texto (TXO): sus CONTINUE llevan los caracteres con su byte de opciones.
fn texto_txo(d: &[u8], cont: &[&[u8]]) -> String {
    let mut n = u16_(d, 10) as usize;
    let mut o = String::new();
    for s in cont {
        if n == 0 {
            break;
        }
        let Some(&op) = s.first() else { continue };
        let ancho = if op & 1 != 0 { 2 } else { 1 };
        let k = ((s.len() - 1) / ancho).min(n);
        let mut r = L::en(s, 1);
        o.push_str(&r.chars(k, ancho == 2).unwrap_or_default());
        n -= k;
    }
    o.replace("\r\n", "\n").replace('\r', "\n")
}

fn leer_hoja(l: &mut Libro, w: &[u8], h: &mut Hoja, i: u16) {
    let mut it = Registros::en(w, h.pos as usize);
    match it.next() {
        Some((0x0809, d)) if u16_(d, 2) == 0x0010 => {}
        Some((0x0809, _)) => {
            l.aviso("las hojas de gráfico o de macros no se traducen");
            return;
        }
        _ => {
            l.aviso("una hoja no se pudo leer");
            return;
        }
    }
    let biff8 = l.biff8;
    let mut hondo = 0;
    let mut texto_pendiente: Option<usize> = None;
    let mut compartidas: HashMap<(u16, u16), (Vec<u8>, Vec<u8>)> = HashMap::new();
    let mut matrices: HashMap<(u16, u16), ([u16; 4], Vec<u8>, Vec<u8>)> = HashMap::new();
    let mut objetos: HashMap<u16, String> = HashMap::new();
    let mut ultimo_obj: Option<u16> = None;
    let mut notas = vec![];
    let mut alto_def = None;
    let mut ordenadas = true;
    let mut ultima = (0u16, 0u16);
    let mut empuja = |h: &mut Hoja, c: Celda| {
        if (c.f, c.c) < ultima {
            ordenadas = false;
        }
        ultima = (c.f, c.c);
        h.celdas.push(c);
    };
    while let Some((t, d)) = it.next() {
        if t == 0x0809 {
            hondo += 1;
            l.aviso("los gráficos no se traducen");
            continue;
        }
        if t == 0x000A {
            if hondo == 0 {
                break;
            }
            hondo -= 1;
            continue;
        }
        if hondo > 0 {
            continue;
        }
        let (f, c, xf) = (u16_(d, 0), u16_(d, 2), u16_(d, 4));
        if t != 0x0207 && t != 0x04BC && t != 0x0221 && t != 0x003C {
            texto_pendiente = None;
        }
        match t {
            0x0201 => empuja(h, Celda { f, c, xf, v: Valor::Vacio }),
            0x00BE => {
                let n = d.len().saturating_sub(6) / 2;
                for k in 0..n {
                    empuja(h, Celda { f, c: c.saturating_add(k as u16), xf: u16_(d, 4 + 2 * k), v: Valor::Vacio });
                }
            }
            0x0203 => {
                let v = L::en(d, 6).f64().unwrap_or(0.);
                empuja(h, Celda { f, c, xf, v: Valor::Num(v) })
            }
            0x027E => empuja(h, Celda { f, c, xf, v: Valor::Num(rk(u32_(d, 6))) }),
            0x00BD => {
                let n = d.len().saturating_sub(6) / 6;
                for k in 0..n {
                    let p = 4 + 6 * k;
                    empuja(h, Celda { f, c: c.saturating_add(k as u16), xf: u16_(d, p), v: Valor::Num(rk(u32_(d, p + 2))) });
                }
            }
            0x00FD => empuja(h, Celda { f, c, xf, v: Valor::Sst(u32_(d, 6)) }),
            0x0204 | 0x00D6 => {
                let s = texto(l, d, 6);
                empuja(h, Celda { f, c, xf, v: Valor::Texto(s) })
            }
            0x0205 => {
                let b = *d.get(6).unwrap_or(&0);
                let v = if d.get(7) == Some(&1) { Valor::Error(b) } else { Valor::Bool(b != 0) };
                empuja(h, Celda { f, c, xf, v })
            }
            0x0006 => {
                let val = d.get(6..14).unwrap_or(&[0; 8]);
                let resultado = if val[6..8] == [0xFF, 0xFF] {
                    match val[0] {
                        0 => Valor::Texto(String::new()),
                        1 => Valor::Bool(val[2] != 0),
                        2 => Valor::Error(val[2]),
                        _ => Valor::Texto(String::new()),
                    }
                } else {
                    Valor::Num(f64::from_le_bytes(val.try_into().unwrap_or([0; 8])))
                };
                let cce = u16_(d, 20) as usize;
                let rgce = d.get(22..22 + cce).unwrap_or(&[]);
                let extra = d.get(22 + cce..).unwrap_or(&[]);
                let mut fo = Formula { texto: None, resultado, exp: None, matriz: None };
                if rgce.first() == Some(&0x01) && rgce.len() >= 5 {
                    fo.exp = Some((u16_(rgce, 1), u16_(rgce, 3)));
                } else if rgce.first() == Some(&0x02) {
                    // Tabla de datos (¿Qué pasa si?): solo valor.
                } else {
                    fo.texto = formula::traducir(l, rgce, extra, (f, c), false);
                    if fo.texto.is_none() {
                        l.sin_traducir += 1;
                    }
                }
                let espera = val[6..8] == [0xFF, 0xFF] && val[0] == 0;
                empuja(h, Celda { f, c, xf, v: Valor::Formula(Box::new(fo)) });
                if espera {
                    texto_pendiente = Some(h.celdas.len() - 1);
                }
            }
            0x0207 => {
                if let Some(i) = texto_pendiente.take() {
                    let s = texto(l, d, 0);
                    if let Some(Valor::Formula(fo)) = h.celdas.get_mut(i).map(|c| &mut c.v) {
                        fo.resultado = Valor::Texto(s);
                    }
                }
            }
            0x04BC => {
                let cce = u16_(d, 8) as usize;
                let rgce = d.get(10..10 + cce).unwrap_or(&[]).to_vec();
                let extra = d.get(10 + cce..).unwrap_or(&[]).to_vec();
                compartidas.insert((u16_(d, 0), *d.get(4).unwrap_or(&0) as u16), (rgce, extra));
            }
            0x0221 => {
                let r = [u16_(d, 0), u16_(d, 2), *d.get(4).unwrap_or(&0) as u16, *d.get(5).unwrap_or(&0) as u16];
                let cce = u16_(d, 12) as usize;
                let rgce = d.get(14..14 + cce).unwrap_or(&[]).to_vec();
                let extra = d.get(14 + cce..).unwrap_or(&[]).to_vec();
                matrices.insert((r[0], r[2]), (r, rgce, extra));
            }
            0x0208 => {
                let alto = u16_(d, 6);
                let g = u32_(d, 12);
                h.filas.insert(
                    f,
                    Fila {
                        alto: (alto & 0x7FFF) as f64 / 20.,
                        propio: g & 0x40 != 0,
                        oculta: g & 0x20 != 0,
                        xf: (g & 0x80 != 0).then_some(((g >> 16) & 0xFFF) as u16),
                        nivel: (g & 7) as u8,
                    },
                );
            }
            0x007D => {
                let g = u16_(d, 8);
                h.columnas.push(Columna {
                    de: f.min(255),
                    a: c.min(255),
                    ancho: u16_(d, 4) as f64 / 256.,
                    xf: u16_(d, 6),
                    oculta: g & 1 != 0,
                    nivel: ((g >> 8) & 7) as u8,
                });
            }
            0x0055 => h.ancho_base = Some(f),
            0x0099 => h.ancho_defecto = Some(f as f64 / 256.),
            0x0225 => alto_def = Some(c as f64 / 20.),
            0x00E5 => {
                let n = (f as usize).min(d.len().saturating_sub(2) / 8);
                for k in 0..n {
                    let p = 2 + 8 * k;
                    h.combinadas.push([u16_(d, p), u16_(d, p + 2), u16_(d, p + 4), u16_(d, p + 6)]);
                }
            }
            0x023E => {
                let g = f;
                h.sin_rejilla = g & 2 == 0;
                h.derecha_izquierda = g & 0x40 != 0;
                h.seleccionada = g & 0x200 != 0;
                if g & 8 != 0 {
                    h.panel = Some((0, 0));
                }
                if biff8 && d.len() >= 14 && u16_(d, 12) > 0 && u16_(d, 12) != 100 {
                    h.zoom = Some(u16_(d, 12));
                }
            }
            0x0041 => {
                // x: columnas a la izquierda; y: filas arriba.
                if h.panel.is_some() {
                    h.panel = Some((f, c));
                }
            }
            0x01B8 => {
                if let Some(e) = enlace(d) {
                    if e.url.is_some() || e.lugar.is_some() {
                        h.enlaces.push(e);
                    }
                }
            }
            0x0800 => {
                let s = crate::lectura::utf16(d.get(10..).unwrap_or(&[]));
                let r = [u16_(d, 2), u16_(d, 4), u16_(d, 6), u16_(d, 8)];
                if let Some(e) = h.enlaces.iter_mut().rev().find(|e| e.rango == r) {
                    e.nota = Some(s.trim_end_matches('\0').to_string());
                }
            }
            0x005D => {
                // Primer subregistro: ftCmo, con el tipo de objeto y su número.
                let ot = u16_(d, 4);
                ultimo_obj = Some(u16_(d, 6));
                match ot {
                    0x19 | 0x14 => {}
                    0x05 => l.aviso("los gráficos no se traducen"),
                    0x08 => l.aviso("las imágenes no se traducen"),
                    _ => l.aviso("las formas y controles no se traducen"),
                }
            }
            0x01B6 => {
                let cont = it.continuaciones();
                if let Some(id) = ultimo_obj.take() {
                    objetos.insert(id, texto_txo(d, &cont));
                }
            }
            0x001C => {
                if biff8 {
                    let mut r = L::en(d, 8);
                    let autor = l.cadena(&mut r, true).unwrap_or_default();
                    notas.push((f, c, u16_(d, 6), autor));
                } else if f != 0xFFFF {
                    let n = u16_(d, 4) as usize;
                    let s = cp1252(d.get(6..6 + n).unwrap_or(&[]));
                    h.notas.push((f, c, String::new(), s));
                }
            }
            0x0026..=0x0029 => h.pagina.margenes[(t - 0x26) as usize] = L::new(d).f64().filter(|m| (0. ..100.).contains(m)),
            0x00A1 => {
                let g = u16_(d, 10);
                if g & 4 == 0 {
                    h.pagina.papel = Some(f).filter(|&p| p > 0);
                    h.pagina.escala = Some(c).filter(|&e| (10..=400).contains(&e) && e != 100);
                    h.pagina.horizontal = g & 2 == 0 && g & 0x40 == 0;
                }
                h.pagina.ajuste = (u16_(d, 6), u16_(d, 8));
            }
            // SETUP trae siempre ancho y alto, pero solo valen si WSBOOL pide ajustar.
            0x0081 => h.pagina.ajustar = f & 0x100 != 0,
            0x0014 | 0x0015 if !d.is_empty() => {
                let s = l.cadena(&mut L::new(d), biff8).unwrap_or_default();
                if t == 0x14 {
                    h.pagina.encabezado = s
                } else {
                    h.pagina.pie = s
                }
            }
            0x01B0 | 0x01B1 | 0x087A | 0x087B => l.aviso("el formato condicional no se traduce"),
            0x01B2 => l.aviso("la validación de datos no se traduce"),
            0x0012 if f == 1 => l.aviso("la protección de la hoja no se conserva"),
            _ => {}
        }
    }
    h.alto_defecto = alto_def;
    for (f, c, id, autor) in notas {
        let t = objetos.remove(&id).unwrap_or_default();
        h.notas.push((f, c, autor, t));
    }
    // Fórmulas compartidas y matriciales: su definición viene después de la primera celda.
    for k in 0..h.celdas.len() {
        let (f, c) = (h.celdas[k].f, h.celdas[k].c);
        let Valor::Formula(fo) = &mut h.celdas[k].v else { continue };
        let Some(e) = fo.exp.take() else { continue };
        if let Some((rgce, extra)) = compartidas.get(&e) {
            fo.texto = formula::traducir(l, rgce, extra, (f, c), false);
        } else if let Some((r, rgce, extra)) = matrices.get(&e) {
            if (f, c) == e {
                fo.texto = formula::traducir(l, rgce, extra, (f, c), false);
                fo.matriz = Some(*r);
            } else {
                continue;
            }
        } else {
            continue;
        }
        if fo.texto.is_none() {
            l.sin_traducir += 1;
        }
    }
    if !ordenadas {
        h.celdas.sort_by_key(|c| (c.f, c.c));
    }
    // Una celda repetida se queda con la última.
    h.celdas.dedup_by(|b, a| {
        let igual = a.f == b.f && a.c == b.c;
        if igual {
            std::mem::swap(a, b);
        }
        igual
    });
    // El filtro automático es el nombre oculto _FilterDatabase de la hoja.
    if let Some(n) = l.nombres.iter().find(|n| n.nombre == "_xlnm._FilterDatabase" && n.hoja == Some(i)) {
        h.filtro = n.formula.as_deref().and_then(formula::rango_de);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn reg(o: &mut Vec<u8>, t: u16, d: &[u8]) {
        o.extend_from_slice(&t.to_le_bytes());
        o.extend_from_slice(&(d.len() as u16).to_le_bytes());
        o.extend_from_slice(d);
    }
    fn celda(f: u16, c: u16, xf: u16) -> Vec<u8> {
        [f.to_le_bytes(), c.to_le_bytes(), xf.to_le_bytes()].concat()
    }

    /// Flujo `Workbook` mínimo: lo global (con `global`) y una hoja con `hoja`.
    fn libro(version: u16, global: &[(u16, Vec<u8>)], hoja: &[(u16, Vec<u8>)]) -> Vec<u8> {
        let mut o = vec![];
        reg(&mut o, 0x0809, &[version.to_le_bytes(), 5u16.to_le_bytes(), [0, 0], [0, 0]].concat());
        for (t, d) in global {
            reg(&mut o, *t, d);
        }
        let mut nombre = vec![4u8];
        if version == 0x0600 {
            nombre.push(0);
        }
        nombre.extend_from_slice(b"Uno");
        nombre[0] = 3;
        let p = o.len() + 4;
        reg(&mut o, 0x0085, &[&[0u8; 4][..], &[0, 0], &nombre].concat());
        reg(&mut o, 0x000A, &[]);
        let ini = o.len() as u32;
        o[p..p + 4].copy_from_slice(&ini.to_le_bytes());
        reg(&mut o, 0x0809, &[version.to_le_bytes(), 0x10u16.to_le_bytes(), [0, 0], [0, 0]].concat());
        for (t, d) in hoja {
            reg(&mut o, *t, d);
        }
        reg(&mut o, 0x000A, &[]);
        o
    }

    #[test]
    fn biff5_basico() {
        let mut label = celda(0, 0, 0);
        label.extend_from_slice(&[5, 0, b'A', 0xF1, b'o', b' ', 0x80]);
        let mut num = celda(0, 1, 0);
        num.extend_from_slice(&2.5f64.to_le_bytes());
        // =B1+1 con referencia relativa de BIFF5 (fila de 16 bits con banderas y columna de 8).
        let mut f = celda(0, 2, 0);
        f.extend_from_slice(&3.5f64.to_le_bytes());
        f.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        let rgce = [0x44, 0, 0xC0, 1, 0x1E, 1, 0, 0x03];
        f.extend_from_slice(&(rgce.len() as u16).to_le_bytes());
        f.extend_from_slice(&rgce);
        let w = libro(0x0500, &[], &[(0x0204, label), (0x0203, num), (0x0006, f)]);
        let l = leer(&w).unwrap();
        assert!(!l.biff8);
        let h = &l.hojas[0];
        assert_eq!(h.nombre, "Uno");
        assert!(matches!(&h.celdas[0].v, Valor::Texto(s) if s == "Año €"));
        let Valor::Formula(fo) = &h.celdas[2].v else { panic!() };
        assert_eq!(fo.texto.as_deref(), Some("B1+1"));
        let c = salida::xlsx(&l).unwrap();
        assert!(!c.bytes.is_empty());
    }

    #[test]
    fn biff8_mulrk_paneles_y_sst_partida() {
        // SST de 2 cadenas: la segunda empieza comprimida y sigue en UTF-16 tras un CONTINUE.
        let mut sst = vec![2, 0, 0, 0, 2, 0, 0, 0];
        sst.extend_from_slice(&[2, 0, 0, b'h', b'i']);
        sst.extend_from_slice(&[4, 0, 0, b'a', b'b']);
        let mut cont = vec![1u8];
        cont.extend("ñ€".encode_utf16().flat_map(|u| u.to_le_bytes()));
        let mut mulrk = vec![1, 0, 0, 0];
        for v in [1u32 << 2 | 2, 7 << 2 | 3] {
            mulrk.extend_from_slice(&[0, 0]);
            mulrk.extend_from_slice(&v.to_le_bytes());
        }
        mulrk.extend_from_slice(&[1, 0]);
        let mut err = celda(2, 0, 0);
        err.extend_from_slice(&[0x07, 1]);
        let mut sst0 = celda(3, 0, 0);
        sst0.extend_from_slice(&1u32.to_le_bytes());
        let w = libro(
            0x0600,
            &[(0x00FC, sst), (0x003C, cont)],
            &[(0x00BD, mulrk), (0x0205, err), (0x00FD, sst0), (0x023E, vec![0x0E, 0, 0, 0, 0, 0, 0, 0, 0, 0]), (0x0041, vec![1, 0, 2, 0, 2, 0, 1, 0, 0])],
        );
        let l = leer(&w).unwrap();
        assert_eq!(l.sst[1].texto, "abñ€");
        let h = &l.hojas[0];
        assert!(matches!(h.celdas[0].v, Valor::Num(v) if v == 1.));
        assert!(matches!(h.celdas[1].v, Valor::Num(v) if v == 0.07));
        assert!(matches!(h.celdas[2].v, Valor::Error(7)));
        assert_eq!(h.panel, Some((1, 2)));
        let c = salida::xlsx(&l).unwrap();
        let mut q = ooxml::Paquete::de_bytes(c.bytes).unwrap();
        let x = String::from_utf8(q.parte("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        assert!(x.contains("xSplit=\"1\" ySplit=\"2\" topLeftCell=\"B3\""), "{x}");
        // Con contraseña: error claro.
        let w = libro(0x0600, &[(0x002F, vec![1, 0])], &[]);
        assert!(cifrado(&w));
        assert!(leer(&w).is_err());
    }
}
