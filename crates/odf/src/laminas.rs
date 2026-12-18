//! ODP ↔ PPTX.
//!
//! Cada formato se lee a un modelo común (`modelo`) y se escribe desde él. Las imágenes no se
//! descomprimen: se copian tal cual de un ZIP al otro.
mod dom;
mod escribir_odp;
mod escribir_pptx;
mod geometria;
mod leer_odp;
mod leer_pptx;
mod modelo;
#[cfg(test)]
mod pruebas;

use crate::{Convertido, Resultado};
use modelo::Transicion;
use std::io::{Cursor, Read};

/// Lo más que se lee de una parte XML (los ODP enormes son casi siempre imágenes).
const MAX_XML: u64 = 256 << 20;

/// ODP (o su plantilla) a PPTX, en memoria.
pub fn a_pptx(odf: &[u8]) -> Resultado {
    let mut z = Zip::de(odf)?;
    let p = leer_odp::leer(&mut z)?;
    let bytes = escribir_pptx::escribir(&p, &mut z)?;
    Ok(Convertido { bytes, avisos: p.avisos.into_iter().map(mayuscula).collect() })
}

/// PPTX a ODP, en memoria.
pub fn de_pptx(ooxml: &[u8]) -> Resultado {
    let mut z = Zip::de(ooxml)?;
    let p = leer_pptx::leer(&mut z)?;
    let bytes = escribir_odp::escribir(&p, &mut z)?;
    Ok(Convertido { bytes, avisos: p.avisos.into_iter().map(mayuscula).collect() })
}

/// PPTX a ODG (OpenDocument Drawing), en memoria: las diapositivas pasan a ser páginas de dibujo.
pub fn de_pptx_dibujo(ooxml: &[u8]) -> Resultado {
    let _ = ooxml;
    Err("todavía no se escribe ODG".into())
}

fn mayuscula(s: String) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(p) => p.to_uppercase().chain(c).collect::<String>() + ".",
        None => s,
    }
}

/// ZIP de origen: lee partes con límites y copia entradas sin descomprimirlas.
pub(crate) struct Zip<'b> {
    z: zip::ZipArchive<Cursor<&'b [u8]>>,
    pub nombres: Vec<String>,
    queda: u64,
}

impl<'b> Zip<'b> {
    fn de(b: &'b [u8]) -> Result<Zip<'b>, String> {
        let z = zip::ZipArchive::new(Cursor::new(b)).map_err(|_| "El archivo está dañado o no es una presentación.".to_string())?;
        let mut nombres = vec![];
        for i in 0..z.len().min(100_000) {
            if let Some(Ok(n)) = z.name_for_index(i) {
                nombres.push(n.to_string());
            }
        }
        Ok(Zip { z, nombres, queda: 2 << 30 })
    }
    /// Contenido de una parte (sin la barra inicial), o nada si falta, está cifrada o es enorme.
    pub fn leer(&mut self, n: &str) -> Option<Vec<u8>> {
        let n = n.trim_start_matches('/');
        let i = self.z.index_for_name(n).or_else(|| self.nombres.iter().position(|x| x.eq_ignore_ascii_case(n)).and_then(|k| self.z.index_for_name(&self.nombres[k].clone())))?;
        let e = self.z.by_index(i).ok()?;
        if e.encrypted() || e.size() > MAX_XML.max(self.queda.min(1 << 30)) {
            return None;
        }
        let mut v = Vec::with_capacity(e.size().min(64 << 20) as usize);
        let lim = MAX_XML.min(self.queda);
        e.take(lim + 1).read_to_end(&mut v).ok()?;
        if v.len() as u64 > lim {
            return None;
        }
        self.queda = self.queda.saturating_sub(v.len() as u64);
        Some(v)
    }
    pub fn existe(&self, n: &str) -> bool {
        self.z.index_for_name(n.trim_start_matches('/')).is_some()
    }
    /// Copia una entrada al ZIP de salida con otro nombre, sin descomprimirla.
    pub fn copiar(&mut self, n: &str, a: &str, w: &mut zip::ZipWriter<Cursor<Vec<u8>>>) -> bool {
        let Some(i) = self.z.index_for_name(n.trim_start_matches('/')) else { return false };
        match self.z.by_index_raw(i) {
            Ok(e) if !e.encrypted() => w.raw_copy_file_rename(e, a).is_ok(),
            _ => false,
        }
    }
    /// Tamaño natural de una imagen en EMU, por su cabecera y su resolución (96 ppp si no la dice).
    pub fn tamano_natural(&mut self, n: &str) -> Option<(i64, i64)> {
        let i = self.z.index_for_name(n)?;
        let e = self.z.by_index(i).ok()?;
        let mut b = Vec::new();
        e.take(256 << 10).read_to_end(&mut b).ok()?;
        let (w, h, dx, dy) = dimensiones(&b)?;
        let emu = |px: u32, ppp: f64| (px as f64 / ppp * 914_400.) as i64;
        Some((emu(w, dx), emu(h, dy)))
    }
}

/// Píxeles y puntos por pulgada de PNG, JPEG, GIF o BMP.
pub(crate) fn dimensiones(b: &[u8]) -> Option<(u32, u32, f64, f64)> {
    let be32 = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let be16 = |i: usize| Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?) as u32);
    let le16 = |i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as u32);
    let le32 = |i: usize| Some(i32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
    if b.starts_with(b"\x89PNG") {
        let (w, h) = (be32(16)?, be32(20)?);
        let (mut dx, mut dy) = (96., 96.);
        let mut i = 8;
        while i + 8 < b.len() {
            let largo = be32(i)? as usize;
            if &b[i + 4..i + 8] == b"pHYs" && b.get(i + 16) == Some(&1) {
                let (x, y) = (be32(i + 8)? as f64 * 0.0254, be32(i + 12)? as f64 * 0.0254);
                if x > 1. && y > 1. {
                    (dx, dy) = (x, y);
                }
            }
            if &b[i + 4..i + 8] == b"IDAT" {
                break;
            }
            i += 12 + largo;
        }
        return Some((w, h, dx, dy));
    }
    if b.starts_with(&[0xFF, 0xD8]) {
        let (mut dx, mut dy) = (96., 96.);
        let mut i = 2;
        while i + 9 < b.len() {
            if b[i] != 0xFF {
                i += 1;
                continue;
            }
            let m = b[i + 1];
            let largo = be16(i + 2)? as usize;
            if m == 0xE0 && b.get(i + 4..i + 9) == Some(b"JFIF\0") {
                let (u, x, y) = (b[i + 11], be16(i + 12)? as f64, be16(i + 14)? as f64);
                if x > 1. && y > 1. && (u == 1 || u == 2) {
                    let f = if u == 2 { 2.54 } else { 1. };
                    (dx, dy) = (x * f, y * f);
                }
            }
            if matches!(m, 0xC0..=0xCF) && !matches!(m, 0xC4 | 0xC8 | 0xCC) {
                return Some((be16(i + 7)?, be16(i + 5)?, dx, dy));
            }
            i += 2 + largo;
        }
        return None;
    }
    if b.starts_with(b"GIF8") {
        return Some((le16(6)?, le16(8)?, 96., 96.));
    }
    if b.starts_with(b"BM") {
        let (w, h) = (le32(18)?.unsigned_abs(), le32(22)?.unsigned_abs());
        let (x, y) = (le32(38)? as f64 * 0.0254, le32(42)? as f64 * 0.0254);
        let (dx, dy) = if x > 1. && y > 1. { (x, y) } else { (96., 96.) };
        return Some((w, h, dx, dy));
    }
    None
}

/// Transiciones comunes: elemento de OOXML con su atributo, tipo y subtipo de SMIL, y si va al revés.
const TRANSICIONES: &[(&str, &str, &str, &str, &str, bool)] = &[
    ("fade", "", "", "fade", "crossfade", false),
    ("fade", "thruBlk", "1", "fade", "fadeOverColor", false),
    ("push", "dir", "u", "pushWipe", "fromBottom", false),
    ("push", "dir", "d", "pushWipe", "fromTop", false),
    ("push", "dir", "l", "pushWipe", "fromRight", false),
    ("push", "dir", "r", "pushWipe", "fromLeft", false),
    ("wipe", "dir", "r", "barWipe", "leftToRight", false),
    ("wipe", "dir", "l", "barWipe", "leftToRight", true),
    ("wipe", "dir", "d", "barWipe", "topToBottom", false),
    ("wipe", "dir", "u", "barWipe", "topToBottom", true),
    ("cover", "dir", "l", "slideWipe", "fromRight", false),
    ("cover", "dir", "r", "slideWipe", "fromLeft", false),
    ("cover", "dir", "u", "slideWipe", "fromBottom", false),
    ("cover", "dir", "d", "slideWipe", "fromTop", false),
    ("cover", "dir", "lu", "slideWipe", "fromBottomRight", false),
    ("cover", "dir", "ru", "slideWipe", "fromBottomLeft", false),
    ("cover", "dir", "ld", "slideWipe", "fromTopRight", false),
    ("cover", "dir", "rd", "slideWipe", "fromTopLeft", false),
    ("pull", "dir", "l", "slideWipe", "fromRight", true),
    ("pull", "dir", "r", "slideWipe", "fromLeft", true),
    ("pull", "dir", "u", "slideWipe", "fromBottom", true),
    ("pull", "dir", "d", "slideWipe", "fromTop", true),
    ("split", "orient", "horz", "barnDoorWipe", "horizontal", false),
    ("split", "orient", "vert", "barnDoorWipe", "vertical", false),
    ("dissolve", "", "", "dissolve", "default", false),
    ("blinds", "dir", "vert", "blindsWipe", "vertical", false),
    ("blinds", "dir", "horz", "blindsWipe", "horizontal", false),
    ("checker", "dir", "horz", "checkerBoardWipe", "across", false),
    ("checker", "dir", "vert", "checkerBoardWipe", "down", false),
    ("circle", "", "", "ellipseWipe", "circle", false),
    ("diamond", "", "", "irisWipe", "diamond", false),
    ("plus", "", "", "fourBoxWipe", "cornersIn", false),
    ("wedge", "", "", "fanWipe", "centerTop", false),
    ("wheel", "spokes", "1", "pinWheelWipe", "oneBlade", false),
    ("wheel", "spokes", "2", "pinWheelWipe", "twoBladeVertical", false),
    ("wheel", "spokes", "4", "pinWheelWipe", "fourBlade", false),
    ("randomBar", "dir", "vert", "randomBarWipe", "vertical", false),
    ("randomBar", "dir", "horz", "randomBarWipe", "horizontal", false),
    ("random", "", "", "random", "random", false),
];

/// Transición de ODF (`smil:type`, `smil:subtype`, `smil:direction`) al modelo.
pub(crate) fn transicion_de_smil(tipo: Option<&str>, sub: Option<&str>, dir: Option<&str>, _color: Option<&str>) -> Option<Transicion> {
    let tipo = tipo?;
    let reves = dir == Some("reverse");
    let fila = TRANSICIONES
        .iter()
        .find(|t| t.3 == tipo && sub.is_none_or(|s| s == t.4) && t.5 == reves)
        .or_else(|| TRANSICIONES.iter().find(|t| t.3 == tipo))
        .unwrap_or(&TRANSICIONES[0]);
    let atrs = if fila.1.is_empty() { vec![] } else { vec![(fila.1.to_string(), fila.2.to_string())] };
    Some(Transicion { nombre: fila.0.into(), atrs, dur_ms: None, auto_ms: None })
}

/// Transición del modelo a SMIL: tipo, subtipo y si va al revés.
pub(crate) fn smil_de_transicion(t: &Transicion) -> (&'static str, &'static str, bool) {
    let atr = |k: &str| t.atrs.iter().find(|a| a.0 == k).map(|a| a.1.as_str());
    let f = TRANSICIONES
        .iter()
        .find(|f| f.0 == t.nombre && (f.1.is_empty() || atr(f.1) == Some(f.2)))
        .or_else(|| TRANSICIONES.iter().find(|f| f.0 == t.nombre && (f.1.is_empty() || atr(f.1).is_none())))
        .or_else(|| TRANSICIONES.iter().find(|f| f.0 == t.nombre))
        .unwrap_or(&TRANSICIONES[0]);
    (f.3, f.4, f.5)
}
