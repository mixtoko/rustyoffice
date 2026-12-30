//! What a single click or key does to the cells in other spreadsheets: merging without centring or
//! row by row, the indent one step more or less, everything out of the cells at once, and what typing
//! a text with several lines or an address brings with it.
use crate::edit::{Content, Editor, R};
use crate::eval::Value;
use crate::merging::{at_stake, Keep, MAX_TEXT};
use crate::sheet_extras::Clear;
use crate::{Kind, Range, Restyle, Sheet, Workbook};
use std::collections::HashMap;

/// Rows merged one by one at most: more would leave a file that takes long to open.
const MOST_ROWS: u32 = 10_000;
/// The largest indent of a cell in Excel.
const MOST_INDENT: u32 = 250;

/// The pieces of `r` that `across` makes of it: each row, or all of it.
pub fn pieces(r: Range, across: bool) -> impl Iterator<Item = Range> {
    let n = if across { r.f1 - r.f0 + 1 } else { 1 };
    (0..n).map(move |k| if across { Range { f0: r.f0 + k, f1: r.f0 + k, ..r } } else { r })
}
/// Cells that would lose what they have if `r` were merged, whole or row by row. It stops counting
/// at the first piece that has some.
pub fn would_lose(l: &Workbook, h: &Sheet, r: Range, across: bool) -> bool {
    if across {
        let last = h.used.0.max(1) - 1;
        if r.f0 > last {
            return false;
        }
        return pieces(Range { f1: r.f1.min(last), ..r }, true).take(MOST_ROWS as usize).any(|p| at_stake(l, h, p) > 0);
    }
    at_stake(l, h, r) > 0
}
/// The address in a text, if it is all of it: what a cell with it leads to.
pub fn address(t: &str) -> Option<String> {
    let t = t.trim();
    if t.len() > 2000 || t.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let low = t.get(..8).unwrap_or(t).to_ascii_lowercase();
    let host = |s: &str| s.split(['/', '?', '#']).next().is_some_and(|h| h.contains('.') && !h.starts_with('.') && !h.ends_with('.') && !h.contains(".."));
    let ok = if let Some(p) = ["https://", "http://", "ftp://"].iter().find(|p| low.starts_with(**p)) {
        t.len() > p.len()
    } else if low.starts_with("mailto:") {
        t[7..].contains('@')
    } else if low.starts_with("www.") {
        host(&t[4..])
    } else {
        let mail = |c: char| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '+');
        t.split_once('@').is_some_and(|(a, b)| !a.is_empty() && a.chars().all(mail) && !a.starts_with('.') && host(b) && b.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-')))
    };
    ok.then(|| crate::links::is_valid_target(t).ok()).flatten()
}

impl Editor {
    /// Merges the cells of the range, or those of each of its rows, without changing how they are aligned.
    pub fn merge_plain(&mut self, l: &mut Workbook, i: usize, r: Range, across: bool, keep: Keep) -> R<()> {
        if across && r.c0 == r.c1 {
            return Err("Selecciona varias columnas para combinar cada fila".into());
        }
        if across && r.f1 - r.f0 >= MOST_ROWS {
            return Err("Son demasiadas filas de una vez".into());
        }
        if (r.f0, r.c0) == (r.f1, r.c1) {
            return Err("Selecciona varias celdas para combinarlas".into());
        }
        self.may_merge(&l.sheets[i], r)?;
        self.joined(l, |e, l| {
            // What there was merged inside gives way.
            if l.sheets[i].merged.iter().any(|m| crate::areas::inside(*m, r)) {
                e.put_merged_as_tall(l, i, r, vec![])?;
            }
            let h = l.sheets[i].clone();
            let (mut change, mut moves) = (vec![], Vec::<Range>::new());
            for p in pieces(r, across) {
                let mut full = h.in_range(p).filter(|(_, c)| c.kind != Kind::Blank || c.formula).map(|(f, c)| (f, c.col as u32)).peekable();
                let Some(&first) = full.peek() else { continue };
                let corner = (p.f0, p.c0);
                let mut text = String::new();
                let mut n = 0;
                let joined = keep == Keep::Joined;
                for (f, c) in full {
                    n += 1;
                    if joined && text.len() <= 4 * MAX_TEXT {
                        let x = l.visible(&h, f, c);
                        if !text.is_empty() && !x.is_empty() {
                            text.push(' ');
                        }
                        text.push_str(&x);
                    }
                    if (f, c) != first {
                        change.push((f, c, Some(Content::empty()), None));
                    }
                }
                if joined && n > 1 {
                    change.retain(|x| (x.0, x.1) != corner);
                    if first != corner {
                        change.push((first.0, first.1, Some(Content::empty()), None));
                    }
                    let text: String = text.chars().take(MAX_TEXT).collect();
                    change.push((corner.0, corner.1, Some(Content::from_value(Value::Txt(text))), None));
                } else if first != corner {
                    // Those of the same column in rows that follow one another go together.
                    match moves.last_mut().filter(|m| across && m.f1 + 1 == first.0 && m.c0 == first.1) {
                        Some(m) => m.f1 = first.0,
                        None => moves.push(Range::single(first.0, first.1)),
                    }
                }
            }
            if !change.is_empty() {
                e.change(l, i, change, r)?;
            }
            for m in moves {
                // Moved, so the formulas that use it follow it.
                let what = Editor::copy(l, i, m, String::new(), true);
                e.paste(l, i, Range::single(if across { m.f0 } else { r.f0 }, r.c0), &what, false)?;
            }
            e.put_merged(l, i, r, pieces(r, across).collect())
        })
    }
    /// Unmerges what is merged in the ranges. Returns how many there were.
    pub fn unmerge(&mut self, l: &mut Workbook, i: usize, v: &[Range]) -> R<usize> {
        let count = |l: &Workbook, r: &Range| l.sheets[i].merged.iter().filter(|m| crate::areas::inside(**m, *r)).count();
        self.joined(l, |e, l| {
            let mut n = 0;
            for r in v {
                let k = count(l, r);
                if k > 0 {
                    e.merge(l, i, *r)?;
                }
                n += k;
            }
            Ok(n)
        })
    }
    /// Each cell gets its own indent plus `by`.
    pub fn indent_by(&mut self, l: &mut Workbook, i: usize, v: &[Range], by: i32) -> R<()> {
        let (h, styles) = (l.sheets[i].clone(), l.styles.clone());
        self.style_many(l, i, v, &|_, f, c| {
            let n = styles.style(h.style(f, c)).indent;
            vec![Restyle::Indent(n.saturating_add_signed(by).min(MOST_INDENT))]
        })
    }
    /// Contents, formats, notes and links out of the cells, in one step, and what was merged comes apart.
    pub fn clear_all(&mut self, l: &mut Workbook, i: usize, v: &[Range]) -> R<()> {
        self.joined(l, |e, l| {
            e.clear_links(l, i, v)?;
            e.unmerge(l, i, v)?;
            e.clear(l, i, v, Clear { texts: true, numbers: true, dates: true, formulas: true, notes: true, formats: true })
        })
    }
    pub fn clear_notes(&mut self, l: &mut Workbook, i: usize, v: &[Range]) -> R<()> {
        self.clear(l, i, v, Clear { texts: false, numbers: false, dates: false, formulas: false, notes: true, formats: false })
    }
    /// The cells keep their text, without its link nor how a link looks. Returns how many there were.
    pub fn clear_links(&mut self, l: &mut Workbook, i: usize, v: &[Range]) -> R<usize> {
        let had: Vec<Range> = l.sheets[i].links.iter().flat_map(|k| v.iter().filter_map(|r| crate::areas::intersect(k.range, *r))).collect();
        if had.is_empty() {
            return Ok(0);
        }
        crate::protection::allowed(&l.sheets[i], crate::protection::Permission::InsertHyperlinks)?;
        let had = crate::areas::disjoint(&had);
        self.joined(l, |e, l| {
            let focus = had[0];
            e.whole(l, (i, focus), |s, l| s.put_links(l, i, v, vec![]))?;
            if !l.sheets[i].forbids(crate::protection::Permission::FormatCells) {
                e.style_many(l, i, &had, &|_, _, _| vec![Restyle::Color(None), Restyle::Underline(false)])?;
            }
            Ok(had.len())
        })
    }
    /// The texts that say a number, a date or a percentage become what they say, as if they were typed
    /// again: with them as texts nothing adds them up. Returns how many there were.
    pub fn texts_to_numbers(&mut self, l: &mut Workbook, i: usize, v: &[Range]) -> R<usize> {
        if self.is_csv() {
            return Ok(0);
        }
        let h = l.sheets[i].clone();
        let mut change = vec![];
        // The style of each one without the format of the texts.
        let mut plain: HashMap<u16, u16> = HashMap::new();
        for r in crate::areas::disjoint(v) {
            for (f, x) in h.in_range(r) {
                if x.formula || !matches!(x.kind, Kind::SharedStr | Kind::Inline) || h.array(f, x.col as u32).is_some() {
                    continue;
                }
                let t = l.raw(&h, x).to_string();
                let t = t.trim();
                // Nothing longer is a number; and what is typed as a formula goes on as a text.
                if t.is_empty() || t.len() > 60 || t.starts_with('=') || !t.bytes().any(|b| b.is_ascii_digit()) {
                    continue;
                }
                let own = h.style(f, x.col as u32);
                let style = match plain.get(&own) {
                    Some(s) => *s,
                    None => {
                        let s = if l.styles.format(own).is_text() { self.derive(l, own, &Restyle::Format("General".into()))? } else { own };
                        plain.insert(own, s);
                        s
                    }
                };
                let (said, code) = self.read_as(l, i, (f, x.col as u32), style, t)?;
                if !matches!(said.value, Value::Num(_)) {
                    continue;
                }
                let style = match code {
                    Some(k) => self.derive(l, style, &Restyle::Format(k.into()))?,
                    None => style,
                };
                change.push((f, x.col as u32, Some(said), (style != own).then_some(style)));
            }
        }
        let n = change.len();
        if let Some(focus) = v.first().filter(|_| n > 0) {
            self.change(l, i, change, *focus)?;
        }
        Ok(n)
    }
    /// Writes in a cell what was typed. A text with several lines is seen in several lines.
    pub fn write_typed(&mut self, l: &mut Workbook, i: usize, (f, c): (u32, u32), t: String) -> R<()> {
        let lines = t.contains('\n') && !t.starts_with('=') && !self.is_csv();
        let h = &l.sheets[i];
        if !lines || l.styles.style(h.style(f, c)).wrap_text || h.forbids(crate::protection::Permission::FormatCells) {
            return self.write(l, i, vec![(f, c, t)]);
        }
        self.joined(l, |e, l| {
            // First, so that the row grows with what is written.
            e.style(l, i, Range::single(f, c), &|_, _| vec![Restyle::Fit(true)])?;
            e.write(l, i, vec![(f, c, t)])
        })
    }
}

#[cfg(test)]
#[path = "quick_tests.rs"]
mod tests;
