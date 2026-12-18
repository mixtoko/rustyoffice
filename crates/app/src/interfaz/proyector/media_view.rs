//! Video and sound clips on slides: a play mark over their poster frame while editing and in the
//! show, where a click on one hands its file to the system's player.
use super::*;
use presentacion::edicion::MediaClip;

/// Clips of one slide, by its version.
#[derive(Default)]
pub(in crate::interfaz) struct MediaCache {
    key: Option<(usize, u64)>,
    clips: Vec<MediaClip>,
}

/// A round play mark of radius `r` centred on `(cx, cy)`.
pub(in crate::interfaz) fn play_mark(o: &mut Vec<Orden>, cx: f32, cy: f32, r: f32, video: bool) {
    let puntos = (0..24).map(|k| {
        let a = k as f32 * std::f32::consts::TAU / 24.;
        (cx + r * a.cos(), cy + r * a.sin())
    });
    o.push(Orden::Poligono { puntos: puntos.collect(), color: 0x202020 });
    let t = r * 0.45;
    if video {
        o.push(Orden::Poligono { puntos: vec![(cx - t * 0.7, cy - t), (cx + t, cy), (cx - t * 0.7, cy + t)], color: 0xFFFFFF });
    } else {
        // A loudspeaker for sound.
        o.push(Orden::Rect { x: cx - t, y: cy - t * 0.4, w: t * 0.6, h: t * 0.8, color: 0xFFFFFF });
        o.push(Orden::Poligono { puntos: vec![(cx - t * 0.4, cy - t * 0.4), (cx + t * 0.5, cy - t), (cx + t * 0.5, cy + t), (cx - t * 0.4, cy + t * 0.4)], color: 0xFFFFFF });
    }
}
/// Radius of the mark for a clip of that size on screen.
pub(in crate::interfaz) fn mark_radius(w: f32, h: f32) -> f32 {
    (w.min(h) * 0.18).clamp(8., 36.)
}

impl VistaLaminas {
    /// Clips of slide `k` (none if the presentation is not open for editing).
    pub(in crate::interfaz) fn clips(&mut self, k: usize) -> &[MediaClip] {
        let ver = self.editor.as_ref().map(|e| e.version(k));
        let c = &mut self.extra.media;
        match (ver, self.editor.as_mut()) {
            (Some(v), Some(e)) if c.key != Some((k, v)) => {
                c.clips = e.media(k);
                c.key = Some((k, v));
            }
            (None, _) => c.clips.clear(),
            _ => {}
        }
        &self.extra.media.clips
    }
    /// The play marks over the clips of the slide in view.
    pub(super) fn media_marks(&mut self, o: &mut Vec<Orden>) {
        if self.en_patron() {
            return;
        }
        let k = self.actual;
        let clips = self.clips(k).to_vec();
        for c in clips {
            let (x, y) = self.a_pantalla(None, (c.caja[0] + c.caja[2] / 2., c.caja[1] + c.caja[3] / 2.));
            let s = self.sitio.k;
            play_mark(o, x, y, mark_radius(c.caja[2] * s, c.caja[3] * s), c.video);
        }
    }
}

/// Writes a clip where the player can read it; the same clip is written once.
pub(in crate::interfaz) fn media_file(part: &str, bytes: &[u8]) -> Result<String, String> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.len().hash(&mut h);
    bytes[..bytes.len().min(1 << 16)].hash(&mut h);
    let ext: String = part.rsplit_once('.').map(|x| x.1).unwrap_or("bin").chars().filter(|c| c.is_ascii_alphanumeric()).take(5).collect();
    let dir = std::env::temp_dir().join("rustyoffice-media");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let f = dir.join(format!("{:016x}.{ext}", h.finish()));
    if std::fs::metadata(&f).map(|m| m.len()).ok() != Some(bytes.len() as u64) {
        let tmp = f.with_extension("parcial");
        std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, &f)).map_err(|e| e.to_string())?;
    }
    Ok(f.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests;
