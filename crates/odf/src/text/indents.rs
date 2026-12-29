//! Indents of paragraphs with a border. Word measures them to the text, with the border outside;
//! ODF to the border, with the text inside. Border and indent can come from different places (the
//! paragraph, any of its styles, the level of its list), so both are resolved before moving them.
use super::model::*;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq)]
pub enum To {
    Word,
    Odf,
    /// They are to the text already: LibreOffice does it so in what comes from Word.
    Same,
}

/// Left and right: what a paragraph or a style ends up with.
#[derive(Clone, Copy, Default)]
struct Ends {
    /// As the document says it, and as it has to be said.
    from: [f32; 2],
    to: [f32; 2],
    /// What border and padding take.
    pad: [f32; 2],
    /// The left ones without those of lists: what is left when the list is taken off.
    bare: [f32; 2],
    list: Option<(usize, u8)>,
}

pub struct Indents {
    way: To,
    base: Ends,
    styles: HashMap<String, Ends>,
}

const SIDES: [usize; 2] = [2, 3];

impl Indents {
    pub fn new(d: &Doc, way: To) -> Indents {
        let mut r = Indents { way, base: Ends::default(), styles: HashMap::new() };
        r.base = r.ends(d, &d.default_pp, None, Ends::default()).0;
        let by_id: HashMap<&str, &Style> = d.styles.iter().rev().filter(|s| s.kind == StyleKind::Paragraph).map(|s| (s.id.as_str(), s)).collect();
        for s in &d.styles {
            // From the first ancestor that is known down to this one.
            let mut chain: Vec<&Style> = vec![];
            let mut at = by_id.get(s.id.as_str()).copied();
            while let Some(x) = at.filter(|x| chain.len() < 40 && !r.styles.contains_key(&x.id) && !chain.iter().any(|y| y.id == x.id)) {
                chain.push(x);
                at = x.parent.as_deref().and_then(|p| by_id.get(p)).copied();
            }
            for x in chain.iter().rev() {
                let up = r.of(x.parent.as_deref());
                let e = r.ends(d, &x.pp, x.list.map(|l| (l, true)), up).0;
                r.styles.insert(x.id.clone(), e);
            }
        }
        r
    }
    fn of(&self, style: Option<&str>) -> Ends {
        style.and_then(|s| self.styles.get(s)).copied().unwrap_or(self.base)
    }
    /// `list` with whether a style says it. Also gives the indents to write, if any.
    fn ends(&self, d: &Doc, p: &PropP, list: Option<((usize, u8), bool)>, up: Ends) -> (Ends, [Option<f32>; 2]) {
        let mut e = up;
        if let Some((l, of_style)) = list {
            if let Some(level) = d.lists.get(l.0).and_then(|x| x.levels.get(l.1 as usize)) {
                // In ODF a paragraph of the list of its style keeps the indent of the style.
                let same = !of_style && up.list == Some(l);
                if !same || self.way == To::Odf {
                    e.from[0] = level.left;
                }
                if !same || self.way != To::Odf {
                    e.to[0] = level.left;
                }
            }
            if l.0 == NO_LIST {
                (e.from[0], e.to[0]) = (up.bare[0], up.bare[1]);
            }
            e.list = Some(l);
        }
        let mut write = [None; 2];
        for (k, own) in [p.left, p.right].into_iter().enumerate() {
            if let Some(b) = p.borders.as_ref().and_then(|b| b[SIDES[k]].as_ref()) {
                e.pad[k] = b.as_ref().map_or(0., |b| {
                    let was = if self.way == To::Odf { p.kept.taken(["-left", "-right"][k], b) } else { None };
                    was.unwrap_or(b.space + b.whole())
                });
                if self.way == To::Same {
                    e.pad[k] = 0.;
                }
            }
            let from = own.unwrap_or(e.from[k]);
            let to = if self.way == To::Word { from + e.pad[k] } else { from - e.pad[k] };
            // Without borders around there is nothing to move.
            let moved = (e.pad[k] != 0. || up.pad[k] != 0.) && (to - e.to[k]).abs() > 0.01;
            (e.from[k], e.to[k]) = (from, if own.is_some() || moved { to } else { e.to[k] });
            write[k] = (own.is_some() || moved).then_some(to);
        }
        e.bare = [p.left.unwrap_or(up.bare[0]), write[0].unwrap_or(up.bare[1])];
        (e, write)
    }
    fn put(p: &mut PropP, [left, right]: [Option<f32>; 2]) {
        (p.left, p.right) = (left, right);
    }
    pub fn base(&self, d: &Doc, p: &mut PropP) {
        Self::put(p, self.ends(d, &d.default_pp, None, Ends::default()).1);
    }
    pub fn style(&self, d: &Doc, s: &Style) -> PropP {
        let mut p = s.pp.clone();
        Self::put(&mut p, self.ends(d, &s.pp, s.list.map(|l| (l, true)), self.of(s.parent.as_deref())).1);
        p
    }
    /// What border and padding take on the left is what this gives back.
    pub fn paragraph(&self, d: &Doc, p: &mut PropP, style: Option<&str>, list: Option<&ListRef>) -> f32 {
        let (e, write) = self.ends(d, p, list.map(|l| ((l.list, l.level), false)), self.of(style));
        Self::put(p, write);
        e.pad[0]
    }
    pub fn left_pad(&self, style: &str) -> f32 {
        self.of(Some(style)).pad[0]
    }
}
