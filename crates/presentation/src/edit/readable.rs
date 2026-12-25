//! The text without a colour of its own is still read when what is behind it goes from light to dark, or the
//! other way round: text and background change places in the colour map, as the background styles of
//! PowerPoint do.
use super::master::{Class, MASTER};
use super::*;

/// Below this contrast the letters of a slide are hard to read.
const LEGIBLE: f32 = 3.;
const PAIRS: [(&str, &str); 2] = [("bg1", "tx1"), ("bg2", "tx2")];
/// What each colour of the text and the background is in the theme, as the file says it.
type Map = Vec<(String, String)>;

fn get<'a>(m: &'a Map, k: &str) -> Option<&'a str> {
    m.iter().find(|x| x.0 == k).map(|x| x.1.as_str())
}
fn swapped(m: &Map) -> Map {
    let other = |k: &str| PAIRS.iter().find_map(|(a, b)| if k == *a { Some(*b) } else if k == *b { Some(*a) } else { None });
    m.iter().map(|(k, v)| (k.clone(), other(k).and_then(|o| get(m, o)).unwrap_or(v).to_string())).collect()
}

impl Editor {
    fn kind(&self, i: usize) -> Option<(Class, usize)> {
        let x = self.state.infos.get(i.checked_sub(MASTER)?)?;
        Some((x.class, MASTER + x.master))
    }
    /// What a slide or a layout takes its looks from.
    fn above(&mut self, i: usize) -> Option<usize> {
        match self.kind(i) {
            Some((Class::Layout, m)) => Some(m),
            Some(_) => None,
            None => self.master_of(i),
        }
    }
    /// The map that slide, layout or master says itself.
    fn own_map(&mut self, i: usize) -> Option<Map> {
        let master = matches!(self.kind(i), Some((Class::Master, _)));
        let root = &self.xml(i).ok()?.0.root;
        let e = if master { root.child("clrMap")? } else { root.child("clrMapOvr")?.child("overrideClrMapping")? };
        Some(e.list().into_iter().filter(|a| !a.0.contains(':') && a.0 != "xmlns").map(|a| (a.0.to_string(), a.1.to_string())).collect())
    }
    /// The one it is drawn with.
    fn map_of(&mut self, i: usize) -> Option<Map> {
        let mut at = Some(i);
        for _ in 0..3 {
            let k = at?;
            if let Some(m) = self.own_map(k) {
                return Some(m);
            }
            at = self.above(k);
        }
        None
    }
    fn set_map(&mut self, i: usize, m: &Map) -> R<()> {
        let master = matches!(self.kind(i), Some((Class::Master, _)));
        // The same as underneath is not said twice.
        let same = !master && self.above(i).and_then(|k| self.map_of(k)).as_ref() == Some(m);
        self.load(i)?;
        self.make(None, |e| {
            let x = e.touch(i)?;
            if master {
                let c = x.0.root.child_mut("clrMap").ok_or("el patrón está dañado")?;
                m.iter().for_each(|(k, v)| c.set_attr(k, v));
                return Ok(());
            }
            let pp = x.0.root.prefix().to_string();
            let pa = prefix(&mut x.0.root, A, "a");
            let inside = if same {
                format!("<{pa}:masterClrMapping/>")
            } else {
                let said: String = m.iter().map(|(k, v)| format!(" {k}=\"{}\"", ooxml::tree::escape(v))).collect();
                format!("<{pa}:overrideClrMapping{said}/>")
            };
            let o = x.0.from_text(&format!("<{pp}:clrMapOvr>{inside}</{pp}:clrMapOvr>"));
            x.0.root.remove("clrMapOvr");
            insert(&mut x.0.root, o, &["cSld", "clrMapOvr", "transition", "timing", "hf", "extLst"]);
            Ok(())
        })
    }
    /// The colours of its own background, if they are plain ones.
    pub(super) fn colors_behind(&mut self, i: usize) -> Vec<u32> {
        let Ok(x) = self.xml(i) else { return vec![] };
        let fill = x.0.root.child("cSld").and_then(|c| c.child("bg")?.child("bgPr")).and_then(|b| b.child("solidFill").or_else(|| b.child("gradFill")?.child("gsLst")));
        let Some(fill) = fill else { return vec![] };
        let read = |e: &Elem| u32::from_str_radix(&e.child("srgbClr")?.attr("val")?, 16).ok();
        if fill.is("solidFill") { read(fill).into_iter().collect() } else { fill.elems().map(read).collect::<Option<_>>().unwrap_or_default() }
    }
    /// After its background has changed; `before` are the colours that it had.
    pub(super) fn keep_legible(&mut self, i: usize, before: &[u32]) -> R<()> {
        let master = matches!(self.kind(i), Some((Class::Master, _)));
        if !self.has_background(i) {
            // Its map was for the background that is gone.
            if !master && self.own_map(i).is_some() {
                let under = self.above(i).and_then(|k| self.map_of(k));
                return under.map_or(Ok(()), |m| self.set_map(i, &m));
            }
            let usual = |m: &Map| get(m, "tx1") != Some("lt1");
            return match self.map_of(i).filter(|m| master && !before.is_empty() && !usual(m)) {
                Some(m) => self.change_map(i, &m),
                None => Ok(()),
            };
        }
        let behind = self.colors_behind(i);
        let Some(map) = self.map_of(i) else { return Ok(()) };
        let top = match self.kind(i) {
            Some((_, m)) => m,
            None => self.above(i).and_then(|k| self.kind(k)).map_or(MASTER, |k| k.1),
        };
        let Some((colors, ..)) = self.colors_and_fonts(top) else { return Ok(()) };
        let color = |k: &str| get(&map, k).and_then(|n| ooxml::theme::COLOR_NAMES.iter().position(|x| *x == n)).and_then(|k| colors.get(k).copied());
        let (Some(text), Some(other)) = (color("tx1"), color("bg1")) else { return Ok(()) };
        let contrast = ::accessibility::contrast;
        if behind.is_empty() || !behind.iter().all(|c| contrast(text, *c) < LEGIBLE && contrast(other, *c) > contrast(text, *c)) {
            return Ok(());
        }
        self.change_map(i, &map)
    }
    /// Text and background change places; what is above it with a background of its own stays as it was.
    fn change_map(&mut self, i: usize, was: &Map) -> R<()> {
        self.set_map(i, &swapped(was))?;
        if i < MASTER {
            return Ok(());
        }
        // First the layouts: what they keep, their slides keep too.
        let layouts: Vec<usize> = (0..self.state.infos.len()).map(|k| MASTER + k).filter(|k| matches!(self.kind(*k), Some((Class::Layout, _)))).collect();
        for k in layouts.into_iter().chain(0..self.num()) {
            if self.has_background(k) && self.own_map(k).is_none() && self.is_under(k, i) && self.map_of(k).as_ref() != Some(was) {
                self.set_map(k, was)?;
            }
        }
        Ok(())
    }
    fn is_under(&mut self, k: usize, i: usize) -> bool {
        let one = self.above(k);
        one == Some(i) || one.and_then(|k| self.above(k)) == Some(i)
    }
}
