//! Modelo compacto de un libro de Excel, solo lectura.
pub mod condicional;
pub mod csv;
pub mod estilos;
pub mod evaluar;
pub mod funciones;
mod lector;

use estilos::{AlinH, Estilos, Fuente};
use ooxml::formato::{general, Formateado};
use ooxml::grafico::Grafico;
use ooxml::tema::Color;
pub use ooxml::Error;
use std::sync::Arc;

pub const MAX_FILAS: u32 = 1_048_576;
pub const MAX_COLS: u32 = 16_384;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tipo {
    Vacia,
    Num,
    /// Índice en los textos compartidos.
    Compartido,
    /// Desplazamiento (40 bits) y longitud (24 bits) en `Hoja::textos`.
    Propio,
    Logico,
    Error,
}

#[derive(Clone, Copy, Debug)]
pub struct Celda {
    pub(crate) dato: u64,
    pub col: u16,
    pub estilo: u16,
    pub tipo: Tipo,
    pub formula: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Fila {
    pub num: u32,
    pub ini: u32,
    pub estilo: Option<u16>,
}

/// Rango con extremos incluidos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rango {
    pub f0: u32,
    pub c0: u32,
    pub f1: u32,
    pub c1: u32,
}
impl Rango {
    pub fn contiene(&self, f: u32, c: u32) -> bool {
        f >= self.f0 && f <= self.f1 && c >= self.c0 && c <= self.c1
    }
    pub fn leer(s: &str) -> Option<Rango> {
        let s = s.rsplit('!').next()?;
        let (a, b) = s.split_once(':').unwrap_or((s, s));
        let (a, b) = (referencia(a)?, referencia(b)?);
        Some(Rango { f0: a.0.min(b.0), c0: a.1.min(b.1), f1: a.0.max(b.0), c1: a.1.max(b.1) })
    }
    pub fn lista(s: &str) -> Vec<Rango> {
        s.split_whitespace().filter_map(Rango::leer).collect()
    }
}

/// `$B$3` da (2, 1). Índices desde cero.
pub fn referencia(s: &str) -> Option<(u32, u32)> {
    let (mut c, mut f, mut letras) = (0u32, 0u32, 0);
    for b in s.bytes() {
        match b {
            b'$' => {}
            b'A'..=b'Z' | b'a'..=b'z' if f == 0 => {
                c = c.checked_mul(26)? + (b.to_ascii_uppercase() - b'A') as u32 + 1;
                letras += 1;
            }
            b'0'..=b'9' => f = f.checked_mul(10)?.checked_add((b - b'0') as u32)?,
            _ => return None,
        }
    }
    (letras > 0 && f > 0 && c <= MAX_COLS && f <= MAX_FILAS).then(|| (f - 1, c - 1))
}

pub fn letras(mut c: u32) -> String {
    let mut v = vec![];
    loop {
        v.push(b'A' + (c % 26) as u8);
        if c < 26 {
            break;
        }
        c = c / 26 - 1;
    }
    v.reverse();
    String::from_utf8(v).unwrap_or_default()
}

/// Tamaños de filas o columnas: un valor por defecto y tramos distintos. En píxeles a 96 ppp.
#[derive(Clone, Debug)]
pub struct Eje {
    pub defecto: f64,
    /// (inicio, fin excluido, tamaño, posición de inicio)
    tramos: Vec<(u32, u32, f32, f64)>,
}
impl Eje {
    pub fn nuevo(defecto: f64, mut t: Vec<(u32, u32, f32)>) -> Eje {
        t.sort_by_key(|x| x.0);
        let mut e = Eje { defecto, tramos: Vec::with_capacity(t.len()) };
        for (a, b, s) in t {
            let a = a.max(e.tramos.last().map_or(0, |x| x.1));
            if b <= a {
                continue;
            }
            if let Some(u) = e.tramos.last_mut() {
                if u.1 == a && u.2 == s {
                    u.1 = b;
                    continue;
                }
            }
            let p = e.pos(a);
            e.tramos.push((a, b, s, p));
        }
        e.tramos.shrink_to_fit();
        e
    }
    pub fn pos(&self, i: u32) -> f64 {
        let k = self.tramos.partition_point(|t| t.0 <= i);
        match k.checked_sub(1).map(|k| self.tramos[k]) {
            None => i as f64 * self.defecto,
            Some((a, b, s, p)) if i <= b => p + (i - a) as f64 * s as f64,
            Some((a, b, s, p)) => p + (b - a) as f64 * s as f64 + (i - b) as f64 * self.defecto,
        }
    }
    pub fn tam(&self, i: u32) -> f64 {
        let k = self.tramos.partition_point(|t| t.0 <= i);
        match k.checked_sub(1).map(|k| self.tramos[k]) {
            Some((_, b, s, _)) if i < b => s as f64,
            _ => self.defecto,
        }
    }
    /// Índice visible que contiene la posición `x`.
    pub fn indice(&self, x: f64, max: u32) -> u32 {
        let (mut a, mut b) = (0, max);
        while a < b {
            let m = (a + b) / 2;
            if self.pos(m + 1) > x {
                b = m;
            } else {
                a = m + 1;
            }
        }
        a.min(max.saturating_sub(1))
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Formula {
    Propia(Box<str>),
    Compartida(u32),
}

#[derive(Clone, Debug)]
pub struct Enlace {
    pub rango: Rango,
    pub destino: String,
}

#[derive(Clone, Debug)]
pub enum Contenido {
    Imagen(Arc<Vec<u8>>),
    Grafico(Arc<Grafico>),
    Forma { texto: String, relleno: Option<Color>, borde: Option<Color>, color: Color },
    Otro(String),
}
/// Posición en celdas más desplazamiento en píxeles.
#[derive(Clone, Copy, Debug, Default)]
pub struct Punto {
    pub col: u32,
    pub dx: f64,
    pub fila: u32,
    pub dy: f64,
}
#[derive(Clone, Copy, Debug)]
pub enum Ancla {
    Dos(Punto, Punto),
    Una(Punto, f64, f64),
}
#[derive(Clone, Debug)]
pub struct Objeto {
    pub ancla: Ancla,
    pub contenido: Contenido,
}

#[derive(Clone, Debug)]
pub struct Tabla {
    pub rango: Rango,
    pub cabecera: bool,
    pub totales: bool,
    pub franjas: bool,
    pub estilo: Option<(Intensidad, Color)>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Intensidad {
    Clara,
    Media,
    Oscura,
}

#[derive(Clone, Debug)]
pub struct Hoja {
    pub nombre: String,
    pub oculta: bool,
    pub cargada: bool,
    pub(crate) filas: Vec<Fila>,
    pub(crate) celdas: Vec<Celda>,
    pub(crate) textos: String,
    pub(crate) sin_valor: Vec<(u32, u16)>,
    pub(crate) formulas: Vec<(u32, u16, Formula)>,
    pub(crate) bases: std::collections::HashMap<u32, (u32, u16, Box<str>)>,
    pub(crate) estilos_col: Vec<(u32, u32, u16)>,
    pub alto: Eje,
    pub ancho: Eje,
    pub combinadas: Vec<Rango>,
    pub condicional: Vec<condicional::Regla>,
    pub enlaces: Vec<Enlace>,
    pub objetos: Vec<Objeto>,
    pub tablas: Vec<Tabla>,
    /// Filas y columnas inmovilizadas.
    pub fijas: (u32, u32),
    pub origen: (u32, u32),
    pub cuadricula: bool,
    pub zoom: f32,
    pub color_pestana: Option<Color>,
    pub filtro: Option<Rango>,
    /// Filas y columnas con algo que enseñar.
    pub usadas: (u32, u32),
    pub avisos: Vec<String>,
}

impl Default for Hoja {
    fn default() -> Self {
        Hoja {
            nombre: String::new(),
            oculta: false,
            cargada: false,
            filas: vec![],
            celdas: vec![],
            textos: String::new(),
            sin_valor: vec![],
            formulas: vec![],
            bases: Default::default(),
            estilos_col: vec![],
            alto: Eje::nuevo(20., vec![]),
            ancho: Eje::nuevo(64., vec![]),
            combinadas: vec![],
            condicional: vec![],
            enlaces: vec![],
            objetos: vec![],
            tablas: vec![],
            fijas: (0, 0),
            origen: (0, 0),
            cuadricula: true,
            zoom: 1.,
            color_pestana: None,
            filtro: None,
            usadas: (0, 0),
            avisos: vec![],
        }
    }
}

impl Hoja {
    fn rango_fila(&self, i: usize) -> &[Celda] {
        let fin = self.filas.get(i + 1).map_or(self.celdas.len(), |f| f.ini as usize);
        &self.celdas[self.filas[i].ini as usize..fin]
    }
    pub fn fila(&self, f: u32) -> &[Celda] {
        match self.filas.binary_search_by_key(&f, |x| x.num) {
            Ok(i) => self.rango_fila(i),
            Err(_) => &[],
        }
    }
    pub fn celda(&self, f: u32, c: u32) -> Option<&Celda> {
        let v = self.fila(f);
        v.binary_search_by_key(&c, |x| x.col as u32).ok().map(|i| &v[i])
    }
    /// Todas las celdas dentro del rango, en orden.
    pub fn en_rango(&self, r: Rango) -> impl Iterator<Item = (u32, &Celda)> {
        let a = self.filas.partition_point(|x| x.num < r.f0);
        let b = self.filas.partition_point(|x| x.num <= r.f1);
        (a..b).flat_map(move |i| {
            let v = self.rango_fila(i);
            let j = v.partition_point(|x| (x.col as u32) < r.c0);
            let k = v.partition_point(|x| x.col as u32 <= r.c1);
            v[j..k.max(j)].iter().map(move |c| (self.filas[i].num, c))
        })
    }
    /// Estilo efectivo, también para celdas que no existen.
    pub fn estilo(&self, f: u32, c: u32) -> u16 {
        if let Some(x) = self.celda(f, c) {
            return x.estilo;
        }
        if let Ok(i) = self.filas.binary_search_by_key(&f, |x| x.num) {
            if let Some(e) = self.filas[i].estilo {
                return e;
            }
        }
        self.estilos_col.iter().find(|e| c >= e.0 && c <= e.1).map_or(0, |e| e.2)
    }
    /// Fórmula original, en inglés y sin el signo igual.
    pub fn formula(&self, f: u32, c: u32) -> Option<String> {
        let i = self.formulas.binary_search_by_key(&(f, c as u16), |x| (x.0, x.1)).ok()?;
        match &self.formulas[i].2 {
            Formula::Propia(t) => Some(t.to_string()),
            Formula::Compartida(si) => {
                // Excel no admite más de 8.192 caracteres: copiarla a miles de celdas agotaría el tiempo.
                let (bf, bc, t) = self.bases.get(si).filter(|b| b.2.len() <= 4 * 8192)?;
                Some(funciones::desplazar(t, f as i64 - *bf as i64, c as i64 - *bc as i64))
            }
        }
    }
    pub fn combinada(&self, f: u32, c: u32) -> Option<Rango> {
        self.combinadas.iter().find(|r| r.contiene(f, c)).copied()
    }
    pub fn enlace(&self, f: u32, c: u32) -> Option<&str> {
        self.enlaces.iter().find(|e| e.rango.contiene(f, c)).map(|e| e.destino.as_str())
    }
    pub fn num_celdas(&self) -> usize {
        self.celdas.len()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Textos {
    pub(crate) arena: String,
    pub(crate) fin: Vec<u32>,
    pub(crate) ricos: std::collections::HashMap<u32, Vec<Tramo>>,
}
#[derive(Clone, Debug)]
pub struct Tramo {
    pub ini: usize,
    pub fuente: Fuente,
}
impl Textos {
    pub fn get(&self, i: usize) -> &str {
        let a = if i == 0 { 0 } else { *self.fin.get(i - 1).unwrap_or(&0) as usize };
        self.fin.get(i).and_then(|b| self.arena.get(a..*b as usize)).unwrap_or("")
    }
}

#[derive(Clone, Debug, Default)]
pub struct Libro {
    pub hojas: Vec<Arc<Hoja>>,
    pub activa: usize,
    pub textos: Arc<Textos>,
    pub estilos: Arc<Estilos>,
    pub f1904: bool,
    pub avisos: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct TextoCelda {
    pub formateado: Formateado,
    pub alin: AlinH,
    pub numero: Option<f64>,
}

const ERRORES: [(&str, &str); 9] = [
    ("#NULL!", "#¡NULO!"),
    ("#DIV/0!", "#¡DIV/0!"),
    ("#VALUE!", "#¡VALOR!"),
    ("#REF!", "#¡REF!"),
    ("#NAME?", "#¿NOMBRE?"),
    ("#NUM!", "#¡NUM!"),
    ("#N/A", "#N/D"),
    ("#SPILL!", "#¡DESBORDAMIENTO!"),
    ("#CALC!", "#¡CALC!"),
];

impl Libro {
    pub fn crudo<'a>(&'a self, h: &'a Hoja, c: &Celda) -> &'a str {
        match c.tipo {
            Tipo::Compartido => self.textos.get(c.dato as usize),
            Tipo::Propio => {
                let (a, n) = ((c.dato >> 24) as usize, (c.dato & 0xFF_FFFF) as usize);
                h.textos.get(a..a + n).unwrap_or("")
            }
            Tipo::Error => ERRORES.get(c.dato as usize).map_or("#¿?", |e| e.1),
            _ => "",
        }
    }
    pub fn ricos(&self, c: &Celda) -> Option<&[Tramo]> {
        (c.tipo == Tipo::Compartido)
            .then(|| self.textos.ricos.get(&(c.dato as u32)))
            .flatten()
            .map(|v| v.as_slice())
    }
    pub fn numero(&self, c: &Celda) -> Option<f64> {
        (c.tipo == Tipo::Num).then(|| f64::from_bits(c.dato))
    }
    pub fn texto(&self, h: &Hoja, c: &Celda) -> TextoCelda {
        let fmt = self.estilos.formato(c.estilo);
        let (formateado, alin, numero) = match c.tipo {
            Tipo::Vacia => (Formateado::default(), AlinH::Izquierda, None),
            Tipo::Num => {
                let v = f64::from_bits(c.dato);
                (fmt.numero(v, self.f1904), AlinH::Derecha, Some(v))
            }
            Tipo::Logico => {
                let t = if c.dato != 0 { "VERDADERO" } else { "FALSO" };
                (Formateado { texto: t.into(), ..Default::default() }, AlinH::Centro, None)
            }
            Tipo::Error => {
                (Formateado { texto: self.crudo(h, c).into(), ..Default::default() }, AlinH::Centro, None)
            }
            _ => (fmt.texto(self.crudo(h, c)), AlinH::Izquierda, None),
        };
        TextoCelda { formateado, alin, numero }
    }
    /// Contenido para la barra de fórmulas.
    pub fn editable(&self, h: &Hoja, f: u32, c: u32) -> String {
        if let Some(x) = h.formula(f, c) {
            return if x.len() > 4 * 8192 { "=…".into() } else { format!("={}", funciones::a_espanol(&x)) };
        }
        match h.celda(f, c) {
            Some(x) if x.tipo == Tipo::Num => {
                let v = f64::from_bits(x.dato);
                let fm = self.estilos.formato(x.estilo);
                if fm.es_fecha() {
                    fm.numero(v, self.f1904).texto
                } else {
                    general(v, 15)
                }
            }
            Some(x) => self.texto(h, x).formateado.texto,
            None => String::new(),
        }
    }
    /// Texto visible con los huecos de alineación convertidos en espacios normales.
    pub fn visible(&self, h: &Hoja, f: u32, c: u32) -> String {
        h.celda(f, c)
            .map(|x| self.texto(h, x).formateado.texto.replace('\u{2007}', " "))
            .unwrap_or_default()
    }
    pub fn buscar(&self, h: &Hoja, aguja: &str) -> Vec<(u32, u32)> {
        self.buscar_con(h, aguja, &Default::default())
    }
    /// Se interrumpe en cuanto `parar` es cierto.
    pub fn buscar_con(&self, h: &Hoja, aguja: &str, parar: &std::sync::atomic::AtomicBool) -> Vec<(u32, u32)> {
        let a = aguja.to_lowercase();
        if a.is_empty() {
            return vec![];
        }
        let todo = Rango { f0: 0, c0: 0, f1: MAX_FILAS, c1: MAX_COLS };
        h.en_rango(todo)
            .take_while(|_| !parar.load(std::sync::atomic::Ordering::Relaxed))
            .filter(|(_, c)| c.tipo != Tipo::Vacia)
            .filter(|(_, c)| self.texto(h, c).formateado.texto.to_lowercase().contains(&a))
            .map(|(f, c)| (f, c.col as u32))
            .take(100_000)
            .collect()
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn referencias() {
        assert_eq!(referencia("$B$3"), Some((2, 1)));
        assert_eq!(referencia("XFD1048576"), Some((1_048_575, 16_383)));
        assert_eq!((referencia("XFE1"), referencia("A0"), referencia("3B")), (None, None, None));
        assert_eq!((letras(0), letras(25), letras(26), letras(16383)), ("A".into(), "Z".into(), "AA".into(), "XFD".into()));
        assert_eq!(std::mem::size_of::<Celda>(), 16);
    }
    #[test]
    fn ejes() {
        let e = Eje::nuevo(10., vec![(2, 4, 20.), (6, 7, 0.)]);
        assert_eq!([0, 2, 3, 4, 6, 7, 8].map(|i| e.pos(i)), [0., 20., 40., 60., 80., 80., 90.]);
        assert_eq!((e.tam(1), e.tam(3), e.tam(6)), (10., 20., 0.));
        assert_eq!((e.indice(0., 100), e.indice(45., 100), e.indice(80., 100)), (0, 3, 7));
    }
}
