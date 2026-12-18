//! Modelo compacto de un libro de Excel, solo lectura.
pub mod analizar;
pub use ooxml::clave;
pub mod proteccion;
pub mod nombres;
pub mod paginas;
pub mod catalogo;
pub mod condicional;
pub mod reglas;
pub mod rotulos;
pub mod minigraficos;
pub mod validacion;
pub mod editar_grafico;
pub mod notas;
pub mod enlaces;
pub mod pegado;
pub mod pestanas;
pub mod datos;
pub mod csv;
pub mod dinamica;
pub mod esquema;
pub mod objetivo;
mod dinamica_libro;
pub use dinamica_libro::Destino;
pub mod entrada;
pub mod estilos;
pub mod evaluar;
pub mod funciones;
mod lector;
pub mod objetos;
pub mod recalculo;
pub mod edicion;
#[cfg(test)]
mod edicion_pruebas;
#[cfg(test)]
mod regional_pruebas;
mod estilizar;
mod estructura;
pub mod filtro;
pub mod nuevo;
pub mod trozos;
pub use estilizar::{Estilizar, LadoBorde};
pub mod volcar;

use estilos::{AlinH, Estilos, Fuente};
use ooxml::formato::{general, Formateado, Formato};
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
    /// `B2:C5`, o `B2` si es una sola celda.
    pub fn a1(&self) -> String {
        let a = format!("{}{}", letras(self.c0), self.f0 + 1);
        if (self.f0, self.c0) == (self.f1, self.c1) { a } else { format!("{a}:{}{}", letras(self.c1), self.f1 + 1) }
    }
    pub fn una(f: u32, c: u32) -> Rango {
        Rango { f0: f, c0: c, f1: f, c1: c }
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
    /// Tramos con tamaño propio: inicio, fin excluido y tamaño.
    pub fn lista(&self) -> impl Iterator<Item = (u32, u32, f32)> + '_ {
        self.tramos.iter().map(|t| (t.0, t.1, t.2))
    }
    /// Cambia el tamaño desde `a` hasta `b`, incluidos.
    pub fn poner(&mut self, a: u32, b: u32, s: f32) {
        let mut v = vec![(a, b + 1, s)];
        for (x, y, t) in self.lista() {
            v.push((x, y.min(a), t));
            v.push((x.max(b + 1), y, t));
        }
        v.retain(|t| t.0 < t.1);
        *self = Eje::nuevo(self.defecto, v);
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
    /// Qué hijo del dibujo es.
    pub(crate) n: usize,
}

#[derive(Clone, Debug)]
pub struct Tabla {
    pub nombre: String,
    pub columnas: Vec<String>,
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
    /// Fórmulas que no se saben calcular: enseñan su texto.
    pub(crate) sin_valor: std::collections::BTreeSet<(u32, u32)>,
    /// Fórmulas que llenan varias celdas a la vez.
    pub(crate) matrices: Vec<Rango>,
    pub(crate) formulas: Vec<(u32, u16, Formula)>,
    pub(crate) bases: std::collections::HashMap<u32, (u32, u16, Box<str>)>,
    pub(crate) estilos_col: Vec<(u32, u32, u16)>,
    pub alto: Eje,
    /// Filas a las que el usuario dio un alto.
    pub(crate) altos_fijos: Vec<u32>,
    pub ancho: Eje,
    pub combinadas: Vec<Rango>,
    pub condicional: Vec<condicional::Regla>,
    pub validaciones: Vec<validacion::Validacion>,
    /// Minigráficos, por celda.
    pub minigraficos: Vec<minigraficos::Minigrafico>,
    pub enlaces: Vec<Enlace>,
    /// Comentarios por celda, en orden.
    pub comentarios: std::collections::BTreeMap<(u32, u32), String>,
    /// Notas que se ven siempre, no solo al pasar por encima.
    pub notas_visibles: std::collections::BTreeSet<(u32, u32)>,
    pub objetos: Vec<Objeto>,
    pub tablas: Vec<Tabla>,
    /// Filas y columnas inmovilizadas.
    pub fijas: (u32, u32),
    pub origen: (u32, u32),
    pub cuadricula: bool,
    pub zoom: f32,
    pub color_pestana: Option<Color>,
    pub filtro: Option<filtro::Filtro>,
    /// Alto que tenían las filas escondidas.
    pub(crate) altos_previos: std::collections::BTreeMap<u32, f32>,
    /// Filas y columnas con algo que enseñar.
    pub usadas: (u32, u32),
    pub protegida: bool,
    /// What the protection still allows, and its password hashes.
    pub permisos: proteccion::Permisos,
    pub claves: clave::Claves,
    pub impresion: Impresion,
    /// No se pudo leer entera: no se deja editar.
    pub incompleta: bool,
    /// Sitio de las tablas dinámicas.
    pub(crate) dinamicas: Vec<Rango>,
    /// Parte de cada tabla dinámica, en el mismo orden.
    pub(crate) partes_dinamicas: Vec<String>,
    /// Grouped rows and columns.
    pub esquema: esquema::Esquema,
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
            sin_valor: Default::default(),
            matrices: vec![],
            formulas: vec![],
            bases: Default::default(),
            estilos_col: vec![],
            alto: Eje::nuevo(20., vec![]),
            altos_fijos: vec![],
            ancho: Eje::nuevo(64., vec![]),
            combinadas: vec![],
            condicional: vec![],
            minigraficos: vec![],
            validaciones: vec![],
            enlaces: vec![],
            comentarios: Default::default(),
            notas_visibles: Default::default(),
            objetos: vec![],
            tablas: vec![],
            fijas: (0, 0),
            origen: (0, 0),
            cuadricula: true,
            zoom: 1.,
            color_pestana: None,
            filtro: None,
            altos_previos: Default::default(),
            usadas: (0, 0),
            protegida: false,
            permisos: Default::default(),
            claves: Default::default(),
            impresion: Impresion::default(),
            incompleta: false,
            dinamicas: vec![],
            partes_dinamicas: vec![],
            esquema: Default::default(),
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

/// Nombre definido, de todo el libro o de una hoja.
#[derive(Clone, Debug)]
pub struct Nombre {
    pub nombre: String,
    pub hoja: Option<usize>,
    pub formula: String,
}

/// Cómo se reparte una hoja en papel. Medidas en puntos.
#[derive(Clone, Debug, PartialEq)]
pub struct Impresion {
    /// Ancho y alto del papel, ya girado.
    pub papel: (f32, f32),
    /// Izquierda, derecha, arriba, abajo, cabecera y pie.
    pub margen: [f32; 6],
    pub escala: f32,
    /// Páginas de ancho y de alto en las que debe caber; cero es sin límite.
    pub ajustar: Option<(u32, u32)>,
    pub cuadricula: bool,
    pub centrada: (bool, bool),
    /// Texto de cabecera y de pie, con los códigos de Excel.
    pub cabecera: String,
    pub pie: String,
    /// Saltos puestos a mano: la fila o columna empieza página.
    pub saltos: (Vec<u32>, Vec<u32>),
}
impl Impresion {
    /// Texto del encabezado o del pie, si lleva número de página y si tiene algo más que eso.
    pub fn zona(&self, pie: bool) -> (String, bool, bool) {
        let (mut t, mut num, mut mas) = (String::new(), false, false);
        let mut c = (if pie { &self.pie } else { &self.cabecera }).chars().peekable();
        while let Some(x) = c.next() {
            if x != '&' {
                t.push(x);
                continue;
            }
            match c.next() {
                Some('&') => t.push('&'),
                Some('P') => num = true,
                Some('L' | 'C' | 'R') => t.push(' '),
                Some(d) => {
                    mas = true;
                    if d == '"' {
                        c.by_ref().find(|x| *x == '"');
                    }
                    while d.is_ascii_digit() && c.next_if(char::is_ascii_digit).is_some() {}
                }
                None => {}
            }
        }
        (t.trim().to_string(), num, mas)
    }
}
impl Default for Impresion {
    fn default() -> Self {
        Impresion { papel: (595.3, 841.9), margen: [50.4, 50.4, 54., 54., 21.6, 21.6], escala: 1., ajustar: None, cuadricula: false, centrada: (false, false), cabecera: String::new(), pie: String::new(), saltos: (vec![], vec![]) }
    }
}
impl Libro {
    /// Zonas que se imprimen y filas que se repiten en cada página.
    pub fn zona_impresa(&self, i: usize) -> (Vec<Rango>, Option<(u32, u32)>) {
        let nombre = |n: &str| self.nombres.iter().find(|x| x.hoja == Some(i) && x.nombre.eq_ignore_ascii_case(n)).map(|x| x.formula.as_str());
        let zonas = nombre("_xlnm.Print_Area").map(|s| partes(s).filter_map(Rango::leer).collect()).unwrap_or_default();
        let filas = nombre("_xlnm.Print_Titles").and_then(|s| {
            partes(s).find_map(|p| {
                let (a, b) = p.rsplit('!').next()?.split_once(':')?;
                let f = |x: &str| x.replace('$', "").parse::<u32>().ok().filter(|x| *x > 0 && *x <= MAX_FILAS).map(|x| x - 1);
                Some((f(a)?, f(b)?)).filter(|x| x.0 <= x.1)
            })
        });
        (zonas, filas)
    }
}
/// Separa por comas, salvo dentro de un nombre de hoja entre comillas.
fn partes(s: &str) -> impl Iterator<Item = &str> {
    let mut dentro = false;
    s.split(move |c| {
        dentro ^= c == '\'';
        c == ',' && !dentro
    })
}

#[derive(Clone, Debug, Default)]
pub struct Libro {
    pub hojas: Vec<Arc<Hoja>>,
    pub nombres: Arc<Vec<Nombre>>,
    pub activa: usize,
    pub textos: Arc<Textos>,
    pub estilos: Arc<Estilos>,
    pub f1904: bool,
    /// Viene de un CSV: todo es texto tal cual.
    pub csv: bool,
    /// The structure is locked: no sheet can be added, removed, renamed, moved or hidden.
    pub estructura: bool,
    pub claves_libro: clave::Claves,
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

/// `VERDADERO` or `TRUE`, as the locale writes it.
pub(crate) fn logico(b: bool) -> &'static str {
    let c = ooxml::regional::actual();
    if b { c.verdadero } else { c.falso }
}

impl Libro {
    /// El gráfico con los valores que tienen ahora sus celdas.
    /// Algunos programas guardan los gráficos sin copia de sus datos.
    pub fn sin_copia(g: &Grafico) -> bool {
        g.grupos.iter().flat_map(|g| &g.series).any(|s| s.valores.is_empty() && s.refs[2].is_some())
    }
    pub fn grafico_al_dia(&self, g: &Grafico, hoja: usize) -> Grafico {
        let leer = |r: &Option<String>| {
            let r = r.as_deref()?;
            let h = match r.rsplit_once('!') {
                Some((n, _)) => self.indice_hoja(&analizar::nombre_hoja(&format!("{n}!")))?,
                None => hoja,
            };
            let r = Rango::leer(r)?;
            let n = (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64;
            (n <= 20_000).then(|| (r.f0..=r.f1).flat_map(move |f| (r.c0..=r.c1).map(move |c| (h, f, c))).collect::<Vec<_>>())
        };
        let num = |v: Vec<(usize, u32, u32)>| v.into_iter().map(|(h, f, c)| self.hojas[h].celda(f, c).and_then(|x| self.numero(x)));
        let txt = |v: Vec<(usize, u32, u32)>| v.into_iter().map(|(h, f, c)| self.visible(&self.hojas[h], f, c)).collect::<Vec<_>>();
        let mut g = g.clone();
        for (puntos, s) in g.grupos.iter_mut().flat_map(|g| {
            let puntos = g.tipo == ooxml::grafico::Tipo::Dispersion;
            g.series.iter_mut().map(move |s| (puntos, s))
        }) {
            if let Some(v) = leer(&s.refs[0]) {
                s.nombre = txt(v).join(" ");
            }
            if let Some(v) = leer(&s.refs[1]) {
                if puntos || !s.xs.is_empty() {
                    s.xs = num(v.clone()).enumerate().map(|(i, x)| x.unwrap_or(i as f64 + 1.)).collect();
                }
                s.categorias = txt(v);
            }
            if let Some(v) = leer(&s.refs[2]) {
                s.valores = num(v).collect();
            }
        }
        g
    }
    pub fn indice_hoja(&self, n: &str) -> Option<usize> {
        self.hojas.iter().position(|h| h.nombre == n).or_else(|| {
            let n = n.to_lowercase();
            self.hojas.iter().position(|h| h.nombre.to_lowercase() == n)
        })
    }
    /// Nombre definido visto desde una hoja: los suyos tapan a los del libro.
    pub fn nombre(&self, n: &str, hoja: usize) -> Option<&Nombre> {
        let n = n.to_lowercase();
        let v = || self.nombres.iter().filter(|x| x.nombre.to_lowercase() == n);
        v().find(|x| x.hoja == Some(hoja)).or_else(|| v().find(|x| x.hoja.is_none()))
    }
    /// `Tabla1[Columna]`, `Tabla1[[#This Row],[Columna]]` y similares.
    pub(crate) fn ref_tabla(&self, t: &str, hoja: usize, celda: (u32, u32)) -> Option<(usize, Rango)> {
        let (n, resto) = t.split_once('[').map_or((t, ""), |(a, b)| (a, b));
        let dentro = |h: usize, x: &Tabla| if n.is_empty() { h == hoja && x.rango.contiene(celda.0, celda.1) } else { x.nombre.eq_ignore_ascii_case(n) };
        let (h, x) = self.hojas.iter().enumerate().find_map(|(i, h)| h.tablas.iter().find(|x| dentro(i, x)).map(|x| (i, x)))?;
        let cuerpo = resto.strip_suffix(']').unwrap_or(resto);
        let mut partes = vec![];
        if cuerpo.starts_with('[') {
            let mut a = String::new();
            let (mut p, mut esc) = (0, false);
            for c in cuerpo.chars() {
                match c {
                    _ if esc => {
                        a.push(c);
                        esc = false;
                    }
                    '\'' if p > 0 => esc = true,
                    '[' => p += 1,
                    ']' => {
                        p -= 1;
                        partes.push(std::mem::take(&mut a));
                    }
                    ':' if p == 0 => partes.push(":".into()),
                    ',' | ' ' if p == 0 => {}
                    c => a.push(c),
                }
            }
        } else if !cuerpo.is_empty() {
            partes.push(cuerpo.replace('\'', ""));
        }
        let mut r = x.rango;
        let (cab, tot) = (x.cabecera as u32, x.totales as u32);
        let (datos0, datos1) = (r.f0 + cab, (r.f1 + 1).checked_sub(tot + 1)?);
        let mut filas: Option<(u32, u32)> = None;
        let mut cols: Option<(u32, u32)> = None;
        for p in &partes {
            let f = match p.to_lowercase().as_str() {
                ":" => continue,
                "#this row" => (datos0..=datos1).contains(&celda.0).then_some((celda.0, celda.0))?,
                "#all" => (r.f0, r.f1),
                "#data" => (datos0, datos1),
                "#headers" => (cab > 0).then_some((r.f0, r.f0))?,
                "#totals" => (tot > 0).then_some((r.f1, r.f1))?,
                _ => {
                    let c = r.c0 + x.columnas.iter().position(|y| y.to_lowercase() == p.to_lowercase())? as u32;
                    cols = Some(cols.map_or((c, c), |k| (k.0.min(c), k.1.max(c))));
                    continue;
                }
            };
            filas = Some(filas.map_or(f, |k| (k.0.min(f.0), k.1.max(f.1))));
        }
        (r.f0, r.f1) = filas.unwrap_or((datos0, datos1));
        if let Some(c) = cols {
            (r.c0, r.c1) = c;
        }
        (r.f0 <= r.f1).then_some((h, r))
    }
    pub fn crudo<'a>(&'a self, h: &'a Hoja, c: &Celda) -> &'a str {
        match c.tipo {
            Tipo::Compartido => self.textos.get(c.dato as usize),
            Tipo::Propio => {
                let (a, n) = ((c.dato >> 24) as usize, (c.dato & 0xFF_FFFF) as usize);
                h.textos.get(a..a + n).unwrap_or("")
            }
            Tipo::Error => funciones::error_local(c.dato as usize),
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
                let t = logico(c.dato != 0);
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
            return if x.len() > 4 * 8192 { "=…".into() } else { format!("={}", funciones::a_local(&x)) };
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
    /// Como `editable`, pero escribirlo tal cual en la celda la deja igual.
    pub fn para_editar(&self, h: &Hoja, f: u32, c: u32) -> String {
        if let Some(x) = h.formula(f, c) {
            return format!("={}", funciones::a_local(&x));
        }
        let Some(x) = h.celda(f, c) else { return String::new() };
        let fm = self.estilos.formato(x.estilo);
        match x.tipo {
            Tipo::Num => {
                let v = f64::from_bits(x.dato);
                if fm.es_fecha() && v >= 0. {
                    let hora = v.fract() != 0.;
                    let seg = (v * 86400.).round() as i64 % 60 != 0;
                    let fecha = ooxml::regional::actual().fecha_corta;
                    let k = match (v >= 1., hora, seg) {
                        (true, false, _) => fecha.to_string(),
                        (true, true, false) => format!("{fecha} h:mm"),
                        (true, true, true) => format!("{fecha} h:mm:ss"),
                        (false, _, false) => "h:mm".into(),
                        (false, _, true) => "h:mm:ss".into(),
                    };
                    Formato::analizar(&k).numero(v, self.f1904).texto
                } else if fm.es_porcentaje() {
                    format!("{}%", general(v * 100., 15))
                } else {
                    general(v, 15)
                }
            }
            Tipo::Compartido | Tipo::Propio => {
                let t = self.crudo(h, x);
                let s = t.trim();
                let cv = ooxml::regional::actual();
                let parece = t.starts_with(['=', '\''])
                    || s.eq_ignore_ascii_case(cv.verdadero)
                    || s.eq_ignore_ascii_case(cv.falso)
                    || ERRORES.iter().any(|e| e.1.eq_ignore_ascii_case(s) || e.0.eq_ignore_ascii_case(s))
                    || entrada::numero(s, 45_000., self.f1904).is_some();
                if parece && !fm.es_texto() && !self.csv { format!("'{t}") } else { t.to_string() }
            }
            _ => self.texto(h, x).formateado.texto,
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
        match busqueda::Patron::nuevo(aguja, Default::default()) {
            Ok(p) => self.buscar_patron(h, &p, parar),
            Err(_) => vec![],
        }
    }
    /// Cells whose text as shown matches; stops as soon as `parar` is true.
    pub fn buscar_patron(&self, h: &Hoja, p: &busqueda::Patron, parar: &std::sync::atomic::AtomicBool) -> Vec<(u32, u32)> {
        if p.vacio() {
            return vec![];
        }
        let todo = Rango { f0: 0, c0: 0, f1: MAX_FILAS, c1: MAX_COLS };
        h.en_rango(todo)
            .take_while(|_| !parar.load(std::sync::atomic::Ordering::Relaxed))
            .filter(|(_, c)| c.tipo != Tipo::Vacia)
            .filter(|(_, c)| p.hay(&self.texto(h, c).formateado.texto))
            .map(|(f, c)| (f, c.col as u32))
            .take(busqueda::MAX_HALLAZGOS)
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
        let mut p = e.clone();
        p.poner(3, 6, 5.);
        assert_eq!(p.lista().collect::<Vec<_>>(), [(2, 3, 20.), (3, 7, 5.)]);
        p.poner(5, 5, 1.);
        assert_eq!(p.lista().collect::<Vec<_>>(), [(2, 3, 20.), (3, 5, 5.), (5, 6, 1.), (6, 7, 5.)]);
        assert_eq!((e.indice(0., 100), e.indice(45., 100), e.indice(80., 100)), (0, 3, 7));
    }
}
