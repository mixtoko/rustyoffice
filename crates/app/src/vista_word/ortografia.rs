//! Ortografía en la vista de Word: qué palabras de cada página no están en el diccionario,
//! y su subrayado ondulado. Solo se miran las páginas que se dibujan, y cada una una sola
//! vez mientras no cambie: tras una pulsación solo se vuelve a mirar la página recompuesta,
//! y en ella solo las palabras nuevas llegan al diccionario (las vistas salen de memoria).
use super::*;
use crate::interfaz::{Emisor, Evento};
use documento::idioma;
use dibujo::Fuentes;
use ::ortografia::{Corrector, Diccionario, Personal};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Idioma si ni el texto ni el documento dicen nada.
pub const IDIOMA_DEFECTO: &str = "es-ES";
const ROJO: u32 = 0xE0201C;

/// Palabra que no está en el diccionario: texto y byte donde empieza y acaba en su página.
#[derive(Clone, Debug, PartialEq)]
pub struct Errata {
    pub a: (usize, usize),
    pub b: (usize, usize),
    pub palabra: String,
    /// Código del diccionario con que se miró, como `es-ES`.
    pub idioma: String,
}

#[derive(Default)]
pub struct Erratas {
    /// Por página: huella de su texto y lo encontrado.
    paginas: Vec<Option<(u64, Vec<Errata>)>>,
    /// Con qué versión del revisor se miró.
    version: u64,
    /// Idioma elegido para todo el documento, en lugar del de cada texto.
    pub idioma: Option<String>,
    /// El revisor de la aplicación; sin él no se revisa.
    pub rev: Option<Compartido>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Veredicto {
    Bien,
    Mal,
    /// El diccionario se está cargando.
    Espera,
    /// No hay diccionario para ese idioma, o la revisión está apagada.
    NoSe,
}

enum Estado {
    Cargando,
    Listo(Corrector),
    Falta,
}
enum Llegada {
    Dic(String, Result<Arc<Diccionario>, String>, Duration),
    Personal(Personal),
    Sugerencias(String, Vec<String>),
}

pub type Compartido = Arc<Mutex<Revisor>>;

/// Diccionarios cargados, diccionario personal y palabras ignoradas: uno para toda la aplicación.
pub struct Revisor {
    pub activa: bool,
    dics: HashMap<String, Estado>,
    /// Código pedido → diccionario que le toca (`es-MX` → `es_ES`), o ninguno.
    alias: HashMap<String, Option<String>>,
    personal: Option<Personal>,
    personal_pedido: bool,
    ignoradas: HashSet<String>,
    sugeridas: HashMap<String, Vec<String>>,
    /// Cambia cuando algo puede volver correcta o incorrecta una palabra.
    pub version: u64,
    buzon: Arc<Mutex<Vec<Llegada>>>,
    emisor: Option<Emisor>,
    /// Para medir: cuánto tardó cada carga.
    pub cargas: Vec<(String, Duration)>,
}

/// En las pruebas nunca se toca la configuración de verdad.
fn ruta_personal() -> Option<std::path::PathBuf> {
    if cfg!(test) {
        return Some(std::env::temp_dir().join(format!("oficina-pruebas-{}/diccionario.txt", std::process::id())));
    }
    Personal::ruta_por_defecto()
}

fn clave_sug(idioma: &str, w: &str) -> String {
    format!("{idioma}\u{0}{w}")
}

/// `Hola` → `hola`, para que lo añadido en minúsculas valga a principio de frase.
fn sin_inicial(w: &str) -> Option<String> {
    let mut c = w.chars();
    let p = c.next()?;
    (p.is_uppercase() && c.all(|x| !x.is_uppercase())).then(|| w.to_lowercase())
}

impl Revisor {
    pub fn nuevo(emisor: Option<Emisor>) -> Revisor {
        Revisor {
            activa: true,
            dics: HashMap::new(),
            alias: HashMap::new(),
            personal: None,
            personal_pedido: false,
            ignoradas: HashSet::new(),
            sugeridas: HashMap::new(),
            version: 1,
            buzon: Arc::default(),
            emisor,
            cargas: vec![],
        }
    }
    pub fn compartido(emisor: Option<Emisor>) -> Compartido {
        Arc::new(Mutex::new(Revisor::nuevo(emisor)))
    }
    /// Diccionario para un código, o ninguno si no está instalado.
    fn clave(&mut self, codigo: &str) -> Option<String> {
        if let Some(c) = self.alias.get(codigo) {
            return c.clone();
        }
        // Unas pocas comprobaciones de archivos, una vez por idioma.
        let c = ::ortografia::buscar(codigo).map(|(a, _)| a.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
        self.alias.insert(codigo.to_string(), c.clone());
        c
    }
    /// Lee en otro hilo un diccionario (y el personal la primera vez).
    fn pedir(&mut self, clave: &str) {
        self.dics.insert(clave.to_string(), Estado::Cargando);
        let (buzon, em, c) = (self.buzon.clone(), self.emisor.clone(), clave.to_string());
        let personal = !std::mem::replace(&mut self.personal_pedido, true);
        std::thread::spawn(move || {
            let t = Instant::now();
            let d = std::panic::catch_unwind(|| Diccionario::cargar(&c)).unwrap_or_else(|_| Err("diccionario dañado".into()));
            let mut v = vec![Llegada::Dic(c, d.map(Arc::new), t.elapsed())];
            if personal {
                v.push(Llegada::Personal(Personal::cargar(ruta_personal())));
            }
            if let Ok(mut b) = buzon.lock() {
                b.extend(v);
            }
            if let Some(e) = em {
                e(Evento::Ortografia);
            }
        });
    }
    /// Recoge lo que han terminado los otros hilos. Devuelve si cambia algo.
    pub fn recoger(&mut self) -> bool {
        let v = match self.buzon.lock() {
            Ok(mut b) => std::mem::take(&mut *b),
            Err(_) => return false,
        };
        let mut cambia = false;
        for l in v {
            match l {
                Llegada::Dic(c, d, t) => {
                    self.cargas.push((c.clone(), t));
                    self.dics.insert(c, d.map_or(Estado::Falta, |d| Estado::Listo(Corrector::nuevo(d))));
                    cambia = true;
                }
                Llegada::Personal(p) => {
                    self.personal = Some(p);
                    cambia = true;
                }
                Llegada::Sugerencias(k, s) => {
                    self.sugeridas.insert(k, s);
                }
            }
        }
        if cambia {
            self.version += 1;
        }
        cambia
    }
    /// Algún diccionario está a medio cargar.
    pub fn cargando(&self) -> bool {
        self.dics.values().any(|e| matches!(e, Estado::Cargando))
    }
    fn aceptada(&self, w: &str) -> bool {
        let en = |s: &str| self.ignoradas.contains(s) || self.personal.as_ref().is_some_and(|p| p.contiene(s));
        en(w) || sin_inicial(w).is_some_and(|m| en(&m))
    }
    pub fn mirar(&mut self, codigo: &str, w: &str) -> Veredicto {
        if !self.activa {
            return Veredicto::NoSe;
        }
        let Some(clave) = self.clave(codigo) else { return Veredicto::NoSe };
        if !self.dics.contains_key(&clave) {
            self.pedir(&clave);
        }
        let bien = match self.dics.get_mut(&clave) {
            Some(Estado::Listo(c)) => c.correcta(w),
            Some(Estado::Falta) => return Veredicto::NoSe,
            _ => return Veredicto::Espera,
        };
        if bien || self.aceptada(w) {
            Veredicto::Bien
        } else {
            Veredicto::Mal
        }
    }
    pub fn ignorar(&mut self, w: &str) {
        self.ignoradas.insert(w.to_string());
        self.version += 1;
    }
    pub fn anadir(&mut self, w: &str) -> Result<(), String> {
        let p = self.personal.get_or_insert_with(|| Personal::cargar(ruta_personal()));
        let r = p.anadir(w);
        self.version += 1;
        r
    }
    pub fn sugerencias_ya(&mut self, codigo: &str, w: &str) -> Option<Vec<String>> {
        self.recoger();
        self.sugeridas.get(&clave_sug(codigo, w)).cloned()
    }
    /// Pide sugerencias en otro hilo: las largas pueden tardar decenas de milisegundos.
    pub fn pedir_sugerencias(&mut self, codigo: &str, w: &str, max: usize) -> Option<mpsc::Receiver<Vec<String>>> {
        let clave = self.clave(codigo)?;
        let Some(Estado::Listo(c)) = self.dics.get(&clave) else { return None };
        let (d, buzon, em, k, w) = (c.dic.clone(), self.buzon.clone(), self.emisor.clone(), clave_sug(codigo, w), w.to_string());
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let v = std::panic::catch_unwind(|| d.sugerencias(&w, max)).unwrap_or_default();
            let _ = tx.send(v.clone());
            if let Ok(mut b) = buzon.lock() {
                b.push(Llegada::Sugerencias(k, v));
            }
            if let Some(e) = em {
                e(Evento::Ortografia);
            }
        });
        Some(rx)
    }
}

/// Huella de lo que hay en una página: si no cambia, lo encontrado sigue valiendo.
/// Se calcula en cada dibujo: mezcla rápida, sin SipHash.
fn huella(g: &Pagina) -> u64 {
    let mezcla = |h: u64, x: u64| (h.rotate_left(5) ^ x).wrapping_mul(0x517c_c1b7_2722_0a95);
    g.textos.iter().fold(g.textos.len() as u64, |h, t| {
        let h = mezcla(h, Arc::as_ptr(&t.forma) as usize as u64 ^ (t.forma.texto.len() as u64) << 48);
        let h = mezcla(h, (t.x.to_bits() as u64) << 32 | t.y.to_bits() as u64);
        mezcla(h, t.sale.idioma as u64 | (t.sale.fijo as u64) << 16 | (t.tras as u64) << 17)
    })
}

/// Busca las palabras desconocidas de una página. Devuelve también si está completa
/// (falso si esperaba algún diccionario).
pub fn revisar_pagina(g: &Pagina, r: &mut Revisor, elegido: Option<&str>) -> (Vec<Errata>, bool) {
    let mut v = vec![];
    let mut completa = true;
    // Textos seguidos de un mismo renglón o párrafo, con dónde empieza cada uno.
    let mut tira = String::new();
    let mut trozos: Vec<(usize, usize)> = vec![];
    let mut nombres: HashMap<u16, Option<Arc<str>>> = HashMap::new();
    let mut soltar = |tira: &mut String, trozos: &mut Vec<(usize, usize)>| {
        for (a, b) in ::ortografia::palabras(tira) {
            let donde = |x: usize| trozos.partition_point(|t| t.0 <= x).saturating_sub(1);
            let (qa, qb) = (donde(a), donde(b - 1));
            let n = g.textos[trozos[qa].1].sale.idioma;
            if n == idioma::SIN_REVISION {
                continue;
            }
            let propio = nombres.entry(n).or_insert_with(|| idioma::nombre(n)).clone();
            let codigo = elegido.map(str::to_string).or(propio.map(|s| s.to_string())).unwrap_or_else(|| IDIOMA_DEFECTO.into());
            let w = &tira[a..b];
            match r.mirar(&codigo, w) {
                Veredicto::Mal => v.push(Errata { a: (trozos[qa].1, a - trozos[qa].0), b: (trozos[qb].1, b - trozos[qb].0), palabra: w.to_string(), idioma: codigo }),
                Veredicto::Espera => completa = false,
                _ => {}
            }
        }
        tira.clear();
        trozos.clear();
    };
    for (q, t) in g.textos.iter().enumerate() {
        // Campos, objetos y marcas cortan las palabras.
        if t.sale.fijo {
            soltar(&mut tira, &mut trozos);
            continue;
        }
        trozos.push((tira.len(), q));
        tira.push_str(&t.forma.texto);
        if t.tras != Tras::Nada {
            soltar(&mut tira, &mut trozos);
        }
    }
    soltar(&mut tira, &mut trozos);
    (v, completa)
}

impl Erratas {
    /// Lo encontrado en una página, mirándola si hace falta.
    pub fn de_pagina(&mut self, i: usize, g: &Pagina) -> Option<&[Errata]> {
        let rev = self.rev.clone()?;
        let mut r = rev.lock().ok()?;
        if !r.activa {
            return None;
        }
        r.recoger();
        if r.version != self.version {
            self.paginas.clear();
            self.version = r.version;
        }
        if self.paginas.len() <= i {
            self.paginas.resize(i + 1, None);
        }
        let h = huella(g);
        if self.paginas[i].as_ref().is_none_or(|x| x.0 != h) {
            let (v, completa) = revisar_pagina(g, &mut r, self.idioma.as_deref());
            // A medio cargar no se guarda: se mira otra vez al llegar el diccionario.
            self.paginas[i] = Some((if completa { h } else { h ^ 1 }, v));
        }
        self.paginas[i].as_ref().map(|x| x.1.as_slice())
    }
    fn completa(&self, i: usize, g: &Pagina) -> bool {
        self.paginas.get(i).and_then(|x| x.as_ref()).is_some_and(|x| x.0 == huella(g))
    }
    pub fn olvidar(&mut self) {
        self.paginas.clear();
    }
}

/// Subraya en rojo ondulado lo desconocido de una página. `cursor` es dónde se escribe:
/// la palabra que acaba justo ahí aún se está tecleando y no se marca.
pub(super) fn pintar(er: &mut Erratas, i: usize, g: &Pagina, cursor: Option<Pos>, k: f32, o: &mut Vec<Orden>) {
    let Some(v) = er.de_pagina(i, g) else { return };
    // Medidas en píxeles de pantalla, pasadas a puntos de la página.
    let (paso, alto, grosor) = (2. / k, 1.25 / k, 1. / k);
    for x in v {
        if cursor.is_some_and(|c| c.pag == i && (c.txt, c.byte) == x.b) {
            continue;
        }
        for q in x.a.0..=x.b.0.min(g.textos.len().saturating_sub(1)) {
            let t = &g.textos[q];
            let ini = if q == x.a.0 { x.a.1 } else { 0 };
            let fin = if q == x.b.0 { x.b.1 } else { t.forma.texto.len() };
            let (x0, x1) = (t.x + edicion::x_de(t, ini), t.x + edicion::x_de(t, fin));
            // Bajo la línea base, que queda a un cuarto del cuerpo del borde inferior.
            let y = t.y + t.h - t.tam * 0.1;
            let mut p = x0;
            let mut arriba = false;
            while p < x1 {
                let s = (p + paso).min(x1);
                let (ya, yb) = if arriba { (y - alto, y) } else { (y, y - alto) };
                o.push(Orden::Linea { x0: p, y0: ya, x1: s, y1: yb, grosor, color: ROJO, patron: dibujo::Patron::Continuo });
                arriba = !arriba;
                p = s;
            }
        }
    }
}

impl VistaWord {
    /// Palabra desconocida bajo un punto de la pantalla.
    pub fn errata_en(&mut self, x: f32, y: f32) -> Option<(usize, Errata)> {
        if self.laminas.is_some() {
            return None;
        }
        let p = self.posicion(x, y)?;
        let (pag, px, py) = self.en_pagina(x, y)?;
        let g = self.paginas.get(pag)?;
        let t = g.textos.get(p.txt)?;
        // Debe caer sobre el texto, no al lado.
        if !crate::dentro([t.x - 1., t.y, t.w + 2., t.h], px, py) {
            return None;
        }
        let v = self.erratas.de_pagina(pag, g)?;
        v.iter().find(|e| e.a <= (p.txt, p.byte) && (p.txt, p.byte) <= e.b).map(|e| (pag, e.clone()))
    }
    /// La errata sigue donde estaba, con el mismo texto.
    fn sigue(&self, pag: usize, e: &Errata) -> bool {
        let Some(g) = self.paginas.get(pag) else { return false };
        let mut s = String::new();
        for q in e.a.0..=e.b.0 {
            let Some(t) = g.textos.get(q) else { return false };
            let ini = if q == e.a.0 { e.a.1 } else { 0 };
            let fin = if q == e.b.0 { e.b.1 } else { t.forma.texto.len() };
            s += t.forma.texto.get(ini..fin.max(ini)).unwrap_or("");
        }
        s == e.palabra
    }
    /// Elige la palabra en el documento y la enseña.
    pub fn elegir_errata(&mut self, pag: usize, e: &Errata) {
        let a = Pos { pag, txt: e.a.0, byte: e.a.1 };
        let b = Pos { pag, txt: e.b.0, byte: e.b.1 };
        self.sel = Some((a, b));
        self.ver_cursor();
    }
    /// Sustituye la palabra, como un cambio que se puede deshacer.
    pub fn cambiar_errata(&mut self, f: &mut Fuentes, pag: usize, e: &Errata, nueva: &str) -> Result<(), String> {
        if !self.sigue(pag, e) {
            return Err("El texto ha cambiado: vuelve a pulsar sobre la palabra".into());
        }
        let a = Pos { pag, txt: e.a.0, byte: e.a.1 };
        let b = Pos { pag, txt: e.b.0, byte: e.b.1 };
        if self.sitio(a).is_none() || self.sitio(b).is_none() {
            return Err("Aquí no se puede cambiar el texto".into());
        }
        self.sel = Some((a, b));
        self.editar(f, |ed, s| ed.escribir(s, nueva, &[]))
    }
    /// Cursor o principio de lo elegido.
    pub fn donde_cursor(&self) -> Option<(usize, usize, usize)> {
        self.orden_sel().map(|s| s.0).or(self.sel.map(|s| s.1)).map(|p| (p.pag, p.txt, p.byte))
    }
    /// Siguiente palabra desconocida desde un punto (página, texto, byte) hasta otro o hasta
    /// el final. `Err` si algún diccionario aún se está cargando.
    pub fn siguiente_errata(&mut self, desde: (usize, usize, usize), hasta: Option<(usize, usize, usize)>) -> Result<Option<(usize, Errata)>, ()> {
        let fin = hasta.map_or(self.paginas.len(), |h| (h.0 + 1).min(self.paginas.len()));
        for i in desde.0..fin {
            let Some(g) = self.paginas.get(i) else { break };
            let Some(v) = self.erratas.de_pagina(i, g) else { return Ok(None) };
            let dentro = |e: &&Errata| (i, e.a.0, e.a.1) >= desde && hasta.is_none_or(|h| (i, e.a.0, e.a.1) < h);
            let hallada = v.iter().find(dentro).cloned();
            // Con una página a medias se podría saltar alguna.
            if !self.erratas.completa(i, g) {
                return Err(());
            }
            if let Some(e) = hallada {
                return Ok(Some((i, e)));
            }
        }
        Ok(None)
    }
}
