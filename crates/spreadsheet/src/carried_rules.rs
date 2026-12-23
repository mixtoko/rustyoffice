//! Conditional formats and validations go with the cells that are copied, filled or put in, as
//! their other formats do. In the same sheet the rule takes in the new cells; in another one it
//! gets a copy.
use crate::areas::{inside, intersect, subtract};
use crate::conditional::CfRule;
use crate::edit::{Clipboard, Editor, R};
use crate::functions::shift;
use crate::rules::{NewRule, RuleSource};
use crate::validation::Validation;
use crate::{Range, Sheet, Workbook, MAX_COLS, MAX_ROWS};

/// Pieces of one rule, or of one change of cells: beyond that the rules are left as they are.
const MAX_PIECES: usize = 300;

/// Cells that get what others have: `from` is repeated all over `to`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spread {
    pub from: Range,
    pub to: Range,
    pub transpose: bool,
}
/// The first cell of a rule, where its formulas are seen from.
pub(crate) fn corner(v: &[Range]) -> (u32, u32) {
    (v.iter().map(|r| r.f0).min().unwrap_or(0), v.iter().map(|r| r.c0).min().unwrap_or(0))
}
/// The same cells in fewer ranges, where two of them make one.
fn joined(mut v: Vec<Range>) -> Vec<Range> {
    let one = |a: &Range, b: &Range| {
        if inside(*b, *a) || inside(*a, *b) {
            return Some(if inside(*b, *a) { *a } else { *b });
        }
        let touch = |a0: u32, a1: u32, b0: u32, b1: u32| b0 <= a1.saturating_add(1) && a0 <= b1.saturating_add(1);
        let whole = Range { f0: a.f0.min(b.f0), c0: a.c0.min(b.c0), f1: a.f1.max(b.f1), c1: a.c1.max(b.c1) };
        ((a.c0, a.c1) == (b.c0, b.c1) && touch(a.f0, a.f1, b.f0, b.f1) || (a.f0, a.f1) == (b.f0, b.f1) && touch(a.c0, a.c1, b.c0, b.c1)).then_some(whole)
    };
    let mut i = 0;
    while i < v.len() {
        match (i + 1..v.len()).find_map(|j| Some((j, one(&v[i], &v[j])?))) {
            Some((j, r)) => {
                v[i] = r;
                v.remove(j);
                i = 0;
            }
            None => i += 1,
        }
    }
    v
}
impl Spread {
    /// Where the cells of `r` get to. `None` if they are too many pieces.
    fn land(&self, r: Range) -> Option<Vec<Range>> {
        let Some(x) = intersect(r, self.from) else { return Some(vec![]) };
        let (o, t) = (self.from, self.to);
        let mut x = Range { f0: x.f0 - o.f0, f1: x.f1 - o.f0, c0: x.c0 - o.c0, c1: x.c1 - o.c0 };
        let (mut rows, mut cols) = (o.f1 - o.f0 + 1, o.c1 - o.c0 + 1);
        if self.transpose {
            x = Range { f0: x.c0, f1: x.c1, c0: x.f0, c1: x.f1 };
            (rows, cols) = (cols, rows);
        }
        // Along each side: all of it, or a piece of each repetition.
        let side = |a: u32, b: u32, n: u32, t0: u32, t1: u32| -> Option<Vec<(u32, u32)>> {
            if a == 0 && b + 1 == n {
                return Some(vec![(t0, t1)]);
            }
            let v: Vec<_> = (t0..=t1).step_by(n as usize).take(MAX_PIECES + 1).map(|k| (k + a, k.saturating_add(b).min(t1))).filter(|x| x.0 <= t1).collect();
            (v.len() <= MAX_PIECES).then_some(v)
        };
        let (rows, cols) = (side(x.f0, x.f1, rows, t.f0, t.f1)?, side(x.c0, x.c1, cols, t.c0, t.c1)?);
        (rows.len() * cols.len() <= MAX_PIECES).then(|| rows.iter().flat_map(|f| cols.iter().map(move |c| Range { f0: f.0, f1: f.1, c0: c.0, c1: c.1 })).collect())
    }
}
/// What a rule covers when it leaves the cells of `cleared` and takes those of `gets`.
/// `None` if it is the same as before.
fn covers(old: &[Range], cleared: &[Range], gets: &[Range]) -> Option<Vec<Range>> {
    let rest = |v: &[Range], w: &[Range]| w.iter().fold(v.to_vec(), |v, x| v.into_iter().flat_map(|r| subtract(r, *x)).collect());
    let lost = cleared.iter().flat_map(|t| old.iter().filter_map(|r| intersect(*r, *t))).collect::<Vec<_>>();
    if rest(gets, old).is_empty() && rest(&lost, gets).is_empty() {
        return None;
    }
    // Its ranges are cut only where they have to.
    let mut v = rest(old, &rest(cleared, gets));
    v.extend(rest(gets, &v));
    Some(joined(v))
}

/// The new list of rules of a sheet, or nothing if it stays the same.
type Formats = Option<Vec<NewRule>>;
type Accepts = Option<Vec<Validation>>;

/// How far the first cell of a range is from that of another.
fn apart(from: &[Range], to: &[Range]) -> (i64, i64) {
    let (a, z) = (corner(from), corner(to));
    (z.0 as i64 - a.0 as i64, z.1 as i64 - a.1 as i64)
}
/// What a rule says when its cells are others.
fn seen(v: &Validation, to: Vec<Range>) -> Validation {
    let (df, dc) = apart(&v.ranges, &to);
    Validation { f1: shift(&v.f1, df, dc), f2: shift(&v.f2, df, dc), order: v.order.filter(|_| (df, dc) == (0, 0)), ranges: to, ..v.clone() }
}
fn same_rule(a: &CfRule, b: &CfRule) -> bool {
    let (df, dc) = apart(&a.ranges, &b.ranges);
    a.dxf == b.dxf && a.def.kind == b.def.kind && a.def.seen_from(df, dc) == b.def
}
fn same_validation(a: &Validation, b: &Validation) -> bool {
    a.class == b.class && Validation { order: b.order, ..seen(a, b.ranges.clone()) } == *b
}

/// `brings`: what the cells get, and where. A rule that the sheet already has takes in more cells.
fn formats(l: &Workbook, i: usize, cleared: &[Range], brings: &[(CfRule, Vec<Range>)]) -> Formats {
    let mut list: Vec<NewRule> = vec![];
    let mut changed = false;
    let mut placed = vec![false; brings.len()];
    for r in &l.sheets[i].conditional {
        let own = brings.iter().enumerate().position(|(k, b)| !placed[k] && same_rule(&b.0, r));
        own.inspect(|k| placed[*k] = true);
        match covers(&r.ranges, cleared, own.map_or(&[], |k| &brings[k].1)) {
            Some(v) => {
                changed = true;
                if !v.is_empty() {
                    list.push(NewRule { ranges: v, source: RuleSource::Moved(r.order) });
                }
            }
            None => list.push(NewRule { ranges: r.ranges.clone(), source: RuleSource::Equals(r.order) }),
        }
    }
    for ((r, to), _) in brings.iter().zip(&placed).filter(|(b, placed)| !**placed && !b.1.is_empty() && b.0.is_known()) {
        let (df, dc) = apart(&r.ranges, to);
        changed = true;
        let mut def = r.def.seen_from(df, dc);
        // One about texts that only has its formula.
        if def.text.is_empty() && !def.formulas.is_empty() && matches!(def.kind.as_str(), "containsText" | "notContainsText" | "beginsWith" | "endsWith") {
            def.kind = "expression".into();
        }
        list.push(NewRule { ranges: joined(to.clone()), source: RuleSource::Like(Box::new(def), r.dxf) });
    }
    (changed && list.iter().all(|r| r.ranges.len() <= MAX_PIECES)).then_some(list)
}
fn accepts(l: &Workbook, i: usize, cleared: &[Range], brings: &[(Validation, Vec<Range>)]) -> Accepts {
    let mut list = vec![];
    let mut changed = false;
    let mut placed = vec![false; brings.len()];
    for v in &l.sheets[i].validations {
        let own = brings.iter().enumerate().position(|(k, b)| !placed[k] && same_validation(&b.0, v));
        own.inspect(|k| placed[*k] = true);
        match covers(&v.ranges, cleared, own.map_or(&[], |k| &brings[k].1)) {
            Some(to) => {
                changed = true;
                if !to.is_empty() {
                    list.push(seen(v, to));
                }
            }
            None => list.push(v.clone()),
        }
    }
    for ((v, to), _) in brings.iter().zip(&placed).filter(|(b, placed)| !**placed && !b.1.is_empty()) {
        changed = true;
        list.push(Validation { order: None, ..seen(v, joined(to.clone())) });
    }
    (changed && list.iter().all(|v| v.ranges.len() <= MAX_PIECES)).then_some(list)
}

/// The rules that some cells have, as their formats and what they accept.
#[derive(Clone, Default, Debug)]
pub struct CellRules {
    formats: Vec<CfRule>,
    accepts: Vec<Validation>,
}
impl CellRules {
    pub(crate) fn of(h: &Sheet, r: Range) -> CellRules {
        let near = |v: &[Range]| v.iter().any(|x| intersect(*x, r).is_some());
        CellRules { formats: h.conditional.iter().filter(|c| near(&c.ranges)).cloned().collect(), accepts: h.validations.iter().filter(|v| near(&v.ranges)).cloned().collect() }
    }
    /// The same as if each piece of the sheet was in the place where it was copied to.
    pub(crate) fn gathered(h: &Sheet, v: &[Spread]) -> CellRules {
        let land = |r: &[Range]| land_all(v, r).filter(|v| !v.is_empty()).map(joined);
        CellRules {
            formats: h.conditional.iter().filter_map(|c| {
                let to = land(&c.ranges)?;
                let (df, dc) = apart(&c.ranges, &to);
                let mut c = c.clone();
                (c.def, c.ranges) = (c.def.seen_from(df, dc), to);
                Some(c)
            }).collect(),
            accepts: h.validations.iter().filter_map(|x| Some(seen(x, land(&x.ranges)?))).collect(),
        }
    }
    pub(crate) fn only_formats(self) -> CellRules {
        CellRules { accepts: vec![], ..self }
    }
}
fn land_all(v: &[Spread], r: &[Range]) -> Option<Vec<Range>> {
    let mut o = vec![];
    for (s, r) in v.iter().flat_map(|s| r.iter().map(move |r| (s, r))) {
        o.extend(s.land(*r)?);
        if o.len() > MAX_PIECES {
            return None;
        }
    }
    Some(o)
}
/// What changes of the rules of a sheet when some cells get what others have.
#[derive(Default)]
pub(crate) struct Carried {
    formats: Formats,
    accepts: Accepts,
}
impl Carried {
    pub(crate) fn is_empty(&self) -> bool {
        self.formats.is_none() && self.accepts.is_none()
    }
    pub(crate) fn only_formats(self) -> Carried {
        Carried { accepts: None, ..self }
    }
}

impl Editor {
    /// Pasting: the cells take the rules of what was copied, and leave the ones they had.
    pub(crate) fn pasted_rules(&self, l: &Workbook, i: usize, what: &Clipboard, dest: Range, transpose: bool) -> Carried {
        let o = what.range;
        // Whole columns and rows are pasted as far as they are used.
        let (rows, cols) = if transpose { (dest.c1 - dest.c0, dest.f1 - dest.f0) } else { (dest.f1 - dest.f0, dest.c1 - dest.c0) };
        let from = Range { f1: if o.f1 - o.f0 == MAX_ROWS - 1 { o.f0 + rows } else { o.f1 }, c1: if o.c1 - o.c0 == MAX_COLS - 1 { o.c0 + cols } else { o.c1 }, ..o };
        self.spread(l, i, &[Spread { from, to: dest, transpose }], &what.carries)
    }
    /// Filling: the same, with the rules that the sheet has now.
    pub(crate) fn filled_rules(&self, l: &Workbook, i: usize, v: &[Spread]) -> Carried {
        let Some(from) = crate::areas::bounds(&v.iter().map(|s| s.from).collect::<Vec<_>>()) else { return Carried::default() };
        self.spread(l, i, v, &CellRules::of(&l.sheets[i], from))
    }
    pub(crate) fn spread(&self, l: &Workbook, i: usize, v: &[Spread], c: &CellRules) -> Carried {
        let h = &l.sheets[i];
        // Nothing to look at in most sheets.
        if self.is_csv() || h.protected || v.len() > MAX_PIECES || c.formats.is_empty() && c.accepts.is_empty() && h.conditional.is_empty() && h.validations.is_empty() {
            return Carried::default();
        }
        let cleared: Vec<Range> = v.iter().map(|s| s.to).collect();
        // Too many pieces: they stay as they are.
        let Some(f) = c.formats.iter().map(|r| Some((r.clone(), land_all(v, &r.ranges)?))).collect::<Option<Vec<_>>>() else { return Carried::default() };
        let Some(a) = c.accepts.iter().map(|r| Some((r.clone(), land_all(v, &r.ranges)?))).collect::<Option<Vec<_>>>() else { return Carried::default() };
        Carried { formats: formats(l, i, &cleared, &f), accepts: accepts(l, i, &cleared, &a) }
    }
    /// The cells of `r` were taken somewhere else.
    pub(crate) fn emptied_rules(&self, l: &Workbook, i: usize, r: Range) -> Carried {
        Carried { formats: formats(l, i, &[r], &[]), accepts: accepts(l, i, &[r], &[]) }
    }
    /// Puts them, without a step of their own.
    pub(crate) fn put_rules(&mut self, l: &mut Workbook, i: usize, c: Carried) -> R<()> {
        self.unrecorded(|s| {
            if let Some(v) = c.formats {
                s.conditional(l, i, v)?;
            }
            c.accepts.map_or(Ok(()), |v| s.set_validations(l, i, v))
        })
    }
    /// [`Editor::change`] of cells of one sheet, with the rules they take, as one step.
    pub(crate) fn change_with_rules(&mut self, l: &mut Workbook, i: usize, v: Vec<crate::cells::Change>, focus: Range, c: Carried) -> R<()> {
        if c.is_empty() {
            return self.change(l, i, v, focus);
        }
        self.whole(l, (i, focus), |s, l| {
            s.change_unrecorded(l, vec![(i, v)])?;
            s.put_rules(l, i, c)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Axis2;
    use crate::rules::{Definition, Format};
    use crate::validation::Class;
    fn r(s: &str) -> Range {
        Range::read(s).unwrap()
    }
    fn list(v: &[Range]) -> String {
        v.iter().map(|r| r.a1()).collect::<Vec<_>>().join(" ")
    }
    /// Two sheets, and in the first a rule in A2:A5, `B2>1`, and a list in C2:C5.
    fn workbook() -> (Workbook, Editor) {
        let mut q = crate::blank::template("Uno");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.add_sheet(&mut l, 0).unwrap();
        e.write(&mut l, 0, (0..6).flat_map(|f| (0..3).map(move |c| (f, c, (f + c).to_string()))).collect()).unwrap();
        let def = Definition { kind: "expression".into(), formulas: vec!["B2>1".into()], ..Default::default() };
        let source = RuleSource::New(def, Some(Format { bold: true, ..Default::default() }));
        e.conditional(&mut l, 0, vec![NewRule { ranges: vec![r("A2:A5")], source }]).unwrap();
        e.validate(&mut l, 0, r("C2:C5"), Some(Validation { class: Class::Own, f1: "D2>0".into(), ..Default::default() })).unwrap();
        (l, e)
    }
    fn has(l: &Workbook, i: usize) -> Vec<String> {
        let h = &l.sheets[i];
        let f = h.conditional.iter().map(|c| format!("{} {}", list(&c.ranges), c.def.formulas[0]));
        f.chain(h.validations.iter().map(|v| format!("{} {}", list(&v.ranges), v.f1))).collect()
    }
    fn paste(l: &mut Workbook, e: &mut Editor, from: &str, i: usize, to: &str, cut: bool) {
        let c = Editor::copy(l, 0, r(from), String::new(), cut);
        e.paste(l, i, r(to), &c, false).unwrap();
    }

    #[test]
    fn rules_go_with_what_is_copied() {
        let (mut l, mut e) = workbook();
        let before = has(&l, 0);
        let steps = e.done.len();
        // Below, on the same rule, and in cells that are before it.
        paste(&mut l, &mut e, "A4:C5", 0, "A8", false);
        assert_eq!(has(&l, 0), ["A2:A5 A8:A9 B2>1", "C2:C5 C8:C9 D2>0"]);
        assert_eq!(e.done.len(), steps + 1);
        e.undo(&mut l, false).unwrap();
        assert_eq!(has(&l, 0), before);
        paste(&mut l, &mut e, "A4:C4", 0, "A3", false);
        assert_eq!(has(&l, 0), before);
        paste(&mut l, &mut e, "A3:C3", 0, "A1", false);
        assert_eq!(has(&l, 0), ["A1:A5 B1>1", "C1:C5 D1>0"]);
        let g = Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(has(&g, 0), has(&l, 0));
        e.undo(&mut l, false).unwrap();
        // Repeated, with cells between that have nothing.
        paste(&mut l, &mut e, "A5:A6", 0, "E1:E4", false);
        assert_eq!(has(&l, 0)[0], "A2:A5 E1 E3 B1>1");
        e.undo(&mut l, false).unwrap();
        // What has no rules takes them away.
        paste(&mut l, &mut e, "B2:B3", 0, "A2", false);
        assert_eq!(has(&l, 0), ["A4:A5 B4>1", "C2:C5 D2>0"]);
        e.undo(&mut l, false).unwrap();
        // Pasted twice, still one rule.
        let c = Editor::copy(&l, 0, r("A3"), String::new(), false);
        e.paste(&mut l, 0, r("A10"), &c, false).unwrap();
        e.paste(&mut l, 0, r("A1"), &c, false).unwrap();
        assert_eq!(has(&l, 0)[0], "A1:A5 A10 B1>1");
        e.undo(&mut l, false).unwrap();
        e.undo(&mut l, false).unwrap();
        // Another sheet, copied and cut.
        paste(&mut l, &mut e, "A2:C3", 1, "B4", false);
        assert_eq!((has(&l, 0), has(&l, 1)), (before.clone(), vec!["B4:B5 C4>1".into(), "D4:D5 E4>0".into()]));
        assert_eq!(l.sheets[1].conditional[0].dxf, l.sheets[0].conditional[0].dxf);
        e.undo(&mut l, false).unwrap();
        paste(&mut l, &mut e, "A2:C3", 1, "B4", true);
        assert_eq!((has(&l, 0), has(&l, 1)), (vec!["A4:A5 B4>1".to_string(), "C4:C5 D4>0".into()], vec!["B4:B5 C4>1".to_string(), "D4:D5 E4>0".into()]));
        e.undo(&mut l, false).unwrap();
        assert_eq!((has(&l, 0), has(&l, 1).len()), (before, 0));
    }
    #[test]
    fn rules_go_with_the_brush_and_loose_ranges() {
        let (mut l, mut e) = workbook();
        let before = has(&l, 0);
        let steps = e.done.len();
        // The brush carries how it looks, not what it accepts.
        let look = crate::cells::Look::of(&l.sheets[0], r("A3:C3"));
        e.paint_format(&mut l, 0, r("A8:C9"), &look).unwrap();
        assert_eq!((has(&l, 0), e.done.len()), (vec!["A2:A5 A8:A9 B2>1".to_string(), "C2:C5 D2>0".into()], steps + 1));
        e.undo(&mut l, false).unwrap();
        assert_eq!(has(&l, 0), before);
        // Rows 1, 3 and 5, together.
        let c = Editor::copy_many(&l, 0, &[r("A1:C1"), r("A3:C3"), r("A5:C5")], String::new()).unwrap();
        e.paste(&mut l, 1, r("A1"), &c, false).unwrap();
        assert_eq!(has(&l, 1), ["A2:A3 B2>1", "C2:C3 D2>0"]);
        e.undo(&mut l, false).unwrap();
        e.paste_special(&mut l, 1, r("A1"), &c, crate::paste::Special { what: crate::paste::Paste::Formats, transpose: true, ..Default::default() }).unwrap();
        assert_eq!(has(&l, 1), ["B1:C1 C1>1"]);
        e.undo(&mut l, false).unwrap();
        // And those that a filter lets see: 1, 2, 4 and 6.
        e.filter_values(&mut l, 0, Some(r("A1:C6"))).unwrap();
        e.filter_column(&mut l, 0, 0, Some(vec!["1".into(), "3".into(), "5".into()])).unwrap();
        let c = Editor::copy(&l, 0, r("A1:C6"), String::new(), false);
        e.paste(&mut l, 1, r("A1"), &c, false).unwrap();
        assert_eq!(has(&l, 1), ["A2:A3 B2>1", "C2:C3 D2>0"]);
    }
    #[test]
    fn rules_go_with_what_is_filled_and_put_in() {
        let (mut l, mut e) = workbook();
        let steps = e.done.len();
        e.fill_in(&mut l, 0, r("A5:C5"), r("A5:C9")).unwrap();
        assert_eq!((has(&l, 0), e.done.len()), (vec!["A2:A9 B2>1".to_string(), "C2:C9 D2>0".into()], steps + 1));
        e.undo(&mut l, false).unwrap();
        e.fill_sides(&mut l, 0, &[r("C5:D5")], crate::cells::Side::Right).unwrap();
        assert_eq!(has(&l, 0)[1], "C2:C5 D5 D2>0");
        e.undo(&mut l, false).unwrap();
        // After the last one, but not just under the titles.
        e.insert_formatted(&mut l, 0, Axis2::Rows, 5, 2).unwrap();
        assert_eq!((has(&l, 0), e.done.len()), (vec!["A2:A7 B2>1".to_string(), "C2:C7 D2>0".into()], steps + 1));
        e.undo(&mut l, false).unwrap();
        e.insert_formatted(&mut l, 0, Axis2::Rows, 1, 1).unwrap();
        assert_eq!(has(&l, 0), ["A3:A6 B3>1", "C3:C6 D3>0"]);
    }
}
