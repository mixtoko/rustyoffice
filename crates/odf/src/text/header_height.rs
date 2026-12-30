//! How tall a header or footer of ODT is. There it pushes the text and keeps its distance to it; in
//! Word it only has the margin, which therefore has to be as big as it is, more or less.
use super::model::*;

/// Nothing worth more lines than these pushes the text of a page.
const MOST: f32 = 1500.;

/// Paragraph format of a style with those of its parents.
fn of_style(d: &Doc, id: Option<&str>) -> (PropP, PropC) {
    let mut chain = vec![];
    let mut at = id.and_then(|s| d.style(s));
    while let Some(s) = at.filter(|_| chain.len() < 40) {
        chain.push(s);
        at = s.parent.as_deref().and_then(|p| d.style(p));
    }
    let (mut p, mut c) = (d.default_pp.clone(), d.default_rp.clone());
    for s in chain.iter().rev() {
        p.over(&s.pp);
        c.over(&s.pc);
    }
    (p, c)
}

fn line(c: &PropC) -> f32 {
    let usual = match c.font.as_deref() {
        Some("Carlito" | "Calibri") => 1.22,
        Some("DejaVu Sans" | "DejaVu Serif" | "Cambria" | "Caladea") => 1.17,
        _ => 1.15,
    };
    c.size.unwrap_or(12.).clamp(1., 400.) * usual
}

fn paragraph(d: &Doc, p: &Paragraph, width: f32, first: bool, last: bool) -> f32 {
    let (mut pp, mut pc) = of_style(d, p.style.as_deref());
    pp.over(&p.pp);
    pc.over(&p.pc);
    let (own, size) = (line(&pc), pc.size.unwrap_or(12.));
    // The tallest of each line, whose pictures are only in one of those it is broken into; half the
    // size is what a letter takes, more or less.
    let (mut lines, mut tall, mut words, mut across, mut empty) = (0f32, 0f32, 0f32, 0f32, true);
    let broken = |tall: f32, words: f32, across: f32| tall + if words > 0. { words } else { tall } * ((across / width).ceil().clamp(1., 50.) - 1.);
    for i in &p.ins {
        let mut add = |w: f32, h: f32| {
            (across, tall, empty) = (across + w, tall.max(h), false);
        };
        match i {
            Ins::Text { t, pc: c, .. } | Ins::Field { text: t, pc: c, .. } => {
                let mut c2 = pc.clone();
                c2.over(c);
                add(t.chars().take(20_000).count() as f32 * c2.size.unwrap_or(size) * 0.45, line(&c2));
                words = words.max(line(&c2));
            }
            Ins::Image(m) if m.anchor.is_none() => add(m.width, m.height),
            Ins::Chart(m) if m.anchor.is_none() => add(m.width, m.height),
            Ins::TextBox(m) if m.anchor.is_none() => add(m.width, m.height),
            Ins::Break(Break::Line, _) => {
                lines += broken(tall.max(if empty { own } else { 0. }), words, across);
                (tall, words, across, empty) = (0., 0., 0., true);
            }
            _ => {}
        }
    }
    lines += broken(tall.max(if empty { own } else { 0. }), words, across);
    let inside = match pp.line_spacing {
        Some(LineRule::Prop(n) | LineRule::Added(_, n)) if n > 0. => lines * n.max(1.),
        Some(LineRule::Exact(h) | LineRule::AtLeast(h)) => lines.max(h),
        _ => lines,
    };
    let edge = |k: usize| pp.borders.as_ref().and_then(|b| b[k].as_ref()).and_then(|b| b.as_ref()).map_or(0., |b| b.space + b.whole());
    let gap = |v: Option<f32>, not: bool| if not { 0. } else { v.unwrap_or(0.).max(0.) };
    inside + edge(0) + edge(1) + gap(pp.before, first) + gap(pp.after, last)
}

pub fn of(d: &Doc, blocks: &[Block], width: f32) -> f32 {
    inside(d, blocks, width.max(20.), 0).min(MOST)
}

fn inside(d: &Doc, blocks: &[Block], width: f32, depth: u8) -> f32 {
    // The text goes round a table with a place of its own.
    let shown = |b: &&Block| matches!(b, Block::P(_)) || matches!(b, Block::T(t) if t.float.is_none());
    let n = blocks.iter().filter(shown).count();
    blocks
        .iter()
        .filter(shown)
        .take(200)
        .enumerate()
        .map(|(k, b)| match b {
            Block::P(p) => paragraph(d, p, width, false, k + 1 == n),
            Block::T(t) if depth < 4 => t.space[0] + t.space[1] + t.rows.iter().take(200).map(|r| row(d, t, r, width, depth)).sum::<f32>(),
            _ => 0.,
        })
        .sum()
}

fn row(d: &Doc, t: &Table, r: &Row, width: f32, depth: u8) -> f32 {
    let (least, exact) = r.height.unwrap_or((0., false));
    if exact {
        return least;
    }
    let mut at = 0usize;
    let mut most = least;
    for c in &r.cells {
        let own: f32 = t.columns.iter().skip(at).take(c.span as usize).sum();
        at = at.saturating_add(c.span as usize);
        if c.vmerge != VMerge::No || c.turn != 0 {
            continue;
        }
        let pad = c.fill.unwrap_or([0., 0., 5.4, 5.4]);
        let edge = |k: usize| c.borders[k].as_ref().and_then(|b| b.as_ref()).map_or(0., Border::whole);
        let w = (if own > 0. { own } else { width }) - pad[2] - pad[3];
        most = most.max(inside(d, &c.blocks, w.max(10.), depth + 1) + pad[0] + pad[1] + edge(0).max(edge(1)));
    }
    most
}
