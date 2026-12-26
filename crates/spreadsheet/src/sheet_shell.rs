//! What a sheet of another workbook has around its cells: its drawings and charts, its notes,
//! conditional formats, validations, sparklines, views and how it is printed. It comes as its file
//! says it, with what reads other sheets of that workbook changed for what it had.
use crate::edit::{err, Editor, R};
use crate::sheet_copy::{Abroad, Copier, Room};
use crate::sheet_import::travels;
use crate::structure::{fix, Op};
use crate::validation::{Class, Validation};
use crate::{chunks, Range, Workbook};
use ooxml::theme::Theme;
use ooxml::tree::{Child, Elem, Tree};
use std::collections::{HashMap, HashSet};

/// Longest list of values that a validation can say by itself.
const LONGEST_LIST: usize = 255;
/// Of the shell of the other sheet, what is of its workbook.
const LEFT: &[&str] = &["sheetCalcPr", "dataConsolidate", "phoneticPr", "customProperties", "smartTags"];
const DML: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";

/// Which sheets come from which workbook, and what they are called here.
pub(crate) struct Trip<'a> {
    pub from: &'a Workbook,
    pub all: &'a [usize],
    pub names: (&'a [String], &'a [String]),
    /// The colours and letters of that workbook, if those of this one are others.
    pub theme: Option<&'a Theme>,
}
/// Whether something of a chart or of an extension of the sheet is a formula.
fn is_formula(e: &Elem) -> bool {
    matches!(e.local(), "f" | "formula" | "formula1" | "formula2") && e.elems().next().is_none()
}

impl Trip<'_> {
    /// The formula with the names that the sheets have now. `None` if it reads something that does not come.
    pub fn formula(&self, f: &str) -> Option<String> {
        if !travels(f, self.from, self.all) || f.contains("#REF!") {
            return None;
        }
        let mut t = f.to_string();
        for (a, b) in self.names.0.iter().zip(self.names.1).filter(|(a, b)| a != b) {
            if let Some(n) = fix(&t, false, a, &Op::Rename(b.clone())) {
                t = n;
            }
        }
        Some(t)
    }
    /// Colours and letters of the theme said by themselves, for a workbook with another one.
    pub fn dress(&self, e: &mut Elem) {
        let Some(t) = self.theme else { return };
        e.walk_mut(&mut |e| {
            if e.is("schemeClr") {
                let Some(c) = e.attr("val").and_then(|v| t.by_name(&v)) else { return };
                e.name = e.name.replace("schemeClr", "srgbClr").into();
                e.set_attr("val", &format!("{c:06X}"));
            } else if e.is("latin") {
                let own = match e.attr("typeface").as_deref() {
                    Some("+mn-lt") => &t.minor,
                    Some("+mj-lt") => &t.major,
                    _ => return,
                };
                e.set_attr("typeface", own);
            }
        });
    }
    /// The same in a sheet and in its styles.
    pub fn dress_cells(&self, e: &mut Elem) {
        let Some(t) = self.theme else { return };
        e.walk_mut(&mut |e| {
            if let Some(c) = e.attr("theme").and_then(|i| t.by_index(i.parse().ok()?, 0.)) {
                e.remove_attr("theme");
                e.set_attr("rgb", &format!("FF{c:06X}"));
            }
            e.children.retain(|c| !matches!(c, Child::E(x) if x.is("scheme") && x.attr("val").is_some()));
        });
    }
    /// The texts of cells and the macros of the shapes of a drawing.
    pub fn drawing(&self, e: &mut Elem) {
        crate::cameras::rewrite(e, &|f| self.formula(f));
        e.walk_mut(&mut |e| {
            if e.attr("macro").is_some_and(|m| !m.is_empty()) {
                e.set_attr("macro", "");
            }
            if let Some(f) = e.attr("textlink").filter(|f| !f.is_empty()) {
                match self.formula(&f) {
                    Some(n) => e.set_attr("textlink", &n),
                    None => e.remove_attr("textlink"),
                }
            }
        });
    }
    /// The cells that the controls change. False if some are of a sheet that does not come.
    pub fn controls(&self, e: &mut Elem) -> bool {
        let mut all = true;
        e.walk_mut(&mut |e| {
            e.children.retain_mut(|c| {
                let Child::E(x) = c else { return true };
                if !x.local().starts_with("Fmla") {
                    return true;
                }
                let new = if x.is("FmlaMacro") { None } else { self.formula(&x.text()) };
                all &= new.is_some();
                new.map(|n| x.set_text(&n)).is_some()
            });
        });
        all
    }
    /// A chart: what it reads of a sheet that does not come is left as the chart remembers it.
    /// False if it cannot be said so.
    pub fn chart(&self, a: &mut Tree) -> bool {
        let modern = a.root.child("chartData").is_some();
        a.root.children.retain(|c| !matches!(c, Child::E(e) if e.is("pivotSource")));
        let mut ok = true;
        self.references(&mut a.root, "", modern, &mut ok);
        ok
    }
    fn references(&self, e: &mut Elem, above: &str, modern: bool, ok: &mut bool) {
        let here = e.local().to_string();
        if here == "extLst" {
            e.children.retain(|c| {
                let Child::E(x) = c else { return true };
                let mut good = true;
                x.walk(&mut |x| good &= !matches!(x.local(), "f" | "sqref") || x.elems().next().is_some() || self.formula(&x.text()).is_some());
                good
            });
        }
        let title = (here == "tx" && matches!(above, "title" | "dLbl")).then(|| e.prefix().to_string());
        for c in &mut e.children {
            let Child::E(x) = c else { continue };
            if matches!(x.local(), "strRef" | "numRef" | "multiLvlStrRef") {
                let Some(f) = x.child("f").map(|f| f.text()) else { continue };
                match (self.formula(&f), &title) {
                    (Some(n), _) => {
                        if let Some(f) = x.child_mut("f") {
                            f.set_text(&n);
                        }
                    }
                    (None, Some(pre)) => *x = rich(x, pre),
                    (None, None) => *x = literal(x, here == "tx"),
                }
            } else if matches!(x.local(), "f" | "sqref") && x.elems().next().is_none() {
                match self.formula(&x.text()) {
                    Some(n) => x.set_text(&n),
                    None => *ok &= !modern,
                }
            } else {
                self.references(x, &here, modern, ok);
            }
        }
    }
    /// Whether every formula in it comes, which then has the names of now.
    fn comes(&self, e: &mut Elem) -> bool {
        let mut all = true;
        let formula = |e: &Elem| if is_formula(e) { Some(e.text()) } else { e.attr("val").filter(|_| e.is("cfvo") && e.attr("type").as_deref() == Some("formula")) };
        e.walk(&mut |e| all &= formula(e).is_none_or(|f| self.formula(&f).is_some()));
        if all {
            e.walk_mut(&mut |e| {
                let Some(n) = formula(e).and_then(|f| self.formula(&f)) else { return };
                if is_formula(e) { e.set_text(&n) } else { e.set_attr("val", &n) }
            });
        }
        all
    }
    /// Conditional formats, validations and sparklines that read something that does not come go
    /// away, but for the lists, which say their values. False if there was one.
    fn settle(&self, e: &mut Elem, i: usize) -> bool {
        let mut all = true;
        e.children.retain_mut(|c| {
            let Child::E(x) = c else { return true };
            match x.local() {
                "cfRule" | "sparkline" => {
                    let comes = self.comes(x);
                    all &= comes;
                    comes
                }
                "dataValidation" => {
                    let comes = self.comes(x) || self.listed(x, i);
                    all &= comes;
                    comes
                }
                "conditionalFormatting" | "conditionalFormattings" | "dataValidations" | "sparklines" | "sparklineGroup" | "sparklineGroups" | "ext" | "extLst" => {
                    let was = x.elems().count();
                    all &= self.settle(x, i);
                    let has = |n: &str| x.elems().any(|e| e.is(n));
                    let left = match x.local() {
                        "conditionalFormatting" => has("cfRule"),
                        "sparklineGroup" => has("sparklines") && x.child("f").is_none_or(|f| self.formula(&f.text()).is_some()),
                        _ => was == 0 || x.elems().next().is_some(),
                    };
                    if x.is("sparklineGroup") {
                        if let Some(n) = x.child("f").and_then(|f| self.formula(&f.text())) {
                            x.child_mut("f").into_iter().for_each(|f| f.set_text(&n));
                        }
                    }
                    if x.is("dataValidations") && x.attr("count").is_some() {
                        x.set_attr("count", &x.elems().count().to_string());
                    }
                    left
                }
                _ => true,
            }
        });
        all
    }
    /// A list of cells of another sheet, with the values that they have.
    fn listed(&self, e: &mut Elem, i: usize) -> bool {
        if e.attr("type").as_deref() != Some("list") {
            return false;
        }
        let ranges = Range::list(&e.attr("sqref").or_else(|| e.child("sqref").map(|s| s.text())).unwrap_or_default());
        let mut f1 = None;
        e.walk(&mut |x| f1 = f1.take().or_else(|| is_formula(x).then(|| x.text())));
        let (Some(f1), Some(h)) = (f1, self.from.sheets.get(i)) else { return false };
        let cell = crate::carried_rules::corner(&ranges);
        let v = Validation { class: Class::List, f1, ranges, ..Default::default() }.options(self.from, h, cell);
        let t = v.join(",");
        if v.is_empty() || t.chars().count() > LONGEST_LIST || v.iter().any(|s| s.contains([',', '"'])) {
            return false;
        }
        e.walk_mut(&mut |x| {
            if is_formula(x) {
                x.set_text(&format!("\"{t}\""));
            }
        });
        true
    }
}
/// The values that a reference of a chart remembers, without the cells they were in.
fn literal(x: &Elem, name: bool) -> Elem {
    let pre = x.prefix().to_string();
    let q = |n: &str| if pre.is_empty() { n.to_string() } else { format!("{pre}:{n}") };
    let mut e = x.childless();
    let cache = ["strCache", "numCache"].iter().find_map(|n| x.child(n)).cloned();
    if name {
        e.name = q("v").into();
        let mut t = String::new();
        cache.iter().for_each(|c| c.walk(&mut |x| if x.is("v") {
            t += if t.is_empty() { "" } else { " " };
            t += &x.text();
        }));
        e.set_text(&t);
        return e;
    }
    e.name = q(if x.is("numRef") { "numLit" } else { "strLit" }).into();
    e.children = match cache {
        Some(c) => c.children,
        // Of several levels, the one that is by the points.
        None => x.child("multiLvlStrCache").map_or(vec![], |c| {
            let count = c.elems().find(|e| e.is("ptCount")).cloned().map(Child::E);
            count.into_iter().chain(c.child("lvl").into_iter().flat_map(|l| l.children.clone())).collect()
        }),
    };
    if !e.elems().any(|e| e.is("ptCount")) {
        let mut n = x.childless();
        n.name = q("ptCount").into();
        n.set_attr("val", "0");
        e.children.insert(0, Child::E(n));
    }
    e
}
/// The title that was in a cell, as a text.
fn rich(x: &Elem, pre: &str) -> Elem {
    let t = literal(x, true).text();
    let q = if pre.is_empty() { String::new() } else { format!("{pre}:") };
    let text = format!("<{q}rich xmlns:a=\"{DML}\"><a:bodyPr/><a:p><a:r><a:t>{}</a:t></a:r></a:p></{q}rich>", ooxml::tree::escape(&t));
    Tree::read(text.as_bytes()).map_or_else(|_| x.clone(), |t| t.root)
}
/// Takes out what points to a part that is not there: of a drawing, the whole object. Says whether
/// there was something.
pub(crate) fn without_missing(e: &mut Elem, drawing: bool, kept: &HashSet<String>) -> bool {
    let loose = |e: &Elem| e.list().iter().any(|(k, v)| k.starts_with("r:") && !v.is_empty() && !kept.contains(*v));
    fn links(e: &mut Elem, loose: &dyn Fn(&Elem) -> bool, all: bool) -> bool {
        let before = e.children.len();
        e.children.retain(|c| !matches!(c, Child::E(x) if (all || x.local().starts_with("hlink")) && loose(x)));
        let gone = before != e.children.len();
        e.elems_mut().fold(gone, |g, x| links(x, loose, all) || g)
    }
    let mut gone = links(e, &loose, !drawing);
    if drawing {
        let before = e.children.len();
        e.children.retain(|c| {
            let mut bad = false;
            if let Child::E(x) = c {
                x.walk(&mut |x| bad |= loose(x));
            }
            !bad
        });
        gone |= before != e.children.len();
    }
    gone
}
/// The elements of a sheet without their prefix, which the cells of this one do not have.
fn without_prefix(e: &mut Elem, pre: &str) {
    if let Some(n) = e.name.strip_prefix(pre) {
        e.name = n.to_string().into();
    }
    e.elems_mut().for_each(|x| without_prefix(x, pre));
}

impl Editor {
    /// Gives sheet `to` of this workbook, that has already its cells, what sheet `i` of the other one has around
    /// them. Says whether something stayed behind.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn bring_shell(&mut self, l: &mut Workbook, (to, i): (usize, usize), other: &mut Editor, trip: &Trip, styles: &HashMap<u16, u16>, formats: &mut HashMap<usize, usize>, pictures: &mut HashMap<String, String>, room: &mut Room) -> R<bool> {
        let (part, own) = (other.parts[i].clone(), self.parts[to].clone());
        let x = chunks::text(&other.package.part(&part).map_err(err)?).map_err(err)?;
        let rels = other.package.relationships(&part);
        let names = trip.from.names.iter().filter(|n| ooxml::chart::modern::is_own_name(&n.name)).map(|n| (n.name.to_lowercase(), trip.from.chart_ref(&n.name).to_string())).collect();
        let mut c = Copier { q: &mut self.package, names: ("", ""), own: names, done: HashMap::new(), room, known: Default::default(), from: Some(Abroad { q: &mut other.package, trip, pictures }), lost: false };
        let there = c.of_sheet(&part, &own).map_err(err)?;
        let mut lost = c.lost;
        let p = chunks::split(&x).map_err(err)?;
        let mut a = Tree::read(format!("{}<{}sheetData/>{}", p.before, p.pre, p.after).as_bytes()).map_err(err)?;
        if !p.pre.is_empty() {
            let uri = a.root.attr(&format!("xmlns:{}", p.pre.trim_end_matches(':'))).unwrap_or_default();
            without_prefix(&mut a.root, p.pre);
            a.root.set_attr("xmlns", &uri);
        }
        lost |= crate::tabs::without_what_stays(&mut a.root, &rels, &|id| there.contains(id));
        for n in LEFT {
            a.root.remove(n);
        }
        if let Some(e) = a.root.child_mut("sheetPr") {
            e.remove_attr("codeName");
        }
        if let Some(v) = a.root.child_mut("sheetViews") {
            // The other windows of that workbook are not here.
            let mut first = true;
            v.children.retain(|c| !matches!(c, Child::E(e) if e.is("sheetView") && !std::mem::take(&mut first)));
            for e in v.elems_mut().filter(|e| e.is("sheetView")) {
                e.remove_attr("tabSelected");
                e.set_attr("workbookViewId", "0");
                e.children.retain(|c| !matches!(c, Child::E(e) if e.is("pivotSelection")));
            }
        }
        for e in a.root.child_mut("cols").into_iter().flat_map(|c| c.elems_mut()) {
            match e.attr("style").and_then(|s| styles.get(&s.parse().ok()?)) {
                Some(s) => e.set_attr("style", &s.to_string()),
                None => e.remove_attr("style"),
            }
        }
        for e in a.root.child_mut("hyperlinks").into_iter().flat_map(|c| c.elems_mut()) {
            if let Some(n) = e.attr("location").and_then(|t| trip.formula(&t)) {
                e.set_attr("location", &n);
            }
        }
        lost |= !trip.settle(&mut a.root, i);
        trip.dress_cells(&mut a.root);
        let mut wanted = vec![];
        a.root.walk(&mut |e| wanted.extend(e.attr("dxfId").and_then(|d| d.parse::<usize>().ok())));
        wanted.retain(|d| !formats.contains_key(d));
        if !wanted.is_empty() {
            let from = other.table_styles()?.clone();
            let to = self.table_styles()?;
            for d in wanted {
                if let (std::collections::hash_map::Entry::Vacant(e), Some(n)) = (formats.entry(d), to.adopt_dxf(&from, d, |e, x, y| {
                    crate::sheet_import::adopt(e, x, y);
                    trip.dress_cells(e);
                })?) {
                    e.insert(n);
                }
            }
            self.styles_written(l);
        }
        a.root.walk_mut(&mut |e| {
            let Some(d) = e.attr("dxfId") else { return };
            match d.parse().ok().and_then(|d: usize| formats.get(&d)) {
                Some(n) => e.set_attr("dxfId", &n.to_string()),
                None => e.remove_attr("dxfId"),
            }
        });
        // Its cells, which are already as those of this workbook.
        let b = chunks::text(&self.package.part(&own).map_err(err)?).map_err(err)?;
        let o = chunks::split(&b).map_err(err)?;
        let bad = || "hoja no válida".to_string();
        if !o.pre.is_empty() {
            return Err(bad());
        }
        let around = Tree::read(format!("{}<sheetData/>{}", o.before, o.after).as_bytes()).map_err(err)?;
        for (k, v) in around.root.attributes().iter().filter(|k| k.0.starts_with("xmlns:")) {
            if a.root.attr(k).is_none() {
                a.root.set_attr(k, v);
            }
        }
        let t = String::from_utf8(a.write()).map_err(|_| bad())?;
        let (x, y) = t.split_once("<sheetData/>").ok_or_else(bad)?;
        self.package.set(&own, format!("{x}<sheetData{}>{}</sheetData>{y}", o.attrs, o.rows).into_bytes());
        Ok(lost)
    }
    /// What is printed of each sheet, and the titles that are repeated.
    pub(crate) fn bring_print_names(&mut self, l: &mut Workbook, first: usize, other: &mut Editor, trip: &Trip) -> R<()> {
        let part = other.workbook_part.clone();
        let n = other.package.xml(&part).map_err(err)?;
        let own = n.child("definedNames").into_iter().flat_map(|d| d.all_items("definedName"));
        for e in own.filter(|e| e.attr("name").is_some_and(|n| n.starts_with("_xlnm."))) {
            let Some(k) = e.num::<usize>("localSheetId").and_then(|i| trip.all.iter().position(|x| *x == i)) else { continue };
            if let (Some(name), Some(f)) = (e.attr("name"), trip.formula(e.text.trim())) {
                self.own_name(l, first + k, name, Some(f), e.attr("hidden") == Some("1"))?;
            }
        }
        Ok(())
    }
}
