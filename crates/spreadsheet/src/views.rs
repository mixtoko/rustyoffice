//! Custom views: how a workbook is seen, kept with a name. Rows and columns that are hidden, the
//! filter, what is frozen, the zoom, the place and the sheet in front.
//!
//! In XLSX there is a `customWorkbookView` for each one, and a `customSheetView` in every sheet
//! with the same `guid`. Which rows and columns are hidden is said by names of the sheet
//! (`Z_…_.wvu.Rows`), which follow the cells when some are inserted or removed. The file is the
//! only place where they are: nobody reads them until they are asked for, and undoing a change
//! brings back the parts it touched.
use crate::dump::ORDER;
use crate::edit::{Editor, R};
use crate::filter::Filter;
use crate::functions::quote_sheet;
use crate::tabs::WORKBOOK;
use crate::{cell_ref, letters, names, Range, Workbook, MAX_COLS, MAX_ROWS};
use ooxml::light_sort::LightSort as _;
use ooxml::tree::{escape, insert, Child, Elem, Tree};
use ooxml::xml::Node;
use std::fmt::Write;
use std::hash::{BuildHasher, Hasher};
use std::sync::Arc;

/// Views of a workbook, and letters of the name of one.
const MAX: usize = 255;
const MAX_NAME: usize = 255;
/// The longest formula that Excel reads.
const MAX_FORMULA: usize = 8000;

#[derive(Clone, Debug, PartialEq)]
pub struct CustomView {
    pub name: String,
    guid: String,
    /// It says which rows and columns are hidden, and the filters.
    pub hidden: bool,
    /// Number of the sheet in front, as the file has it.
    sheet: Option<u32>,
}
/// Where one is in a sheet, which only who shows it knows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub zoom: f32,
    /// Seen by pages, as it is printed.
    pub paged: bool,
    pub origin: (u32, u32),
    pub panes: crate::split::Panes,
    pub selected: Range,
}
/// What is left to do for who shows the workbook, once a view has been put.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub active: Option<usize>,
    /// Of each sheet; nothing in those that came after the view.
    pub looks: Vec<Option<Look>>,
    /// Sheets left as they were for being protected.
    pub locked: usize,
}

/// The names that go with a view say so.
pub(crate) fn is_own_name(n: &str) -> bool {
    n.starts_with("Z_") && n.contains("_.wvu.")
}
fn name_of(guid: &str, what: &str) -> String {
    format!("Z_{}_.wvu.{what}", guid.trim_matches(['{', '}']).replace('-', "_"))
}
fn new_guid() -> String {
    // Each one of these has its own random keys.
    let n = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    let (a, b) = (n(), n());
    format!("{{{:08X}-{:04X}-4{:03X}-{:04X}-{:012X}}}", a >> 32, a >> 16 & 0xFFFF, a & 0xFFF, b >> 48 & 0x3FFF | 0x8000, b & 0xFFFF_FFFF_FFFF)
}
fn is_guid(s: &str) -> bool {
    s.len() == 38 && s.starts_with('{') && s.ends_with('}') && s[1..37].bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}
fn on(v: Option<&str>, usual: bool) -> bool {
    v.map_or(usual, |v| v == "1" || v == "true")
}
fn prefix(a: &Tree) -> String {
    match a.root.prefix() {
        "" => String::new(),
        p => format!("{p}:"),
    }
}
/// Rows or columns in a row, from the first to the last of each stretch.
fn runs(v: impl Iterator<Item = u32>) -> Vec<(u32, u32)> {
    let mut o: Vec<(u32, u32)> = vec![];
    for x in v {
        match o.last_mut() {
            Some(r) if r.1 + 1 == x => r.1 = x,
            _ => o.push((x, x)),
        }
    }
    o
}
/// The rows (or columns) of `Sheet!$3:$5,Sheet!$9:$9`.
fn read_runs(l: &Workbook, i: usize, formula: &str, rows: bool) -> Vec<(u32, u32)> {
    // A name with a comma goes in quotes, and none of these has any other.
    let mut quoted = false;
    let mut v: Vec<(u32, u32)> = formula
        .split(|c| {
            quoted ^= c == '\'';
            c == ',' && !quoted
        })
        .filter_map(|t| names::range_of_ref(l, t, i))
        .filter(|(j, _)| *j == i)
        .map(|(_, r)| if rows { (r.f0, r.f1.min(MAX_ROWS - 1)) } else { (r.c0, r.c1.min(MAX_COLS - 1)) })
        .filter(|r| r.0 <= r.1)
        .collect();
    // A file may say them in any order, and many times.
    v.light_sort_by_key(|r| r.0);
    v.dedup_by(|b, a| {
        let one = b.0 <= a.1.saturating_add(1);
        if one {
            a.1 = a.1.max(b.1);
        }
        one
    });
    v
}
fn write_runs(sheet: &str, v: &[(u32, u32)], rows: bool) -> String {
    let h = quote_sheet(sheet);
    let one = |x: u32| if rows { format!("${}", x + 1) } else { format!("${}", letters(x)) };
    v.iter().map(|(a, b)| format!("{h}!{}:{}", one(*a), one(*b))).collect::<Vec<_>>().join(",")
}
/// The rows and the columns that are hidden by hand, not by a filter.
fn hidden(h: &crate::Sheet, rows: bool) -> Vec<(u32, u32)> {
    if !rows {
        return h.width.list().filter(|t| t.2 == 0. && t.0 < MAX_COLS).map(|t| (t.0, t.1.min(MAX_COLS) - 1)).collect();
    }
    let spans = h.hidden_rows();
    if h.filtering().next().is_none() {
        return spans;
    }
    runs(spans.into_iter().flat_map(|t| t.0..=t.1).filter(|f| !h.filtered(*f)))
}

impl Editor {
    /// The views of the workbook, in the order of the file.
    pub fn custom_views(&mut self) -> Vec<CustomView> {
        let part = self.workbook_part.clone();
        let Ok(n) = self.package.xml(&part) else { return vec![] };
        let Some(v) = n.child("customWorkbookViews") else { return vec![] };
        v.all_items("customWorkbookView")
            .filter_map(|x| {
                let guid = x.attr("guid").filter(|g| is_guid(g))?.to_string();
                Some(CustomView { name: x.attr("name")?.into(), guid, hidden: on(x.attr("includeHiddenRowCol"), true), sheet: x.num("activeSheetId") })
            })
            .take(MAX)
            .collect()
    }
    fn can_have_views(&self) -> R<()> {
        if self.is_csv() { Err("Un CSV solo guarda valores: guárdalo como Excel u ODS".into()) } else { Ok(()) }
    }
    /// Keeps how the workbook is seen now, in place of the view with that name if there is one.
    pub fn save_view(&mut self, l: &mut Workbook, name: &str, hidden: bool, active: usize, looks: &[Look]) -> R<()> {
        self.can_have_views()?;
        let name = name.trim();
        if name.is_empty() {
            return Err("Escribe un nombre para la vista".into());
        }
        if name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
            return Err("Ese nombre no vale para una vista".into());
        }
        let views = self.custom_views();
        let old = views.iter().position(|v| v.name.to_lowercase() == name.to_lowercase());
        if old.is_none() && views.len() >= MAX {
            return Err("Ya hay demasiadas vistas".into());
        }
        let guid = new_guid();
        self.whole(l, (active, Range::single(0, 0)), |s, l| {
            if let Some(k) = old {
                s.forget_view(l, &views[k].guid)?;
            }
            for i in 0..l.sheets.len() {
                let look = looks.get(i).copied().unwrap_or(Look { zoom: 1., paged: false, origin: (0, 0), panes: Default::default(), selected: Range::single(0, 0) });
                s.write_sheet_view(l, i, &guid, hidden, look)?;
            }
            let mut id = None;
            s.sheet_xml(|v, _| id = v.get(active).and_then(|e| e.attr("sheetId")))?;
            s.workbook_xml(|a| {
                let pre = prefix(a);
                if a.root.child("customWorkbookViews").is_none() {
                    let e = a.new(&format!("{pre}customWorkbookViews"));
                    insert(&mut a.root, e, WORKBOOK);
                }
                let e = a.from_text(&format!(
                    "<{pre}customWorkbookView name=\"{}\" guid=\"{guid}\" includePrintSettings=\"0\"{} maximized=\"1\" windowWidth=\"1600\" windowHeight=\"900\" activeSheetId=\"{}\"/>",
                    escape(name),
                    if hidden { "" } else { " includeHiddenRowCol=\"0\"" },
                    id.as_deref().unwrap_or("1")
                ));
                if let Some(v) = a.root.child_mut("customWorkbookViews") {
                    let at = old.map_or(v.children.len(), |k| k.min(v.children.len()));
                    v.children.insert(at, Child::E(e));
                }
            })
        })
    }
    pub fn remove_view(&mut self, l: &mut Workbook, k: usize) -> R<()> {
        let v = self.custom_views().into_iter().nth(k).ok_or("No existe esa vista")?;
        self.whole(l, (l.active.min(l.sheets.len().saturating_sub(1)), Range::single(0, 0)), |s, l| s.forget_view(l, &v.guid))
    }
    fn forget_view(&mut self, l: &mut Workbook, guid: &str) -> R<()> {
        let of = |e: &Elem| e.attr("guid").is_some_and(|g| g.eq_ignore_ascii_case(guid));
        let clean = |a: &mut Tree, list: &str| {
            let Some(v) = a.root.child_mut(list) else { return };
            v.children.retain(|c| !matches!(c, Child::E(e) if of(e)));
            if v.elems().next().is_none() {
                a.root.remove(list);
            }
        };
        for i in 0..l.sheets.len() {
            self.tail(l, i, |a, _| {
                clean(a, "customSheetViews");
                Ok(())
            })?;
        }
        let own = name_of(guid, "").to_lowercase();
        let its = |n: &str| n.to_lowercase().starts_with(&own);
        self.workbook_xml(|a| {
            clean(a, "customWorkbookViews");
            if let Some(n) = a.root.child_mut("definedNames") {
                n.children.retain(|c| !matches!(c, Child::E(e) if e.attr("name").is_some_and(|n| its(&n))));
                if n.elems().next().is_none() {
                    a.root.remove("definedNames");
                }
            }
        })?;
        Arc::make_mut(&mut l.names).retain(|n| !its(&n.name));
        Ok(())
    }
    fn write_sheet_view(&mut self, l: &mut Workbook, i: usize, guid: &str, with_hidden: bool, look: Look) -> R<()> {
        let h = l.sheets[i].clone();
        let at = |(f, c): (u32, u32)| format!("{}{}", letters(c), f + 1);
        let mut t = format!("guid=\"{guid}\" scale=\"{}\"", (look.zoom * 100.).round().clamp(10., 400.));
        let mut flag = |on: bool, k: &str, v: &str| {
            if on {
                let _ = write!(t, " {k}=\"{v}\"");
            }
        };
        let (rows, cols) = if with_hidden { (hidden(&h, true), hidden(&h, false)) } else { (vec![], vec![]) };
        let filter = h.filter.as_ref().filter(|_| with_hidden);
        flag(h.show_formulas, "showFormulas", "1");
        flag(!h.gridlines, "showGridLines", "0");
        flag(!h.headers, "showRowCol", "0");
        flag(!h.zeros, "zeroValues", "0");
        flag(filter.is_some_and(|g| g.active()), "filter", "1");
        flag(filter.is_some(), "showAutoFilter", "1");
        flag(!rows.is_empty(), "hiddenRows", "1");
        flag(!cols.is_empty(), "hiddenColumns", "1");
        flag(h.hidden, "state", "hidden");
        flag(look.paged, "view", "pageLayout");
        let mut inside = String::new();
        let origin = (look.origin.0.max(h.frozen.0), look.origin.1.max(h.frozen.1));
        let mut pane = "";
        let split = h.division != (0., 0.) && h.frozen == (0, 0);
        if h.frozen != (0, 0) || split {
            let (y, x) = if split { (h.division.0 * crate::split::TWIPS, h.division.1 * crate::split::TWIPS) } else { (h.frozen.0 as f32, h.frozen.1 as f32) };
            pane = if split { look.panes } else { Default::default() }.name((y, x));
            if split && origin != (0, 0) {
                let _ = write!(t, " topLeftCell=\"{}\"", at(origin));
            }
            inside += "<P:pane";
            for (k, v) in [("xSplit", x), ("ySplit", y)] {
                if v > 0. {
                    let _ = write!(inside, " {k}=\"{}\"", v.round());
                }
            }
            let _ = write!(inside, " topLeftCell=\"{}\" activePane=\"{pane}\"{}/>", at(if split { look.panes.second.unwrap_or(origin) } else { origin }), if split { "" } else { " state=\"frozen\"" });
        } else if origin != (0, 0) {
            let _ = write!(t, " topLeftCell=\"{}\"", at(origin));
        }
        let r = look.selected;
        let _ = write!(inside, "<P:selection{} activeCell=\"{}\" sqref=\"{}\"/>", if pane.is_empty() { String::new() } else { format!(" pane=\"{pane}\"") }, at((r.f0, r.c0)), r.a1());
        self.tail(l, i, |a, pre| {
            let mut e = a.from_text(&format!("<{pre}customSheetView {t}>{}</{pre}customSheetView>", inside.replace("<P:", &format!("<{pre}"))));
            if let Some(g) = filter {
                // Written after that of the sheet, for what is only known to the file.
                let f = g.write(a, pre);
                e.children.push(Child::E(a.copy(&f)));
            }
            if a.root.child("customSheetViews").is_none() {
                let v = a.new(&format!("{pre}customSheetViews"));
                insert(&mut a.root, v, ORDER);
            }
            if let Some(v) = a.root.child_mut("customSheetViews") {
                v.children.push(Child::E(e));
            }
            Ok(())
        })?;
        for (what, v, is_rows) in [("Rows", &rows, true), ("Cols", &cols, false)] {
            if v.is_empty() {
                continue;
            }
            let f = write_runs(&h.name, v, is_rows);
            if f.len() > MAX_FORMULA {
                return Err("Hay demasiadas filas o columnas ocultas sueltas para guardarlas en una vista".into());
            }
            self.own_name(l, i, &name_of(guid, what), Some(f), true)?;
        }
        if let Some(g) = filter {
            let f = names::absolute_ref(l, i, g.range);
            self.own_name(l, i, &name_of(guid, "FilterData"), Some(f), true)?;
        }
        Ok(())
    }
    /// Puts the workbook as a view says, in one step. The rest is for who shows it.
    pub fn show_view(&mut self, l: &mut Workbook, k: usize) -> R<Shown> {
        self.can_have_views()?;
        let v = self.custom_views().into_iter().nth(k).ok_or("No existe esa vista")?;
        let front = l.active.min(l.sheets.len().saturating_sub(1));
        self.whole(l, (front, Range::single(0, 0)), |s, l| {
            let mut shown = Shown::default();
            let mut states = vec![];
            for i in 0..l.sheets.len() {
                let mut own = None;
                s.tail(l, i, |a, _| {
                    let e = a.root.child("customSheetViews").and_then(|x| x.elems().find(|e| e.attr("guid").is_some_and(|g| g.eq_ignore_ascii_case(&v.guid))));
                    own = e.map(|e| {
                        let mut t = String::new();
                        e.write(&mut t);
                        t
                    });
                    Ok(())
                })?;
                let own = own.and_then(|t| Node::read(t.as_bytes()).ok());
                shown.looks.push(own.as_ref().map(look_of));
                let Some(n) = own else { continue };
                states.push((i, n.attr("state").is_some_and(|x| x != "visible")));
                if l.sheets[i].protected {
                    shown.locked += 1;
                    continue;
                }
                s.show_sheet_view(l, i, &v, &n)?;
            }
            // Those that come into view first: one has to be left.
            states.light_sort_by_key(|x| x.1);
            if !l.structure {
                for (i, hide) in states {
                    if l.sheets[i].hidden != hide && (!hide || l.sheets.iter().filter(|h| !h.hidden).count() > 1) {
                        s.unrecorded(|s| s.hide_sheet(l, i, hide))?;
                    }
                }
            }
            let mut ids = vec![];
            s.sheet_xml(|v, _| ids = v.iter().map(|e| e.attr("sheetId").and_then(|x| x.parse::<u32>().ok())).collect())?;
            shown.active = v.sheet.and_then(|x| ids.iter().position(|y| *y == Some(x))).filter(|i| l.sheets.get(*i).is_some_and(|h| !h.hidden));
            Ok(shown)
        })
    }
    fn show_sheet_view(&mut self, l: &mut Workbook, i: usize, v: &CustomView, n: &Node) -> R<()> {
        let h = Arc::make_mut(&mut l.sheets[i]);
        h.show_formulas = on(n.attr("showFormulas"), false);
        h.gridlines = on(n.attr("showGridLines"), true);
        h.headers = on(n.attr("showRowCol"), true);
        h.zeros = on(n.attr("zeroValues"), true);
        let pane = n.child("pane");
        let frozen = pane.filter(|p| p.attr("state").is_some_and(|s| s != "split"));
        let k = |p: &Node, a: &str, max: u32| p.num::<f64>(a).filter(|x| *x >= 0.).map_or(0, |x| x as u32).min(max);
        h.frozen = frozen.map_or((0, 0), |p| (k(p, "ySplit", 1000), k(p, "xSplit", 100)));
        h.division = if frozen.is_some() { (0., 0.) } else { pane.and_then(crate::split::read_pane).unwrap_or((0., 0.)) };
        (self.k[i].view, self.k[i].show_formulas, self.k[i].frozen) = (true, true, true);
        if !v.hidden {
            return Ok(());
        }
        let range = |what: &str| {
            let name = name_of(&v.guid, what);
            l.names.iter().find(|x| x.sheet == Some(i) && x.name.eq_ignore_ascii_case(&name)).map(|x| x.formula.clone())
        };
        let list = |what: &str, rows: bool| range(what).map_or(vec![], |f| read_runs(l, i, &f, rows));
        let (rows, cols) = (list("Rows", true), list("Cols", false));
        // Where the list is now: the name has followed it, and what the view says has not.
        let now = range("FilterData").and_then(|f| names::range_of_ref(l, &f, i)).filter(|r| r.0 == i).map(|r| r.1);
        let filter = n.child("autoFilter").and_then(|f| Filter::read(f, &l.styles.dxf)).and_then(|g| moved(g, now)).filter(|g| {
            // One over a table is of the table, and not of the sheet.
            !l.sheets[i].tables.iter().any(|t| crate::areas::intersect(t.range, g.range).is_some())
        });
        self.hide_exactly(l, i, &cols);
        self.filter_and_hide(l, i, &rows, filter)
    }
    fn hide_exactly(&mut self, l: &mut Workbook, i: usize, hide: &[(u32, u32)]) {
        let now: Vec<(u32, u32)> = hidden(&l.sheets[i], false);
        if now == hide {
            return;
        }
        now.iter().for_each(|x| self.show(l, i, false, x.0, x.1, true));
        hide.iter().for_each(|x| self.show(l, i, false, x.0, x.1, false));
    }
    /// The rows that the filter leaves and are not in the list. Those that a table filters stay as they are.
    fn filter_and_hide(&mut self, l: &mut Workbook, i: usize, hide: &[(u32, u32)], filter: Option<Filter>) -> R<()> {
        let (from, to, pass) = match &filter {
            Some(g) => l.shown_rows(i, Some(g), g.range),
            None => (0, 0, vec![]),
        };
        let h = &l.sheets[i];
        let tables: Vec<Range> = h.tables.iter().filter_map(|t| t.filter.as_ref()).filter(|g| g.active()).map(|g| g.range).collect();
        let before = h.clone();
        // Those down to the end go all at once.
        let rest = hide.last().filter(|r| r.1 >= MAX_ROWS - 1).map(|r| r.0);
        match rest {
            Some(from) => self.hide_rest(l, i, from),
            None => self.show_rest(l, i, 0),
        }
        let h = &l.sheets[i];
        let ends = hide.iter().copied().chain(h.hidden_rows()).filter(|r| r.1 < MAX_ROWS - 1).map(|r| r.1);
        let last = ends.chain(rest.map(|r| r.saturating_sub(1))).fold(to, u32::max).min(MAX_ROWS - 1);
        let mut show = vec![true; last as usize + 1];
        for (a, b) in hide {
            if *a <= last {
                show[*a as usize..=(*b).min(last) as usize].fill(false);
            }
        }
        for (f, on) in (from..=to).zip(&pass) {
            show[f as usize] &= on;
        }
        for r in tables {
            for f in r.f0 + 1..=r.f1.min(last) {
                show[f as usize] = before.height.size(f) > 0.;
            }
        }
        self.set_shown(l, i, filter, (0, last), &|f| show[f as usize]);
        if Arc::make_mut(&mut l.sheets[i]).advanced.take().is_some() {
            self.name_advanced(l, i)?;
        }
        Ok(())
    }
}
/// A filter where its list is now. Nothing if it has another width: the columns are not the same.
fn moved(g: Filter, now: Option<Range>) -> Option<Filter> {
    let Some(r) = now.filter(|r| *r != g.range) else { return Some(g) };
    if r.c1 - r.c0 != g.range.c1 - g.range.c0 || r.f1 <= r.f0 {
        return None;
    }
    let to = |c: u32| c - g.range.c0 + r.c0;
    Some(Filter { criteria: g.criteria.into_iter().map(|(c, k)| (to(c), k)).collect(), range: r, any: g.any.into_iter().map(|b| b.into_iter().map(|(c, k)| (to(c), k)).collect()).collect() })
}
fn look_of(n: &Node) -> Look {
    let within = |c: &(u32, u32)| c.0 < MAX_ROWS && c.1 < MAX_COLS;
    let cell = |t: Option<&str>| t.and_then(cell_ref).filter(within);
    // Of a split window, that of the first pane: the other goes with the panes.
    let split = n.child("pane").and_then(crate::split::read_pane).is_some();
    let panes = if split { crate::split::Panes::read(n) } else { Default::default() };
    let origin = cell(n.child("pane").filter(|_| !split).and_then(|p| p.attr("topLeftCell"))).or(cell(n.attr("topLeftCell"))).unwrap_or((0, 0));
    let s = n.all_items("selection").last();
    let selected = s.and_then(|s| Range::read(s.attr("sqref")?.split_whitespace().next()?)).filter(|r| within(&(r.f1, r.c1)) && r.f0 <= r.f1 && r.c0 <= r.c1);
    let selected = selected.or(crate::place::read(n).map(|(f, c)| Range::single(f, c))).unwrap_or(Range::single(0, 0));
    Look { zoom: (n.num::<f32>("scale").filter(|z| z.is_finite()).unwrap_or(100.) / 100.).clamp(0.1, 4.), paged: n.attr("view") == Some("pageLayout"), origin, panes, selected }
}

#[cfg(test)]
#[path = "views_tests.rs"]
mod tests;
