//! Video and sound clips on slides: a play mark over their poster frame while editing and in the
//! show, where a click on one hands its file to the system's player.
use super::*;
use presentation::edit::MediaClip;

/// Clips of one slide, by its version.
#[derive(Default)]
pub(in crate::ui) struct MediaCache {
    key: Option<(usize, u64)>,
    clips: Vec<MediaClip>,
}
impl MediaCache {
    /// Whether that shape is one of the clips last seen, on that slide.
    pub(super) fn has(&self, slide: usize, shape: u32) -> bool {
        self.key.is_some_and(|k| k.0 == slide) && self.clips.iter().any(|c| c.shape == shape)
    }
}

/// A round play mark of radius `r` centred on `(cx, cy)`.
pub(in crate::ui) fn play_mark(o: &mut Vec<Command>, cx: f32, cy: f32, r: f32, video: bool) {
    let points = (0..24).map(|k| {
        let a = k as f32 * std::f32::consts::TAU / 24.;
        (cx + r * a.cos(), cy + r * a.sin())
    });
    o.push(Command::Polygon { points: points.collect(), color: 0x202020 });
    let t = r * 0.45;
    if video {
        o.push(Command::Polygon { points: vec![(cx - t * 0.7, cy - t), (cx + t, cy), (cx - t * 0.7, cy + t)], color: 0xFFFFFF });
    } else {
        // A loudspeaker for sound.
        o.push(Command::Rect { x: cx - t, y: cy - t * 0.4, w: t * 0.6, h: t * 0.8, color: 0xFFFFFF });
        o.push(Command::Polygon { points: vec![(cx - t * 0.4, cy - t * 0.4), (cx + t * 0.5, cy - t), (cx + t * 0.5, cy + t), (cx - t * 0.4, cy + t * 0.4)], color: 0xFFFFFF });
    }
}
/// Radius of the mark for a clip of that size on screen.
pub(in crate::ui) fn mark_radius(w: f32, h: f32) -> f32 {
    (w.min(h) * 0.18).max(8.)
}

impl SlidesView {
    /// Clips of slide `k` (none if the presentation is not open for editing).
    pub(in crate::ui) fn clips(&mut self, k: usize) -> &[MediaClip] {
        let show = self.editor.as_ref().map(|e| e.version(k));
        let c = &mut self.extra.media;
        match (show, self.editor.as_mut()) {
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
    pub(super) fn media_marks(&mut self, o: &mut Vec<Command>) {
        if self.in_master() {
            return;
        }
        let k = self.current;
        let clips = match self.editor {
            Some(_) => self.clips(k).to_vec(),
            None => self.read_clips.iter().find(|c| c.0 == k).map_or(vec![], |c| c.1.clone()),
        };
        for c in clips {
            let (x, y) = self.to_screen(None, (c.bbox[0] + c.bbox[2] / 2., c.bbox[1] + c.bbox[3] / 2.));
            let s = self.position.k;
            play_mark(o, x, y, mark_radius(c.bbox[2] * s, c.bbox[3] * s), c.video);
        }
    }
}

#[cfg(test)]
mod tests;
