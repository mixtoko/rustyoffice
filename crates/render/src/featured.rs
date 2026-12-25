//! Text shaped with what its font is asked for: old-style figures, its own small capitals...
use crate::{Face, Fonts, Shape};
use ooxml::font_features as ff;
use std::collections::HashMap;
use std::sync::Arc;

/// Most different texts that are kept.
const MAX: usize = 5000;
/// The features, by whether pairs of letters come closer and whether it is right to left; and
/// then, by font and text.
#[derive(Default)]
pub(crate) struct Cache {
    known: HashMap<(Arc<str>, bool, bool), HashMap<(u64, Box<str>), Arc<Shape>>>,
    n: usize,
}

impl Fonts {
    /// As `shape_dir`, with the features of the font that `features` says.
    #[inline(never)]
    pub fn shape_with(&mut self, face: &Arc<Face>, text: &str, kern: bool, rtl: bool, features: &Arc<str>) -> Arc<Shape> {
        let (key, k) = ((features.clone(), kern, rtl), (face.key, Box::from(text)));
        if let Some(f) = self.featured.as_ref().and_then(|c| c.known.get(&key)?.get(&k)) {
            return f.clone();
        }
        // The last one wins, as in LibreOffice.
        let mut v: Vec<([u8; 4], u16)> = vec![];
        for t in ff::tags(features).chain((!kern).then_some((*b"kern", 0))) {
            v.retain(|x| x.0 != t.0);
            v.push(t);
        }
        let mirrored = if rtl { crate::bidi::mirrored(text) } else { String::new() };
        let f = Arc::new(self.shape_runs(face, text, if rtl { &mirrored } else { text }, &v, rtl));
        let c = self.featured.get_or_insert_with(Default::default);
        if c.n >= MAX {
            **c = Cache::default();
        }
        if text.len() <= 64 {
            c.known.entry(key).or_default().insert(k, f.clone());
            c.n += 1;
        }
        f
    }
}

impl Face {
    /// The features that the font has, in order and once each.
    pub fn features(&self) -> Vec<[u8; 4]> {
        let mut v: Vec<[u8; 4]> = self.font().features().map(|f| f.tag().to_be_bytes()).collect();
        v.sort_unstable();
        v.dedup();
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn figures_ligatures_and_fractions() {
        let mut f = Fonts::default();
        let c = f.find("Carlito", false, false);
        let has = c.features();
        for t in [b"onum", b"tnum", b"frac", b"liga"] {
            assert!(has.contains(t), "{has:?}");
        }
        let ids = |f: &mut Fonts, t: &str, x: &str| f.shape_with(&c, t, true, false, &x.into()).glyphs.iter().map(|g| g.id).collect::<Vec<_>>();
        let plain: Vec<u16> = f.shape_text(&c, "1239").glyphs.iter().map(|g| g.id).collect();
        assert_eq!(ids(&mut f, "1239", "lnum"), plain);
        assert_ne!(ids(&mut f, "1239", "onum"), plain);
        // The same text again, and with other features.
        assert_ne!(ids(&mut f, "1239", "onum"), ids(&mut f, "1239", "onum=0"));
        assert_eq!((ids(&mut f, "tti", "liga").len(), ids(&mut f, "tti", "liga=0&clig=0&dlig=0").len()), (f.shape_text(&c, "tti").glyphs.len(), 3));
        assert_ne!(ids(&mut f, "1/2", "frac"), ids(&mut f, "1/2", "frac=0"));
        // Nothing is held once its document is closed.
        f.forget_closed();
        assert!(f.featured.is_none());
    }
}
