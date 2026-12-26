//! The text of what moves: whole, or each word or letter to its own place.
use ooxml::light_sort::LightSort as _;
use super::between::{self, Frame, Pair};
use super::{Item, Layer, Object, Seen};
use crate::transition::By;
use render::fonts::Glyph;
use render::{Command, Shape};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

/// Most words or letters of a slide that go on their own; with more, the text goes whole.
const MAX_PIECES: usize = 8000;

/// A word or a letter.
struct Piece {
    text: String,
    cmd: Command,
    /// Which text of the slides it comes from.
    from: usize,
}
/// Between which bytes of a text each word goes, or each letter.
fn cuts(s: &Shape, letters: bool) -> Vec<(u32, u32)> {
    if letters {
        let mut v: Vec<u32> = s.glyphs.iter().map(|g| g.byte).collect();
        v.sort_unstable();
        v.dedup();
        let ends = v.iter().skip(1).copied().chain([s.text.len() as u32]);
        return v.iter().copied().zip(ends).collect();
    }
    s.text.split_whitespace().map(|w| { let a = w.as_ptr() as usize - s.text.as_ptr() as usize; (a as u32, (a + w.len()) as u32) }).collect()
}
/// Takes a run of text apart. The place of each piece is where its first glyph is.
fn pieces(c: &Command, letters: bool, from: usize, out: &mut Vec<Piece>) {
    let Command::Text { x, y, size, color, shape, rotation } = c else { return };
    let (sin, cos) = rotation.to_radians().sin_cos();
    let cuts = cuts(shape, letters);
    let mut parts: Vec<Vec<Glyph>> = vec![vec![]; cuts.len()];
    for g in &shape.glyphs {
        let n = cuts.partition_point(|c| c.1 <= g.byte);
        if cuts.get(n).is_some_and(|c| c.0 <= g.byte) {
            parts[n].push(*g);
        }
    }
    for ((a, b), v) in cuts.into_iter().zip(parts) {
        let text = shape.text.get(a as usize..b as usize).unwrap_or_default();
        let Some(x0) = v.iter().map(|g| g.x).reduce(f32::min).filter(|_| !text.trim().is_empty()) else { continue };
        let glyphs = v.iter().map(|g| Glyph { x: g.x - x0, byte: g.byte - a, ..*g }).collect();
        let width = v.iter().map(|g| g.advance).sum();
        let shape = Arc::new(Shape { text: text.into(), faces: shape.faces.clone(), glyphs, width, rtl: shape.rtl, look: shape.look });
        let cmd = Command::Text { x: x + x0 * size * cos, y: y - x0 * size * sin, size: *size, color: *color, shape, rotation: *rotation };
        out.push(Piece { text: text.into(), cmd, from });
    }
}
fn is_text(c: &Command) -> bool {
    matches!(c, Command::Text { .. })
}

/// The layers of the text of each item, in its place.
pub(super) fn flights<'a, 'b: 'a>(items: impl Iterator<Item = &'a Item<'b>>, by: By, looks: &mut usize) -> Vec<Vec<Layer>> {
    let items: Vec<(Option<&Object>, Option<&Object>)> = items
        .map(|i| match i {
            Item::Still(_) => (None, None),
            Item::Both(a, b) => (Some(*a), Some(*b)),
            Item::Goes(a) => (Some(*a), None),
            Item::Comes(b) => (None, Some(*b)),
        })
        .collect();
    let mut out: Vec<Vec<Layer>> = items.iter().map(|_| vec![]).collect();
    // How each text is seen while it comes or goes: with its pair, or where it is.
    let frame = |n: usize| match items[n] {
        (Some(a), Some(b)) => Frame::new(a, b),
        (Some(o), None) | (None, Some(o)) => Frame::new(o, o),
        _ => unreachable!("it has no text"),
    };
    let count: usize = items.iter().flat_map(|i| [i.0, i.1]).flatten().flat_map(|o| o.letters()).map(|c| if let Command::Text { shape, .. } = c { shape.glyphs.len() } else { 0 }).sum();
    let apart = by != By::Object && count <= MAX_PIECES;
    let (mut old, mut new): (Vec<Piece>, Vec<Piece>) = (vec![], vec![]);
    // The ones with the same text that go word by word even if nobody asks: it is in other lines.
    let mut moved: Vec<bool> = vec![false; items.len()];
    for (n, (a, b)) in items.iter().enumerate() {
        let (x, y) = (a.map_or(&[][..], |o| o.letters()), b.map_or(&[][..], |o| o.letters()));
        if x.is_empty() && y.is_empty() {
            continue;
        }
        let f = frame(n);
        if let Some(v) = between::pairs(x, y, &f, a.is_some() && b.is_some(), looks) {
            out[n].push(Layer::Moving(v, f));
            continue;
        }
        let same = a.zip(*b).is_some_and(|(a, b)| a.text == b.text) && x.iter().chain(y).filter(|c| is_text(c)).count() <= MAX_PIECES;
        moved[n] = apart || same;
        for (v, last, to) in [(x, false, &mut old), (y, true, &mut new)] {
            let seen = if last { Seen::Coming } else { Seen::Going };
            let left: Vec<Command> = v.iter().filter(|c| !(moved[n] && is_text(c))).cloned().collect();
            if moved[n] {
                v.iter().for_each(|c| pieces(c, by == By::Letter, n, to));
            }
            if !left.is_empty() {
                out[n].push(Layer::Letters { cmds: left, frame: f, last, seen });
            }
        }
    }
    // First with those of the same object, and then with any other if each word looks for its place.
    let mut mate: Vec<Option<usize>> = vec![None; new.len()];
    let mut used = vec![false; old.len()];
    for anywhere in [false, true] {
        if anywhere && !apart {
            break;
        }
        let mut places: HashMap<(usize, &str), VecDeque<usize>> = HashMap::new();
        let key = |p: &Piece| if anywhere { usize::MAX } else { p.from };
        for (i, p) in old.iter().enumerate().filter(|(i, _)| !used[*i]) {
            places.entry((key(p), &p.text)).or_default().push_back(i);
        }
        for (j, p) in new.iter().enumerate().filter(|(j, _)| mate[*j].is_none()).collect::<Vec<_>>() {
            if let Some(i) = places.get_mut(&(key(p), &*p.text)).and_then(|v| v.pop_front()) {
                (mate[j], used[i]) = (Some(i), true);
            }
        }
    }
    let object = |n: usize, last: bool| if last { items[n].1.or(items[n].0) } else { items[n].0.or(items[n].1) };
    // Those that go together share a layer.
    let mut together: HashMap<(usize, usize), Vec<Pair>> = HashMap::new();
    let (mut comes, mut goes): (HashMap<usize, Vec<Command>>, HashMap<usize, Vec<Command>>) = Default::default();
    for (j, p) in new.iter().enumerate() {
        let both = mate[j].and_then(|i| {
            let f = Frame::new(object(old[i].from, false)?, object(p.from, true)?);
            Some((old[i].from, between::letters(&old[i].cmd, &p.cmd, &f), i))
        });
        match both {
            Some((from, Some(pair), _)) => together.entry((p.from, from)).or_default().push(pair),
            Some((_, None, i)) => {
                // In another font: each one in its own.
                used[i] = false;
                comes.entry(p.from).or_default().push(p.cmd.clone());
            }
            None => comes.entry(p.from).or_default().push(p.cmd.clone()),
        }
    }
    for (_, p) in old.into_iter().enumerate().filter(|(i, _)| !used[*i]) {
        goes.entry(p.from).or_default().push(p.cmd);
    }
    let mut together: Vec<_> = together.into_iter().collect();
    together.light_sort_by_key(|t| t.0);
    for n in 0..items.len() {
        for (set, last, seen) in [(&mut goes, false, Seen::Going), (&mut comes, true, Seen::Coming)] {
            if let Some(cmds) = set.remove(&n) {
                out[n].push(Layer::Letters { cmds, frame: frame(n), last, seen });
            }
        }
    }
    for ((n, from), v) in together {
        if let Some((a, b)) = object(from, false).zip(object(n, true)) {
            out[n].push(Layer::Moving(v, Frame::new(a, b)));
        }
    }
    out
}
