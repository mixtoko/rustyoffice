//! The paragraph with an identifier, from where the last one was. What is done to a selection asks
//! for each of its paragraphs in turn, and a table may have thousands in one block.
use super::*;

/// How many blocks, rows and cells after the last one are looked at before going over everything.
const AHEAD: usize = 3;

#[cfg(test)]
thread_local! {
    /// Blocks looked at, for the tests.
    pub(super) static LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn here(b: &Block, id: u32) -> Option<&Paragraph> {
    #[cfg(test)]
    LOOKED.set(LOOKED.get() + 1);
    match b {
        Block::Paragraph(p) if p.id == id => Some(p),
        // In a text box of it.
        Block::Paragraph(p) if p.chunks.iter().any(|t| matches!(t.content, RunContent::Object(_))) => {
            let mut r = None;
            paragraphs(std::slice::from_ref(b), &mut |p| if p.id == id && r.is_none() { r = Some(p) });
            r
        }
        _ => None,
    }
}
/// Leaves in `at`, from its place `d`, these steps.
fn set(at: &mut Vec<usize>, d: usize, steps: &[usize]) {
    at.truncate(d);
    at.extend(steps);
}
/// In the block of the last time or a few after it, and the same inside a table.
pub(super) fn follow<'a>(blocks: &'a [Block], at: &mut Vec<usize>, d: usize, id: u32) -> Option<&'a Paragraph> {
    let from = at.get(d).copied().unwrap_or(0);
    for (i, b) in blocks.iter().enumerate().skip(from).take(AHEAD + 1) {
        if i != from {
            set(at, d, &[i]);
        }
        let Block::Table(t) = b else {
            if let Some(p) = here(b, id) {
                set(at, d, &[i]);
                return Some(p);
            }
            continue;
        };
        let row = at.get(d + 1).copied().unwrap_or(0);
        for (r, x) in t.rows.iter().enumerate().skip(row).take(AHEAD + 1) {
            if r != row {
                set(at, d, &[i, r]);
            }
            let cell = at.get(d + 2).copied().unwrap_or(0);
            for (c, y) in x.cells.iter().enumerate().skip(cell).take(AHEAD + 1) {
                if c != cell || at.len() < d + 3 {
                    set(at, d, &[i, r, c]);
                }
                if let Some(p) = follow(&y.blocks, at, d + 3, id) {
                    return Some(p);
                }
            }
        }
    }
    None
}
/// Anywhere in them.
pub(super) fn search<'a>(blocks: &'a [Block], at: &mut Vec<usize>, d: usize, id: u32) -> Option<&'a Paragraph> {
    for (i, b) in blocks.iter().enumerate() {
        let Block::Table(t) = b else {
            if let Some(p) = here(b, id) {
                set(at, d, &[i]);
                return Some(p);
            }
            continue;
        };
        at.resize(at.len().max(d + 3), 0);
        for (r, x) in t.rows.iter().enumerate() {
            for (c, y) in x.cells.iter().enumerate() {
                if let Some(p) = search(&y.blocks, at, d + 3, id) {
                    at[d..d + 3].copy_from_slice(&[i, r, c]);
                    return Some(p);
                }
            }
        }
    }
    None
}
