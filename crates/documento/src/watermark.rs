//! Word's picture watermark: an image behind the text of every page, washed out.
use crate::Dibujo;
use ooxml::xml::Nodo;

/// How much of the page shows through a washed-out picture (the white veil over it).
pub const WASHOUT: f32 = 0.7;

/// A VML image (`v:imagedata`) with Word's washout (`gain` and `blacklevel`).
pub fn washed_vml(_shape: &Nodo, data: &Nodo, d: Dibujo) -> Dibujo {
    let washed = data.atr("gain").is_some() && data.atr("blacklevel").is_some();
    if washed && matches!(d, Dibujo::Imagen { .. }) {
        Dibujo::Washout(Box::new(d))
    } else {
        d
    }
}
/// A DrawingML picture made lighter and with less contrast (`a:lum bright` up, `contrast` down).
pub fn washed_dml(blip: &Nodo) -> bool {
    blip.hijo("lum").is_some_and(|l| l.num::<i64>("bright").unwrap_or(0) > 0 && l.num::<i64>("contrast").unwrap_or(0) < 0)
}
