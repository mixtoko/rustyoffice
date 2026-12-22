//! Tables: widths, heights and splitting across pages.
use crate::pages::{Engine, Piece};
use crate::DrawList;
use render::{Command, Dash};
use document::*;

pub(crate) struct LaidCell {
    x: f32,
    w: f32,
    pieces: Vec<Piece>,
    height: f32,
    background: Option<Color>,
    borders: Borders,
    margin: [f32; 4],
    vertical: Vertical,
    union: UnionV,
    /// Rows it spans if it starts a vertical merge.
    spans: usize,
}
pub(crate) struct LaidRow {
    pub height: f32,
    exact: bool,
    pub header: bool,
    pub cant_split: bool,
    cells: Vec<LaidCell>,
}
pub(crate) struct LaidTable {
    pub x: f32,
    pub rows: Vec<LaidRow>,
    /// Column edges from `x`, to change their widths, and the first paragraph of the table.
    pub borders: Vec<f32>,
    pub p: u32,
    /// Its first column is on the right: the edges count from there.
    pub rtl: bool,
}

/// Longest line of the text of a turned cell that decides the height of its row.
const LONGEST: f32 = 250.;

/// Whether a row goes on with the vertical merge of the column at `x`.
fn continues(f: &Row, widths: &[f32], x: f32) -> bool {
    let mut c = f.before;
    f.cells.iter().any(|k| {
        let at: f32 = widths.iter().take(c).sum();
        c += k.columns;
        k.union == UnionV::Continue && (at - x).abs() < 0.5
    })
}
/// Longest line of some texts, wherever it is aligned.
fn line_length(v: &[crate::PageText]) -> f32 {
    let mut longest = 0f32;
    let mut i = 0;
    while i < v.len() {
        let y = v[i].y;
        let n = v[i..].iter().take_while(|t| (t.y - y).abs() < 0.5).count();
        let line = &v[i..i + n];
        let from = line.iter().map(|t| t.x).fold(f32::MAX, f32::min);
        longest = longest.max(line.iter().map(|t| t.x + t.w).fold(0f32, f32::max) - from);
        i += n;
    }
    longest
}

pub(crate) fn side(o: &mut Vec<Command>, l: &Option<Side>, x0: f32, y0: f32, x1: f32, y1: f32) {
    let Some(l) = l else { return };
    let dash = match l.style {
        BorderStyle::Points => Dash::Points,
        BorderStyle::Dashed => Dash::Dashed,
        _ => Dash::Solid,
    };
    let mut put = |d: f32, g: f32| {
        let (dx, dy) = if x0 == x1 { (d, 0.) } else { (0., d) };
        o.push(Command::Line { x0: x0 + dx, y0: y0 + dy, x1: x1 + dx, y1: y1 + dy, thickness: g, color: l.color, dash });
    };
    if l.style == BorderStyle::Double {
        put(-l.thickness, l.thickness);
        put(l.thickness, l.thickness);
    } else {
        put(0., l.thickness);
    }
}

/// Height or width a border takes.
fn border_width(l: &Option<Side>) -> f32 {
    l.map_or(0., |l| if l.style == BorderStyle::Double { 3. * l.thickness } else { l.thickness })
}

impl Engine<'_> {
    fn widths(&mut self, t: &Table, disp: f32) -> Vec<f32> {
        let n = t
            .rows
            .iter()
            .map(|f| f.before + f.cells.iter().map(|c| c.columns).sum::<usize>())
            .max()
            .unwrap_or(1)
            .clamp(1, 1000);
        let mut v = t.grid.clone();
        v.resize(n.max(v.len()), 0.);
        v.truncate(n);
        if v.iter().any(|w| *w < 1.) {
            // No usable grid: the cell widths are used.
            let mut p = vec![0f32; n];
            for f in &t.rows {
                let mut c = f.before;
                for k in &f.cells {
                    // Columns beyond the 1000 laid out have no width of their own.
                    if let (1, Some(w), Some(x)) = (k.columns, k.width, p.get_mut(c)) {
                        *x = x.max(w);
                    }
                    c += k.columns;
                }
            }
            for (a, b) in v.iter_mut().zip(p) {
                if *a < 1. {
                    *a = b;
                }
            }
            let in_use: f32 = v.iter().sum();
            let missing = v.iter().filter(|w| **w < 1.).count();
            if missing > 0 {
                let w = ((disp - in_use) / missing as f32).max(20.);
                v.iter_mut().filter(|w| **w < 1.).for_each(|x| *x = w);
            }
        }
        let sum: f32 = v.iter().sum();
        let wants = match t.width {
            TableWidth::Auto => sum,
            TableWidth::Points(p) if t.fixed_layout || (p - sum).abs() > sum * 0.02 => p,
            TableWidth::Points(_) => sum,
            TableWidth::Fraction(k) => disp * k,
        };
        // A table that goes far off the page is shrunk so it can be read whole.
        let wants = if wants > disp * 1.35 { disp } else { wants };
        let k = if sum > 0. { wants / sum } else { 1. };
        v.iter_mut().for_each(|w| *w *= k);
        v
    }

    pub(crate) fn measure_table(&mut self, t: &Table, disp: f32) -> LaidTable {
        let an = self.widths(t, disp);
        let total: f32 = an.iter().sum();
        let x = match t.align {
            Align::Center => (disp - total) / 2.,
            Align::Right => disp - total,
            _ => t.indent,
        };
        // Right to left (`w:bidiVisual`): the first column on the right, and the start is the right.
        let rtl = t.rows.first().is_some_and(|f| f.rtl);
        let x = if rtl { disp - total - x } else { x };
        let mut rows: Vec<LaidRow> = vec![];
        // The rules between rows take their place: the widest above each row, and the last one below.
        let shown: Vec<&Row> = t.rows.iter().filter(|f| self.doc.show_changes || !f.deleted).collect();
        let rule = |f: Option<&&Row>, k: usize| f.map_or(0., |f| f.cells.iter().map(|c| border_width(&c.borders[k])).fold(0f32, f32::max));
        for (r, f) in shown.iter().enumerate() {
            let above = rule(Some(f), 0).max(r.checked_sub(1).map_or(0., |r| rule(shown.get(r), 2)));
            let below = if r + 1 == shown.len() { rule(Some(f), 2) } else { 0. };
            let mut c = f.before;
            let mut cx: f32 = an.iter().take(c).sum();
            let mut m = LaidRow { height: f.height, exact: f.exact && f.height > 0., header: f.header, cant_split: f.cant_split, cells: vec![] };
            for k in &f.cells {
                let margin = [k.margin[0] + above, k.margin[1], k.margin[2] + below, k.margin[3]];
                let w: f32 = an.iter().skip(c).take(k.columns).sum();
                let pieces = if k.union == UnionV::Continue || k.turn != 0 {
                    vec![]
                } else {
                    self.in_cell = true;
                    self.stack_up(&k.blocks, (w - k.margin[1] - k.margin[3]).max(4.))
                };
                let height = pieces.iter().map(|p| p.height).sum::<f32>() + margin[0] + margin[2];
                if !m.exact && k.union == UnionV::No {
                    m.height = m.height.max(height);
                }
                m.cells.push(LaidCell {
                    x: cx,
                    w,
                    pieces,
                    height,
                    background: k.background,
                    borders: k.borders,
                    margin,
                    vertical: k.vertical,
                    union: k.union,
                    spans: 1,
                });
                cx += w;
                c += k.columns;
            }
            for (j, k) in f.cells.iter().enumerate().filter(|(_, k)| k.turn != 0 && k.union != UnionV::Continue) {
                // As long as the rows it spans, if they say it; if not, as its longest line.
                let x = m.cells[j].x;
                let below = shown[r + 1..].iter().take_while(|f| k.union == UnionV::Start && continues(f, &an, x)).map(|f| f.height).sum::<f32>();
                let c = &mut m.cells[j];
                let room = m.height + below - c.margin[0] - c.margin[2];
                let across = (c.w - k.margin[1] - k.margin[3]).max(4.);
                let p = self.turned_cell(k, room, (f.height + below > 0., f.height > 0. && f.exact), across);
                c.height = p.height + c.margin[0] + c.margin[2];
                (c.pieces, c.vertical) = (vec![p], Vertical::Top);
                if !m.exact && k.union == UnionV::No {
                    m.height = m.height.max(c.height);
                }
            }
            if !m.exact {
                m.height = m.height.max(2.);
            }
            if f.rtl {
                for c in &mut m.cells {
                    c.x = total - c.x - c.w;
                    c.borders.swap(1, 3);
                    c.margin.swap(1, 3);
                }
            }
            rows.push(m);
        }
        // Vertical merges: how many rows they span and whether their text forces the last one to grow.
        for i in 0..rows.len() {
            for j in 0..rows[i].cells.len() {
                let k = &rows[i].cells[j];
                if k.union != UnionV::Start {
                    continue;
                }
                let (x, height) = (k.x, k.height);
                let mut end = i + 1;
                while end < rows.len() && rows[end].cells.iter().any(|q| q.union == UnionV::Continue && (q.x - x).abs() < 0.5) {
                    end += 1;
                }
                let any: f32 = rows[i..end].iter().map(|f| f.height).sum();
                if height > any && !rows[end - 1].exact {
                    rows[end - 1].height += height - any;
                }
                let (background, ab) = (rows[i].cells[j].background, rows[end - 1].cells.iter().find(|q| (q.x - x).abs() < 0.5).map(|q| q.borders[2]));
                for (n, f) in rows[i + 1..end].iter_mut().enumerate() {
                    if let Some(q) = f.cells.iter_mut().find(|q| (q.x - x).abs() < 0.5) {
                        q.background = q.background.or(background);
                        q.borders[0] = None;
                        if i + 1 + n + 1 < end {
                            q.borders[2] = None;
                        }
                    }
                }
                let q = &mut rows[i].cells[j];
                q.spans = end - i;
                if end > i + 1 {
                    q.borders[2] = None;
                    let _ = ab;
                }
            }
        }
        let borders = std::iter::once(0.).chain(an.iter().scan(0., |a, w| {
            *a += w;
            Some(*a)
        })).collect();
        let p = t.rows.first().and_then(|f| f.cells.first()).and_then(|c| c.blocks.first()).map_or(0, |b| if let Block::Paragraph(p) = b { p.id } else { 0 });
        LaidTable { x, rows, borders, p, rtl: t.rows.first().is_some_and(|f| f.rtl) }
    }

    /// The text of a cell turned a quarter, `across` wide and at least `room` high, which the
    /// document may have said, and be exact.
    fn turned_cell(&mut self, k: &Cell, room: f32, (said, exact): (bool, bool), across: f32) -> Piece {
        self.in_cell = true;
        let mut length = room.max(4.);
        // One inside another does not measure: each level would double the work.
        let nested = std::mem::replace(&mut self.in_turned, true);
        if nested && !said {
            length = LONGEST / 4.;
        } else if !exact && !nested {
            // At least its longest word; if nothing says the height, its longest line.
            let v = self.stack_up(&k.blocks, LONGEST);
            let texts = v.iter().map(|p| &p.d.texts);
            let least = if said { texts.flatten().map(|t| t.w).fold(0f32, f32::max) } else { texts.map(|t| line_length(t)).fold(0f32, f32::max) + 0.5 };
            length = length.max(least.min(LONGEST));
        }
        self.in_cell = true;
        let v = self.stack_up(&k.blocks, length);
        self.in_turned = nested;
        let total: f32 = v.iter().map(|p| p.height).sum();
        let free = (across - total).max(0.);
        let mut y = match k.vertical {
            Vertical::Top => 0.,
            Vertical::Center => free / 2.,
            Vertical::Bottom => free,
        };
        let mut o = Piece::default();
        o.height = length;
        for p in v {
            o.notes.extend(p.notes);
            o.d.put(p.d, 0., y);
            y += p.height;
        }
        o.d = o.d.turned(k.turn, length, across);
        o
    }

    /// Splits the content of the vertical merges that start at row `i`: what does not fit in
    /// `stub` moves to the first row of the next page.
    pub(crate) fn split_merges(t: &mut LaidTable, i: usize, stub: f32) {
        for j in 0..t.rows[i].cells.len() {
            let (x, spans, height) = (t.rows[i].cells[j].x, t.rows[i].cells[j].spans, t.rows[i].cells[j].height);
            if spans < 2 || t.rows[i].exact {
                continue;
            }
            let end = (i + spans).min(t.rows.len());
            let mut n = i;
            let mut any = 0f32;
            while n < end && (n == i || any + t.rows[n].height <= stub + 0.1) {
                any += t.rows[n].height;
                n += 1;
            }
            let Some(k) = t.rows.get(n).filter(|_| n < end).and_then(|f| f.cells.iter().position(|q| (q.x - x).abs() < 0.5)) else { continue };
            let c = &mut t.rows[i].cells[j];
            c.spans = n - i;
            if height <= any + 0.1 {
                continue;
            }
            let m = c.margin[0] + c.margin[2];
            let mut in_use = m;
            let mut fit = 0;
            while fit < c.pieces.len() && in_use + c.pieces[fit].height <= any + 0.1 {
                in_use += c.pieces[fit].height;
                fit += 1;
            }
            let queue = c.pieces.split_off(fit);
            (c.height, c.vertical) = (in_use, Vertical::Top);
            let margin = c.margin;
            let height = queue.iter().map(|p| p.height).sum::<f32>() + m;
            let q = &mut t.rows[n].cells[k];
            (q.pieces, q.height, q.margin, q.vertical) = (queue, height, margin, Vertical::Top);
            (q.union, q.spans) = (UnionV::Start, end - n);
            Self::grow(t, n, k);
        }
    }
    pub(crate) fn fit_merges(t: &mut LaidTable, i: usize) {
        for j in 0..t.rows[i].cells.len() {
            if t.rows[i].cells[j].spans > 1 {
                Self::grow(t, i, j);
            }
        }
    }
    /// The last row of a merge grows if its content does not fit.
    fn grow(t: &mut LaidTable, i: usize, j: usize) {
        let c = &t.rows[i].cells[j];
        let end = (i + c.spans).min(t.rows.len());
        let is_missing = c.height - t.rows[i..end].iter().map(|f| f.height).sum::<f32>();
        if is_missing > 0. && !t.rows[end - 1].exact {
            t.rows[end - 1].height += is_missing;
        }
    }

    /// Draws row `i`. Borders go separately so they end up above the shading.
    pub(crate) fn paint_row(&mut self, t: &mut LaidTable, i: usize, d: &mut DrawList, borders: &mut Vec<Command>, notes: &mut Vec<usize>, y: f32, repeat: bool) {
        let heights: Vec<f32> = t.rows[i..].iter().take(1000).map(|f| f.height).collect();
        let f = &mut t.rows[i];
        let h = f.height;
        for c in &mut f.cells {
            let x = t.x + c.x;
            // A merge down takes the shading of its first cell, over all its rows.
            if let Some(color) = c.background.filter(|_| c.union != UnionV::Continue) {
                let h = if c.spans > 1 { heights.iter().take(c.spans).sum() } else { h };
                d.cmds.push(Command::Rect { x, y, w: c.w, h, color });
            }
            side(borders, &c.borders[0], x, y, x + c.w, y);
            side(borders, &c.borders[2], x, y + h, x + c.w, y + h);
            side(borders, &c.borders[3], x, y, x, y + h);
            side(borders, &c.borders[1], x + c.w, y, x + c.w, y + h);
            let total: f32 = heights.iter().take(c.spans).sum();
            let free = (total - c.height).max(0.);
            let mut cy = y + c.margin[0]
                + match c.vertical {
                    Vertical::Top => 0.,
                    Vertical::Center => free / 2.,
                    Vertical::Bottom => free,
                };
            if f.exact {
                d.cmds.push(Command::Clip { x, y, w: c.w, h });
            }
            let pieces = if repeat { c.pieces.clone() } else { std::mem::take(&mut c.pieces) };
            for p in pieces {
                notes.extend(&p.notes);
                let a = p.height;
                d.put(p.d, x + c.margin[3], cy);
                cy += a;
            }
            if f.exact {
                d.cmds.push(Command::EndClip);
            }
        }
    }

    /// Separates what fits in `stub`. The original row keeps the rest. `None` if nothing fits.
    pub(crate) fn split_row(f: &mut LaidRow, stub: f32, forced: bool) -> Option<LaidRow> {
        // With a merge that continues further down, it is only split if there is no other way.
        let joins = f.cells.iter().any(|c| c.spans > 1 && !c.pieces.is_empty());
        if f.exact || (f.cant_split || joins) && !forced {
            return None;
        }
        let mut fits = vec![];
        for c in &f.cells {
            let mut h = c.margin[0] + c.margin[2];
            let mut n = 0;
            for p in &c.pieces {
                if h + p.height > stub && !(forced && n == 0) {
                    break;
                }
                h += p.height;
                n += 1;
            }
            if n == 0 && !c.pieces.is_empty() {
                return None;
            }
            fits.push((n, h));
        }
        if fits.iter().zip(&f.cells).all(|(k, c)| k.0 == c.pieces.len()) {
            return None;
        }
        let height = fits.iter().map(|k| k.1).fold(0f32, f32::max).min(stub.max(1.));
        let mut part = LaidRow { height, exact: false, header: false, cant_split: false, cells: vec![] };
        let mut rest = 0f32;
        for (c, (n, _)) in f.cells.iter_mut().zip(fits) {
            let queue = c.pieces.split_off(n);
            let pieces = std::mem::replace(&mut c.pieces, queue);
            let m = c.margin[0] + c.margin[2];
            part.cells.push(LaidCell {
                x: c.x,
                w: c.w,
                height: pieces.iter().map(|p| p.height).sum::<f32>() + m,
                pieces,
                background: c.background,
                borders: [c.borders[0], c.borders[1], c.borders[2].or(c.borders[0]), c.borders[3]],
                margin: c.margin,
                vertical: Vertical::Top,
                union: c.union,
                spans: 1,
            });
            c.height = c.pieces.iter().map(|p| p.height).sum::<f32>() + m;
            c.vertical = Vertical::Top;
            c.borders[0] = c.borders[0].or(c.borders[2]);
            // What remains of a merge also gets the following rows.
            if c.spans == 1 {
                rest = rest.max(c.height);
            }
        }
        f.height = rest.max(2.);
        Some(part)
    }
}
