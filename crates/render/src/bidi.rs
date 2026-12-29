//! The Unicode Bidirectional Algorithm (UAX #9), on the character tables swash already has
//! (bidirectional class, mirrored glyph, bracket pairs): no tables of its own.
//!
//! `levels` resolves a paragraph (rules P2 to I2) and `visual` reorders a line (rule L2).
//! Rule L1 is applied by whoever cuts the lines, with `reset_trailing`.
use swash::text::{BidiClass, Codepoint};
use BidiClass::*;

/// Deepest embedding level (BD2).
pub const MAX_DEPTH: u8 = 125;
/// Most open brackets kept while pairing them (BD16).
const MAX_BRACKETS: usize = 63;

/// Whether `s` has anything that makes the algorithm reorder it: a right-to-left letter or
/// mark, an embedding or override to the right, or an Arabic digit. Those are all at U+0590 or
/// later, so text without a UTF-8 byte from 0xD6 on is not even decoded.
pub fn has_rtl(s: &str) -> bool {
    // Eight at a time: the ones from 0x80 on with 0x56 or more in the other seven bits, which reach
    // 0x80 when adding 0x2A.
    const ONES: u64 = 0x0101_0101_0101_0101;
    let (blocks, rest) = s.as_bytes().as_chunks::<8>();
    let late = blocks.iter().any(|c| {
        let c = u64::from_le_bytes(*c);
        c & ((c & 0x7F * ONES) + 0x2A * ONES) & 0x80 * ONES != 0
    }) || rest.iter().any(|b| *b >= 0xD6);
    late && s.chars().any(|c| c as u32 >= 0x590 && matches!(c.bidi_class(), R | AL | AN | RLE | RLO | RLI))
}

/// The first strong letter is right to left (P2/P3 without isolates): the paragraph runs that way.
/// Latin text answers at once.
pub fn starts_rtl(s: &str) -> bool {
    has_rtl(s) && s.chars().map(class).find_map(|k| match k {
        L => Some(false),
        R | AL => Some(true),
        _ => None,
    }) == Some(true)
}

/// Whether it goes from right to left by itself: a letter, not a digit.
pub fn is_rtl_letter(c: char) -> bool {
    matches!(c.bidi_class(), R | AL)
}

/// The class used by the algorithm.
pub fn class(c: char) -> BidiClass {
    c.bidi_class()
}

/// A text at an odd level with its characters mirrored (rule L4). A pair whose halves differ in
/// length is left alone.
pub fn mirrored(text: &str) -> String {
    text.chars().map(|c| mirror(c).filter(|m| m.len_utf8() == c.len_utf8()).unwrap_or(c)).collect()
}
/// The mirrored glyph of a character at an odd level (rule L4), if it has one.
pub fn mirror(c: char) -> Option<char> {
    if c.is_ascii_alphanumeric() {
        return None;
    }
    c.mirror()
}

/// Levels of `text`, one per byte, and the paragraph level. `rtl`: the direction of the
/// paragraph, or `None` to take it from its first strong character (rules P2 and P3).
/// The characters rule X9 removes get the level of the one before them.
pub fn levels(text: &str, rtl: Option<bool>) -> (u8, Vec<u8>) {
    let chars: Vec<char> = text.chars().collect();
    let classes: Vec<BidiClass> = chars.iter().map(|c| c.bidi_class()).collect();
    let (base, per_char) = resolve(&chars, &classes, rtl.map(u8::from));
    let mut v = Vec::with_capacity(text.len());
    let mut last = base;
    for (c, l) in chars.iter().zip(&per_char) {
        let l = if *l == REMOVED { last } else { *l };
        last = l;
        v.extend(std::iter::repeat_n(l, c.len_utf8()));
    }
    (base, v)
}

/// Marks a character removed by rule X9.
pub(crate) const REMOVED: u8 = u8::MAX;

/// Whether a class takes part in rule L1 as whitespace at the end of a line or before a tab.
pub fn trailing_class(c: BidiClass) -> bool {
    matches!(c, WS | FSI | LRI | RLI | PDI | BN | LRE | RLE | LRO | RLO | PDF)
}

/// Rule L1 on the levels of a line of `text` (bytes, as `levels` gives them): tabs and
/// paragraph separators, and the whitespace before them or at the end, go to `base`.
pub fn reset_trailing(text: &str, levels: &mut [u8], base: u8) {
    let mut run_from: Option<usize> = None;
    for (i, c) in text.char_indices() {
        let k = c.bidi_class();
        let end = (i + c.len_utf8()).min(levels.len());
        if matches!(k, S | B) {
            let from = run_from.unwrap_or(i).min(end);
            levels[from..end].fill(base);
            run_from = None;
        } else if trailing_class(k) {
            run_from.get_or_insert(i);
        } else {
            run_from = None;
        }
    }
    if let Some(from) = run_from {
        let from = from.min(levels.len());
        levels[from..].fill(base);
    }
}

/// Stretches of `text` of one level, in logical order: start, end and level.
pub fn runs(text: &str, levels: &[u8]) -> Vec<(usize, usize, u8)> {
    let mut v: Vec<(usize, usize, u8)> = vec![];
    for (i, c) in text.char_indices() {
        let l = levels[i];
        match v.last_mut() {
            Some(r) if r.2 == l => r.1 = i + c.len_utf8(),
            _ => v.push((i, i + c.len_utf8(), l)),
        }
    }
    v
}

/// Visual order of items with these levels (rule L2): the positions, from left to right.
pub fn visual(levels: &[u8]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..levels.len()).collect();
    let Some(&top) = levels.iter().max() else { return order };
    let lowest_odd = levels.iter().copied().min().unwrap_or(0) | 1;
    let mut level = top;
    while level >= lowest_odd && level > 0 {
        let mut i = 0;
        while i < order.len() {
            if levels[order[i]] >= level {
                let start = i;
                while i < order.len() && levels[order[i]] >= level {
                    i += 1;
                }
                order[start..i].reverse();
            } else {
                i += 1;
            }
        }
        level -= 1;
    }
    order
}

/// Whether the levels need any reordering at all.
pub fn all_even(levels: &[u8]) -> bool {
    levels.iter().all(|l| l % 2 == 0)
}

/// Paragraph level from the first strong character from `from`, skipping isolates; with
/// `in_isolate`, it stops at the PDI that closes the isolate it is in.
fn first_strong(classes: &[BidiClass], from: usize, in_isolate: bool) -> Option<u8> {
    let mut depth = 0usize;
    for k in &classes[from.min(classes.len())..] {
        match k {
            L if depth == 0 => return Some(0),
            R | AL if depth == 0 => return Some(1),
            LRI | RLI | FSI => depth += 1,
            PDI if depth > 0 => depth -= 1,
            PDI if in_isolate => return None,
            B => return None,
            _ => {}
        }
    }
    None
}

/// The bracket a character pairs with, with U+2329/U+232A taken as U+3008/U+3009 (their
/// canonical equivalents). `true` for an opening one.
fn bracket(c: char) -> Option<(char, bool)> {
    let norm = |c: char| match c {
        '\u{2329}' => '\u{3008}',
        '\u{232A}' => '\u{3009}',
        c => c,
    };
    match c.bracket_type() {
        swash::text::BracketType::Open(o) => Some((norm(o), true)),
        swash::text::BracketType::Close(o) => Some((norm(o), false)),
        swash::text::BracketType::None => None,
    }
}

struct Status {
    level: u8,
    over: Option<BidiClass>,
    isolate: bool,
}

/// Levels per character (`REMOVED` for those rule X9 takes out) and the paragraph level.
pub(crate) fn resolve(chars: &[char], original: &[BidiClass], base: Option<u8>) -> (u8, Vec<u8>) {
    let n = chars.len();
    let base = base.unwrap_or_else(|| first_strong(original, 0, false).unwrap_or(0)).min(1);
    let mut levels = vec![base; n];
    let mut classes = original.to_vec();
    // Without embeddings, isolates or separators the whole paragraph is one sequence at its
    // own level: the usual case.
    if !original.iter().any(|k| matches!(k, RLE | LRE | RLO | LRO | RLI | LRI | FSI | PDI | PDF | BN | B)) {
        let embedding = levels.clone();
        let seq: Vec<usize> = (0..n).collect();
        sequence(chars, original, &mut classes, &mut levels, &embedding, &seq, &[], base);
        return (base, levels);
    }
    // Matching PDI of each isolate initiator, and whether a PDI has an initiator (BD9).
    let mut matching: Vec<Option<usize>> = vec![None; n];
    let mut opener_of: Vec<Option<usize>> = vec![None; n];
    {
        let mut open: Vec<usize> = vec![];
        for (i, k) in original.iter().enumerate() {
            match k {
                LRI | RLI | FSI => open.push(i),
                PDI => {
                    if let Some(o) = open.pop() {
                        matching[o] = Some(i);
                        opener_of[i] = Some(o);
                    }
                }
                B => open.clear(),
                _ => {}
            }
        }
    }
    // X1 to X8.
    let mut stack = vec![Status { level: base, over: None, isolate: false }];
    let (mut overflow_isolate, mut overflow_embed, mut valid_isolate) = (0usize, 0usize, 0usize);
    let mut removed = vec![false; n];
    let next = |level: u8, odd: bool| if odd { (level + 1) | 1 } else { (level + 2) & !1 };
    for i in 0..n {
        let top = stack.last().map_or(base, |s| s.level);
        match original[i] {
            k @ (RLE | LRE | RLO | LRO) => {
                let new = next(top, matches!(k, RLE | RLO));
                if new <= MAX_DEPTH && overflow_isolate == 0 && overflow_embed == 0 {
                    let over = match k {
                        RLO => Some(R),
                        LRO => Some(L),
                        _ => None,
                    };
                    stack.push(Status { level: new, over, isolate: false });
                } else if overflow_isolate == 0 {
                    overflow_embed += 1;
                }
                removed[i] = true;
                levels[i] = top;
            }
            k @ (RLI | LRI | FSI) => {
                levels[i] = top;
                if let Some(o) = stack.last().and_then(|s| s.over) {
                    classes[i] = o;
                }
                let rtl = match k {
                    RLI => true,
                    LRI => false,
                    _ => first_strong(original, i + 1, true) == Some(1),
                };
                let new = next(top, rtl);
                if new <= MAX_DEPTH && overflow_isolate == 0 && overflow_embed == 0 {
                    valid_isolate += 1;
                    stack.push(Status { level: new, over: None, isolate: true });
                } else {
                    overflow_isolate += 1;
                }
            }
            PDI => {
                if overflow_isolate > 0 {
                    overflow_isolate -= 1;
                } else if valid_isolate > 0 {
                    overflow_embed = 0;
                    while stack.len() > 1 && !stack.last().is_some_and(|s| s.isolate) {
                        stack.pop();
                    }
                    if stack.len() > 1 {
                        stack.pop();
                    }
                    valid_isolate -= 1;
                }
                let s = stack.last();
                levels[i] = s.map_or(base, |s| s.level);
                if let Some(o) = s.and_then(|s| s.over) {
                    classes[i] = o;
                }
            }
            PDF => {
                if overflow_isolate > 0 {
                } else if overflow_embed > 0 {
                    overflow_embed -= 1;
                } else if stack.len() >= 2 && !stack.last().is_some_and(|s| s.isolate) {
                    stack.pop();
                }
                removed[i] = true;
                levels[i] = top;
            }
            B => levels[i] = base,
            BN => {
                removed[i] = true;
                levels[i] = top;
            }
            _ => {
                levels[i] = top;
                if let Some(o) = stack.last().and_then(|s| s.over) {
                    classes[i] = o;
                }
            }
        }
    }
    // X10: level runs of what is left, chained into isolating run sequences.
    let kept: Vec<usize> = (0..n).filter(|i| !removed[*i]).collect();
    let mut runs: Vec<(usize, usize)> = vec![];
    for (k, &i) in kept.iter().enumerate() {
        match runs.last_mut() {
            Some(r) if levels[kept[r.1 - 1]] == levels[i] => r.1 = k + 1,
            _ => runs.push((k, k + 1)),
        }
    }
    let mut run_of = vec![usize::MAX; n];
    for (r, &(a, b)) in runs.iter().enumerate() {
        for &i in &kept[a..b] {
            run_of[i] = r;
        }
    }
    // Embedding levels, before any sequence resolves its own: sos and eos are taken from them.
    let embedding = levels.clone();
    let mut used = vec![false; runs.len()];
    for r in 0..runs.len() {
        if used[r] {
            continue;
        }
        let first = kept[runs[r].0];
        // Joined to the sequence of its initiator when that one ends a level run.
        if original[first] == PDI && opener_of[first].is_some_and(|o| kept[runs[run_of[o]].1 - 1] == o) {
            continue;
        }
        let mut seq: Vec<usize> = vec![];
        let mut cur = r;
        loop {
            used[cur] = true;
            seq.extend_from_slice(&kept[runs[cur].0..runs[cur].1]);
            let last = *seq.last().unwrap_or(&0);
            match matching[last].filter(|_| matches!(original[last], LRI | RLI | FSI)) {
                Some(m) if run_of[m] != usize::MAX && kept[runs[run_of[m]].0] == m && !used[run_of[m]] => cur = run_of[m],
                _ => break,
            }
        }
        sequence(chars, original, &mut classes, &mut levels, &embedding, &seq, &removed, base);
    }
    // Paragraph separators stay at the paragraph level.
    for i in 0..n {
        if removed[i] {
            levels[i] = REMOVED;
        } else if original[i] == B {
            levels[i] = base;
        }
    }
    (base, levels)
}

/// Rules W1 to I2 on one isolating run sequence (positions in order).
#[allow(clippy::too_many_arguments)]
fn sequence(chars: &[char], original: &[BidiClass], classes: &mut [BidiClass], levels: &mut [u8], embedding: &[u8], seq: &[usize], removed: &[bool], base: u8) {
    let (Some(&first), Some(&last)) = (seq.first(), seq.last()) else { return };
    let level = embedding[first];
    let dir = |l: u8| if l % 2 == 1 { R } else { L };
    let kept = |i: &usize| !removed.get(*i).copied().unwrap_or(false);
    let before = (0..first).rev().find(kept).map_or(base, |i| embedding[i]);
    let after = if matches!(original[last], LRI | RLI | FSI) {
        base
    } else {
        (last + 1..chars.len()).find(kept).map_or(base, |i| embedding[i])
    };
    let sos = dir(level.max(before));
    let eos = dir(level.max(after));
    let mut t: Vec<BidiClass> = seq.iter().map(|&i| classes[i]).collect();
    let m = t.len();
    // W1.
    for k in 0..m {
        if t[k] == NSM {
            t[k] = if k == 0 {
                sos
            } else if matches!(t[k - 1], LRI | RLI | FSI | PDI) {
                ON
            } else {
                t[k - 1]
            };
        }
    }
    // W2 and W3.
    let mut strong = sos;
    for x in t.iter_mut() {
        match *x {
            L | R | AL => strong = *x,
            EN if strong == AL => *x = AN,
            _ => {}
        }
    }
    for x in t.iter_mut() {
        if *x == AL {
            *x = R;
        }
    }
    // W4.
    for k in 1..m.saturating_sub(1) {
        match (t[k - 1], t[k], t[k + 1]) {
            (EN, ES | CS, EN) => t[k] = EN,
            (AN, CS, AN) => t[k] = AN,
            _ => {}
        }
    }
    // W5.
    let mut k = 0;
    while k < m {
        if t[k] == ET {
            let a = k;
            while k < m && t[k] == ET {
                k += 1;
            }
            if (a > 0 && t[a - 1] == EN) || (k < m && t[k] == EN) {
                t[a..k].fill(EN);
            }
        } else {
            k += 1;
        }
    }
    // W6.
    for x in t.iter_mut() {
        if matches!(*x, ES | ET | CS) {
            *x = ON;
        }
    }
    // W7.
    let mut strong = sos;
    for x in t.iter_mut() {
        match *x {
            L | R => strong = *x,
            EN if strong == L => *x = L,
            _ => {}
        }
    }
    // N0: bracket pairs.
    let e = dir(level);
    let mut pairs: Vec<(usize, usize)> = vec![];
    let mut open: Vec<(char, usize)> = vec![];
    for k in 0..m {
        if t[k] != ON {
            continue;
        }
        let Some((other, opening)) = bracket(chars[seq[k]]) else { continue };
        if opening {
            if open.len() >= MAX_BRACKETS {
                pairs.clear();
                break;
            }
            open.push((other, k));
        } else {
            let me = match chars[seq[k]] {
                '\u{232A}' => '\u{3009}',
                '\u{2329}' => '\u{3008}',
                c => c,
            };
            if let Some(p) = open.iter().rposition(|(closer, _)| *closer == me) {
                pairs.push((open[p].1, k));
                open.truncate(p);
            }
        }
    }
    pairs.sort_unstable();
    let strong_of = |x: BidiClass| match x {
        L => Some(L),
        R | AL | EN | AN => Some(R),
        _ => None,
    };
    for (a, b) in pairs {
        let mut found_e = false;
        let mut found_other = false;
        for x in &t[a + 1..b] {
            match strong_of(*x) {
                Some(s) if s == e => found_e = true,
                Some(_) => found_other = true,
                None => {}
            }
        }
        let new = if found_e {
            Some(e)
        } else if found_other {
            let context = t[..a].iter().rev().find_map(|x| strong_of(*x)).unwrap_or(sos);
            Some(if context != e { context } else { e })
        } else {
            None
        };
        if let Some(d) = new {
            t[a] = d;
            t[b] = d;
            // Marks after a bracket follow it.
            for at in [a, b] {
                let mut k = at + 1;
                while k < m && original[seq[k]] == NSM {
                    t[k] = d;
                    k += 1;
                }
            }
        }
    }
    // N1 and N2.
    let ni = |x: BidiClass| matches!(x, B | S | WS | ON | FSI | LRI | RLI | PDI);
    let mut k = 0;
    while k < m {
        if !ni(t[k]) {
            k += 1;
            continue;
        }
        let a = k;
        while k < m && ni(t[k]) {
            k += 1;
        }
        let prev = if a == 0 { sos } else { strong_of(t[a - 1]).unwrap_or(e) };
        let next = if k >= m { eos } else { strong_of(t[k]).unwrap_or(e) };
        let d = if prev == next { prev } else { e };
        t[a..k].fill(d);
    }
    // I1 and I2.
    for (k, &i) in seq.iter().enumerate() {
        levels[i] = match (level % 2, t[k]) {
            (0, R) => level + 1,
            (0, AN | EN) => level + 2,
            (1, L | EN | AN) => level + 1,
            _ => level,
        };
        classes[i] = t[k];
    }
}

#[cfg(test)]
mod tests;
