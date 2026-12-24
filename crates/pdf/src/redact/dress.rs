//! What dresses the words that go whole: the lines under, over and through them, and what is behind
//! them. An area rarely has all of it, and what is left would say how wide the word was.
use super::letters::{box_of, Ink};
use super::line::extent;
use super::{letters::turn, line::turned, sane, Area};
use ooxml::light_sort::LightSort as _;
use render::Command;
use std::collections::HashMap;

/// Pairs of a word and a drawing looked at on a page. With more, everything that is no higher than
/// what is behind a word goes, but for the background of the page.
const MAX_LOOKED: usize = 20_000_000;

/// A text without any of its letters left, as its line sees it.
#[derive(Clone, Copy)]
struct Gone {
    from: f32,
    to: f32,
    height: f32,
    size: f32,
}
/// Those of one turn, by their height.
#[derive(Default)]
struct Turned {
    /// Each text on its own.
    words: Vec<Gone>,
    /// Those that follow one another, together: other programs draw one line under several.
    joined: Vec<Gone>,
    biggest: f32,
}

/// Takes out what dresses the words that are whole in the areas.
pub(super) fn take_off(commands: &mut Vec<Command>, areas: &[Area], page: Area, ink: &mut Ink) {
    let mut all: HashMap<u32, Turned> = HashMap::new();
    for c in commands.iter() {
        let Command::Text { x, y, size, shape, rotation, .. } = c else { continue };
        if !sane(c) || *size <= 0. {
            continue;
        }
        let mut ends = (f32::MAX, f32::MIN);
        let whole = shape.glyphs.iter().filter(|g| !shape.text.get(g.byte as usize..).is_some_and(|t| t.starts_with(char::is_whitespace))).all(|g| {
            ends = (ends.0.min(g.x), ends.1.max(g.x + g.advance));
            let b = box_of(shape, g, (*x, *y), *size, *rotation, ink);
            areas.iter().any(|a| b.is_in(*a))
        });
        if whole && ends.0 < ends.1 {
            let (u, height) = turned(*x, *y, turn(*rotation));
            let t = all.entry(rotation.to_bits()).or_default();
            t.biggest = t.biggest.max(*size);
            t.words.push(Gone { from: u + ends.0 * size, to: u + ends.1 * size, height, size: *size });
        }
    }
    if all.is_empty() {
        return;
    }
    for t in all.values_mut() {
        t.words.light_sort_by(|a, b| a.height.total_cmp(&b.height).then(a.from.total_cmp(&b.from)));
        for w in &t.words {
            match t.joined.last_mut() {
                Some(l) if (l.height - w.height).abs() < 0.05 * w.size && w.from - l.to < 0.6 * w.size && w.from >= l.from => {
                    (l.to, l.size) = (l.to.max(w.to), l.size.max(w.size));
                }
                _ => t.joined.push(*w),
            }
        }
    }
    let mut left = Some(MAX_LOOKED);
    commands.retain(|c| {
        let dress = matches!(c, Command::Line { .. } | Command::Rect { .. } | Command::Overlay { .. } | Command::Polygon { .. } | Command::Figure(_));
        !dress || !sane(c) || !all.iter().any(|(r, t)| t.has(c, f32::from_bits(*r), page, &mut left))
    });
}
/// How far from the end of a word what dresses it may end. The border of a cell is further, even if
/// the word takes up all of it: there is some padding.
fn close(size: f32) -> f32 {
    (0.06 * size).min(0.5)
}
impl Turned {
    fn has(&self, c: &Command, rotation: f32, page: Area, left: &mut Option<usize>) -> bool {
        let own = super::drawn_in(c);
        let b = extent(c, own.as_ref(), rotation, turn(rotation));
        let (high, middle) = (b[3] - b[1], (b[1] + b[3]) / 2.);
        if high > 1.8 * self.biggest || b[2] < b[0] {
            return false;
        }
        let near = |v: &[Gone], left: &mut Option<usize>, is: &dyn Fn(&Gone) -> bool| {
            let from = v.partition_point(|w| w.height < middle - 2.6 * self.biggest);
            let to = v.partition_point(|w| w.height <= middle + 2.6 * self.biggest).max(from);
            *left = left.and_then(|n| n.checked_sub(to - from + 1));
            if left.is_none() {
                // Nobody knows whether it is of a word.
                return !own.is_some_and(|b| super::inside(page, &[b]));
            }
            v[from..to].iter().any(is)
        };
        // At an angle, the box is that of its ends.
        let half = match c {
            Command::Line { thickness, .. } if rotation % 90. == 0. => thickness.max(0.25) / 2.,
            _ => 0.,
        };
        let (from, to) = (b[0] + half, b[2] - half);
        // The very ends of a word, although it is raised over its line or lowered from it.
        let same = |w: &Gone| {
            let near = close(w.size);
            let at = (middle - w.height) / w.size;
            high < 0.35 * w.size && (from - w.from).abs() < near && (to - w.to).abs() < near && at > -1.7 && at < 2.6
        };
        if near(&self.words, left, &same) {
            return true;
        }
        let behind = matches!(c, Command::Rect { .. } | Command::Overlay { .. });
        near(&self.joined, left, &|w| {
            let (top, bottom) = ((b[1] - w.height) / w.size, (b[3] - w.height) / w.size);
            let thin = high < 0.35 * w.size && top > -1.2 && bottom < 0.7;
            // A space may go with it, on the side where the text goes on.
            let space = 0.6 * w.size;
            let (before, after) = (w.from - from, to - w.to);
            let inside = before.min(after) < close(w.size) && before.max(after) < space;
            let back = behind && !thin && high < 1.8 * w.size && top > -1.6 && bottom < 0.9 && bottom > 0. && before > -0.12 * w.size && after > -0.12 * w.size;
            inside && (thin || back)
        })
    }
}
