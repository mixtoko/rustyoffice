//! Checkboxes in cells («Insert > Checkbox» of Excel): cells with TRUE or FALSE whose format says that they are
//! seen as a box. The format does not say it itself: it has the number of an item of `xl/featurePropertyBag`.
use crate::edit::{err, Content, Editor, MAX_CELLS, R};
use crate::eval::Value;
use crate::{Kind, Range, Restyle, Workbook};
use ooxml::parts::{add_part, edit};
use ooxml::tree::{Child, Elem};
use ooxml::xml::Node;
use ooxml::{Error, Package};
use std::sync::Arc;

pub(crate) const REL: &str = "FeaturePropertyBag";
const KIND: &str = "http://schemas.microsoft.com/office/2022/11/relationships/FeaturePropertyBag";
const CONTENT: &str = "application/vnd.ms-excel.featurepropertybag+xml";
pub(crate) const NS: &str = "http://schemas.microsoft.com/office/spreadsheetml/2022/featurepropertybag";
/// The extension of a format with one of those items.
pub(crate) const URI: &str = "{C7286773-470A-42A8-94C5-96B5CB345126}";
const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<FeaturePropertyBags xmlns=\"http://schemas.microsoft.com/office/spreadsheetml/2022/featurepropertybag\"/>";
const MAPPED: &str = "MappedFeaturePropertyBags";
/// More than these are not looked at.
const MOST: usize = 65_536;

/// For each item that a format can have, whether it is a checkbox.
pub(crate) fn marks(n: &Node) -> Arc<[bool]> {
    let bags: Vec<&Node> = n.all_items("bag").take(MOST).collect();
    let bag = |text: &str| text.trim().parse::<usize>().ok().and_then(|i| bags.get(i).copied());
    let inside = |b: &Node, k: &str| bag(&b.all_items("bagId").find(|x| x.attr("k") == Some(k))?.text);
    let is = |b: &Node, t: &str| b.attr("type") == Some(t);
    let checkbox = |b: &Node| is(b, "XFComplement") && inside(b, "XFControls").and_then(|c| inside(c, "CellControl")).is_some_and(|c| is(c, "Checkbox"));
    let mapped = bags.iter().find(|b| is(b, "XFComplements")).and_then(|b| b.all_items("a").find(|a| a.attr("k") == Some(MAPPED)));
    mapped.map(|a| a.all_items("bagId").take(MOST).map(|x| bag(&x.text).is_some_and(checkbox)).collect()).unwrap_or_default()
}
/// Those of a workbook, and the number of one that is a checkbox, which is added if there is none.
fn ready(q: &mut Package, workbook: &str) -> Result<Arc<[bool]>, Error> {
    q.refresh();
    let part = q.relationships(workbook).values().find(|r| r.kind == REL && !r.external).map(|r| r.target.clone()).filter(|p| q.exists(p));
    let part = match part {
        Some(p) => p,
        None => {
            let p = "xl/featurePropertyBag/featurePropertyBag.xml".to_string();
            add_part(q, workbook, &p, HEAD.into(), KIND, CONTENT)?;
            p
        }
    };
    let known = marks(&q.xml(&part)?);
    if known.contains(&true) {
        return Ok(known);
    }
    edit(q, &part, |a| {
        let pre = a.root.prefix().to_string();
        let pre = if pre.is_empty() { pre } else { format!("{pre}:") };
        let n = a.root.elems().filter(|e| e.is("bag")).count();
        for x in [
            format!("<{pre}bag type=\"Checkbox\"/>"),
            format!("<{pre}bag type=\"XFControls\"><{pre}bagId k=\"CellControl\">{n}</{pre}bagId></{pre}bag>"),
            format!("<{pre}bag type=\"XFComplement\"><{pre}bagId k=\"XFControls\">{}</{pre}bagId></{pre}bag>", n + 1),
        ] {
            let e = a.from_text(&x);
            a.root.children.push(Child::E(e));
        }
        let id = a.from_text(&format!("<{pre}bagId>{}</{pre}bagId>", n + 2));
        let list = |e: &Elem| e.is("bag") && e.attr("type").as_deref() == Some("XFComplements");
        if !a.root.elems().any(list) {
            let e = a.from_text(&format!("<{pre}bag type=\"XFComplements\" extRef=\"XFComplementsMapperExtRef\"><{pre}a k=\"{MAPPED}\"/></{pre}bag>"));
            a.root.children.push(Child::E(e));
        }
        let all = a.root.elems_mut().find(|e| list(e)).and_then(|e| e.elems_mut().find(|x| x.is("a") && x.attr("k").as_deref() == Some(MAPPED)));
        all.ok_or_else(|| Error::Corrupt("casillas no válidas".into()))?.children.push(Child::E(id));
        Ok(())
    })?;
    Ok(marks(&q.xml(&part)?))
}

impl Workbook {
    /// Whether some box of those ranges can be ticked.
    pub fn has_checkboxes(&self, i: usize, v: &[Range]) -> bool {
        self.styles.any_checkbox() && self.sheets.get(i).is_some_and(|h| v.iter().flat_map(|r| h.in_range(*r)).any(|(_, x)| is_box(self, x)))
    }
    /// The value of a cell that is a checkbox.
    pub fn is_ticked(&self, c: &crate::Cell) -> bool {
        c.kind == Kind::Bool && c.datum != 0
    }
    /// Whether that cell is a checkbox, and whether it is ticked. One without a value is not; with another
    /// value, that is what is seen.
    pub fn checkbox(&self, i: usize, f: u32, c: u32) -> Option<bool> {
        let x = self.sheets.get(i)?.cell(f, c).filter(|x| x.kind == Kind::Bool)?;
        self.styles.style(x.style).checkbox.then_some(x.datum != 0)
    }
}
fn is_box(l: &Workbook, x: &crate::Cell) -> bool {
    !x.formula && matches!(x.kind, Kind::Bool | Kind::Blank) && l.styles.style(x.style).checkbox
}
/// Its formats cannot be changed: the boxes stay.
fn fixed_formats(l: &Workbook, i: usize) -> bool {
    l.sheets[i].forbids(crate::protection::Permission::FormatCells)
}
/// The boxes of some ranges of a sheet that can be ticked: not those that a formula ticks.
fn boxes(l: &Workbook, i: usize, v: &[Range]) -> Vec<(u32, u32, bool)> {
    let h = &l.sheets[i];
    if !l.styles.any_checkbox() {
        return vec![];
    }
    let mut o: Vec<(u32, u32, bool)> = v.iter().flat_map(|r| h.in_range(*r)).filter(|(f, x)| is_box(l, x) && !h.filtered(*f)).take(MAX_CELLS as usize + 1).map(|(f, x)| (f, x.col as u32, x.kind == Kind::Bool && x.datum != 0)).collect();
    o.sort_unstable();
    o.dedup();
    o
}

impl Editor {
    /// Formats can be of checkboxes from now on. It is not part of what is undone: alone it says nothing.
    pub(crate) fn ready_for_checkboxes(&mut self, l: &mut Workbook) -> R<()> {
        let part = self.workbook_part.clone();
        let marks = ready(&mut self.package, &part).map_err(err)?;
        let place = marks.iter().position(|x| *x).ok_or("estilos dañados")?;
        self.table_styles()?.checkbox = Some(place as u32);
        Arc::make_mut(&mut l.styles).checks = marks;
        Ok(())
    }
    /// Makes checkboxes of those cells, or cells as the others. The empty ones start without a tick; what is
    /// written in the rest stays.
    pub fn set_checkboxes(&mut self, l: &mut Workbook, i: usize, v: &[Range], on: bool) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV no guarda casillas: guárdalo como Excel".into());
        }
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        // Of whole rows and columns, up to where the sheet has something.
        let part = |r: &Range| Range { f1: if r.f1 - r.f0 == crate::MAX_ROWS - 1 { h.used.0.max(1) - 1 } else { r.f1 }, c1: if r.c1 - r.c0 == crate::MAX_COLS - 1 { h.used.1.max(1) - 1 } else { r.c1 }, ..*r };
        let v = crate::areas::disjoint(&v.iter().map(part).collect::<Vec<_>>());
        if v.iter().map(|r| (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64).sum::<u64>() > MAX_CELLS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        crate::protection::allowed(h, crate::protection::Permission::FormatCells)?;
        if on {
            self.ready_for_checkboxes(l)?;
        }
        self.joined(l, |s, l| {
            for r in v {
                if on {
                    let h = &l.sheets[i];
                    let free = |f: u32, c: u32| h.cell(f, c).is_none_or(|x| x.kind == Kind::Blank && !x.formula) && h.array(f, c).is_none() && h.merged_at(f, c).is_none_or(|m| (m.f0, m.c0) == (f, c));
                    let v = (r.f0..=r.f1).filter(|f| !h.filtered(*f)).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c))).filter(|p| free(p.0, p.1));
                    let v: Vec<_> = v.map(|(f, c)| (f, c, Some(Content::from_value(Value::Log(false))), None)).collect();
                    if !v.is_empty() {
                        s.change(l, i, v, r)?;
                    }
                }
                s.style(l, i, r, &|_, _| vec![Restyle::Checkbox(on)])?;
            }
            Ok(())
        })
    }
    /// What the key that deletes does where all there is are checkboxes: it takes their ticks away and, if none has
    /// one, the boxes. `false`: there is something else, or nothing.
    pub fn delete_checkboxes(&mut self, l: &mut Workbook, i: usize, v: &[Range]) -> R<bool> {
        let Some(h) = l.sheets.get(i).filter(|_| l.styles.any_checkbox()) else { return Ok(false) };
        let mut any = false;
        for (_, x) in v.iter().flat_map(|r| h.in_range(*r)).filter(|(f, x)| (x.kind != Kind::Blank || x.formula) && !h.filtered(*f)) {
            if x.kind != Kind::Bool || x.formula || !l.styles.style(x.style).checkbox {
                return Ok(false);
            }
            any = true;
        }
        if !any || self.untick(l, i, v)? {
            return Ok(any);
        }
        if fixed_formats(l, i) {
            return Ok(false);
        }
        self.joined(l, |s, l| {
            s.delete_many(l, i, v)?;
            crate::areas::disjoint(v).into_iter().try_for_each(|r| s.style(l, i, r, &|_, _| vec![Restyle::Checkbox(false)]))
        })?;
        Ok(true)
    }
    /// Ticks all the boxes of those ranges or, if they all are, takes their ticks away. `false`: there are none.
    pub fn tick(&mut self, l: &mut Workbook, i: usize, v: &[Range]) -> R<bool> {
        if l.sheets.get(i).is_none() {
            return Ok(false);
        }
        let v = boxes(l, i, v);
        if v.is_empty() {
            return Ok(false);
        }
        let on = v.iter().any(|x| !x.2);
        self.set_ticks(l, i, v, on).map(|_| true)
    }
    /// Takes their ticks away. `false`: there was none.
    pub fn untick(&mut self, l: &mut Workbook, i: usize, v: &[Range]) -> R<bool> {
        if l.sheets.get(i).is_none() {
            return Ok(false);
        }
        let v: Vec<_> = boxes(l, i, v).into_iter().filter(|x| x.2).collect();
        if v.is_empty() {
            return Ok(false);
        }
        self.set_ticks(l, i, v, false).map(|_| true)
    }
    fn set_ticks(&mut self, l: &mut Workbook, i: usize, v: Vec<(u32, u32, bool)>, on: bool) -> R<()> {
        if v.len() as u64 > MAX_CELLS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        let r = crate::edit::bbox(v.iter().map(|x| (x.0, x.1))).ok_or("No hay casillas")?;
        self.change(l, i, v.into_iter().map(|(f, c, _)| (f, c, Some(Content::from_value(Value::Log(on))), None)).collect(), r)
    }
}

#[cfg(test)]
#[path = "checkboxes_tests.rs"]
mod tests;
