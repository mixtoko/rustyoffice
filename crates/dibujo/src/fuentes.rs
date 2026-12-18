//! Búsqueda de fuentes y conversión de texto en glifos.
#[cfg(not(all(unix, not(target_os = "macos"))))]
use crate::catalogo::{Fontconfig, Pattern, UnicodeCoverage, FC_FAMILY, FC_SLANT, FC_WEIGHT};
#[cfg(all(unix, not(target_os = "macos")))]
use fontconfig::{Fontconfig, Pattern, UnicodeCoverage, FC_FAMILY, FC_SLANT, FC_WEIGHT};
use std::collections::{BTreeSet, HashMap};
use std::ffi::CString;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use swash::shape::{Direction, ShapeContext};
use swash::text::{Codepoint, Script};
use swash::{CacheKey, FontRef};

enum Datos {
    Fijos(&'static [u8]),
    Mapa(memmap2::Mmap),
}
pub struct Cara {
    datos: Datos,
    desplazamiento: u32,
    cache: CacheKey,
    pub clave: u64,
    pub familia: String,
    /// La familia no tiene negrita o cursiva propia: se simula.
    pub negrita_falsa: bool,
    pub cursiva_falsa: bool,
    pub peso: Option<f32>,
    /// Proporciones respecto al cuerpo.
    pub ascenso: f32,
    pub descenso: f32,
    pub entrelinea: f32,
    pub altura_x: f32,
}
impl std::fmt::Debug for Cara {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Cara({})", self.familia)
    }
}
impl Cara {
    fn nueva(datos: Datos, indice: usize, familia: String, negrita: bool, cursiva: bool) -> Option<Cara> {
        static CLAVE: AtomicU64 = AtomicU64::new(1);
        let b: &[u8] = match &datos {
            Datos::Fijos(b) => b,
            Datos::Mapa(m) => m,
        };
        let f = FontRef::from_index(b, indice)?;
        let m = f.metrics(&[]);
        let em = m.units_per_em as f32;
        if em <= 0. {
            return None;
        }
        let at = f.attributes();
        let eje = f.variations().find(|v| v.tag() == swash::tag_from_bytes(b"wght"));
        let peso = eje.map(|v| if negrita { 700f32 } else { 400. }.clamp(v.min_value(), v.max_value()));
        let (desplazamiento, cache) = (f.offset, f.key);
        Some(Cara {
            desplazamiento,
            cache,
            clave: CLAVE.fetch_add(1, Ordering::Relaxed),
            familia,
            negrita_falsa: negrita && peso.is_none() && at.weight().0 < 600,
            cursiva_falsa: cursiva && at.style() == swash::Style::Normal,
            peso,
            ascenso: m.ascent / em,
            descenso: m.descent / em,
            entrelinea: m.leading / em,
            altura_x: if m.x_height > 0. { m.x_height / em } else { 0.5 },
            datos,
        })
    }
    pub fn fuente(&self) -> FontRef<'_> {
        let data: &[u8] = match &self.datos {
            Datos::Fijos(b) => b,
            Datos::Mapa(m) => m,
        };
        FontRef { data, offset: self.desplazamiento, key: self.cache }
    }
    fn tiene(&self, c: char) -> bool {
        self.fuente().charmap().map(c) != 0
    }
    pub fn variaciones(&self) -> impl Iterator<Item = (&'static str, f32)> {
        self.peso.map(|p| ("wght", p)).into_iter()
    }
    pub fn alto(&self) -> f32 {
        self.ascenso + self.descenso + self.entrelinea
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Glifo {
    pub id: u16,
    /// Posición y avance en cuerpos (multiplicar por el tamaño).
    pub x: f32,
    pub y: f32,
    pub avance: f32,
    /// Byte del texto del que procede.
    pub byte: u32,
    pub cara: u8,
}
#[derive(Debug)]
pub struct Forma {
    pub texto: Box<str>,
    pub caras: Vec<Arc<Cara>>,
    pub glifos: Vec<Glifo>,
    pub ancho: f32,
}
impl Forma {
    /// Distancia desde el inicio hasta el byte `b`, en cuerpos.
    pub fn x_de(&self, b: usize) -> f32 {
        self.glifos.iter().filter(|g| (g.byte as usize) < b).map(|g| g.avance).sum()
    }
    /// Byte más cercano a la distancia `x`, en cuerpos.
    pub fn byte_en(&self, x: f32) -> usize {
        let mut a = 0.;
        for g in &self.glifos {
            if a + g.avance / 2. > x {
                return g.byte as usize;
            }
            a += g.avance;
        }
        self.texto.len()
    }
}

macro_rules! incluida {
    ($f:literal) => {
        include_bytes!(concat!("../fuentes/", $f)) as &'static [u8]
    };
}

type ClaveCara = (String, bool, bool);

/// Characters of numbers, dates and times. Shaped once each per face: a sheet has thousands
/// of different numbers, and shaping every one was a good part of exporting it.
const RAPIDOS: &[u8; 20] = b"0123456789.,-+%:/() ";
const NR: usize = RAPIDOS.len();
/// Those glyphs alone, and the advance of each one before each other (kerning), shaped the
/// first time they are needed: a face only pays for the pairs its numbers use.
struct Rapida {
    /// `None` until needed; `Some(None)` if that character needs swash (missing, several glyphs).
    solos: [Option<Option<Glifo>>; NR],
    /// NaN until needed; infinite if that pair is shaped in some other way (a ligature, an
    /// alternate) and needs swash.
    antes: [[f32; NR]; NR],
}

/// Built by `herramientas/simbolos.py`.
const SIMBOLOS: &[u8] = incluida!("Simbolos.ttf");

/// Whether the bundled symbol font draws `c`.
pub fn tiene_simbolo(c: char) -> bool {
    static S: OnceLock<Option<FontRef<'static>>> = OnceLock::new();
    S.get_or_init(|| FontRef::from_index(SIMBOLOS, 0)).is_some_and(|f| f.charmap().map(c) != 0)
}

/// Whether the interface can draw `c` with the bundled fonts alone, without fontconfig.
pub fn sin_reserva(c: char) -> bool {
    static C: OnceLock<Option<FontRef<'static>>> = OnceLock::new();
    let carlito = C.get_or_init(|| FontRef::from_index(incluida!("Carlito-Regular.ttf"), 0));
    carlito.is_some_and(|f| f.charmap().map(c) != 0) || tiene_simbolo(c)
}

pub struct Fuentes {
    caras: HashMap<ClaveCara, Arc<Cara>>,
    reserva: HashMap<(u32, bool), Option<Arc<Cara>>>,
    /// The bundled symbol font, regular and bold, opened on first use.
    simbolos: [Option<Arc<Cara>>; 2],
    cx: ShapeContext,
    formas: HashMap<u64, HashMap<Box<str>, Arc<Forma>>>,
    /// Per face: the glyph of each character of `RAPIDOS`, if they never affect each other.
    rapidas: HashMap<u64, Box<Rapida>>,
    num_formas: usize,
    /// Fuentes pedidas que no están, con la que se usa en su lugar.
    pub sustituidas: BTreeSet<(String, String)>,
}

impl Default for Fuentes {
    fn default() -> Self {
        Fuentes {
            caras: HashMap::new(),
            reserva: HashMap::new(),
            simbolos: [None, None],
            cx: ShapeContext::with_max_entries(16),
            formas: HashMap::new(),
            rapidas: HashMap::new(),
            num_formas: 0,
            sustituidas: BTreeSet::new(),
        }
    }
}

/// Fontconfig, shared by every `Fuentes`: loading its configuration takes 10 to 20 ms.
fn fc() -> Option<&'static Fontconfig> {
    static FC: OnceLock<Option<Fontconfig>> = OnceLock::new();
    FC.get_or_init(Fontconfig::new).as_ref()
}

/// A font that may have a character the requested one lacks.
struct Candidata {
    ruta: Option<String>,
    indice: usize,
    familia: Option<String>,
}
/// Asks `sort_fonts` to drop fonts that add no coverage (see `candidatas`).
#[cfg(all(unix, not(target_os = "macos")))]
const RECORTAR: UnicodeCoverage = UnicodeCoverage::NoTrim;
#[cfg(not(all(unix, not(target_os = "macos"))))]
const RECORTAR: UnicodeCoverage = UnicodeCoverage::Trim;
/// System fonts sorted by closeness to sans-serif, as fontconfig gives them; computed once.
fn candidatas(negrita: bool) -> &'static [Candidata] {
    static C: [OnceLock<Vec<Candidata>>; 2] = [OnceLock::new(), OnceLock::new()];
    C[negrita as usize].get_or_init(|| {
        let Some(fc) = fc() else { return vec![] };
        let Ok(mut p) = Pattern::new(fc) else { return vec![] };
        if p.add_string(FC_FAMILY, c"sans-serif").is_err() || p.add_integer(FC_WEIGHT, if negrita { 200 } else { 80 }).is_err() {
            return vec![];
        }
        // sort_fonts does the substitutions fontconfig needs before sorting. The trimmed list
        // (fonts that add coverage) is what we want, but fontconfig 0.11 passes the enum's
        // discriminant as FcBool, so `NoTrim` (1) is the one that trims. `recorte_invertido`
        // fails if a later release fixes that.
        let Ok(s) = p.sort_fonts(RECORTAR) else { return vec![] };
        s.iter()
            .take(400)
            .map(|m| Candidata { ruta: m.filename().ok().map(String::from), indice: (m.face_index().unwrap_or(0) & 0xFFFF) as usize, familia: m.get_string(FC_FAMILY).ok().map(String::from) })
            .collect()
    })
}

fn abrir(p: &str) -> Option<Datos> {
    let f = std::fs::File::open(p).ok()?;
    // SAFETY: fuentes instaladas, abiertas solo en lectura; no se modifican en uso normal.
    unsafe { memmap2::Mmap::map(&f) }.ok().map(Datos::Mapa)
}

impl Fuentes {
    fn incluida(n: &str, b: bool, i: bool) -> Option<(&'static [u8], &'static str)> {
        Some(match n {
            "carlito" | "calibri" | "calibri light" => (
                match (b, i) {
                    (false, false) => incluida!("Carlito-Regular.ttf"),
                    (true, false) => incluida!("Carlito-Bold.ttf"),
                    (false, true) => incluida!("Carlito-Italic.ttf"),
                    _ => incluida!("Carlito-BoldItalic.ttf"),
                },
                "Carlito",
            ),
            "caladea" | "cambria" => (
                match (b, i) {
                    (false, false) => incluida!("Caladea-Regular.ttf"),
                    (true, false) => incluida!("Caladea-Bold.ttf"),
                    (false, true) => incluida!("Caladea-Italic.ttf"),
                    _ => incluida!("Caladea-BoldItalic.ttf"),
                },
                "Caladea",
            ),
            _ => return None,
        })
    }

    fn sistema(&self, n: &str, b: bool, i: bool) -> Option<(Arc<Cara>, bool)> {
        let fc = fc()?;
        let mut p = Pattern::new(fc).ok()?;
        p.add_string(FC_FAMILY, &CString::new(n).ok()?).ok()?;
        p.add_integer(FC_WEIGHT, if b { 200 } else { 80 }).ok()?;
        p.add_integer(FC_SLANT, if i { 100 } else { 0 }).ok()?;
        let m = p.font_match().ok()?;
        let fam = m.get_string(FC_FAMILY).ok()?.to_string();
        let exacta = fam.eq_ignore_ascii_case(n);
        let cara = Cara::nueva(abrir(m.filename().ok()?)?, (m.face_index().unwrap_or(0) & 0xFFFF) as usize, fam, b, i)?;
        Some((Arc::new(cara), exacta))
    }

    /// La fuente pedida o la mejor sustituta.
    pub fn buscar(&mut self, nombre: &str, negrita: bool, cursiva: bool) -> Arc<Cara> {
        let k = (nombre.to_lowercase(), negrita, cursiva);
        if let Some(c) = self.caras.get(&k) {
            return c.clone();
        }
        let n = k.0.trim();
        let fija = |n: &str| {
            let (d, fam) = Self::incluida(n, negrita, cursiva)?;
            Cara::nueva(Datos::Fijos(d), 0, fam.into(), negrita, cursiva).map(Arc::new)
        };
        let cara = fija(n).or_else(|| {
            // Equivalentes razonables para fuentes modernas de Office que aquí no existen.
            let parecida = match n {
                "aptos" | "aptos narrow" | "aptos display" | "segoe ui" | "candara" | "corbel" => Some("carlito"),
                "garamond" | "book antiqua" | "palatino linotype" | "georgia" | "constantia" => Some("caladea"),
                "helvetica neue" | "helvetica neue light" | "helvetica" | "verdana" | "tahoma" => Some("liberation sans"),
                _ => None,
            };
            let r = self.sistema(nombre, negrita, cursiva);
            let c = match (r, parecida) {
                (Some((c, true)), _) => return Some(c),
                (r, Some(p)) => fija(p).or_else(|| self.sistema(p, negrita, cursiva).map(|x| x.0)).or(r.map(|x| x.0)),
                (Some((c, _)), None) => Some(c),
                _ => None,
            }?;
            // Arial, Times y Courier tienen equivalentes con las mismas medidas.
            let igual = matches!(n, "arial" | "times new roman" | "courier new") && c.familia.starts_with("Liberation");
            if !igual {
                self.sustituidas.insert((nombre.to_string(), c.familia.clone()));
            }
            Some(c)
        });
        let cara = cara.or_else(|| fija("carlito")).expect("la fuente incluida es válida");
        self.caras.insert(k, cara.clone());
        cara
    }

    /// Una fuente del sistema solo si está instalada con ese nombre. No apunta sustituciones.
    pub fn exacta(&mut self, nombre: &str) -> Option<Arc<Cara>> {
        let k = (format!("={}", nombre.to_lowercase()), false, false);
        if let Some(c) = self.caras.get(&k) {
            return Some(c.clone());
        }
        // The family is checked before opening anything: a substitute is not wanted here.
        let igual = {
            let mut p = Pattern::new(fc()?).ok()?;
            p.add_string(FC_FAMILY, &CString::new(nombre).ok()?).ok()?;
            let m = p.font_match().ok()?;
            let si = m.get_string(FC_FAMILY).is_ok_and(|f| f.eq_ignore_ascii_case(nombre));
            si
        };
        if !igual {
            return None;
        }
        let (c, exacta) = self.sistema(nombre, false, false)?;
        exacta.then(|| {
            self.caras.insert(k, c.clone());
            c
        })
    }

    /// The bundled symbol font (arrows, triangles, check marks, boxes): the interface uses
    /// them and asking fontconfig for them would delay the first frame by 10 to 20 ms.
    fn simbolos(&mut self, negrita: bool) -> Arc<Cara> {
        self.simbolos[negrita as usize]
            .get_or_insert_with(|| Arc::new(Cara::nueva(Datos::Fijos(SIMBOLOS), 0, "RustyOffice Symbols".into(), negrita, false).expect("la fuente incluida es válida")))
            .clone()
    }

    /// Otra fuente del sistema que tenga el carácter.
    fn reserva(&mut self, c: char, negrita: bool) -> Option<Arc<Cara>> {
        if tiene_simbolo(c) {
            return Some(self.simbolos(negrita));
        }
        let k = (c as u32, negrita);
        if let Some(r) = self.reserva.get(&k) {
            return r.clone();
        }
        let ya = self.reserva.values().flatten().find(|f| f.tiene(c)).cloned();
        let r = ya.or_else(|| {
            candidatas(negrita).iter().find_map(|m| {
                let d = abrir(m.ruta.as_deref()?)?;
                let cara = Cara::nueva(d, m.indice, m.familia.clone()?, negrita, false)?;
                cara.tiene(c).then(|| Arc::new(cara))
            })
        });
        if self.reserva.len() > 4096 {
            self.reserva.clear();
        }
        self.reserva.insert(k, r.clone());
        r
    }

    pub fn formar(&mut self, cara: &Arc<Cara>, texto: &str) -> Arc<Forma> {
        if let Some(f) = self.formas.get(&cara.clave).and_then(|m| m.get(texto)) {
            return f.clone();
        }
        let f = Arc::new(self.formar_nuevo(cara, texto));
        if texto.len() <= 64 {
            if self.num_formas > 20_000 {
                self.formas.clear();
                self.num_formas = 0;
            }
            self.num_formas += 1;
            self.formas.entry(cara.clave).or_default().insert(texto.into(), f.clone());
        }
        f
    }

    /// One run of `texto` in `cara`, as `formar_nuevo` shapes it, without fallbacks.
    fn tramo(&mut self, cara: &Cara, texto: &str) -> Vec<swash::shape::cluster::Glyph> {
        let mut sh = self.cx.builder(cara.fuente()).script(Script::Latin).direction(Direction::LeftToRight).size(1.).variations(cara.variaciones()).build();
        sh.add_str(texto);
        let mut v = vec![];
        sh.shape_with(|g| v.extend_from_slice(g.glyphs));
        v
    }
    /// The glyph of `RAPIDOS[a]` alone in `cara`, if swash gives one glyph for it.
    fn solo(&mut self, cara: &Cara, r: &mut Rapida, a: usize) -> Option<Glifo> {
        if r.solos[a].is_none() {
            let c = RAPIDOS[a] as char;
            r.solos[a] = Some(match self.tramo(cara, c.encode_utf8(&mut [0; 4]))[..] {
                [q] if c == ' ' || cara.tiene(c) => Some(Glifo { id: q.id, x: q.x, y: q.y, avance: q.advance, byte: 0, cara: 0 }),
                _ => None,
            });
        }
        r.solos[a].flatten()
    }
    /// The advance of `RAPIDOS[a]` before `RAPIDOS[b]`, if the pair is shaped as the two
    /// glyphs alone and only that advance changes (kerning).
    fn antes(&mut self, cara: &Cara, r: &mut Rapida, a: usize, b: usize) -> Option<f32> {
        if r.antes[a][b].is_nan() {
            let (ga, gb) = (self.solo(cara, r, a), self.solo(cara, r, b));
            let par = [RAPIDOS[a], RAPIDOS[b]];
            let v = self.tramo(cara, std::str::from_utf8(&par).unwrap_or_default());
            let igual = |q: &swash::shape::cluster::Glyph, g: Option<Glifo>, avance: bool| {
                g.is_some_and(|g| q.id == g.id && q.x.to_bits() == g.x.to_bits() && q.y.to_bits() == g.y.to_bits() && (!avance || q.advance.to_bits() == g.avance.to_bits()))
            };
            let vale = v.len() == 2 && igual(&v[0], ga, false) && igual(&v[1], gb, true);
            r.antes[a][b] = if vale { v[0].advance } else { f32::INFINITY };
        }
        r.antes[a][b].is_finite().then_some(r.antes[a][b])
    }
    /// `texto` (only `RAPIDOS`) from the glyphs alone and the kerning of each pair, without
    /// shaping it. Pairs are checked; no default feature of these faces looks further.
    fn rapida(&mut self, cara: &Cara, texto: &str) -> Option<(Vec<Glifo>, f32)> {
        let mut r = self.rapidas.remove(&cara.clave).unwrap_or_else(|| Box::new(Rapida { solos: [None; NR], antes: [[f32::NAN; NR]; NR] }));
        let k: Vec<usize> = texto.bytes().map(|b| RAPIDOS.iter().position(|r| *r == b).unwrap_or(0)).collect();
        let mut glifos = Vec::with_capacity(k.len());
        let mut x = 0.;
        for (i, a) in k.iter().enumerate() {
            let Some(g) = self.solo(cara, &mut r, *a) else { break };
            let Some(avance) = k.get(i + 1).map_or(Some(g.avance), |b| self.antes(cara, &mut r, *a, *b)) else { break };
            glifos.push(Glifo { x: g.x + x, byte: i as u32, avance, ..g });
            x += avance;
        }
        self.rapidas.insert(cara.clave, r);
        (glifos.len() == k.len()).then_some((glifos, x))
    }

    fn formar_nuevo(&mut self, cara: &Arc<Cara>, texto: &str) -> Forma {
        if !texto.is_empty() && texto.len() <= 64 && texto.bytes().all(|b| RAPIDOS.contains(&b)) {
            if let Some((glifos, x)) = self.rapida(cara, texto) {
                return Forma { texto: texto.into(), caras: vec![cara.clone()], glifos, ancho: x };
            }
        }
        let mut caras = vec![cara.clone()];
        // Tramos con la misma fuente y escritura.
        let mut tramos: Vec<(usize, usize, usize, Script)> = vec![];
        for (i, c) in texto.char_indices() {
            let fin = i + c.len_utf8();
            let comun = c.is_whitespace() || c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}');
            let s = c.script();
            let s = if matches!(s, Script::Common | Script::Inherited | Script::Unknown) { None } else { Some(s) };
            if let Some(u) = tramos.last_mut() {
                // A space after a fallback run stays in it only if that face has one: the
                // symbols face has none, and `✓ ` drew a missing-glyph box.
                let junta = if c.is_whitespace() { u.2 == 0 || caras[u.2].tiene(c) } else { comun };
                if junta || (caras[u.2].tiene(c) && s.is_none_or(|s| s == u.3)) && (u.2 == 0 || !cara.tiene(c)) {
                    u.1 = fin;
                    continue;
                }
            }
            let k = if comun || cara.tiene(c) {
                0
            } else if let Some(k) = caras.iter().position(|x| x.tiene(c)) {
                k
            } else {
                match self.reserva(c, cara.negrita_falsa || cara.peso == Some(700.)) {
                    Some(r) if caras.len() < 255 => {
                        caras.push(r);
                        caras.len() - 1
                    }
                    _ => 0,
                }
            };
            tramos.push((i, fin, k, s.unwrap_or(Script::Latin)));
        }
        let mut glifos: Vec<Glifo> = Vec::with_capacity(texto.len());
        let mut x = 0.;
        for (a, b, k, s) in tramos {
            let f = caras[k].clone();
            let rtl = matches!(s, Script::Arabic | Script::Hebrew | Script::Syriac | Script::Thaana);
            let mut sh = self
                .cx
                .builder(f.fuente())
                .script(s)
                .direction(if rtl { Direction::RightToLeft } else { Direction::LeftToRight })
                .size(1.)
                .variations(f.variaciones())
                .build();
            sh.add_str(&texto[a..b]);
            let ini = glifos.len();
            sh.shape_with(|g| {
                for q in g.glyphs {
                    glifos.push(Glifo {
                        id: q.id,
                        x: q.x,
                        y: q.y,
                        avance: q.advance,
                        byte: a as u32 + g.source.start,
                        cara: k as u8,
                    });
                }
            });
            if rtl {
                glifos[ini..].reverse();
            }
            for g in &mut glifos[ini..] {
                g.x += x;
                x += g.avance;
            }
        }
        Forma { texto: texto.into(), caras, glifos, ancho: x }
    }

    pub fn ancho(&mut self, cara: &Arc<Cara>, texto: &str) -> f32 {
        self.formar(cara, texto).ancho
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn calibri_es_carlito() {
        let mut f = Fuentes::default();
        let c = f.buscar("Calibri", true, false);
        assert_eq!((c.familia.as_str(), c.negrita_falsa), ("Carlito", false));
        assert!(f.sustituidas.is_empty());
        // Ancho de una cifra en Calibri: 1038/2048.
        let r = f.buscar("calibri", false, false);
        assert!((f.ancho(&r, "0000") - 4. * 1038. / 2048.).abs() < 0.002);
    }
    #[test]
    fn posiciones() {
        let mut f = Fuentes::default();
        let c = f.buscar("Carlito", false, false);
        let g = f.formar(&c, "añb");
        assert_eq!(g.byte_en(0.), 0);
        assert_eq!(g.byte_en(99.), 4);
        assert!((g.x_de(4) - g.ancho).abs() < 1e-4);
        assert!(Arc::ptr_eq(&g, &f.formar(&c, "añb")));
        for t in ["", "\n", "日本", "שלום", "😀", "\u{301}", "\0"] {
            f.formar(&c, t);
        }
    }
    #[test]
    fn simbolos_incluidos() {
        let mut f = Fuentes::default();
        let c = f.buscar("Carlito", true, false);
        let g = f.formar(&c, "Archivo ▾ ✓ ☐ ⇄");
        for (i, ch) in g.texto.char_indices().filter(|x| !x.1.is_ascii()) {
            let gl = g.glifos.iter().find(|x| x.byte as usize == i).unwrap();
            assert_eq!(g.caras[gl.cara as usize].familia, "RustyOffice Symbols", "{ch}");
            assert_ne!(gl.id, 0, "{ch}");
            assert!(gl.avance > 0.3, "{ch}");
        }
        assert!(sin_reserva('▾') && sin_reserva('á') && !sin_reserva('日'));
        // The spaces after the symbols are real spaces, not missing glyphs.
        assert!(g.glifos.iter().filter(|x| g.texto[x.byte as usize..].starts_with(' ')).all(|x| x.id != 0));
    }
    #[test]
    fn numeros_como_al_formar() {
        let mut f = Fuentes::default();
        for (n, b, i) in [("Carlito", false, false), ("Carlito", true, false), ("Caladea", false, true)] {
            let c = f.buscar(n, b, i);
            for t in ["12.345,67", "-0,5 %", "01/02/2024 10:30", "(3)", " 7 ", "9", "1.-2", "++3", "-.5", "0123456789.,-+%:/() "] {
                let (glifos, ancho) = f.rapida(&c, t).unwrap_or_else(|| panic!("{n} {t}"));
                // A table where every character needs swash: the ordinary path.
                let tabla = f.rapidas.insert(c.clave, Box::new(Rapida { solos: [Some(None); NR], antes: [[f32::NAN; NR]; NR] }));
                let lenta = f.formar_nuevo(&c, t);
                f.rapidas.insert(c.clave, tabla.unwrap());
                assert_eq!(format!("{glifos:?}"), format!("{:?}", lenta.glifos), "{n} {t}");
                assert_eq!(ancho.to_bits(), lenta.ancho.to_bits(), "{n} {t}");
            }
        }
    }
    #[test]
    fn fuente_inexistente() {
        let mut f = Fuentes::default();
        f.buscar("Fuente Que No Existe", false, true);
        assert_eq!(f.sustituidas.len(), 1);
    }
    /// fontconfig 0.11 inverts `UnicodeCoverage` (see `candidatas`): the "NoTrim" list must be
    /// the shorter one. If this fails, a fixed fontconfig is in use and `RECORTAR` must be `Trim`.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn recorte_invertido() {
        let Some(fc) = super::fc() else { return };
        let contar = |r| {
            let mut p = super::Pattern::new(fc).unwrap();
            p.add_string(super::FC_FAMILY, c"sans-serif").unwrap();
            p.sort_fonts(r).map(|s| s.iter().count()).unwrap_or(0)
        };
        let (recortada, completa) = (contar(super::UnicodeCoverage::NoTrim), contar(super::UnicodeCoverage::Trim));
        assert!(recortada <= completa, "NoTrim gave {recortada} fonts and Trim {completa}");
    }

}
