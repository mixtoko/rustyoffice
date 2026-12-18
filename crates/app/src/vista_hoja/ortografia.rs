//! Spelling in RustyCalc: only the text cells that are drawn, each distinct text checked
//! once and remembered. A frame spends at most a few milliseconds on new texts; what
//! does not fit is checked in the next frame, so scrolling never waits for it.
use crate::texto::{Linea, Tramo};
use crate::vista_word::ortografia::{idioma_defecto, ondulada, Compartido, Veredicto};
use dibujo::Orden;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};

type Mezcla = BuildHasherDefault<::ortografia::Rapido>;
/// Misspelled words of a text, as byte ranges.
pub type Marcas = Arc<[(u32, u32)]>;
/// Longest cell text that is checked as you look at it (F7 checks them all).
const MAX_TEXTO: usize = 4000;
const PRESUPUESTO: Duration = Duration::from_millis(4);

/// Underlined word in the last frame: its box on screen, cell and bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Visto {
    pub caja: [f32; 4],
    pub fila: u32,
    pub col: u32,
    pub a: u32,
    pub b: u32,
}

#[derive(Default)]
pub struct ErratasHoja {
    /// The application's checker; without it nothing is checked.
    pub rev: Option<Compartido>,
    /// Language chosen for the workbook; by default, the app's default.
    pub idioma: Option<String>,
    memo: RefCell<HashMap<u64, Marcas, Mezcla>>,
    /// Verdict of each word seen (true: unknown), so a new text only checks new words.
    palabras: RefCell<HashMap<u64, bool, Mezcla>>,
    version: Cell<u64>,
    /// Checking on in this frame (read once per frame).
    activa: Cell<bool>,
    inicio: Cell<Option<Instant>>,
    falta: Cell<bool>,
    pub vistos: RefCell<Vec<Visto>>,
}

fn huella(s: &str) -> u64 {
    let mut h = ::ortografia::Rapido::default();
    s.hash(&mut h);
    h.finish()
}

impl ErratasHoja {
    pub fn codigo(&self) -> String {
        self.idioma.clone().unwrap_or_else(|| idioma_defecto().to_string())
    }
    /// Before a frame: notices dictionaries that arrived and words ignored or added.
    pub fn empezar(&self) {
        self.inicio.set(None);
        self.falta.set(false);
        self.vistos.borrow_mut().clear();
        let Some(r) = &self.rev else {
            self.activa.set(false);
            return;
        };
        let Ok(mut r) = r.lock() else { return };
        r.recoger();
        self.activa.set(r.activa);
        self.al_dia(r.version);
    }
    /// Words ignored or added, or checking turned on or off: forget what was seen.
    fn al_dia(&self, version: u64) {
        if version != self.version.get() {
            self.version.set(version);
            self.olvidar();
        }
    }
    /// Some text was left for the next frame.
    pub fn falta(&self) -> bool {
        self.falta.get()
    }
    pub fn olvidar(&self) {
        self.memo.borrow_mut().clear();
        self.palabras.borrow_mut().clear();
    }
    /// Misspelled words of a cell's text, if it was checked already or there is time.
    pub fn marcas(&self, s: &str) -> Option<Marcas> {
        if !self.activa.get() || s.len() > MAX_TEXTO || !s.chars().any(char::is_alphabetic) {
            return None;
        }
        let h = huella(s);
        if let Some(m) = self.memo.borrow().get(&h) {
            return (!m.is_empty()).then(|| m.clone());
        }
        let t0 = match self.inicio.get() {
            Some(t) => t,
            None => {
                let t = Instant::now();
                self.inicio.set(Some(t));
                t
            }
        };
        if t0.elapsed() > PRESUPUESTO {
            self.falta.set(true);
            return None;
        }
        let (m, completa) = self.revisar(s)?;
        let mut memo = self.memo.borrow_mut();
        if memo.len() > 100_000 {
            memo.clear();
        }
        // A dictionary still loading: try again when it arrives.
        if completa {
            memo.insert(h, m.clone());
        }
        (!m.is_empty()).then_some(m)
    }
    /// Checks a text now, whatever the time. False if a dictionary is still loading.
    pub fn revisar(&self, s: &str) -> Option<(Marcas, bool)> {
        let rev = self.rev.as_ref()?;
        let mut r = rev.lock().ok()?;
        self.al_dia(r.version);
        let defecto;
        let codigo = match &self.idioma {
            Some(s) => s.as_str(),
            None => {
                defecto = idioma_defecto();
                &*defecto
            }
        };
        let mut vistas = self.palabras.borrow_mut();
        if vistas.len() > 200_000 {
            vistas.clear();
        }
        let mut v = vec![];
        let mut completa = true;
        for (a, b) in ::ortografia::palabras(s) {
            let w = &s[a..b];
            let h = huella(w);
            let mal = match vistas.get(&h) {
                Some(&m) => m,
                None => match r.mirar(codigo, w) {
                    Veredicto::Espera => {
                        completa = false;
                        false
                    }
                    x => *vistas.entry(h).or_insert(x == Veredicto::Mal),
                },
            };
            if mal {
                v.push((a as u32, b as u32));
            }
        }
        Some((v.into(), completa))
    }
}

/// Underlines the misspelled words of a cell drawn as `ls` (lines of `tramos`, whose texts
/// joined are the cell's text). `x0` and `bases` are where each line was drawn.
#[allow(clippy::too_many_arguments)]
pub fn subrayar(er: &ErratasHoja, m: &Marcas, ls: &[Linea], tramos: &[Tramo], sitios: &[(f32, f32)], celda: (u32, u32), px: f32, o: &mut Vec<Orden>) {
    // Where each run starts in the cell's text, and where its next piece is.
    let mut ini = Vec::with_capacity(tramos.len());
    let mut n = 0;
    for t in tramos {
        ini.push(n);
        n += t.texto.len();
    }
    let mut van: Vec<usize> = vec![0; tramos.len()];
    for (l, &(x, base)) in ls.iter().zip(sitios) {
        for (k, px0, forma) in l.trozos() {
            let Some(t) = tramos.get(k) else { continue };
            let s: &str = &forma.texto;
            // Line breaks are not drawn: skip them to find the piece in its run.
            let mut i = van[k];
            while i < t.texto.len() && !t.texto[i..].starts_with(s) {
                i += t.texto[i..].chars().next().map_or(1, char::len_utf8);
            }
            if i >= t.texto.len() && !s.is_empty() {
                return;
            }
            van[k] = i + s.len();
            let (a0, a1) = (ini[k] + i, ini[k] + i + s.len());
            for &(a, b) in m.iter() {
                let (a, b) = (a as usize, b as usize);
                let (lo, hi) = (a.max(a0), b.min(a1));
                if lo >= hi {
                    continue;
                }
                let (xa, xb) = (x + px0 + forma.x_de(lo - a0) * t.tam, x + px0 + forma.x_de(hi - a0) * t.tam);
                ondulada(o, xa, xb, base + t.tam * 0.16, px);
                er.vistos.borrow_mut().push(Visto { caja: [xa, base - t.tam, xb - xa, t.tam * 1.3], fila: celda.0, col: celda.1, a: a as u32, b: b as u32 });
            }
        }
    }
}
