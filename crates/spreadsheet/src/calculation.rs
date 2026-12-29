//! How a workbook is computed: by itself or when asked (F9), and formulas that depend on
//! themselves, which can be repeated until they settle.
use crate::edit::{Editor, R};
use crate::eval::{cell_value, Ctx, Value};
use crate::recalc::{no_result, read_formulas, Read, Graph, Maps, Node, Pos, Snapshot, MAX_WORK};
use crate::dump::insert;
use crate::structure::WORKBOOK;
use crate::{Range, Workbook};
use ooxml::parts::edit;
use ooxml::xml::Node as Xml;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

/// What `calcPr` says.
#[derive(Clone, Debug, PartialEq)]
pub struct Calculation {
    /// Only when it is asked for.
    pub manual: bool,
    /// Circular references are repeated.
    pub iterate: bool,
    /// Times at most, and the change that ends it before.
    pub count: u32,
    pub delta: f64,
}
impl Default for Calculation {
    fn default() -> Self {
        Calculation { manual: false, iterate: false, count: 100, delta: 0.001 }
    }
}
/// The most times a circular reference is repeated, as Excel.
pub const MAX_COUNT: u32 = 32_767;

impl Calculation {
    /// From the root of the workbook part.
    pub fn read(workbook: &Xml) -> Calculation {
        let mut c = Calculation::default();
        let Some(n) = workbook.child("calcPr") else { return c };
        c.manual = n.attr("calcMode") == Some("manual");
        c.iterate = matches!(n.attr("iterate"), Some("1" | "true"));
        if let Some(k) = n.num::<u32>("iterateCount") {
            c.count = k.clamp(1, MAX_COUNT);
        }
        if let Some(d) = n.num::<f64>("iterateDelta").filter(|d| d.is_finite() && *d >= 0.) {
            c.delta = d;
        }
        c
    }
}

/// What is waiting to be computed.
#[derive(Clone, Default, Debug)]
pub(crate) struct Late {
    /// Everything: the cells have moved since it was written down.
    all: bool,
    cells: BTreeSet<Pos>,
}
/// Cells written down; with more, everything is computed.
const MAX_LATE: usize = 1 << 20;
impl Late {
    pub fn add(&mut self, v: impl IntoIterator<Item = Pos>) {
        if !self.all {
            self.cells.extend(v);
            if self.cells.len() > MAX_LATE {
                self.everything();
            }
        }
    }
    pub fn everything(&mut self) {
        (self.all, self.cells) = (true, BTreeSet::new());
    }
    pub fn is_empty(&self) -> bool {
        !self.all && self.cells.is_empty()
    }
    /// The cells have moved.
    pub fn moved(&mut self) {
        if !self.is_empty() {
            self.everything();
        }
    }
}

impl Editor {
    /// Something has changed that the formulas do not know yet.
    pub fn is_late(&self) -> bool {
        !self.late.is_empty()
    }
    /// In a workbook computed by hand, leaves for later what already has a result. Returns what
    /// has to be computed now.
    pub(crate) fn leave_for_later(&mut self, l: &Workbook, what: &[Pos]) -> Option<Vec<Pos>> {
        if !l.calculation.manual || self.in_tables || self.computing {
            return None;
        }
        let (now, later): (Vec<Pos>, Vec<Pos>) = what.iter().partition(|p| l.sheets[p.0].no_value.contains(&(p.1, p.2)));
        self.late.add(later);
        Some(now)
    }
    /// The cells that were waiting, with those of `more`; `true`, everything is.
    pub(crate) fn take_late(&mut self) -> (Vec<Pos>, bool) {
        let t = std::mem::take(&mut self.late);
        (t.cells.into_iter().collect(), t.all)
    }
    /// Something changed without computing what uses it: undoing, in a workbook computed by hand.
    pub(crate) fn late_after(&mut self, l: &Workbook, changed: &[Pos]) {
        if l.calculation.manual && !changed.is_empty() {
            let g = self.take_graph(l);
            self.late.add(g.affected(l, changed));
            self.leave_graph(g);
        }
    }
    /// Computes every formula again.
    pub fn recalculate_all(&mut self, l: &mut Workbook) -> R<()> {
        self.late.everything();
        self.recalculate(l)
    }
    /// Changes how the workbook is computed.
    pub fn set_calculation(&mut self, l: &mut Workbook, c: Calculation) -> R<()> {
        if self.is_csv() {
            return Err("un CSV solo guarda valores: guárdalo como libro (.xlsx)".into());
        }
        let was = l.calculation.clone();
        let c = Calculation { count: c.count.clamp(1, MAX_COUNT), delta: if c.delta.is_finite() { c.delta.max(0.) } else { was.delta }, ..c };
        if c == was {
            return Ok(());
        }
        let focus = (l.active, Range::single(0, 0));
        self.whole(l, focus, |s, l| {
            let part = s.workbook_part.clone();
            edit(&mut s.package, &part, |a| {
                if a.root.child("calcPr").is_none() {
                    let pre = a.root.prefix().to_string();
                    let e = a.new(&if pre.is_empty() { "calcPr".into() } else { format!("{pre}:calcPr") });
                    insert(&mut a.root, e, WORKBOOK);
                }
                if let Some(e) = a.root.child_mut("calcPr") {
                    let mut put = |k: &str, v: Option<String>| match v {
                        Some(v) => e.set_attr(k, &v),
                        None => drop(e.remove_attr(k)),
                    };
                    let usual = Calculation::default();
                    if c.manual != was.manual {
                        put("calcMode", c.manual.then(|| "manual".into()));
                    }
                    put("iterate", c.iterate.then(|| "1".into()));
                    put("iterateCount", (c.count != usual.count).then(|| c.count.to_string()));
                    put("iterateDelta", (c.delta != usual.delta).then(|| c.delta.to_string()));
                }
                Ok(())
            })
            .map_err(crate::edit::err)?;
            l.calculation = c.clone();
            // Those that were circular have a result now, or no longer have it.
            if (c.iterate, c.count, c.delta) != (was.iterate, was.count, was.delta) && (c.iterate || was.iterate) {
                s.late.everything();
            }
            if was.manual && !c.manual && !s.computed {
                s.late.everything();
            }
            if !c.manual && s.is_late() {
                s.recalculate(l)?;
            }
            Ok(())
        })
    }
}

/// The formulas to be computed, by sheet and column, to find the ones inside a range.
struct Places(BTreeMap<(usize, u32), Vec<(u32, u32)>>);
/// Steps to look for circles before giving up.
const MAX_STEPS: u64 = 100_000_000;
/// What looking at a column of formulas counts as, against reading one of them.
const COLUMN: u64 = 10;
/// Pieces of columns kept at once while looking for circles.
const MAX_PIECES: usize = 4_000_000;
/// Cells of an array that are looked at as such while looking for circles, and of all of them.
const MAX_FILLED_EACH: u64 = 1_000;
const MAX_FILLED: u64 = 200_000;
/// The same for repeating them: cells read, and some for each formula. And new text, in bytes.
/// The first round of each one is bound as any calculation.
const MAX_REPEATS: u64 = 10_000_000;
const MAX_TEXT: usize = 16 << 20;
impl Places {
    fn new(v: &[Pos]) -> Places {
        let mut m: BTreeMap<(usize, u32), Vec<(u32, u32)>> = BTreeMap::new();
        for (i, p) in v.iter().enumerate() {
            m.entry((p.0, p.2)).or_default().push((p.1, i as u32));
        }
        Places(m)
    }
    /// With the cells that small arrays fill: whoever reads them needs the formula of the first one.
    fn with_arrays(v: &[Pos], nodes: &[Option<Node>]) -> Places {
        let mut o = Places::new(v);
        let mut room = MAX_FILLED;
        for (i, (p, n)) in v.iter().zip(nodes).enumerate() {
            let Some(g) = n.as_ref().and_then(|n| n.matrix).map(|a| a.range).filter(|g| !g.is_single()) else { continue };
            let size = (g.f1 - g.f0 + 1) as u64 * (g.c1 - g.c0 + 1) as u64;
            if size > MAX_FILLED_EACH || size > room {
                continue;
            }
            room -= size;
            for c in g.c0..=g.c1 {
                let col = o.0.entry((p.0, c)).or_default();
                col.extend((g.f0..=g.f1).filter(|f| (*f, c) != (p.1, p.2)).map(|f| (f, i as u32)));
            }
        }
        if room < MAX_FILLED {
            o.0.values_mut().for_each(|v| v.sort_unstable());
        }
        o
    }
    /// The columns of formulas that some ranges read.
    fn spans(&self, refs: &[Read]) -> Vec<&[(u32, u32)]> {
        self.counted(refs, &mut 0, usize::MAX).unwrap_or_default()
    }
    /// The same, counting the columns looked at. `None`: they are too many, or more than `max` have something.
    fn counted(&self, refs: &[Read], steps: &mut u64, max: usize) -> Option<Vec<&[(u32, u32)]>> {
        let mut o = vec![];
        for (h, r) in refs.iter().flat_map(|r| (r.sheets.0..=r.sheets.1).map(move |h| (h, &r.range))) {
            *steps += 1;
            for (_, v) in self.0.range((h, r.c0)..=(h, r.c1)) {
                *steps += COLUMN;
                if *steps > MAX_STEPS && max != usize::MAX || o.len() >= max {
                    return None;
                }
                let (a, b) = (v.partition_point(|x| x.0 < r.f0), v.partition_point(|x| x.0 <= r.f1));
                if a < b {
                    o.push(&v[a..b]);
                }
            }
        }
        Some(o)
    }
}

/// The groups of formulas that depend on each other, each one after those it needs (Tarjan,
/// without recursion). `None` if there are too many to look at.
fn groups(refs: &[Vec<Read>], places: &Places) -> Option<Vec<Vec<u32>>> {
    const NONE: u32 = u32::MAX;
    let n = refs.len();
    let (mut order, mut low, mut on) = (vec![NONE; n], vec![0u32; n], vec![false; n]);
    let (mut stack, mut out, mut next, mut steps): (Vec<u32>, Vec<Vec<u32>>, u32, u64) = (vec![], vec![], 0, 0);
    // What is being looked at: its columns, how far, and how many there were.
    let mut open: Vec<(u32, Vec<&[(u32, u32)]>, usize)> = vec![];
    let mut pieces = 0usize;
    for start in 0..n as u32 {
        if order[start as usize] != NONE {
            continue;
        }
        let mut enter = Some(start);
        loop {
            if let Some(v) = enter.take() {
                (order[v as usize], low[v as usize], on[v as usize]) = (next, next, true);
                next += 1;
                stack.push(v);
                let spans = places.counted(&refs[v as usize], &mut steps, MAX_PIECES - pieces)?;
                pieces += spans.len();
                let n = spans.len();
                open.push((v, spans, n));
            }
            let Some((v, spans, _)) = open.last_mut() else { break };
            let v = *v;
            let mut read = None;
            while let Some(s) = spans.last_mut() {
                if let [(_, w), rest @ ..] = s {
                    *s = rest;
                    read = Some(*w);
                    break;
                }
                spans.pop();
            }
            match read {
                Some(w) => {
                    steps += 1;
                    if steps > MAX_STEPS {
                        return None;
                    }
                    if order[w as usize] == NONE {
                        enter = Some(w);
                    } else if on[w as usize] {
                        low[v as usize] = low[v as usize].min(order[w as usize]);
                    }
                }
                None => {
                    pieces -= open.pop().map_or(0, |x| x.2);
                    if let Some((u, ..)) = open.last() {
                        low[*u as usize] = low[*u as usize].min(low[v as usize]);
                    }
                    if low[v as usize] == order[v as usize] {
                        let mut g = vec![];
                        while let Some(w) = stack.pop() {
                            on[w as usize] = false;
                            g.push(w);
                            if w == v {
                                break;
                            }
                        }
                        g.sort_unstable();
                        out.push(g);
                    }
                }
            }
        }
    }
    Some(out)
}

/// Those of `order` that are in a circle: they read themselves, straight or through others. Who only reads
/// one is not. Empty if there are too many to look at.
pub(crate) fn in_circles(order: &[Pos], nodes: &[Option<Node>]) -> HashSet<Pos> {
    let refs: Vec<Vec<Read>> = nodes.iter().map(|n| n.as_ref().map(|n| n.refs.clone()).unwrap_or_default()).collect();
    let places = Places::with_arrays(order, nodes);
    let circular = |g: &&Vec<u32>| g.len() > 1 || places.spans(&refs[g[0] as usize]).into_iter().flatten().any(|x| x.1 == g[0]);
    groups(&refs, &places).unwrap_or_default().iter().filter(circular).flatten().map(|i| order[*i as usize]).collect()
}
/// Computes some formulas of which there may be circular ones, repeating those. `usual` computes
/// the ones that are not. `None` if there is none: nothing has been done.
pub(crate) fn repeated(l: &mut Workbook, what: &[Pos], graph: Option<&Graph>, usual: &dyn Fn(&mut Workbook, &[Pos], Option<&Graph>) -> (Vec<Snapshot>, Vec<Pos>)) -> Option<(Vec<Snapshot>, Vec<Pos>)> {
    let mut order = what.to_vec();
    order.sort_unstable();
    order.dedup();
    let mut nodes = read_formulas(l, &order, 64 << 20);
    let refs: Vec<Vec<Read>> = nodes.iter().map(|n| n.as_ref().map(|n| n.refs.clone()).unwrap_or_default()).collect();
    let places = Places::with_arrays(&order, &nodes);
    let groups = groups(&refs, &places)?;
    let reads = |i: u32| places.spans(&refs[i as usize]).into_iter().flatten().map(|x| x.1);
    let circular = |g: &[u32]| g.len() > 1 || reads(g[0]).any(|w| w == g[0]);
    let mut kind = vec![Part::Before; order.len()];
    let circles: Vec<bool> = groups.iter().map(|g| circular(g)).collect();
    if !circles.contains(&true) {
        return None;
    }
    for (g, circle) in groups.iter().zip(&circles) {
        if *circle {
            g.iter().for_each(|i| kind[*i as usize] = Part::Circle);
        } else if nodes[g[0] as usize].as_ref().is_some_and(|n| n.anywhere) || reads(g[0]).any(|w| kind[w as usize] != Part::Before) {
            // It may be one of the circles what OFFSET takes.
            kind[g[0] as usize] = Part::After;
        }
    }
    // Those between two circles are needed before the second one.
    for g in groups.iter().rev() {
        for i in g {
            if matches!(kind[*i as usize], Part::Circle | Part::Between) {
                for w in reads(*i) {
                    if kind[w as usize] == Part::After {
                        kind[w as usize] = Part::Between;
                    }
                }
            }
        }
    }
    let of = |k: &[Part]| -> Vec<Pos> { order.iter().zip(&kind).filter(|x| k.contains(x.1)).map(|x| *x.0).collect() };
    let (mut photos, mut more) = usual(l, &of(&[Part::Before]), graph);
    let (mut work, mut text) = (0u64, 0usize);
    let mut bad = Maps::default();
    for (i, h) in l.sheets.iter().enumerate() {
        for (f, c) in h.no_value.iter().filter(|p| order.binary_search(&(i, p.0, p.1)).map_or(true, |k| kind[k] == Part::Before) && !h.is_in_circle(p.0, p.1)) {
            bad.put_all(i, h, *f, *c);
        }
    }
    let settings = l.calculation.clone();
    for (g, circle) in groups.iter().zip(&circles) {
        if !circle && kind[g[0] as usize] != Part::Between {
            continue;
        }
        let v: Vec<(Pos, Node)> = g.iter().filter_map(|i| Some((order[*i as usize], nodes[*i as usize].take()?))).collect();
        photos.extend(v.iter().map(|x| l.sheets[x.0 .0].snapshot(x.0)));
        for (p, _) in &v {
            if l.sheets[p.0].no_value.contains(&(p.1, p.2)) {
                // It shows its formula: it starts from nothing.
                Arc::make_mut(&mut l.sheets[p.0]).set_value(p.1, p.2, Value::Num(0.));
            }
        }
        let times = if *circle { settings.count } else { 1 };
        let mut good = v.iter().all(|x| x.1.e.is_some() && x.1.matrix.is_none() && !x.1.refs.iter().any(|r| r.any_found(&bad).is_some()));
        for k in 0..times {
            // Every circle has its first round while there is work left; the rest, only if it is little.
            good &= k > 0 || work <= MAX_WORK;
            if !good || k > 0 && work > MAX_REPEATS {
                break;
            }
            let mut largest = 0f64;
            for (p, n) in &v {
                let h = &l.sheets[p.0];
                let mut x = Ctx::new(l, h, (p.1, p.2), n.base);
                x.without_result = Some(&bad);
                x.count.here.set(true);
                let Some(new) = n.e.as_ref().and_then(|e| x.compute(e)) else {
                    good = false;
                    break;
                };
                work += x.count.cells.get() + 10;
                if work > MAX_WORK {
                    good = false;
                    break;
                }
                let new = if new == Value::Empty { Value::Num(0.) } else { new };
                let old = cell_value(l, h, p.1, p.2);
                if new != old {
                    if let Value::Txt(t) = &new {
                        text += t.len();
                        if text > MAX_TEXT {
                            good = false;
                            break;
                        }
                    }
                    largest = largest.max(match (&old, &new) {
                        (Value::Num(a), Value::Num(b)) => (a - b).abs(),
                        _ => f64::INFINITY,
                    });
                    Arc::make_mut(&mut l.sheets[p.0]).set_value(p.1, p.2, new);
                }
            }
            if largest <= settings.delta {
                break;
            }
        }
        if !good {
            for (p, _) in &v {
                no_result(l, *p, false);
                bad.put(*p);
            }
        }
    }
    let (p, m) = usual(l, &of(&[Part::After, Part::Between]), graph);
    photos.extend(p);
    more.extend(m);
    more.extend(of(&[Part::Circle]));
    // The first photo of each cell is the one that counts.
    let mut seen = HashSet::new();
    photos.retain(|f| seen.insert(f.pos));
    Some((photos, more))
}
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Before,
    Circle,
    Between,
    After,
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::Package;

    fn open(b: &[u8]) -> (Workbook, Editor) {
        (Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap(), Editor::new(b.to_vec(), false).unwrap())
    }
    fn book() -> (Workbook, Editor) {
        open(&crate::blank::template("Hoja1").write().unwrap())
    }
    fn put(l: &mut Workbook, e: &mut Editor, v: &[(&str, &str)]) {
        let v = v.iter().map(|(c, t)| (Range::read(c).unwrap(), t.to_string())).map(|(r, t)| (r.f0, r.c0, t)).collect();
        e.write(l, 0, v).unwrap();
    }
    fn num(l: &Workbook, a: &str) -> f64 {
        let r = Range::read(a).unwrap();
        cell_value(l, &l.sheets[0], r.f0, r.c0).num().unwrap_or(f64::NAN)
    }
    fn manual() -> Calculation {
        Calculation { manual: true, ..Default::default() }
    }

    #[test]
    fn by_hand_until_asked() {
        let (mut l, mut e) = book();
        put(&mut l, &mut e, &[("A1", "2"), ("B1", "=A1*10"), ("C1", "=B1+1")]);
        e.set_calculation(&mut l, manual()).unwrap();
        assert!(!e.is_late());
        put(&mut l, &mut e, &[("A1", "3")]);
        assert!(e.is_late());
        assert_eq!((num(&l, "B1"), num(&l, "C1")), (20., 21.));
        // One just written has its result, with what there is.
        put(&mut l, &mut e, &[("D1", "=B1+A1")]);
        assert_eq!(num(&l, "D1"), 23.);
        // Kept, and with what is waiting too.
        let (l2, e2) = open(&e.bytes(&l).unwrap());
        assert!(l2.calculation.manual && num(&l2, "B1") == 20. && !e2.is_late());
        // The file does not say what was waiting: asked for once, everything is computed.
        for automatic in [false, true] {
            let (mut l2, mut e2) = open(&e.bytes(&l).unwrap());
            if automatic {
                e2.set_calculation(&mut l2, Calculation::default()).unwrap();
            } else {
                e2.recalculate(&mut l2).unwrap();
            }
            assert_eq!((num(&l2, "B1"), num(&l2, "C1"), num(&l2, "D1")), (30., 31., 33.), "{automatic}");
        }
        e.mark_saved();
        e.recalculate(&mut l).unwrap();
        assert!(!e.is_late());
        // What was saved has the results of before.
        assert!(e.is_modified());
        e.mark_saved();
        e.recalculate_all(&mut l).unwrap();
        assert!(!e.is_modified());
        assert_eq!((num(&l, "B1"), num(&l, "C1"), num(&l, "D1")), (30., 31., 33.));
        // Undone, what depends on it waits again; also when the rows move.
        e.undo(&mut l, false).unwrap();
        e.undo(&mut l, false).unwrap();
        assert!(e.is_late() && num(&l, "A1") == 2.);
        e.insert(&mut l, 0, crate::edit::Axis2::Rows, 0, 1).unwrap();
        e.recalculate(&mut l).unwrap();
        assert_eq!((num(&l, "B2"), num(&l, "C2")), (20., 21.));
        put(&mut l, &mut e, &[("A2", "5")]);
        // Automatic again: what was waiting is computed.
        e.set_calculation(&mut l, Calculation::default()).unwrap();
        assert!(!e.is_late() && num(&l, "C2") == 51.);
        assert!(!open(&e.bytes(&l).unwrap()).0.calculation.manual);
    }

    #[test]
    fn circular_ones_settle() {
        let (mut l, mut e) = book();
        // A commission over what is left after it, with something before and after the circle.
        put(&mut l, &mut e, &[("A1", "500"), ("A2", "=A1*2"), ("B1", "=(A2-B2)"), ("B2", "=B1*0.1"), ("C1", "=B2*2"), ("D1", "=(C1+D2)/2"), ("D2", "=D1/2"), ("E1", "=D1+1")]);
        assert!(l.sheets[0].no_value.contains(&(0, 1)));
        let c = Calculation { iterate: true, delta: 1e-9, ..Default::default() };
        e.set_calculation(&mut l, c.clone()).unwrap();
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
        assert!(l.sheets[0].no_value.is_empty());
        assert!(near(num(&l, "B1"), 1000. / 1.1) && near(num(&l, "B2"), 100. / 1.1), "{}", num(&l, "B1"));
        // D1 = (C1 + D1/2) / 2.
        assert!(near(num(&l, "D1"), num(&l, "C1") * 2. / 3.) && near(num(&l, "E1"), num(&l, "D1") + 1.));
        put(&mut l, &mut e, &[("A1", "50")]);
        assert!(near(num(&l, "B1"), 100. / 1.1) && near(num(&l, "E1"), 20. / 1.1 * 2. / 3. + 1.));
        let (l2, _) = open(&e.bytes(&l).unwrap());
        assert_eq!(l2.calculation, c);
        assert!(near(num(&l2, "B1"), 100. / 1.1));
        e.undo(&mut l, false).unwrap();
        assert!(near(num(&l, "B1"), 1000. / 1.1));
        // A counter stops at the times there are.
        put(&mut l, &mut e, &[("F1", "=F1+1")]);
        assert_eq!(num(&l, "F1"), 100.);
        // Not repeated any more, they show the formula.
        e.set_calculation(&mut l, Calculation::default()).unwrap();
        assert!(l.sheets[0].no_value.contains(&(0, 1)) && l.sheets[0].no_value.contains(&(0, 5)));
        e.undo(&mut l, false).unwrap();
        assert!(l.calculation.iterate && near(num(&l, "B1"), 1000. / 1.1));
    }

    /// Whoever reads a circular one has no result either, however it gets there: such a cell keeps the
    /// letters of its formula, and they are not a value.
    #[test]
    fn a_cell_without_result_is_never_read_as_text() {
        const OF: [&str; 14] = ["{}", "{}+1", "SUMA({})", "CONTARA({})", "LARGO({})", "T({})", "ESTEXTO({})", "ESBLANCO({})", "SI.ERROR({};1)", "CELDA(\"contenido\";{})", "CONCAT({})", "BUSCARV(1;{};1;0)", "SI(VERDADERO;{})", "LET(x;{};x&\"\")"];
        const ONE: [&str; 7] = ["B2", "DESREF(A1;1;1)", "INDIRECTO(\"B2\")", "INDIRECTO(\"F2C2\";FALSO)", "INDICE(A1:B2;2;2)", "Lejos", "INDIRECTO(\"H\"&\"oja1!B\"&2)"];
        const MANY: [&str; 4] = ["A1:C3", "DESREF(A1;0;0;3;3)", "INDIRECTO(\"A1:C3\")", "DESREF(A1;0;0):C3"];
        // The second cell of an array that has none.
        const FILLED: [&str; 3] = ["B8", "DESREF(A1;7;1)", "INDIRECTO(\"B8\")"];
        for together in [true, false] {
            for iterate in [false, true] {
                let (mut l, mut e) = book();
                e.define_name(&mut l, None, "Lejos", None, "=DESREF(Hoja1!$A$1;1;1)").unwrap();
                let none = vec![(0, 0, "1".to_string()), (1, 1, "=SERVICIOWEB(\"m\")".into()), (3, 1, "=B2".into())];
                let mut v: Vec<(u32, u32, String)> = vec![];
                for (k, r) in ONE.iter().chain(&MANY).chain(&FILLED).enumerate() {
                    v.extend(OF.iter().enumerate().map(|(i, f)| (20 + k as u32, i as u32, format!("={}", f.replace("{}", r)))));
                }
                // They are asked for again, and the array has none since before.
                let array = |l: &mut Workbook, e: &mut Editor| e.write_array(l, 0, Range::read("A8:C8").unwrap(), "=B2*{1;2;3}").unwrap();
                if together {
                    e.write(&mut l, 0, v.iter().cloned().chain(none).collect()).unwrap();
                    array(&mut l, &mut e);
                } else {
                    e.write(&mut l, 0, none).unwrap();
                    array(&mut l, &mut e);
                    e.write(&mut l, 0, v.clone()).unwrap();
                }
                if iterate {
                    e.set_calculation(&mut l, Calculation { iterate: true, ..Default::default() }).unwrap();
                    e.set_calculation(&mut l, Calculation::default()).unwrap();
                }
                for (f, c, t) in &v {
                    assert!(l.sheets[0].no_value.contains(&(*f, *c)), "{together} {iterate} {t}: {:?}", cell_value(&l, &l.sheets[0], *f, *c));
                }
                let (l2, _) = open(&e.bytes(&l).unwrap());
                assert_eq!(l2.sheets[0].no_value, l.sheets[0].no_value);
            }
        }
    }
    /// Those letters have the name of the sheet: with another one, the file was not like the workbook and
    /// it was not saved.
    #[test]
    fn a_circle_in_a_sheet_with_another_name_is_saved() {
        // From a program that does not write the results.
        let mut q = crate::blank::template("Hoja1");
        let part = "xl/worksheets/sheet1.xml";
        let s = String::from_utf8(q.part(part).unwrap()).unwrap();
        let (a, b) = (s.find("<sheetData").unwrap(), s.find("</sheetData>").map_or_else(|| s.find("<sheetData/>").unwrap() + 12, |k| k + 12));
        let rows = [(2, "B2", "Hoja1!B4"), (4, "B4", "B2"), (6, "F6", "OFFSET(A1,1,1)"), (7, "F7", "INDIRECT(\"B2\")")].map(|(r, c, f)| format!("<row r=\"{r}\"><c r=\"{c}\"><f>{f}</f></c></row>")).concat();
        q.set(part, format!("{}<sheetData>{rows}</sheetData>{}", &s[..a], &s[b..]).into_bytes());
        let (mut l, mut e) = open(&q.write().unwrap());
        e.rename(&mut l, 0, "Otra").unwrap();
        let (l2, _) = open(&e.bytes(&l).unwrap());
        assert_eq!(l2.visible(&l2.sheets[0], 5, 5), l.visible(&l.sheets[0], 5, 5));
        // Out of the circle they have the value.
        put(&mut l, &mut e, &[("B4", "7")]);
        assert_eq!((num(&l, "F6"), num(&l, "F7")), (7., 7.));
    }

    #[test]
    fn long_chains_and_circles_are_quick() {
        let (mut l, mut e) = book();
        e.set_calculation(&mut l, Calculation { iterate: true, count: 10, ..Default::default() }).unwrap();
        let t = testdir::CpuTimer::start();
        let n = 20_000u32;
        let mut v: Vec<(u32, u32, String)> = (1..n).map(|f| (f, 0, format!("=A{f}+1"))).collect();
        v.push((0, 0, "1".into()));
        // A circle of all of a column, and a sum over it.
        v.extend((0..n).map(|f| (f, 1, format!("=B{}/2+1", if f == 0 { n } else { f }))));
        v.push((0, 2, format!("=SUM(A1:B{n})")));
        e.write(&mut l, 0, v).unwrap();
        assert_eq!(num(&l, &format!("A{n}")), n as f64);
        assert!((num(&l, "B1") - 2.).abs() < 0.01);
        assert!(num(&l, "C1") > 2e8);
        assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
    }

    #[test]
    fn circles_made_to_never_end() {
        let (mut l, mut e) = book();
        e.set_calculation(&mut l, Calculation { iterate: true, count: MAX_COUNT, delta: 0., ..Default::default() }).unwrap();
        let t = testdir::CpuTimer::start();
        put(&mut l, &mut e, &[("A1", "=A1&A1&\"x\""), ("B1", "=LEN(A1)")]);
        assert!(matches!(cell_value(&l, &l.sheets[0], 0, 0), Value::Error(_)) || l.sheets[0].no_value.contains(&(0, 0)));
        e.write(&mut l, 0, (0..5_000).map(|f| (f, 3, format!("=D{}+1", (f + 1) % 5_000 + 1))).collect()).unwrap();
        assert!(num(&l, "D1") > 0.);
        assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
    }

    #[test]
    fn circles_that_read_too_much_have_no_result() {
        let (mut l, mut e) = book();
        e.set_calculation(&mut l, Calculation { iterate: true, ..Default::default() }).unwrap();
        let n = 2_000u32;
        // Each one reads the whole column of 200,000 numbers, and the next.
        e.write(&mut l, 0, (0..200_000).map(|f| (f, 0, "1".into())).collect()).unwrap();
        let t = testdir::CpuTimer::start();
        e.write(&mut l, 0, (0..n).map(|f| (f, 2, format!("=SUMPRODUCT(A$1:A$200000*1)+C{}/2", (f + 1) % n + 1))).chain([(0, 4, "=E1/2+1".into()), (0, 5, "=C1+E1".into())]).collect()).unwrap();
        assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
        let none = |c: u32| l.sheets[0].no_value.contains(&(0, c));
        // The one that is left without work, and what depends on them.
        assert!(none(2) && none(4) && none(5));
    }
    #[test]
    fn looking_for_circles_is_bound() {
        let read = |range: Range| Read { sheets: (0, 0), range };
        // Formulas in every column, and a chain that reads them all.
        let (w, n) = (16_384u32, 14_000u32);
        let mut v: Vec<Pos> = (0..w).map(|c| (0, 0, c)).chain((1..=n).map(|f| (0, f, 0))).collect();
        v.sort_unstable();
        let all = Range { f0: 0, c0: 0, f1: n, c1: w - 1 };
        let chain = |empty: bool| -> Vec<Vec<Read>> {
            v.iter().map(|p| match p.1 {
                0 => vec![],
                // Each one, the next; and all the columns, where there is something or nothing.
                f => vec![read(Range::single(f + 1, 0)), read(if empty { Range { f0: n + 5, f1: n + 9, ..all } } else { Range { f0: 0, f1: 0, ..all } })],
            }).collect()
        };
        let places = Places::new(&v);
        let t = testdir::CpuTimer::start();
        assert!(groups(&chain(false), &places).is_none());
        assert!(groups(&chain(true), &places).is_none());
        // One formula with many ranges.
        let mut one = vec![vec![]; v.len()];
        one[0] = vec![read(Range { f0: 0, f1: 0, ..all }); 2_000];
        assert!(groups(&one, &places).is_none());
        assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
        // A usual one is seen whole.
        let few = [(0, 0, 0), (0, 1, 0), (0, 2, 0)];
        let at = |f: u32| vec![read(Range::single(f, 0))];
        assert_eq!(groups(&[at(1), at(0), at(1)], &Places::new(&few)).unwrap(), vec![vec![0, 1], vec![2]]);
    }
}
