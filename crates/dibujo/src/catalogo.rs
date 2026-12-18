//! System fonts on Windows and macOS, where there is no fontconfig.
//! It mimics the little of fontconfig that `fuentes.rs` uses (finding a family and sorting
//! the rest) so that nothing changes there. The catalogue is built once, the first time a
//! font that is not bundled is needed, reading only the name table of each file.
// On Linux it is only compiled for its tests: not everything is used there.
#![cfg_attr(all(test, unix, not(target_os = "macos")), allow(dead_code))]
use std::ffi::CStr;
use std::path::{Path, PathBuf};
use swash::{FontDataRef, StringId};

/// Same shape as `fontconfig::FontconfigError` (0.11): every call is fallible there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FontconfigError;
/// Same as `fontconfig::UnicodeCoverage`; the catalogue never trims.
#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub enum UnicodeCoverage {
    Trim,
    NoTrim,
}
pub const FC_FAMILY: &CStr = c"family";
pub const FC_WEIGHT: &CStr = c"weight";
pub const FC_SLANT: &CStr = c"slant";

/// More files than this are not system fonts: a cap so the walk does not go on forever.
const MAXIMO: usize = 20_000;

#[derive(Debug)]
struct Entrada {
    familia: String,
    /// Another name of the same family (the typographic one), in lowercase.
    alias: Option<String>,
    ruta: String,
    indice: u32,
    peso: i32,
    cursiva: bool,
}

#[derive(Debug)]
pub struct Fontconfig {
    lista: Vec<Entrada>,
    /// Families tried first, in order: the usual one and those that cover the most scripts.
    preferidas: &'static [&'static str],
}

impl Fontconfig {
    pub fn new() -> Option<Self> {
        let f = Self::de_carpetas(&carpetas(), PREFERIDAS);
        (!f.lista.is_empty()).then_some(f)
    }
    fn de_carpetas(c: &[PathBuf], preferidas: &'static [&'static str]) -> Self {
        let mut lista = vec![];
        let mut archivos = vec![];
        for d in c {
            recorrer(d, 0, &mut archivos);
        }
        archivos.sort();
        archivos.dedup();
        for a in archivos {
            leer(&a, &mut lista);
        }
        Fontconfig { lista, preferidas }
    }
    /// The one that best matches the family (in lowercase), the weight and the slant.
    fn elegir(&self, familia: &str, peso: i32, cursiva: bool) -> Option<usize> {
        let nota = |e: &Entrada| (e.peso - peso).abs() + if e.cursiva == cursiva { 0 } else { 1000 };
        self.lista
            .iter()
            .enumerate()
            .filter(|(_, e)| e.familia.eq_ignore_ascii_case(familia) || e.alias.as_deref() == Some(familia))
            .min_by_key(|(_, e)| (!e.familia.eq_ignore_ascii_case(familia), nota(e)))
            .map(|(i, _)| i)
    }
}

/// What Linux documents ask for, and the generic families, mapped to what is available here.
fn equivalente(familia: &str) -> &'static [&'static str] {
    match familia {
        "liberation sans" | "arimo" | "helvetica" | "dejavu sans" | "sans" | "sans-serif" => SANS,
        "liberation serif" | "tinos" | "times" | "dejavu serif" | "serif" => SERIF,
        "liberation mono" | "cousine" | "courier" | "dejavu sans mono" | "monospace" | "mono" => MONO,
        _ => SANS,
    }
}

#[cfg(windows)]
mod sistema {
    pub const SANS: &[&str] = &["Segoe UI", "Arial", "Tahoma"];
    pub const SERIF: &[&str] = &["Times New Roman", "Cambria", "Georgia"];
    pub const MONO: &[&str] = &["Consolas", "Courier New"];
    pub const PREFERIDAS: &[&str] = &[
        "Segoe UI", "Arial", "Segoe UI Symbol", "Segoe UI Emoji", "Segoe UI Historic", "Microsoft YaHei", "Yu Gothic", "Malgun Gothic", "Nirmala UI", "Ebrima",
        "Leelawadee UI", "Gadugi", "Microsoft Himalaya", "Mongolian Baiti", "Myanmar Text", "Javanese Text", "Sylfaen", "Cambria Math", "Arial Unicode MS",
    ];
    pub fn carpetas() -> Vec<std::path::PathBuf> {
        let mut v = vec![];
        let w = std::env::var_os("WINDIR").or_else(|| std::env::var_os("SystemRoot")).unwrap_or_else(|| "C:\\Windows".into());
        v.push(std::path::Path::new(&w).join("Fonts"));
        // Those installed for the user only.
        if let Some(l) = std::env::var_os("LOCALAPPDATA") {
            v.push(std::path::Path::new(&l).join("Microsoft\\Windows\\Fonts"));
        }
        v
    }
}
#[cfg(target_os = "macos")]
mod sistema {
    pub const SANS: &[&str] = &["Helvetica Neue", "Helvetica", "Arial"];
    pub const SERIF: &[&str] = &["Times New Roman", "Times"];
    pub const MONO: &[&str] = &["Menlo", "Courier New", "Courier"];
    pub const PREFERIDAS: &[&str] = &[
        "Helvetica Neue", "Arial", "Lucida Grande", "Apple Symbols", "Apple Color Emoji", "PingFang SC", "Hiragino Sans", "Apple SD Gothic Neo", "Kohinoor Devanagari",
        "Geeza Pro", "Arial Hebrew", "Thonburi", "STIX Two Math", "Arial Unicode MS",
    ];
    pub fn carpetas() -> Vec<std::path::PathBuf> {
        let mut v: Vec<std::path::PathBuf> = vec!["/System/Library/Fonts".into(), "/Library/Fonts".into()];
        if let Some(h) = std::env::var_os("HOME") {
            v.push(std::path::Path::new(&h).join("Library/Fonts"));
        }
        v
    }
}
#[cfg(not(any(windows, target_os = "macos")))]
mod sistema {
    // Only for the tests on Linux: fontconfig rules there.
    pub const SANS: &[&str] = &["DejaVu Sans", "Liberation Sans", "Noto Sans"];
    pub const SERIF: &[&str] = &["DejaVu Serif", "Liberation Serif"];
    pub const MONO: &[&str] = &["DejaVu Sans Mono", "Liberation Mono"];
    pub const PREFERIDAS: &[&str] = &["DejaVu Sans", "Liberation Sans", "Noto Sans"];
    pub fn carpetas() -> Vec<std::path::PathBuf> {
        vec!["/usr/share/fonts".into()]
    }
}
use sistema::{carpetas, MONO, PREFERIDAS, SANS, SERIF};

fn recorrer(d: &Path, nivel: u32, v: &mut Vec<PathBuf>) {
    // macOS keeps many in /System/Library/Fonts/Supplemental; deeper is not needed.
    let Ok(l) = std::fs::read_dir(d) else { return };
    for e in l.flatten() {
        if v.len() >= MAXIMO {
            return;
        }
        let p = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() && nivel < 3 => recorrer(&p, nivel + 1, v),
            Ok(_) => {
                let ext = p.extension().and_then(|x| x.to_str()).map(str::to_ascii_lowercase);
                if matches!(ext.as_deref(), Some("ttf" | "otf" | "ttc" | "otc")) {
                    v.push(p);
                }
            }
            Err(_) => {}
        }
    }
}

fn leer(p: &Path, lista: &mut Vec<Entrada>) {
    let Some(ruta) = p.to_str() else { return };
    let Ok(f) = std::fs::File::open(p) else { return };
    // SAFETY: installed fonts, opened read-only and only while the names are read.
    let Ok(m) = (unsafe { memmap2::Mmap::map(&f) }) else { return };
    let Some(datos) = FontDataRef::new(&m) else { return };
    for (indice, f) in datos.fonts().enumerate().take(256) {
        let s = f.localized_strings();
        let nombre = |id| s.find_by_id(id, Some("en")).or_else(|| s.find_by_id(id, None)).map(|x| x.to_string()).filter(|x| !x.trim().is_empty());
        let Some(familia) = nombre(StringId::Family) else { continue };
        let alias = nombre(StringId::TypographicFamily).map(|a| a.to_lowercase()).filter(|a| *a != familia.to_lowercase());
        let a = f.attributes();
        lista.push(Entrada { familia, alias, ruta: ruta.into(), indice: indice as u32, peso: a.weight().0 as i32, cursiva: a.style() != swash::Style::Normal });
    }
}

/// fontconfig weight (80 regular, 200 bold) to OpenType (400, 700).
fn peso(fc: i32) -> i32 {
    if fc >= 200 { 700 } else if fc >= 180 { 600 } else if fc >= 100 { 500 } else { 400 }
}

#[derive(Debug, Clone)]
pub struct Pattern<'a> {
    fc: &'a Fontconfig,
    familia: String,
    peso: i32,
    cursiva: bool,
    elegida: Option<usize>,
}

impl<'a> Pattern<'a> {
    pub fn new(fc: &'a Fontconfig) -> Result<Self, FontconfigError> {
        Ok(Pattern { fc, familia: String::new(), peso: 400, cursiva: false, elegida: None })
    }
    pub fn add_string(&mut self, nombre: &CStr, valor: &CStr) -> Result<(), FontconfigError> {
        if nombre == FC_FAMILY {
            self.familia = valor.to_string_lossy().trim().to_lowercase();
        }
        Ok(())
    }
    pub fn add_integer(&mut self, nombre: &CStr, valor: i32) -> Result<(), FontconfigError> {
        if nombre == FC_WEIGHT {
            self.peso = peso(valor);
        } else if nombre == FC_SLANT {
            self.cursiva = valor > 0;
        }
        Ok(())
    }
    /// Like fontconfig, it always gives one: the requested one or a substitute.
    pub fn font_match(&mut self) -> Result<Pattern<'a>, FontconfigError> {
        let fc = self.fc;
        let e = fc
            .elegir(&self.familia, self.peso, self.cursiva)
            .or_else(|| equivalente(&self.familia).iter().find_map(|f| fc.elegir(&f.to_lowercase(), self.peso, self.cursiva)))
            .or_else(|| fc.preferidas.iter().find_map(|f| fc.elegir(&f.to_lowercase(), self.peso, self.cursiva)))
            .or((!fc.lista.is_empty()).then_some(0));
        Ok(Pattern { elegida: e, ..self.clone() })
    }
    pub fn get_string(&self, nombre: &CStr) -> Result<&str, FontconfigError> {
        (nombre == FC_FAMILY).then(|| self.elegida.map_or(self.familia.as_str(), |i| self.fc.lista[i].familia.as_str())).ok_or(FontconfigError)
    }
    pub fn filename(&self) -> Result<&str, FontconfigError> {
        self.elegida.map(|i| self.fc.lista[i].ruta.as_str()).ok_or(FontconfigError)
    }
    pub fn face_index(&self) -> Result<i32, FontconfigError> {
        self.elegida.map(|i| self.fc.lista[i].indice as i32).ok_or(FontconfigError)
    }
    /// All of them, the preferred ones first and, within each family, those with the closest weight.
    pub fn sort_fonts(&mut self, _recorte: UnicodeCoverage) -> Result<FontSet<'a>, FontconfigError> {
        let fc = self.fc;
        let rango = |e: &Entrada| fc.preferidas.iter().position(|f| e.familia.eq_ignore_ascii_case(f)).unwrap_or(fc.preferidas.len());
        let mut orden: Vec<usize> = (0..fc.lista.len()).collect();
        orden.sort_by_key(|&i| {
            let e = &fc.lista[i];
            (rango(e), (e.peso - self.peso).abs() + if e.cursiva { 1000 } else { 0 }, i)
        });
        Ok(FontSet { fc, orden })
    }
}

pub struct FontSet<'a> {
    fc: &'a Fontconfig,
    orden: Vec<usize>,
}
impl<'a> FontSet<'a> {
    pub fn iter(&self) -> impl Iterator<Item = Pattern<'a>> + '_ {
        let fc = self.fc;
        self.orden.iter().map(move |&i| Pattern { fc, familia: String::new(), peso: 400, cursiva: false, elegida: Some(i) })
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    /// A catalogue with the bundled fonts, to test without depending on the system.
    fn incluidas() -> Fontconfig {
        let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("fuentes");
        Fontconfig::de_carpetas(&[d], &["Caladea", "Carlito"])
    }
    #[test]
    fn busca_por_familia_peso_e_inclinacion() {
        let fc = incluidas();
        assert!(fc.lista.len() >= 8, "{:?}", fc.lista);
        let mut p = Pattern::new(&fc).unwrap();
        p.add_string(FC_FAMILY, c"CARLITO").unwrap();
        p.add_integer(FC_WEIGHT, 200).unwrap();
        p.add_integer(FC_SLANT, 100).unwrap();
        let m = p.font_match().unwrap();
        assert_eq!(m.get_string(FC_FAMILY), Ok("Carlito"));
        assert!(m.filename().unwrap().ends_with("Carlito-BoldItalic.ttf"), "{:?}", m.filename());
        assert_eq!(m.face_index(), Ok(0));
    }
    #[test]
    fn sin_la_pedida_da_otra() {
        let fc = incluidas();
        let mut p = Pattern::new(&fc).unwrap();
        p.add_string(FC_FAMILY, c"Fuente Que No Existe").unwrap();
        let m = p.font_match().unwrap();
        assert_eq!(m.get_string(FC_FAMILY), Ok("Caladea"));
        assert!(m.filename().unwrap().ends_with("Caladea-Regular.ttf"));
        let s = p.sort_fonts(UnicodeCoverage::Trim).unwrap();
        let v: Vec<_> = s.iter().map(|m| m.filename().unwrap().rsplit(['/', '\\']).next().unwrap().to_string()).collect();
        assert_eq!(v.len(), fc.lista.len());
        assert_eq!(v[0], "Caladea-Regular.ttf");
        assert!(v[..4].iter().all(|f| f.starts_with("Caladea")));
    }
    #[test]
    fn carpetas_raras() {
        let d = std::env::temp_dir().join(format!("dibujo-catalogo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("a/b")).unwrap();
        std::fs::write(d.join("a/rota.ttf"), b"no soy una fuente").unwrap();
        std::fs::write(d.join("a/b/vacia.otf"), b"").unwrap();
        std::fs::write(d.join("a/b/nada.TTC"), b"ttcf\0\0\0\0").unwrap();
        let fc = Fontconfig::de_carpetas(&[d.clone(), d.join("no-existe")], &[]);
        assert!(fc.lista.is_empty());
        let mut p = Pattern::new(&fc).unwrap();
        p.add_string(FC_FAMILY, c"x").unwrap();
        assert_eq!(p.font_match().unwrap().filename(), Err(FontconfigError));
        assert_eq!(p.sort_fonts(UnicodeCoverage::Trim).unwrap().iter().count(), 0);
        std::fs::remove_dir_all(d).unwrap();
    }
}
