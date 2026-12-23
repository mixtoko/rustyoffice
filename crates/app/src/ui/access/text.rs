//! Text as screen readers read it: one AccessKit text run per drawn line, with the length of
//! each character and where words start, and the cursor and selection on its owner.
use super::{bounds, Builder};
use crate::Rect;
use accesskit::{Node, NodeId, Role, TextPosition, TextSelection};

pub(in crate::ui) struct Line {
    pub text: String,
    pub rect: Rect,
    /// A line break follows (end of paragraph or forced): it is part of the run.
    pub newline: bool,
}

/// Id of the run of line `l` of `owner`: the same while the line is there.
pub(in crate::ui) fn run_id(owner: NodeId, l: usize) -> NodeId {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    ("run", owner.0, l).hash(&mut h);
    NodeId(h.finish() | 1 << 62 | 1 << 61)
}

/// What there was before a character.
#[derive(Clone, Copy, PartialEq)]
enum Before {
    Space,
    Letter,
    Other,
}
/// Length in bytes of each character, and which ones start a word (those that fit in a byte).
/// All the text on the page goes through it every time something changes: nearly always byte by byte.
fn letters(s: &str, before: &mut Option<Before>) -> (Vec<u8>, Vec<u8>) {
    let (b, mut at) = (s.as_bytes(), 0);
    let mut lengths = Vec::with_capacity(b.len());
    let mut starts = Vec::with_capacity(b.len().min(256) / 4);
    while let Some(&x) = b.get(at) {
        let (n, now) = if x < 0x80 {
            (1, if matches!(x, b' ' | 9..=13) { Before::Space } else if x.is_ascii_alphanumeric() { Before::Letter } else { Before::Other })
        } else {
            let Some(c) = s.get(at..).and_then(|s| s.chars().next()) else { break };
            (c.len_utf8(), if c.is_whitespace() { Before::Space } else if c.is_alphanumeric() { Before::Letter } else { Before::Other })
        };
        let start = match *before {
            None => true,
            Some(Before::Space) => now != Before::Space,
            Some(Before::Letter) => false,
            Some(Before::Other) => now == Before::Letter,
        };
        if start && lengths.len() < 256 {
            starts.push(lengths.len() as u8);
        }
        lengths.push(n as u8);
        *before = Some(now);
        at += n;
    }
    (lengths, starts)
}

/// The runs of some lines, added to the builder. Returns their ids, in order.
pub(in crate::ui) fn runs(b: &mut Builder, owner: NodeId, lines: &[Line]) -> Vec<NodeId> {
    let mut v = Vec::with_capacity(lines.len());
    // A run that starts after a space, or after a line break, starts a word.
    let mut before = None;
    for (l, line) in lines.iter().enumerate() {
        let mut n = Node::new(Role::TextRun);
        let mut s = line.text.clone();
        if line.newline {
            s.push('\n');
        }
        let (lengths, starts) = letters(&s, &mut before);
        n.set_value(s);
        n.set_character_lengths(lengths);
        n.set_word_starts(starts);
        n.set_bounds(bounds(line.rect));
        let id = run_id(owner, l);
        v.push(b.add(id, n));
    }
    // Lines on the same row (a run broken by a tab of another piece is still its own line).
    v
}

/// Puts the cursor and the selection, given as (line, byte in the line), on the owner of `runs`.
pub(in crate::ui) fn select(owner: &mut Node, runs: &[NodeId], lines: &[Line], sel: Option<((usize, usize), (usize, usize))>) {
    let Some((a, z)) = sel else { return };
    let pos = |(l, i): (usize, usize)| -> Option<TextPosition> {
        let line = lines.get(l)?;
        let i = i.min(line.text.len());
        let character_index = line.text.get(..i).map_or(0, |s| s.chars().count());
        Some(TextPosition { node: *runs.get(l)?, character_index })
    };
    if let (Some(anchor), Some(focus)) = (pos(a), pos(z)) {
        owner.set_text_selection(TextSelection { anchor, focus });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The plain way of saying it.
    fn plain(s: &str, before: &mut Option<char>) -> (Vec<u8>, Vec<u8>) {
        let mut starts = vec![];
        for (i, c) in s.chars().enumerate() {
            let start = match *before {
                None => true,
                Some(p) => (p.is_whitespace() && !c.is_whitespace()) || (!p.is_alphanumeric() && c.is_alphanumeric() && !p.is_whitespace()),
            };
            if start && i < 256 {
                starts.push(i as u8);
            }
            *before = Some(c);
        }
        (s.chars().map(|c| c.len_utf8() as u8).collect(), starts)
    }

    #[test]
    fn letters_like_the_plain_way() {
        let some = ['a', ' ', '-', '\t', '\n', '\u{b}', '\u{1c}', '\u{85}', '\u{a0}', 'ñ', '—', '٣', '漢', '\u{2003}', '😀', '9', '\u{301}'];
        let mut k = 7usize;
        for n in 0..400 {
            let (mut a, mut b) = (None, None);
            for part in 0..4 {
                let len = if n % 50 == 0 { 300 } else { (n + part) % 9 };
                let s: String = (0..len)
                    .map(|_| {
                        k = k * 48271 % 2147483647;
                        some[k % some.len()]
                    })
                    .collect();
                assert_eq!(letters(&s, &mut a), plain(&s, &mut b), "{s:?}");
            }
        }
    }
}
