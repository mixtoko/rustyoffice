//! Spelling in the Word view: which words on each page are not in the dictionary,
//! and their wavy underline. Only the pages being drawn are checked, each one only
//! once while it does not change: after a key press only the relaid-out page is checked again,
//! and on it only new words reach the dictionary (words already seen come from memory).
use super::*;
use crate::interfaz::{Emisor, Evento};
use documento::idioma;
use dibujo::Fuentes;
use ::ortografia::{Corrector, Diccionario, Personal};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Language when neither the text nor the document says anything.
pub const IDIOMA_DEFECTO: &str = "es-ES";

/// Language for texts that do not say theirs: the one in Preferences, else the system's (so an
/// English system checks English). Read once and kept, so hot paths never copy the settings;
/// Preferences calls `refrescar_idioma_defecto` when it changes.
pub fn idioma_defecto() -> Arc<str> {
    let g = DEFECTO.read().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = &*g {
        return s.clone();
    }
    drop(g);
    refrescar_idioma_defecto()
}
pub fn refrescar_idioma_defecto() -> Arc<str> {
    let s: Arc<str> = crate::ajustes::idioma().into();
    ::ortografia::hyphen::set_default_language(&s);
    *DEFECTO.write().unwrap_or_else(|e| e.into_inner()) = Some(s.clone());
    s
}
static DEFECTO: std::sync::RwLock<Option<Arc<str>>> = std::sync::RwLock::new(None);
const ROJO: u32 = 0xE0201C;

/// Word that is not in the dictionary: text, and the byte where it starts and ends on its page.
#[derive(Clone, Debug, PartialEq)]
pub struct Errata {
    pub a: (usize, usize),
    pub b: (usize, usize),
    pub palabra: String,
    /// Code of the dictionary it was checked with, as `es-ES`.
    pub idioma: String,
}

#[derive(Default)]
pub struct Erratas {
    /// Per page: fingerprint of its text and what was found.
    paginas: Vec<Option<(u64, Vec<Errata>)>>,
    /// Which version of the checker it was checked with.
    version: u64,
    /// What was found per paragraph, for pages that have only moved.
    parrafos: Parrafos,
    /// Language chosen for the whole document, instead of each text's own.
    pub idioma: Option<String>,
    /// The application's checker; without it nothing is checked.
    pub rev: Option<Compartido>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Veredicto {
    Bien,
    Mal,
    /// The dictionary is loading.
    Espera,
    /// There is no dictionary for that language, or checking is turned off.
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

/// For measuring: total time spent checking pages (ns) and how many times.
pub static GASTO: [std::sync::atomic::AtomicU64; 2] = [std::sync::atomic::AtomicU64::new(0), std::sync::atomic::AtomicU64::new(0)];

/// Loaded dictionaries, personal dictionary and ignored words: one for the whole application.
pub struct Revisor {
    pub activa: bool,
    dics: HashMap<String, Estado>,
    /// Requested code → the dictionary that applies (`es-MX` → `es_ES`), or none.
    alias: HashMap<String, Option<String>>,
    personal: Option<Personal>,
    personal_pedido: bool,
    ignoradas: HashSet<String>,
    sugeridas: HashMap<String, Vec<String>>,
    /// Changes whenever something may turn a word correct or incorrect.
    pub version: u64,
    buzon: Arc<Mutex<Vec<Llegada>>>,
    emisor: Option<Emisor>,
    /// For measuring: how long each load took.
    pub cargas: Vec<(String, Duration)>,
}

/// Tests never touch the real configuration.
fn ruta_personal() -> Option<std::path::PathBuf> {
    if cfg!(test) {
        return Some(std::env::temp_dir().join(format!("oficina-pruebas-{}/diccionario.txt", std::process::id())));
    }
    Personal::ruta_por_defecto()
}

fn clave_sug(idioma: &str, w: &str) -> String {
    format!("{idioma}\u{0}{w}")
}

/// `Hola` → `hola`, so that what was added in lowercase also counts at the start of a sentence.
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
    /// Dictionary for a code, or none if it is not installed.
    fn clave(&mut self, codigo: &str) -> Option<String> {
        if let Some(c) = self.alias.get(codigo) {
            return c.clone();
        }
        // A few file checks, once per language.
        let c = ::ortografia::buscar(codigo).map(|(a, _)| a.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
        self.alias.insert(codigo.to_string(), c.clone());
        c
    }
    /// Reads a dictionary in another thread (and the personal one the first time).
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
    /// Collects what the other threads have finished. Returns whether anything changes.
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
    /// Some dictionary is half loaded.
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
        // The usual case, without copying strings: language already seen and dictionary ready.
        let bien = match self.alias.get(codigo) {
            Some(None) => return Veredicto::NoSe,
            Some(Some(clave)) => match self.dics.get_mut(clave.as_str()) {
                Some(Estado::Listo(c)) => Some(c.correcta(w)),
                Some(Estado::Falta) => return Veredicto::NoSe,
                Some(Estado::Cargando) => return Veredicto::Espera,
                None => None,
            },
            None => None,
        };
        let Some(bien) = bien else {
            if let Some(clave) = self.clave(codigo).filter(|c| !self.dics.contains_key(c)) {
                self.pedir(&clave);
            }
            return if self.alias.get(codigo).is_some_and(Option::is_none) { Veredicto::NoSe } else { Veredicto::Espera };
        };
        if bien || self.aceptada(w) {
            Veredicto::Bien
        } else {
            Veredicto::Mal
        }
    }
    /// For tests: an already loaded dictionary for a code.
    #[cfg(test)]
    pub fn con_diccionario(&mut self, codigo: &str, d: Diccionario) {
        self.alias.insert(codigo.into(), Some(codigo.into()));
        self.dics.insert(codigo.into(), Estado::Listo(Corrector::nuevo(Arc::new(d))));
        self.personal = Some(Personal::cargar(ruta_personal()));
        self.personal_pedido = true;
        self.version += 1;
    }
    /// For tests: behave as if no dictionary for this code were installed, whatever the
    /// machine has (CI runners ship an English dictionary, this machine does not).
    #[cfg(test)]
    pub fn sin_diccionario(&mut self, codigo: &str) {
        self.alias.insert(codigo.into(), None);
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
    /// Requests suggestions in another thread: long ones may take tens of milliseconds.
    pub fn pedir_sugerencias(&mut self, codigo: &str, w: &str, max: usize) -> Option<mpsc::Receiver<Vec<String>>> {
        let clave = self.clave(codigo)?;
        let Some(Estado::Listo(c)) = self.dics.get(&clave) else { return None };
        let (d, buzon, em, k, w) = (c.dic.clone(), self.buzon.clone(), self.emisor.clone(), clave_sug(codigo, w), w.to_string());
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let v = std::panic::catch_unwind(|| d.sugerencias(&w, max)).unwrap_or_default();
            // Into memory first: whoever receives through the channel finds them there already.
            if let Ok(mut b) = buzon.lock() {
                b.push(Llegada::Sugerencias(k, v.clone()));
            }
            let _ = tx.send(v);
            if let Some(e) = em {
                e(Evento::Ortografia);
            }
        });
        Some(rx)
    }
}

/// Fingerprint of what is on a page: if it does not change, what was found still holds.
/// It is computed on every draw: a fast mix, no SipHash.
fn huella(g: &Pagina) -> u64 {
    let mezcla = |h: u64, x: u64| (h.rotate_left(5) ^ x).wrapping_mul(0x517c_c1b7_2722_0a95);
    g.textos.iter().fold(g.textos.len() as u64, |h, t| {
        let h = mezcla(h, Arc::as_ptr(&t.forma) as usize as u64 ^ (t.forma.texto.len() as u64) << 48);
        let h = mezcla(h, (t.x.to_bits() as u64) << 32 | t.y.to_bits() as u64);
        mezcla(h, t.sale.idioma as u64 | (t.sale.fijo as u64) << 16 | (t.tras as u64) << 17)
    })
}

/// Unknown words of a paragraph (or of its piece on a page): start, end and language.
type DelParrafo = Arc<[(usize, usize, Arc<str>)]>;
/// What was found in each paragraph according to its content: a paragraph that has only moved
/// (because the one above grew) is not split into words again.
pub type Parrafos = HashMap<u64, DelParrafo, std::hash::BuildHasherDefault<::ortografia::Rapido>>;

/// Finds the unknown words of a page. Also returns whether it is complete
/// (false if it was waiting for some dictionary).
pub fn revisar_pagina(g: &Pagina, r: &mut Revisor, elegido: Option<&str>, memo: &mut Parrafos) -> (Vec<Errata>, bool) {
    use std::hash::{Hash, Hasher};
    let mut v = vec![];
    let mut completa = true;
    // Consecutive texts of the same line or paragraph, with where each one starts.
    let mut tira = String::new();
    let mut trozos: Vec<(usize, usize)> = vec![];
    // Code of each language on the page, computed once.
    let mut nombres: HashMap<u16, Arc<str>> = HashMap::new();
    if memo.len() > 50_000 {
        memo.clear();
    }
    let mut soltar = |tira: &mut String, trozos: &mut Vec<(usize, usize)>| {
        if tira.is_empty() {
            trozos.clear();
            return;
        }
        let idioma_de = |x: usize| g.textos[trozos[x].1].sale.idioma;
        let mut h = ::ortografia::Rapido::default();
        tira.hash(&mut h);
        trozos.iter().enumerate().for_each(|(i, t)| (t.0, idioma_de(i)).hash(&mut h));
        let clave = h.finish();
        let donde = |x: usize| trozos.partition_point(|t| t.0 <= x).saturating_sub(1);
        let halladas = match memo.get(&clave) {
            Some(x) => x.clone(),
            None => {
                let mut w: Vec<(usize, usize, Arc<str>)> = vec![];
                let mut entera = true;
                for (a, b) in ::ortografia::palabras(tira) {
                    let n = idioma_de(donde(a));
                    if n == idioma::SIN_REVISION {
                        continue;
                    }
                    let codigo = nombres.entry(n).or_insert_with(|| elegido.map(Arc::from).or(idioma::nombre(n)).unwrap_or_else(idioma_defecto));
                    match r.mirar(codigo, &tira[a..b]) {
                        Veredicto::Mal => w.push((a, b, codigo.clone())),
                        Veredicto::Espera => entera = false,
                        _ => {}
                    }
                }
                let w: DelParrafo = w.into();
                // Half loaded, it is not stored.
                if entera {
                    memo.insert(clave, w.clone());
                }
                completa &= entera;
                w
            }
        };
        for (a, b, codigo) in halladas.iter() {
            let (qa, qb) = (donde(*a), donde(b - 1));
            v.push(Errata { a: (trozos[qa].1, a - trozos[qa].0), b: (trozos[qb].1, b - trozos[qb].0), palabra: tira[*a..*b].to_string(), idioma: codigo.to_string() });
        }
        tira.clear();
        trozos.clear();
    };
    for (q, t) in g.textos.iter().enumerate() {
        // Fields, objects and marks split words.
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
    /// What was found on a page, checking it if needed.
    pub fn de_pagina(&mut self, i: usize, g: &Pagina) -> Option<&[Errata]> {
        let t = Instant::now();
        self.mirar_pagina(i, g)?;
        GASTO[0].fetch_add(t.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
        GASTO[1].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.paginas[i].as_ref().map(|x| x.1.as_slice())
    }
    fn mirar_pagina(&mut self, i: usize, g: &Pagina) -> Option<()> {
        let rev = self.rev.clone()?;
        let mut r = rev.lock().ok()?;
        if !r.activa {
            return None;
        }
        r.recoger();
        if r.version != self.version {
            self.paginas.clear();
            self.parrafos.clear();
            self.version = r.version;
        }
        if self.paginas.len() <= i {
            self.paginas.resize(i + 1, None);
        }
        let h = huella(g);
        if self.paginas[i].as_ref().is_none_or(|x| x.0 != h) {
            let (v, completa) = revisar_pagina(g, &mut r, self.idioma.as_deref(), &mut self.parrafos);
            // Half loaded, it is not stored: it is checked again when the dictionary arrives.
            self.paginas[i] = Some((if completa { h } else { h ^ 1 }, v));
        }
        Some(())
    }
    pub fn completa(&self, i: usize, g: &Pagina) -> bool {
        self.paginas.get(i).and_then(|x| x.as_ref()).is_some_and(|x| x.0 == huella(g))
    }
    pub fn olvidar(&mut self) {
        self.paginas.clear();
        self.parrafos.clear();
    }
}

/// Red wavy line from `x0` to `x1` on `y`; `px` is one screen pixel in the units drawn.
pub fn ondulada(o: &mut Vec<Orden>, x0: f32, x1: f32, y: f32, px: f32) {
    let (paso, alto, grosor) = (2. * px, 1.25 * px, px);
    // A long word gets at most a few hundred peaks.
    let paso = paso.max((x1 - x0) / 400.);
    // One filled zigzag band per word: far cheaper to draw than a line per segment.
    let mut arriba = vec![];
    let mut p = x0;
    let mut alta = false;
    while p < x1 {
        arriba.push((p, if alta { y - alto } else { y }));
        alta = !alta;
        p += paso;
    }
    arriba.push((x1, if alta { y - alto } else { y }));
    let abajo: Vec<(f32, f32)> = arriba.iter().rev().map(|&(x, y)| (x, y + grosor)).collect();
    arriba.extend(abajo);
    o.push(Orden::Poligono { puntos: arriba, color: ROJO });
}

/// Underlines the unknown words of a page with a red wavy line. `cursor` is where typing happens:
/// the word that ends right there is still being typed and is not marked.
pub(super) fn pintar(er: &mut Erratas, i: usize, g: &Pagina, cursor: Option<Pos>, k: f32, o: &mut Vec<Orden>) {
    let fin = cursor.filter(|c| c.pag == i).map(|c| (c.txt, c.byte));
    pintar_en(er, i, g, &|e| Some(e.b) == fin, k, o);
}
/// Same, for any page (slides too); `saltar` says which words are still being typed.
pub fn pintar_en(er: &mut Erratas, i: usize, g: &Pagina, saltar: &dyn Fn(&Errata) -> bool, k: f32, o: &mut Vec<Orden>) {
    let Some(v) = er.de_pagina(i, g) else { return };
    for x in v {
        if saltar(x) {
            continue;
        }
        for (q, x0, x1) in tramos_errata(g, x) {
            let t = &g.textos[q];
            // Below the baseline, which sits a quarter of the font size above the bottom edge.
            ondulada(o, x0, x1, t.y + t.h - t.tam * 0.1, 1. / k);
        }
    }
}
/// Pieces of a misspelled word on its page: text, and where it starts and ends.
pub fn tramos_errata(g: &Pagina, x: &Errata) -> Vec<(usize, f32, f32)> {
    let mut v = vec![];
    for q in x.a.0..=x.b.0.min(g.textos.len().saturating_sub(1)) {
        let t = &g.textos[q];
        let ini = if q == x.a.0 { x.a.1 } else { 0 };
        let fin = if q == x.b.0 { x.b.1 } else { t.forma.texto.len() };
        v.push((q, t.x + edicion::x_de(t, ini), t.x + edicion::x_de(t, fin)));
    }
    v
}

/// Text before the cursor, for AutoCorrect: from the start of the paragraph on this page.
pub struct Antes {
    pub texto: String,
    /// The text really starts the paragraph.
    pub inicio: bool,
    /// Language of the text at the cursor, as `es-ES`.
    pub idioma: String,
    pag: usize,
    trozos: Vec<(usize, usize)>,
}

impl VistaWord {
    /// Unknown word under a point of the screen.
    pub fn errata_en(&mut self, x: f32, y: f32) -> Option<(usize, Errata)> {
        if self.laminas.is_some() {
            return None;
        }
        let p = self.posicion(x, y)?;
        let (pag, px, py) = self.en_pagina(x, y)?;
        let g = self.paginas.get(pag)?;
        let t = g.textos.get(p.txt)?;
        // It must fall on the text, not beside it.
        if !crate::dentro([t.x - 1., t.y, t.w + 2., t.h], px, py) {
            return None;
        }
        let v = self.erratas.de_pagina(pag, g)?;
        v.iter().find(|e| e.a <= (p.txt, p.byte) && (p.txt, p.byte) <= e.b).map(|e| (pag, e.clone()))
    }
    /// For tests: screen point in the middle of misspelling number `n` on the first page.
    #[cfg(test)]
    pub fn punto_errata(&mut self, n: usize) -> Option<(f32, f32)> {
        let g = self.paginas.first()?;
        let e = self.erratas.de_pagina(0, g)?.get(n)?.clone();
        let t = &self.paginas[0].textos[e.a.0];
        let (ox, oy) = self.origen(0);
        let x = t.x + edicion::x_de(t, e.a.1) + 2.;
        Some((ox + x * self.k(), oy + (t.y + t.h / 2.) * self.k()))
    }
    /// For tests: the words marked on the first page.
    #[cfg(test)]
    pub fn marcadas(&mut self) -> Vec<String> {
        let Some(g) = self.paginas.first() else { return vec![] };
        self.erratas.de_pagina(0, g).map(|v| v.iter().map(|e| e.palabra.clone()).collect()).unwrap_or_default()
    }
    /// The paragraph up to the cursor, if there is a cursor in editable text.
    pub fn antes_del_cursor(&self) -> Option<Antes> {
        let (_, b) = self.sel.filter(|s| s.0 == s.1 && self.edita.is_some() && self.laminas.is_none())?;
        let g = self.paginas.get(b.pag)?;
        let t = g.textos.get(b.txt).filter(|t| t.sale.p != 0 && !t.sale.fijo)?;
        let p = t.sale.p;
        let mut ini = b.txt;
        while ini > 0 && g.textos[ini - 1].sale.p == p {
            ini -= 1;
        }
        let mut s = String::new();
        let mut trozos: Vec<(usize, usize)> = vec![];
        for q in ini..=b.txt {
            let x = &g.textos[q];
            if x.sale.fijo {
                s.push('\u{1}');
                continue;
            }
            trozos.push((s.len(), q));
            let fin = if q == b.txt { b.byte.min(x.forma.texto.len()) } else { x.forma.texto.len() };
            s.push_str(x.forma.texto.get(..fin).unwrap_or(""));
            match x.tras {
                Tras::Tab => s.push('\t'),
                Tras::Linea | Tras::Parrafo if q < b.txt => s.push('\n'),
                _ => {}
            }
        }
        let inicio = trozos.first().is_some_and(|x| g.textos[x.1].sale.ini == 0);
        let n = t.sale.idioma;
        let idioma = self.erratas.idioma.clone().or_else(|| (n != idioma::SIN_REVISION).then(|| idioma::nombre(n)).flatten().map(|x| x.to_string())).unwrap_or_else(|| idioma_defecto().to_string());
        Some(Antes { texto: s, inicio, idioma, pag: b.pag, trozos })
    }
    /// Applies an AutoCorrect change as its own undo step; the cursor stays after what
    /// was typed. Fields in the way (or anything odd) leave the text as it is.
    pub fn aplicar_autocorreccion(&mut self, f: &mut Fuentes, a: &Antes, c: &::ortografia::autocorreccion::Cambio) -> Result<bool, String> {
        use ::ortografia::autocorreccion::Estilo;
        if a.texto.get(c.desde..c.hasta).is_none_or(|x| x.contains('\u{1}')) {
            return Ok(false);
        }
        let pos = |x: usize| {
            let i = a.trozos.partition_point(|t| t.0 <= x).saturating_sub(1);
            a.trozos.get(i).map(|t| Pos { pag: a.pag, txt: t.1, byte: x - t.0 })
        };
        let (Some(sa), Some(sb)) = (pos(c.desde).and_then(|x| self.sitio(x)), pos(c.hasta).and_then(|x| self.sitio(x))) else { return Ok(false) };
        if sa.p != sb.p {
            return Ok(false);
        }
        let d = c.texto.len() as i64 - (c.hasta - c.desde) as i64;
        let formato: Vec<documento::edicion::FormatoC> = match c.estilo {
            Some(Estilo::Negrita) => vec![documento::edicion::FormatoC::Negrita(true)],
            Some(Estilo::Subrayado) => vec![documento::edicion::FormatoC::Subrayado(true)],
            None => vec![],
        };
        let (texto, enlace) = (c.texto.clone(), c.enlace.clone());
        self.editar(f, |ed, s| {
            ed.cerrar_grupo();
            match &enlace {
                Some(u) => {
                    ed.poner_enlace((sa, sb), u, "")?;
                }
                None => {
                    ed.escribir((sa, sb), &texto, &formato)?;
                }
            }
            // A pure insertion («dont» → «don't») would otherwise take the next keys with it.
            ed.cerrar_grupo();
            let c = documento::edicion::Sitio { p: s.1.p, i: (s.1.i as i64 + d).max(0) as u32 };
            Ok((c, c))
        })?;
        Ok(true)
    }
    /// Pages laid out so far, for word completion.
    pub fn paginas_hechas(&self) -> &[Pagina] {
        &self.paginas
    }
    /// Where the cursor is on the screen: x, top, height and text size.
    pub fn punto_completado(&self) -> Option<(f32, f32, f32, f32)> {
        let (pag, c) = self.cursor()?;
        let t = self.paginas.get(pag)?.textos.get(self.sel?.1.txt)?;
        let (ox, oy) = self.origen(pag);
        let k = self.k();
        Some((ox + c[0] * k, oy + c[1] * k, c[3] * k, t.tam * k))
    }
    #[cfg(test)]
    pub fn al_final(&mut self) {
        if let Some(s) = self.edita.as_ref().map(|e| e.ed.final_()) {
            self.poner_sel((s, s));
        }
    }
    /// For tests: the document's main XML.
    #[cfg(test)]
    pub fn bytes_documento(&mut self) -> Vec<u8> {
        let b = self.bytes().unwrap();
        let mut q = ooxml::Paquete::de_bytes(b).unwrap();
        q.parte("word/document.xml").unwrap()
    }
    /// The misspelling is still where it was, with the same text.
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
    /// Selects the word in the document and shows it.
    pub fn elegir_errata(&mut self, pag: usize, e: &Errata) {
        let a = Pos { pag, txt: e.a.0, byte: e.a.1 };
        let b = Pos { pag, txt: e.b.0, byte: e.b.1 };
        self.sel = Some((a, b));
        self.ver_cursor();
    }
    /// The selection in the document is still that word.
    pub fn errata_elegida(&self, pag: usize, e: &Errata) -> bool {
        self.sel == Some((Pos { pag, txt: e.a.0, byte: e.a.1 }, Pos { pag, txt: e.b.0, byte: e.b.1 }))
    }
    /// Replaces the word, as a change that can be undone.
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
    /// Cursor, or start of the selection.
    pub fn donde_cursor(&self) -> Option<(usize, usize, usize)> {
        self.orden_sel().map(|s| s.0).or(self.sel.map(|s| s.1)).map(|p| (p.pag, p.txt, p.byte))
    }
    /// Next unknown word from one point (page, text, byte) up to another or up to
    /// the end. `Err` if some dictionary is still loading.
    pub fn siguiente_errata(&mut self, desde: (usize, usize, usize), hasta: Option<(usize, usize, usize)>) -> Result<Option<(usize, Errata)>, ()> {
        let fin = hasta.map_or(self.paginas.len(), |h| (h.0 + 1).min(self.paginas.len()));
        for i in desde.0..fin {
            let Some(g) = self.paginas.get(i) else { break };
            let Some(v) = self.erratas.de_pagina(i, g) else { return Ok(None) };
            let dentro = |e: &&Errata| (i, e.a.0, e.a.1) >= desde && hasta.is_none_or(|h| (i, e.a.0, e.a.1) < h);
            let hallada = v.iter().find(dentro).cloned();
            // With a half-checked page one could be skipped.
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

#[cfg(test)]
pub mod pruebas {
    use super::*;

    /// Small test dictionary, standing in for the Spanish one.
    pub fn diccionario() -> Diccionario {
        let aff = "SET UTF-8\nTRY aeoinsrtlcdmpuh\nREP 1\nREP on ón\nSFX S Y 1\nSFX S 0 s [aeiou]\n";
        let dic = "12\nhola\nmundo\ncamión\ncasa/S\nprueba/S\ntexto/S\nel\nla\nde\ncon\nuno\ndos\n";
        Diccionario::de_textos(aff, dic).unwrap()
    }
    pub fn ruta_de_pruebas() -> std::path::PathBuf {
        ruta_personal().unwrap()
    }
    pub fn revisor() -> Compartido {
        let r = Revisor::compartido(None);
        r.lock().unwrap().con_diccionario("es-ES", diccionario());
        r
    }
    fn pagina(trozos: &[(&str, Tras, u16)]) -> Pagina {
        let mut f = dibujo::Fuentes::default();
        let c = f.buscar("Carlito", false, false);
        let mut p = Pagina { ancho: 200., alto: 100., ..Default::default() };
        let mut x = 0.;
        for (s, tras, idioma) in trozos {
            let forma = f.formar(&c, s);
            let w = forma.ancho * 10.;
            p.textos.push(TextoPag { x, y: 10., w, h: 12., tam: 10., forma, tras: *tras, sale: maquetacion::Sale { idioma: *idioma, ..Default::default() } });
            x += w;
        }
        p
    }
    fn palabras(v: &[Errata]) -> Vec<&str> {
        v.iter().map(|e| e.palabra.as_str()).collect()
    }

    #[test]
    fn idiomas_trozos_y_sin_revision() {
        let r = revisor();
        let mut r = r.lock().unwrap();
        r.sin_diccionario("en-US");
        let en = idioma::numero("en-US");
        let es = idioma::numero("es-ES");
        let g = pagina(&[
            ("hola camion ", Tras::Nada, 0),
            ("cam", Tras::Nada, es),
            ("ionn", Tras::Nada, es),
            (" mundo", Tras::Parrafo, 0),
            // Without an English dictionary: not marked.
            ("this is wrongg", Tras::Parrafo, en),
            ("xyzzy", Tras::Nada, idioma::SIN_REVISION),
            (" casas ONU 3er pepe@x.es", Tras::Parrafo, 0),
        ]);
        let (v, completa) = revisar_pagina(&g, &mut r, None, &mut Parrafos::default());
        assert!(completa);
        assert_eq!(palabras(&v), ["camion", "camionn"]);
        // The word split across two texts goes from one to the other.
        assert_eq!((v[1].a, v[1].b), ((1, 0), (2, 4)));
        assert_eq!(v[0].idioma, "es-ES");
        // With a language chosen for everything, English is also checked with it.
        let (v, _) = revisar_pagina(&g, &mut r, Some("es-ES"), &mut Parrafos::default());
        assert_eq!(palabras(&v), ["camion", "camionn", "this", "is", "wrongg"]);
        // Without a dictionary for the chosen one, nothing.
        let (v, _) = revisar_pagina(&g, &mut r, Some("zz-ZZ"), &mut Parrafos::default());
        assert!(v.is_empty());
        r.activa = false;
        assert!(revisar_pagina(&g, &mut r, None, &mut Parrafos::default()).0.is_empty());
    }

    #[test]
    fn memoria_por_pagina_y_version() {
        let r = revisor();
        let mut e = Erratas { rev: Some(r.clone()), ..Default::default() };
        let g = pagina(&[("hola holaa", Tras::Parrafo, 0)]);
        assert_eq!(palabras(e.de_pagina(0, &g).unwrap()), ["holaa"]);
        assert!(e.completa(0, &g));
        // Ignoring changes the version: it is checked again and no longer shows up.
        r.lock().unwrap().ignorar("holaa");
        assert!(e.de_pagina(0, &g).unwrap().is_empty());
        // Another page in the same place (another text) is checked again.
        let g2 = pagina(&[("hola mundoo", Tras::Parrafo, 0)]);
        assert_eq!(palabras(e.de_pagina(0, &g2).unwrap()), ["mundoo"]);
        // What was added in lowercase also counts with an initial capital.
        let g3 = pagina(&[("Mundoo", Tras::Parrafo, 0)]);
        r.lock().unwrap().ignorar("mundoo");
        assert!(e.de_pagina(1, &g3).unwrap().is_empty());
    }

    #[test]
    fn espera_al_diccionario_sin_guardar() {
        // A language that does not exist on the system: neither marked nor waited for.
        let r = Revisor::compartido(None);
        let mut e = Erratas { rev: Some(r.clone()), idioma: Some("qq-QQ".into()), ..Default::default() };
        let g = pagina(&[("holaa", Tras::Parrafo, 0)]);
        assert!(e.de_pagina(0, &g).unwrap().is_empty());
        assert!(!r.lock().unwrap().cargando());
    }

    #[test]
    fn rendimiento_de_una_pagina() {
        let (a, d) = (std::path::Path::new("/usr/share/hunspell/es_ES.aff"), std::path::Path::new("/usr/share/hunspell/es_ES.dic"));
        if !a.exists() {
            return;
        }
        let r = Revisor::compartido(None);
        let t = Instant::now();
        r.lock().unwrap().con_diccionario("es-ES", Diccionario::de_archivos(a, d).unwrap());
        let carga = t.elapsed();
        let frase = "El corrector ortográfico revisa el texto mientras escribes y subraya las palabras que no conoce. ";
        // Each paragraph different: the same words in another order.
        let p: Vec<&str> = frase.split(' ').collect();
        let frases: Vec<String> = (0..40).map(|i| (0..p.len()).map(|k| p[(k * 7 + i) % p.len()]).collect::<Vec<_>>().join(" ") + " ").collect();
        let trozos: Vec<(&str, Tras, u16)> = frases.iter().map(|f| (f.as_str(), Tras::Parrafo, 0)).collect();
        let g = pagina(&trozos);
        let mut e = Erratas { rev: Some(r.clone()), ..Default::default() };
        let t = Instant::now();
        assert!(e.de_pagina(0, &g).unwrap().is_empty());
        let primera = t.elapsed();
        let t = Instant::now();
        e.de_pagina(0, &g);
        let repetida = t.elapsed();
        e.olvidar();
        let t = Instant::now();
        e.de_pagina(0, &g);
        let memoria = t.elapsed();
        // The same page moved: its paragraphs are already seen.
        let mut g2 = g.clone();
        g2.textos.iter_mut().for_each(|t| t.y += 5.);
        let t = Instant::now();
        e.de_pagina(0, &g2);
        let movida = t.elapsed();
        let t = Instant::now();
        let s = r.lock().unwrap().pedir_sugerencias("es-ES", "ortografico", 5).unwrap().recv().unwrap();
        eprintln!("es_ES: carga {carga:?}; página de 640 palabras: {primera:?} la primera vez, {memoria:?} con las palabras ya vistas, {movida:?} con los párrafos ya vistos, {repetida:?} sin cambios; sugerencias {:?} ({s:?})", t.elapsed());
        assert_eq!(s.first().map(String::as_str), Some("ortográfico"));
    }
}
