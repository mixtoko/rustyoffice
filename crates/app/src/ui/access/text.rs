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

/// The runs of some lines, added to the builder. Returns their ids, in order.
pub(in crate::ui) fn runs(b: &mut Builder, owner: NodeId, lines: &[Line]) -> Vec<NodeId> {
    let mut v = Vec::with_capacity(lines.len());
    // A run that starts after a space, or after a line break, starts a word.
    let mut before: Option<char> = None;
    for (l, line) in lines.iter().enumerate() {
        let mut n = Node::new(Role::TextRun);
        let mut s = line.text.clone();
        if line.newline {
            s.push('\n');
        }
        let lengths: Vec<u8> = s.chars().map(|c| c.len_utf8() as u8).collect();
        let mut starts: Vec<u8> = vec![];
        for (i, c) in s.chars().enumerate() {
            let starts_word = match before {
                None => true,
                Some(p) => (p.is_whitespace() && !c.is_whitespace()) || (!p.is_alphanumeric() && c.is_alphanumeric() && !p.is_whitespace()),
            };
            if starts_word && i < 256 {
                starts.push(i as u8);
            }
            before = Some(c);
        }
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
