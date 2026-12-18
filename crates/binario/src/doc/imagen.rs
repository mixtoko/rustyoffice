//! Imágenes en línea de Word 97: PICF y OfficeArt en el flujo `Data`.
use crate::lectura::{u16_, u32_};

pub struct Imagen {
    pub bytes: Vec<u8>,
    pub ext: &'static str,
    /// Tamaño en EMU.
    pub ancho: i64,
    pub alto: i64,
}

/// Imagen que empieza en `pos` del flujo Data. `Err` lleva el motivo si no se puede usar.
pub fn leer(data: &[u8], pos: u32) -> Result<Imagen, &'static str> {
    let p = pos as usize;
    let lcb = u32_(data, p) as usize;
    let cab = u16_(data, p + 4) as usize;
    let fin = p.saturating_add(lcb).min(data.len());
    if lcb < 68 || cab < 68 || p + cab > fin {
        return Err("una imagen está dañada");
    }
    let mm = u16_(data, p + 6);
    let medida = |i: usize| u16_(data, p + i) as i16 as i64;
    let escala = |i: usize| match u16_(data, p + i) {
        0 => 1000,
        e => e as i64,
    };
    let ancho = medida(28) * escala(32) / 1000 * 635;
    let alto = medida(30) * escala(34) / 1000 * 635;
    let mut i = p + cab;
    if mm == 0x66 {
        i += 1 + *data.get(i).unwrap_or(&0) as usize;
    }
    // Contenedor de la forma y luego los FBSE con la imagen dentro.
    let mut vistos = 0;
    while i + 8 <= fin && vistos < 64 {
        vistos += 1;
        let tipo = u16_(data, i + 2);
        let largo = u32_(data, i + 4) as usize;
        let cuerpo = data.get(i + 8..(i + 8).saturating_add(largo).min(fin)).unwrap_or(&[]);
        i = i.saturating_add(8 + largo);
        if tipo != 0xF007 || cuerpo.len() < 36 {
            continue;
        }
        let nombre = cuerpo[33] as usize;
        let blip = cuerpo.get(36 + nombre..).unwrap_or(&[]);
        let (b, ext) = blip_(blip)?;
        return Ok(Imagen { bytes: b, ext, ancho: ancho.max(635), alto: alto.max(635) });
    }
    Err("una imagen no se encontró")
}

/// Datos de un registro OfficeArtBlip: PNG y JPEG tal cual, DIB con su cabecera de BMP.
pub fn blip_(b: &[u8]) -> Result<(Vec<u8>, &'static str), &'static str> {
    let inst = u16_(b, 0) >> 4;
    let tipo = u16_(b, 2);
    let largo = u32_(b, 4) as usize;
    let d = b.get(8..(8usize).saturating_add(largo).min(b.len())).unwrap_or(&[]);
    // Uno o dos identificadores de 16 bytes, según la instancia sea par o impar.
    let uids = |par: u16| if inst == par { 16 } else { 32 };
    let (salto, ext) = match tipo {
        0xF01D | 0xF02A => (uids(if tipo == 0xF01D { 0x46A } else { 0x6E2 }) + 1, "jpeg"),
        0xF01E => (uids(0x6E0) + 1, "png"),
        0xF01F => (uids(0x7A8) + 1, "bmp"),
        0xF029 => (uids(0x6E4) + 1, "tiff"),
        0xF01A | 0xF01B | 0xF01C => return Err("las imágenes WMF, EMF y PICT no se ven"),
        _ => return Err("una imagen tiene un formato desconocido"),
    };
    let x = d.get(salto..).ok_or("una imagen está dañada")?;
    if ext == "bmp" {
        return Ok((bmp(x), ext));
    }
    Ok((x.to_vec(), ext))
}

/// Un DIB no lleva la cabecera de archivo de BMP: se le pone.
fn bmp(d: &[u8]) -> Vec<u8> {
    let cab = u32_(d, 0) as usize;
    let bits = u16_(d, 14);
    let usados = u32_(d, 32) as usize;
    let paleta = if bits <= 8 {
        4 * if usados > 0 { usados.min(256) } else { 1 << bits }
    } else if u32_(d, 16) == 3 {
        12
    } else {
        0
    };
    let mut o = Vec::with_capacity(14 + d.len());
    o.extend_from_slice(b"BM");
    o.extend_from_slice(&((14 + d.len()) as u32).to_le_bytes());
    o.extend_from_slice(&[0; 4]);
    o.extend_from_slice(&((14 + cab + paleta) as u32).to_le_bytes());
    o.extend_from_slice(d);
    o
}
